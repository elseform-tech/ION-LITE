//! Isolate local journal and witness behavior without independent custody.
#![cfg(all(debug_assertions, unix))]

use crate::v3::{Source, activation, deletion, recovery};
use serde_json::json;
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

struct Lab(PathBuf);
impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn preview_cannot_replace_a_live_writer_or_discard_a_later_metadata_edit() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("ion-writable-{}-{nonce}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let lab = Lab(dir);
    let home = lab.0.join("profile");
    let journal = lab.0.join("journal");
    for path in [&home, &journal] {
        fs::DirBuilder::new().mode(0o700).create(path).unwrap();
    }
    let input = lab.0.join("projects.json");
    fs::write(
        &input,
        include_bytes!("../../../tests/fixtures/v3/electron.json"),
    )
    .unwrap();
    let source = Source::Electron(&input);
    let mut profile = activation::open(&home, source).unwrap();
    let head = deletion::initialize(&profile.db, &journal).unwrap();
    let edit = |title: &str| json!({"id":"t1","title":title,"archived":true,"pinned":false});
    profile.edit_chat("p1", &edit("Checkpoint")).unwrap();
    let proof = recovery::capture(
        &profile,
        source,
        &head,
        SystemTime::now() + Duration::from_secs(300),
    )
    .unwrap();
    assert!(recovery::restore(&lab.0, &proof, &head).is_err());
    // This write advances the witness without advancing the deletion journal.
    profile.edit_chat("p1", &edit("Later title")).unwrap();
    let main = PathBuf::from(profile.db.path().unwrap());
    drop(profile);
    assert!(recovery::restore(&lab.0, &proof, &head).is_err());
    let saved = lab.0.join("detached.sqlite3");
    fs::rename(&main, &saved).unwrap();
    let witness = home.join("revision.witness");
    let before = fs::read(&witness).unwrap();

    let mut foreign = head.clone();
    foreign.lineage.push_str("-foreign");
    assert!(recovery::open(&lab.0, &proof, &foreign).is_err());
    assert!(recovery::restore(&lab.0, &proof, &foreign).is_err());
    let preview = recovery::open(&lab.0, &proof, &head).unwrap();
    assert_eq!(
        preview.chat("p1", "t1", None).unwrap()["title"],
        "Checkpoint"
    );
    drop(preview);
    let failure = recovery::restore(&lab.0, &proof, &head)
        .err()
        .expect("lost an ordinary committed edit");
    assert!(failure.contains("revision mismatch"), "{failure}");
    assert!(!home.join("restored").try_exists().unwrap());
    assert!(!main.try_exists().unwrap());
    assert_eq!(fs::read(witness).unwrap(), before);
    fs::rename(saved, main).unwrap();
    let original = activation::open(&home, source).unwrap();
    assert_eq!(
        crate::v3::desktop_read::chat(&original.db, "p1", "t1", None).unwrap()["title"],
        "Later title"
    );
}

