//! Disposable desktop profile. Debug-only fresh opens never adopt a staged or legacy database.
use super::*;
use rusqlite::OpenFlags;
use std::io::Read;

pub struct Profile {
    pub db: Connection,
    #[cfg(unix)]
    pub(super) review: Option<Box<super::recovery::Review>>,
    pub(super) _generation: Option<crate::ProfileLock>,
    pub(super) _owner: crate::ProfileLock,
}

pub(super) fn create(dir: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir).map_err(err)
}

pub(super) fn inventory(dir: &Path, files: &[&str], dirs: &[&str]) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).map_err(err)? {
        let entry = entry.map_err(err)?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "Invalid sandbox filename")?;
        let meta = entry.path().symlink_metadata().map_err(err)?;
        if !(meta.is_dir() && dirs.contains(&name.as_str())
            || meta.is_file() && files.contains(&name.as_str()))
        {
            return Err("Unexpected desktop profile contents. Choose an empty sandbox.".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if (meta.is_file() && meta.nlink() != 1)
                || (matches!(
                    name.as_str(),
                    "profile.lock"
                        | "revision.witness"
                        | "revision.witness-journal"
                        | "restore.id"
                        | "v3"
                        | "sandbox"
                        | "memory-v5"
                        | "before.sqlite3"
                        | "pending.json"
                        | "committed.json"
                        | "learning.sqlite3"
                        | "learning.sqlite3-journal"
                        | "learning.init"
                        | "learning.init-journal"
                        | "ion.sqlite3"
                        | "ion.sqlite3-journal"
                ) && meta.mode() & 0o077 != 0)
            {
                return Err("Unsafe desktop sandbox permissions".into());
            }
        }
        names.push(name);
    }
    Ok(names)
}

impl Profile {
    pub fn open(home: &Path) -> Result<Self> {
        if !cfg!(debug_assertions)
            || !home.is_absolute()
            || home.parent().is_none()
            || home.ends_with(".ion-lite")
        {
            return Err("Choose an explicit disposable debug profile".into());
        }
        match home.symlink_metadata() {
            Ok(m) if m.is_dir() => (),
            Ok(_) => return Err("Expected sandbox directory".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => create(home)?,
            Err(e) => return Err(err(e)),
        }
        let root = home.canonicalize().map_err(err)?;
        if root.parent().is_none()
            || std::env::home_dir()
                .and_then(|p| p.canonicalize().ok())
                .as_ref()
                == Some(&root)
        {
            return Err("Refusing home or filesystem root".into());
        }
        let inspect = || {
            inventory(
                &root,
                &[
                    "profile.lock",
                    "server.json",
                    "connection.json",
                    "models.json",
                ],
                &["v3", "models", "sample", "workspace", "project"],
            )
        };
        let names = inspect()?;
        let has = |name: &str| names.iter().any(|n| n == name);
        let fresh = !has("profile.lock");
        if fresh == has("v3") {
            return Err("Incomplete desktop sandbox".into());
        }
        let mut lock = private_file(&root.join("profile.lock"), fresh)?;
        lock.try_lock().map_err(err)?;
        let tree = root.join("v3");
        let dir = tree.join("sandbox");
        let path = dir.join("ion.sqlite3");
        if fresh {
            create(&tree)?;
            create(&dir)?;
            private_file(&path, true)?;
        }
        inspect()?;
        inventory(&tree, &[], &["sandbox"])?;
        // SQLite rolls back a hot DELETE journal on first access after abrupt exit.
        inventory(
            &dir,
            &["ion.sqlite3", "ion.sqlite3-journal", "connection.json"],
            &[hybrid::DIR],
        )?;
        let mut db = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(err)?;
        db.execute_batch(
            "PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;",
        )
        .map_err(err)?;
        let schema = include_str!("../../migrations/003.sql");
        if fresh {
            let tx = db.transaction().map_err(err)?;
            tx.execute_batch(schema).map_err(err)?;
            tx.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at,activated_at)
              VALUES(1,lower(hex(randomblob(16))),lower(hex(randomblob(16))),0,lower(hex(randomblob(16))),'fresh',unixepoch()*1000,unixepoch()*1000)").map_err(err)?;
            tx.commit().map_err(err)?;
        }
        hybrid::check_open(&db)?;
        let identity:String=db.query_row("SELECT json_array('desktop-sandbox-v3',profile_id,generation_id) FROM profile
            WHERE singleton=1 AND source_kind='fresh' AND activated_at IS NOT NULL
            AND (SELECT foreign_keys FROM pragma_foreign_keys)=1
            AND (SELECT synchronous FROM pragma_synchronous)=2 AND (SELECT journal_mode FROM pragma_journal_mode)='delete'
            AND (SELECT trusted_schema FROM pragma_trusted_schema)=0
            AND (SELECT integrity_check FROM pragma_integrity_check)='ok' AND NOT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
            [],|r|r.get(0)).map_err(err)?;
        if fresh {
            for parent in [&dir, &tree, &root] {
                File::open(parent).and_then(|f| f.sync_all()).map_err(err)?;
            }
            lock.write_all(identity.as_bytes()).map_err(err)?;
            lock.sync_all().map_err(err)?;
        } else {
            let mut stored = String::new();
            Read::by_ref(&mut lock)
                .take(512)
                .read_to_string(&mut stored)
                .map_err(err)?;
            if stored != identity {
                return Err("Desktop sandbox identity mismatch".into());
            }
        }
        hybrid::finish_open(Self {
            db,
            #[cfg(unix)]
            review: None,
            _generation: None,
            _owner: crate::ProfileLock(lock),
        })
    }
}

