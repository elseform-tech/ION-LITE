#![cfg(all(debug_assertions, unix))]

use ion_storage::v3::{Source, activation, deletion, recovery};
use serde_json::json;
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    time::{Duration, SystemTime},
};

struct Lab(PathBuf);
impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn recovery_preserves_native_edits_and_imported_reports_for_both_sqlite_sources() {
    use ion_storage::v3::{desktop_read, recovery::custody};
    use rusqlite::Connection;
    for sql in [
        include_str!("fixtures/v3/v1.sql"),
        include_str!("fixtures/v3/v2.sql"),
    ] {
        let nonce: String = Connection::open_in_memory()
            .unwrap()
            .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))
            .unwrap();
        let root = Lab(std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("ion-recovery-{nonce}")));
        let lab = root.0.join("lab");
        let custody_dir = root.0.join("custody");
        let home = lab.join("profile");
        let journal = lab.join("journal");
        for dir in [&root.0, &lab, &home, &journal, &custody_dir] {
            fs::DirBuilder::new().mode(0o700).create(dir).unwrap();
        }
        let closed = lab.join("closed.sqlite3");
        Connection::open(&closed)
            .unwrap()
            .execute_batch(sql)
            .unwrap();
        let original = fs::read(&closed).unwrap();
        let source = Source::Sqlite(&closed);
        let mut profile = activation::open(&home, source).unwrap();
        let head = deletion::initialize(&profile.db, &journal).unwrap();
        custody::initialize(&custody_dir, &lab, &head).unwrap();
        profile
            .edit_chat("p1", &json!({"id":"t1","title":"Saved","pinned":true}))
            .unwrap();
        let seal = recovery::capture(
            &profile,
            source,
            &head,
            SystemTime::now() + Duration::from_secs(300),
        )
        .unwrap();
        custody::checkpoint(&custody_dir, &lab, &head, &seal).unwrap();
        let main = PathBuf::from(profile.db.path().unwrap());
        let mut expected = desktop_read::chat(&profile.db, "p1", "t1", None).unwrap();
        assert_eq!(expected["turns"][0]["jobs"][0]["text"], "18 ms");
        assert_eq!(expected["turns"][1]["status"], "stopped");
        drop(profile);
        fs::rename(main, lab.join("held.sqlite3")).unwrap();
        fs::rename(&closed, lab.join("offline-source")).unwrap();
        for _ in 0..2 {
            assert_eq!(
                recovery::open(&lab, &seal, &head)
                    .unwrap()
                    .chat("p1", "t1", None)
                    .unwrap(),
                expected
            );
        }
        drop(recovery::restore_with_custody(&lab, &custody_dir).unwrap());
        fs::rename(lab.join("recovery"), root.0.join("detached")).unwrap();
        let database = home.join("restored/ion.sqlite3");
        let witness = home.join("revision.witness");
        let external = custody_dir.join("head.json");
        let snapshot = || [&database, &witness, &external].map(|path| fs::read(path).unwrap());
        let prior = snapshot();
        let reopen = || recovery::reopen_with_custody(&lab, &custody_dir);
        {
            let mut writer = reopen().unwrap();
            writer
                .edit_chat(
                    "p1",
                    &json!({"id":"t1","title":"Restored title","pinned":true}),
                )
                .unwrap();
        }
        expected["title"] = json!("Restored title");
        let latest = snapshot();
        assert!(prior.iter().zip(&latest).all(|(old, new)| old != new));
        let read = || {
            let view = recovery::offline(&lab, &custody_dir).unwrap();
            assert_eq!(
                desktop_read::chat(&view.db, "p1", "t1", None).unwrap(),
                expected
            );
            assert!(reopen().is_err());
        };
        read();
        let refuse = || {
            let before = snapshot();
            for _ in 0..2 {
                assert!(recovery::offline(&lab, &custody_dir).is_err());
                assert!(reopen().is_err());
                assert_eq!(snapshot(), before);
            }
        };
        fs::write(&database, &prior[0]).unwrap();
        refuse();
        // The old database and witness agree with each other, but not with custody.
        fs::write(&witness, &prior[1]).unwrap();
        refuse();
        fs::write(&database, &latest[0]).unwrap();
        fs::write(&witness, &latest[1]).unwrap();
        fs::write(&external, &prior[2]).unwrap();
        refuse();
        fs::write(&external, &latest[2]).unwrap();
        for _ in 0..2 {
            read();
            assert_eq!(snapshot(), latest);
        }
        assert_eq!(fs::read(lab.join("offline-source")).unwrap(), original);
    }
}
