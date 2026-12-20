use ion_storage::v3::{
    self, Source,
    admission::{Admission, Assignment, Intent, admit, lookup},
};
use rusqlite::Connection;
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

struct Lab(PathBuf);
impl Drop for Lab {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn competing_writer_prevents_admission() {
    rehearse(false);
}

#[test]
fn full_database_rolls_back_task_and_first_write() {
    rehearse(true);
}

fn rehearse(full: bool) {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let lab =
        Lab(std::env::temp_dir().join(format!("ion-fault-{}-{nonce}-{full}", std::process::id())));
    fs::create_dir(&lab.0).unwrap();
    let source = lab.0.join("original.sqlite");
    Connection::open(&source)
        .unwrap()
        .execute_batch(include_str!("fixtures/v3/v2.sql"))
        .unwrap();
    let before = fs::read(&source).unwrap();
    let stage = lab.0.join("stage");
    fs::create_dir(&stage).unwrap();
    let pending = v3::stage(&stage, Source::Sqlite(&source)).unwrap();
    // Simulate activation only on a detached disposable copy.
    let path = lab.0.join("writer.sqlite");
    fs::copy(&pending, &path).unwrap();
    let open = || {
        let db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        db.busy_timeout(Duration::from_millis(10)).unwrap();
        db
    };
    let mut db = open();
    let epoch: String = db
        .query_row("SELECT admission_epoch FROM profile", [], |row| row.get(0))
        .unwrap();
    let key = format!("{epoch}:request");
    let prompt = "a".repeat(if full { 32000 } else { 12 });
    let v = json!({"version":1});
    let intent = Intent {
        project: "p1",
        task: None,
        client_operation_id: &key,
        prompt: &prompt,
        recipients: &[],
        pins: &v,
        access: "approval",
    };
    let assignment = Assignment {
        new_task_id: "next",
        title: "New chat",
        defaults: &v,
        turn_id: "send",
        now: 10,
        recipients: &v,
        limits: &v,
        routing: &v,
        verification_policy: &v,
    };
    let unchanged = |db: &Connection| {
        assert!(db.is_autocommit());
        assert_eq!(lookup(db, &intent).unwrap(), None);
        db.query_row(
            "SELECT 1 FROM profile WHERE revision=0 AND first_write_revision IS NULL
            AND (SELECT count(*) FROM tasks)=1 AND (SELECT count(*) FROM turns)=2
            AND NOT EXISTS(SELECT 1 FROM submissions)",
            [],
            |_| Ok(()),
        )
        .unwrap();
    };
    assert_eq!(
        admit(&mut db, &intent, &assignment).unwrap_err(),
        "Inactive profile"
    );
    unchanged(&db);
    db.execute_batch("UPDATE profile SET activated_at=created_at")
        .unwrap();
    let blocker = open();
    if full {
        // Fit existing rows but deny the prompt its overflow pages.
        let pages: i64 = db
            .pragma_query_value(None, "page_count", |row| row.get(0))
            .unwrap();
        db.execute_batch(&format!("PRAGMA max_page_count={pages}"))
            .unwrap();
    } else {
        blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    }
    let failure = admit(&mut db, &intent, &assignment).unwrap_err();
    assert!(
        failure.contains(if full {
            "database or disk is full"
        } else {
            "database is locked"
        }),
        "{failure}"
    );
    unchanged(&db);
    drop(blocker);
    drop(db);
    let mut db = open();
    unchanged(&db);
    let Admission::Created(receipt) = admit(&mut db, &intent, &assignment).unwrap() else {
        panic!("Missing launch authorization")
    };
    drop(db);
    let mut db = open();
    assert_eq!(
        admit(&mut db, &intent, &assignment).unwrap(),
        Admission::Replay(receipt)
    );
    db.query_row("SELECT 1 FROM profile WHERE revision=1 AND first_write_revision=1
        AND (SELECT count(*) FROM tasks)=2 AND (SELECT count(*) FROM turns)=3
        AND (SELECT count(*) FROM submissions)=1 AND EXISTS(SELECT 1 FROM turns WHERE turn_id='send' AND prompt=?1)",
        [&prompt],|_|Ok(())).unwrap();
    assert_eq!(fs::read(&source).unwrap(), before);
    unchanged(&v3::inspect(&pending).unwrap());
}