#[test]
fn desktop_sandbox_is_exclusive_and_checks_identity() -> Result<()> {
    let home = std::env::temp_dir().join(format!(
        "ion-sandbox-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let p = Profile::open(&home)?;
    assert!(Profile::open(&home).is_err());
    assert!(crate::Store::open(&home).is_err());
    drop(p);
    fs::write(home.join("v3/sandbox/connection.json"), "{}").map_err(err)?;
    let p = Profile::open(&home)?;
    p.db.execute_batch("UPDATE profile SET generation_id='different'")
        .map_err(err)?;
    drop(p);
    assert!(Profile::open(&home).is_err());
    let path = home.join("v3/sandbox/ion.sqlite3");
    fs::remove_file(&path).map_err(err)?;
    assert!(Profile::open(&home).is_err());
    assert!(!path.exists());
    fs::remove_dir_all(home).map_err(err)
}

#[test]
fn desktop_sandbox_refuses_unknown_inputs_and_schema_drift() -> Result<()> {
    let home = std::env::temp_dir().join(format!(
        "ion-boundary-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    create(&home)?;
    for marker in [
        "v2",
        "active-profile.json",
        "pending-migration.json",
        "projects.json",
        "unknown",
    ] {
        let path = home.join(marker);
        fs::write(&path, "keep").map_err(err)?;
        assert!(Profile::open(&home).is_err());
        assert!(!home.join("profile.lock").exists());
        fs::remove_file(path).map_err(err)?;
    }
    fs::write(home.join("server.json"), "{}").map_err(err)?;
    let p = Profile::open(&home)?;
    p.db.execute_batch("CREATE TABLE unexpected(a TEXT)")
        .map_err(err)?;
    drop(p);
    assert!(Profile::open(&home).is_err());
    fs::remove_dir_all(home).map_err(err)
}

#[test]
fn hot_journal_rolls_back_before_desktop_reopen() {
    const CHILD: &str = "ION_TEST_V3_HOT_JOURNAL";
    let path = |nonce: &str| std::env::temp_dir().join(format!("ion-hot-{nonce}"));
    if let Ok(nonce) = std::env::var(CHILD) {
        assert!(nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()));
        let root = path(&nonce);
        create(&root).unwrap();
        let p = Profile::open(&root).unwrap();
        p.db.execute_batch("BEGIN IMMEDIATE; UPDATE profile SET generation_id='uncommitted';")
            .unwrap();
        p.db.cache_flush().unwrap();
        std::process::exit(73)
    }
    let nonce = format!(
        "{:032x}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let root = path(&nonce);
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "v3::desktop_profile::hot_journal_rolls_back_before_desktop_reopen",
        ])
        .env(CHILD, nonce)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(73));
    let journal = root.join("v3/sandbox/ion.sqlite3-journal");
    assert!(journal.exists());
    drop(Profile::open(&root).unwrap());
    assert!(!journal.exists());
    fs::remove_dir_all(root).unwrap();
}
