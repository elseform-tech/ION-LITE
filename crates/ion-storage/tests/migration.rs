use ion_storage::Store;
use rusqlite::Connection;
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

struct Profile(PathBuf);
impl Profile {
    fn new() -> Self {
        let home = std::env::temp_dir().join(format!(
            "ion-migration-{}-{:?}-{}",
            std::process::id(),
            std::thread::current().id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&home).unwrap();
        fs::create_dir(home.join("v2")).unwrap();
        Self(home.canonicalize().unwrap())
    }
    fn path(&self) -> PathBuf {
        self.0.join("v2/ion.sqlite3")
    }
    fn db(&self) -> Connection {
        Connection::open(self.path()).unwrap()
    }
}
impl Drop for Profile {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn upgrade_v1_preserves_history_and_never_reclaims_interrupted_work() {
    let profile = Profile::new();
    let db = profile.db();
    db.execute_batch(include_str!("../migrations/001.sql"))
        .unwrap();
    db.execute_batch(r#"
        UPDATE profile SET used=1;
        INSERT INTO projects VALUES('p',0,'{"id":"p","tasks":[]}');
        INSERT INTO tasks VALUES('t','p',0,'{"id":"t","turns":[]}');
        INSERT INTO turns VALUES('done','t',0,'{"id":"done","status":"done","text":"old report","extra":42}');
        INSERT INTO turns VALUES('active','t',1,'{"id":"active","status":"working","jobs":[]}');
        INSERT INTO jobs VALUES('j','active',0,'{"id":"j","status":"staged","integration":"isolated","text":"partial"}');
        INSERT INTO operations VALUES('pending','one',NULL);
        INSERT INTO operations VALUES('finished','two','{"ok":true}');
    "#).unwrap();
    drop(db);
    let mut store = Store::open(&profile.0).unwrap();
    let recovered = store.load().unwrap();
    let turns = &recovered[0]["tasks"][0]["turns"];
    assert_eq!(
        turns[0],
        json!({"id":"done","status":"done","text":"old report","extra":42})
    );
    assert_eq!(turns[1]["status"], "stopped");
    let job = &turns[1]["jobs"][0];
    assert_eq!(job["status"], "stopped");
    assert_eq!(job["integration"], "recovery");
    assert_eq!(job["text"], "partial");
    assert!(!store.claim("pending", "one").unwrap());
    assert_eq!(store.result("pending").unwrap(), None);
    drop(store);
    for _ in 0..2 {
        let mut reopened = Store::open(&profile.0).unwrap();
        assert_eq!(reopened.load().unwrap(), recovered);
        assert!(!reopened.claim("pending", "one").unwrap());
        assert_eq!(
            reopened.result("finished").unwrap(),
            Some(json!({"ok":true}))
        );
    }
    let db = profile.db();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert!(
        db.query_row(
            "SELECT source_sha256 IS NULL AND used=1 FROM profile",
            [],
            |row| row.get::<_, bool>(0)
        )
        .unwrap()
    );
}

#[test]
fn future_database_is_refused_without_writes() {
    let profile = Profile::new();
    profile.db().execute_batch("CREATE TABLE future(data TEXT); INSERT INTO future VALUES('preserve me'); PRAGMA user_version=999;").unwrap();
    let before = fs::read(profile.path()).unwrap();
    assert!(Store::open(&profile.0).is_err());
    assert_eq!(fs::read(profile.path()).unwrap(), before);
}

#[test]
fn failure_at_import_marker_rolls_back_rows_and_allows_retry() {
    let profile = Profile::new();
    let source = profile.0.join("projects.json");
    let original=json!([{"id":"p","cwd":profile.0.join("workspace"),"tasks":[{"id":"t","title":"Sample","threads":{"chief":"legacy"},"turns":[]}]}]).to_string();
    fs::write(&source, &original).unwrap();
    drop(Store::open(&profile.0).unwrap());
    profile
        .db()
        .execute_batch(
            "CREATE TRIGGER interrupt_import BEFORE UPDATE OF legacy_backup ON profile
        WHEN EXISTS (SELECT 1 FROM tasks)
        BEGIN SELECT RAISE(ABORT,'interrupted at marker'); END;",
        )
        .unwrap();
    let mut store = Store::open(&profile.0).unwrap();
    let prior = profile.0.join("v2/legacy-prior.json");
    fs::write(&prior, "untouched").unwrap();
    let error = store.import_legacy(&source).unwrap_err();
    assert!(error.contains("interrupted at marker"), "{error}");
    let backups: Vec<_> = fs::read_dir(profile.0.join("v2"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    assert_eq!(backups, std::slice::from_ref(&prior));
    assert_eq!(fs::read_to_string(prior).unwrap(), "untouched");
    drop(store);
    let db = profile.db();
    assert!(db.query_row("SELECT used=0 AND legacy_backup IS NULL AND source_sha256 IS NULL AND NOT EXISTS(SELECT 1 FROM projects) AND NOT EXISTS(SELECT 1 FROM tasks) FROM profile",[],|row|row.get::<_,bool>(0)).unwrap());
    db.execute_batch("DROP TRIGGER interrupt_import").unwrap();
    drop(db);
    let mut store = Store::open(&profile.0).unwrap();
    let imported = store.import_legacy(&source).unwrap();
    let task = &imported[0]["tasks"][0];
    assert_eq!(task["nativeThreads"]["chief"], "legacy");
    assert!(task.get("threads").is_none());
    drop(store);
    let mut reopened = Store::open(&profile.0).unwrap();
    assert_eq!(reopened.load().unwrap(), imported);
    assert!(reopened.import_legacy(&source).is_err());
    let committed: String = profile
        .db()
        .query_row("SELECT legacy_backup FROM profile", [], |row| row.get(0))
        .unwrap();
    assert!(profile.0.join("v2").join(committed).is_file());
    assert_eq!(fs::read_to_string(source).unwrap(), original);
}