#[test]
fn abrupt_exit_during_restored_chat_edit_preserves_last_commit() {
    use rusqlite::{Connection, OpenFlags};
    use std::{process::Command, time::Instant};

    const CHILD: &str = "ION_TEST_RESTORED_EDIT";
    let root = |nonce: &str| {
        std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("ion-restored-edit-{nonce}"))
    };
    if let Ok(nonce) = std::env::var(CHILD) {
        assert!(nonce.len() == 32 && nonce.bytes().all(|c| c.is_ascii_hexdigit()));
        let head = deletion::Head {
            lineage: std::env::var("ION_TEST_LINEAGE").unwrap(),
            digest: std::env::var("ION_TEST_DIGEST").unwrap(),
            sequence: 0,
        };
        let mut writer = recovery::reopen(
            &root(&nonce),
            &std::env::var("ION_TEST_PROOF").unwrap(),
            &head,
        )
        .unwrap();
        writer
            .edit_chat(
                "p1",
                &json!({"id":"t1","title":"Interrupted","pinned":true,"archived":false}),
            )
            .unwrap();
        panic!("reader did not block the restored commit");
    }

    let nonce = format!(
        "{:032x}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let dir = root(&nonce);
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let lab = Lab(dir);
    let home = lab.0.join("profile");
    let journal = lab.0.join("journal");
    for path in [&home, &journal] {
        fs::DirBuilder::new().mode(0o700).create(path).unwrap();
    }
    let input = lab.0.join("projects.json");
    fs::write(
        &input,
        include_bytes!("../../../tests/fixtures/v3/electron.json"),
    )
    .unwrap();
    let source = Source::Electron(&input);
    let mut profile = activation::open(&home, source).unwrap();
    let head = deletion::initialize(&profile.db, &journal).unwrap();
    assert_eq!(head.sequence, 0);
    profile
        .edit_chat(
            "p1",
            &json!({"id":"t1","title":"Checkpoint","archived":true}),
        )
        .unwrap();
    let proof = recovery::capture(
        &profile,
        source,
        &head,
        SystemTime::now() + Duration::from_secs(300),
    )
    .unwrap();
    let main = PathBuf::from(profile.db.path().unwrap());
    drop(profile);
    let saved = lab.0.join("detached.sqlite3");
    fs::rename(&main, &saved).unwrap();
    let original = fs::read(&saved).unwrap();
    let mut restored = recovery::restore(&lab.0, &proof, &head).unwrap();
    restored
        .edit_chat(
            "p1",
            &json!({"id":"t1","title":"Committed","archived":true}),
        )
        .unwrap();
    let expected = restored.history().unwrap();
    drop(restored);

    let candidate = home.join("restored/ion.sqlite3");
    let witness = home.join("revision.witness");
    let revision = |path: &std::path::Path, sql: &str| {
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap()
            .query_row(sql, [], |r| r.get::<_, i64>(0))
            .unwrap()
    };
    let before = revision(&witness, "SELECT revision FROM revision_guard");
    // A SHARED reader permits both rollback journals to be written but
    // prevents the writer from acquiring EXCLUSIVE to complete its commit.
    let reader = Connection::open_with_flags(&candidate, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    reader
        .execute_batch("BEGIN; SELECT revision FROM profile;")
        .unwrap();
    let page_size = revision(&candidate, "PRAGMA page_size") as u64;
    let main_log = home.join("restored/ion.sqlite3-journal");
    let witness_log = home.join("revision.witness-journal");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "v3::recovery::local_tests::abrupt_exit_during_restored_chat_edit_preserves_last_commit",
        ])
        .env(CHILD, &nonce)
        .env("ION_TEST_LINEAGE", &head.lineage)
        .env("ION_TEST_DIGEST", &head.digest)
        .env("ION_TEST_PROOF", &proof)
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let pending = loop {
        if child.try_wait().unwrap().is_some() || Instant::now() >= deadline {
            break false;
        }
        // Both the profile and task pages must have entered the main journal.
        if main_log.metadata().is_ok_and(|m| m.len() > 2 * page_size)
            && witness_log.metadata().is_ok_and(|m| m.len() > 0)
        {
            break true;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let _ = child.kill();
    let exit = child.wait().unwrap();
    assert!(
        pending && exit.code().is_none(),
        "child did not reach blocked commit: {exit}"
    );
    drop(reader);
    for _ in 0..2 {
        let writer = recovery::reopen(&lab.0, &proof, &head).unwrap();
        assert_eq!(writer.history().unwrap(), expected);
        drop(writer);
        assert_eq!(revision(&candidate, "SELECT revision FROM profile"), before);
        assert_eq!(
            revision(&witness, "SELECT revision FROM revision_guard"),
            before
        );
    }
    assert!(recovery::restore(&lab.0, &proof, &head).is_err());
    assert!(!main.exists());
    assert_eq!(fs::read(saved).unwrap(), original);
}
