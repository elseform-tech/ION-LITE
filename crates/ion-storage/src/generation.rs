//! Offline staging only. The caller supplies a frozen source, rechecks its digest
//! during verification and owns any subsequent activation under fresh locks.
use super::{ProfileLock, Result, err, private_file};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};

fn sync_dir(dir: &Path) -> Result<()> {
    File::open(dir).and_then(|f| f.sync_all()).map_err(err)
}

fn create_dir(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path).map_err(err)?;
    sync_dir(path.parent().ok_or("Missing generation parent")?)
}

// Reject links, including dangling links, before opening any existing artifact.
fn exists(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_symlink() => Err("Unexpected symbolic link in staging profile".into()),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(err(e)),
    }
}

pub(crate) fn lock(dir: &Path) -> Result<ProfileLock> {
    let path = dir.join("profile.lock");
    let file = private_file(&path, !exists(&path)?)?;
    file.try_lock()
        .map_err(|e| format!("Staging profile in use: {e}"))?;
    Ok(ProfileLock(file))
}

fn record(root: &Path, pending: &Value) -> Result<()> {
    let temp = root.join(format!(".pending-{}.tmp", random_id()?));
    let mut file = private_file(&temp, true)?;
    file.write_all(pending.to_string().as_bytes())
        .map_err(err)?;
    file.sync_all().map_err(err)?;
    fs::rename(temp, root.join("pending-migration.json")).map_err(err)?;
    sync_dir(root)
}

fn random_id() -> Result<String> {
    Connection::open_in_memory()
        .map_err(err)?
        .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))
        .map_err(err)
}

fn configure(db: &Connection) -> Result<()> {
    db.busy_timeout(std::time::Duration::from_secs(2))
        .map_err(err)?;
    db.execute_batch("PRAGMA foreign_keys=ON;").map_err(err)?;
    let keys: bool = db
        .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
        .map_err(err)?;
    let mode: String = db
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .map_err(err)?;
    if !keys || mode != "delete" {
        return Err("Staging requires foreign keys and DELETE journaling".into());
    }
    Ok(())
}

pub(crate) fn stage(
    root: &Path,
    source_digest: &str,
    prepare: impl FnOnce(&Path) -> Result<()>,
    build: impl FnOnce(&Transaction<'_>, &str) -> Result<()>,
    verify: impl Fn(&Connection, &str) -> Result<()>,
) -> Result<PathBuf> {
    if !root.is_absolute() || source_digest.trim().is_empty() || !exists(root)? {
        return Err("Supply an explicit staging root and source digest".into());
    }
    let root = root.canonicalize().map_err(err)?;
    if root.parent().is_none()
        || std::env::home_dir()
            .and_then(|p| p.canonicalize().ok())
            .as_ref()
            == Some(&root)
    {
        return Err("Choose a disposable staging directory".into());
    }
    for entry in fs::read_dir(&root).map_err(err)? {
        let name = entry.map_err(err)?.file_name();
        if !matches!(
            name.to_str(),
            Some("profile.lock" | "v2" | "v3" | "pending-migration.json")
        ) {
            return Err("Unrecognized or active staging root".into());
        }
    }
    let _root_lock = lock(&root)?;
    let v2 = root.join("v2");
    let _old_lock = if exists(&v2)? { Some(lock(&v2)?) } else { None };
    let stages = root.join("v3");
    let marker = root.join("pending-migration.json");
    let resume = exists(&marker)?;
    let mut pending = if resume {
        let value: Value = serde_json::from_slice(&fs::read(&marker).map_err(err)?).map_err(err)?;
        if value["source_digest"] != source_digest
            || value["version"] != 3
            || !value["ready"].is_boolean()
        {
            return Err("Staged source or schema changed".into());
        }
        value
    } else {
        if exists(&stages)? {
            return Err("Untracked generation. Inspect before retrying.".into());
        }
        let value = json!({"version":3,"generation_id":random_id()?,"source_digest":source_digest,"ready":false});
        record(&root, &value)?;
        create_dir(&stages)?;
        value
    };
    if pending["ready"] == true {
        pending["ready"] = false.into();
        record(&root, &pending)?;
    }
    let id = pending["generation_id"]
        .as_str()
        .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("Invalid pending generation")?;
    let dir = stages.join(id);
    let path = dir.join("ion.sqlite3");
    if resume {
        if !exists(&stages)? || !exists(&dir)? || !exists(&path)? {
            return Err("Incomplete staging layout. Inspect before retrying.".into());
        }
    } else {
        create_dir(&dir)?;
    }
    let _generation_lock = lock(&dir)?;
    if !resume {
        prepare(&dir)?;
        sync_dir(&dir)?;
        private_file(&path, true)?;
        let mut db =
            Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(err)?;
        configure(&db)?;
        db.execute_batch("PRAGMA synchronous=FULL;").map_err(err)?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        tx.execute_batch(include_str!("../migrations/003.sql"))
            .map_err(err)?;
        build(&tx, id)?;
        tx.pragma_update(None, "user_version", 3).map_err(err)?;
        tx.commit().map_err(err)?;
        db.close().map_err(|(_, e)| err(e))?;
        sync_dir(&dir)?;
    }
    let digest = crate::v3::source::file_digest(&path)?;
    if pending.get("database_digest").is_some_and(|v| *v != digest) {
        return Err("Staged content changed after commit".into());
    }
    for _ in 0..2 {
        let db =
            Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
        configure(&db)?;
        db.execute_batch("PRAGMA query_only=ON;").map_err(err)?;
        let version: i64 = db
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(err)?;
        let integrity: String = db
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(err)?;
        if version != 3
            || integrity != "ok"
            || db
                .query_row("PRAGMA foreign_key_check", [], |_| Ok(()))
                .optional()
                .map_err(err)?
                .is_some()
        {
            return Err("Staged database failed integrity or schema checks".into());
        }
        let inactive: bool = db
            .query_row(
                "SELECT generation_id=?1 AND activated_at IS NULL
             AND first_write_revision IS NULL FROM profile",
                [id],
                |r| r.get(0),
            )
            .map_err(err)?;
        if !inactive {
            return Err("Mismatched or already active generation".into());
        }
        verify(&db, id)?;
        db.close().map_err(|(_, e)| err(e))?;
    }
    if crate::v3::source::file_digest(&path)? != digest {
        return Err("Staged content changed during verification".into());
    }
    pending["database_digest"] = digest.into();
    pending["ready"] = true.into();
    record(&root, &pending)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_competing_owner_and_drift_before_preparation() {
        let root = std::env::temp_dir().join(format!("ion-stage-{}", random_id().unwrap()));
        create_dir(&root).unwrap();
        let attempt = || {
            stage(
                &root,
                "snapshot",
                |_| panic!("prepared"),
                |_, _| panic!("built"),
                |_, _| panic!("verified"),
            )
        };
        let held = lock(&root).unwrap();
        assert!(attempt().unwrap_err().contains("in use"));
        drop(held);
        let pending = json!({"version":3,"source_digest":"different","ready":false});
        record(&root, &pending).unwrap();
        assert!(attempt().unwrap_err().contains("changed"));
        assert!(!root.join("v3").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn process_exit_at_commit_boundary() {
        const CHILD: &str = "ION_TEST_STAGE_EXIT";
        if let Ok(spec) = std::env::var(CHILD) {
            let (phase, nonce) = spec.split_once('/').unwrap();
            assert!(matches!(phase, "build" | "verify"));
            assert!(nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()));
            // The child can only create a new, private fixture. No caller-supplied path.
            let root = std::env::temp_dir().join(format!("ion-stage-exit-{nonce}"));
            create_dir(&root).unwrap();
            stage(&root, "snapshot", |_|Ok(()), |tx,id|{
                tx.execute("INSERT INTO profile
                    (singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at)
                    VALUES(1,'fixture',?1,0,'epoch','fresh',0)",[id]).map_err(err)?;
                if phase=="build"{std::process::exit(71)}
                Ok(())
            },|_,_| std::process::exit(72)).unwrap();
            panic!("child passed its interruption point");
        }

        for (phase, expected) in [("build", 71), ("verify", 72)] {
            let nonce = random_id().unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "generation::tests::process_exit_at_commit_boundary",
                ])
                .env(CHILD, format!("{phase}/{nonce}"))
                .status()
                .unwrap();
            assert_eq!(status.code(), Some(expected));
            let root = std::env::temp_dir()
                .join(format!("ion-stage-exit-{nonce}"))
                .canonicalize()
                .unwrap();
            let pending = || {
                serde_json::from_slice::<Value>(
                    &fs::read(root.join("pending-migration.json")).unwrap(),
                )
                .unwrap()
            };
            let marker = pending();
            assert_eq!(marker["ready"], false);
            let id = marker["generation_id"].as_str().unwrap();
            let path = root.join("v3").join(id).join("ion.sqlite3");
            let original = fs::read(&path).unwrap();
            let checks = std::cell::Cell::new(0);
            let resume = || {
                stage(
                    &root,
                    "snapshot",
                    |_| panic!("prepared twice"),
                    |_, _| panic!("replayed build"),
                    |db, generation| {
                        assert_eq!(generation, id);
                        let profile: String = db
                            .query_row(
                                "SELECT profile_id FROM profile WHERE activated_at IS NULL",
                                [],
                                |row| row.get(0),
                            )
                            .map_err(err)?;
                        assert_eq!(profile, "fixture");
                        checks.set(checks.get() + 1);
                        Ok(())
                    },
                )
            };
            if phase == "build" {
                assert!(resume().is_err());
                assert_eq!(checks.get(), 0);
                assert_eq!(pending(), marker);
            } else {
                for count in [2, 4] {
                    assert_eq!(resume().unwrap(), path);
                    assert_eq!(checks.get(), count);
                    assert_eq!(pending()["ready"], true);
                }
            }
            assert_eq!(fs::read(&path).unwrap(), original);
            assert_eq!(fs::read_dir(root.join("v3")).unwrap().count(), 1);
            assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
            fs::write(&path, b"damaged").unwrap();
            assert!(resume().is_err());
            assert_eq!(fs::read(&path).unwrap(), b"damaged");
            fs::remove_file(&path).unwrap();
            assert!(resume().is_err());
            assert!(!path.exists());
            assert_eq!(pending()["ready"], false);
            fs::remove_dir_all(root).unwrap();
        }
    }
}
