//! Disposable migration only. Never discover an installed profile or change its selector.
use super::{
    desktop_profile::{Profile, inventory},
    *,
};
use rusqlite::OpenFlags;
use std::io::{Seek, SeekFrom};

const WITNESS: &str = "revision.witness";
const WITNESS_JOURNAL: &str = "revision.witness-journal";
const ACTIVE: &str = "active-profile.json";
const TEMP: &str = ".active-profile.tmp";
const PENDING: &str = "pending-migration.json";
const LOCK: &str = "profile.lock";

pub(super) fn read(path: &Path) -> Result<Value> {
    if path.metadata().map_err(err)?.len() > 16384 {
        return Err("Oversized sandbox manifest".into());
    }
    serde_json::from_slice(&fs::read(path).map_err(err)?).map_err(err)
}

fn layout(root: &Path, digest: &str, imported: bool) -> Result<(Value, PathBuf)> {
    let pending = read(&root.join(PENDING))?;
    let id = pending["generation_id"]
        .as_str()
        .filter(|v| v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("Invalid generation")?;
    if pending["version"] != 3
        || pending["source_digest"] != digest
        || !pending["ready"].is_boolean()
        || (pending["ready"] == true && !pending["database_digest"].is_string())
    {
        return Err("Incomplete or mismatched generation".into());
    }
    let tree = root.join("v3");
    inventory(&tree, &[], &[id])?;
    let dir = tree.join(id);
    let mut files = vec![LOCK, "ion.sqlite3"];
    if imported {
        files.extend(["source", "source.json"])
    }
    let required = files.len();
    // Opening the owner database rolls back a hot DELETE journal before inspection.
    files.push("ion.sqlite3-journal");
    let found = inventory(&dir, &files, &[hybrid::DIR])?;
    if files[..required]
        .iter()
        .any(|name| !found.iter().any(|v| v == name))
    {
        return Err("Missing generation files".into());
    }
    Ok((pending, dir.join("ion.sqlite3")))
}

fn verify_backup(snapshot: &Snapshot, dir: &Path) -> Result<()> {
    snapshot.verify_backup(dir)?;
    if snapshot.kind != "fresh"
        && read(&dir.join("source.json"))?
            != json!({"version":1,"kind":snapshot.kind,"digest":snapshot.digest,
        "prior":snapshot.prior,"backup_digest":source::file_digest(&dir.join("source"))?})
    {
        return Err("Backup provenance mismatch".into());
    }
    Ok(())
}

fn file_seals(source: Source<'_>, dir: &Path) -> Result<Value> {
    let (Source::Electron(path) | Source::Sqlite(path)) = source else {
        return Err("Missing sealed source".into());
    };
    Ok(json!({"source":source::file_digest(path)?,
        "backup":source::file_digest(&dir.join("source"))?,
        "manifest":source::file_digest(&dir.join("source.json"))?}))
}

// A separate DELETE-journal database participates in the same SQLite commit.
// TEMP keeps both the trigger and the attachment local to this debug writer.
const WITNESS_DDL: &str = "CREATE TABLE revision_guard(
    seal TEXT PRIMARY KEY, revision INTEGER NOT NULL CHECK(revision>=0),
    inverse INTEGER NOT NULL CHECK(inverse=~revision)) STRICT";

pub(super) fn verify_witness(db: &Connection, root: &Path, manifest: &Value) -> Result<()> {
    let path = root.join(WITNESS);
    if manifest.get("revision_witness").is_none() {
        return if path.try_exists().map_err(err)? {
            Err("Unexpected revision witness".into())
        } else {
            Ok(())
        };
    }
    if manifest["revision_witness"] != 1 || !path.symlink_metadata().map_err(err)?.is_file() {
        return Err("Invalid revision witness".into());
    }
    let schema = db
        .query_row(
            "SELECT group_concat(sql) FROM guard.sqlite_schema WHERE sql IS NOT NULL",
            [],
            |r| r.get::<_, String>(0),
        )
        .map_err(err)?;
    if schema != WITNESS_DDL
        || db
            .query_row("PRAGMA guard.integrity_check", [], |r| {
                r.get::<_, String>(0)
            })
            .map_err(err)?
            != "ok"
    {
        return Err("Damaged revision witness".into());
    }
    db.query_row(
        "SELECT 1 FROM guard.revision_guard g JOIN main.profile p ON p.revision=g.revision
        WHERE g.seal=? AND g.inverse=~g.revision AND (SELECT count(*) FROM guard.revision_guard)=1",
        [hash(manifest)],
        |_| Ok(()),
    )
    .map_err(|_| "Activation revision mismatch".into())
}

pub(super) fn attach_witness(
    db: &Connection,
    root: &Path,
    manifest: &Value,
    create: bool,
) -> Result<()> {
    let path = root.join(WITNESS);
    if create {
        private_file(&path, true)?;
    }
    if !path.symlink_metadata().map_err(err)?.is_file() {
        return Err("Missing revision witness".into());
    }
    db.execute(
        "ATTACH DATABASE ? AS guard",
        [path.to_str().ok_or("Invalid witness path")?],
    )
    .map_err(err)?;
    db.execute_batch("PRAGMA guard.synchronous=FULL;")
        .map_err(err)?;
    if db
        .query_row("PRAGMA guard.journal_mode", [], |r| r.get::<_, String>(0))
        .map_err(err)?
        != "delete"
    {
        return Err("Unexpected witness journal".into());
    }
    if create {
        db.execute_batch(&WITNESS_DDL.replacen("TABLE ", "TABLE guard.", 1))
            .map_err(err)?;
        db.execute(
            "INSERT INTO guard.revision_guard VALUES(?,0,-1)",
            [hash(manifest)],
        )
        .map_err(err)?;
    }
    verify_witness(db, root, manifest)?;
    db.execute_batch(
        "CREATE TEMP TRIGGER advance_revision AFTER UPDATE OF revision ON main.profile BEGIN
        UPDATE revision_guard SET revision=NEW.revision,inverse=~NEW.revision
            WHERE revision=OLD.revision AND NEW.revision=OLD.revision+1;
        SELECT CASE WHEN changes()<>1 THEN RAISE(ABORT,'Revision witness mismatch') END;
    END",
    )
    .map_err(err)
}

fn publish(root: &Path, manifest: &Value) -> Result<()> {
    let path = root.join(TEMP);
    if path.try_exists().map_err(err)? {
        // This is an unpublished private file. Only replace it after inspecting the sealed generation.
        fs::remove_file(&path).map_err(err)?;
    }
    let mut file = private_file(&path, true)?;
    file.write_all(manifest.to_string().as_bytes())
        .map_err(err)?;
    file.sync_all().map_err(err)?;
    #[cfg(test)]
    tests::cut("before-rename");
    fs::rename(path, root.join(ACTIVE)).map_err(err)?;
    #[cfg(test)]
    tests::cut("after-rename");
    File::open(root).and_then(|f| f.sync_all()).map_err(err)
}

pub fn open(root: &Path, source: Source<'_>) -> Result<Profile> {
    open_checked(root, source, |_| Ok(()))
}

/// Validate the complete source before staging. On a sealed reopen the callback
/// receives only the active projects' workspace paths, including later additions.
pub fn open_checked(
    root: &Path,
    source: Source<'_>,
    validate: impl FnOnce(&Value) -> Result<()>,
) -> Result<Profile> {
    if !root.is_absolute()
        || root.parent().is_none()
        || root.canonicalize().map_err(err)? != root
        || root.ends_with(".ion-lite")
        || std::env::home_dir()
            .and_then(|p| p.canonicalize().ok())
            .as_deref()
            == Some(root)
    {
        return Err("Choose a dedicated canonical staging directory".into());
    }
    let source_path = match source {
        Source::Empty => None,
        Source::Electron(path) | Source::Sqlite(path) => {
            if !path.is_absolute()
                || path.canonicalize().map_err(err)? != path
                || path.starts_with(root)
            {
                return Err("Supply a separate canonical synthetic source".into());
            }
            Some(format!(
                "sha256:{:x}",
                Sha256::digest(path.as_os_str().as_encoded_bytes())
            ))
        }
    };
    let check = || {
        inventory(
            root,
            &[LOCK, PENDING, ACTIVE, TEMP, WITNESS, WITNESS_JOURNAL],
            &["v3"],
        )
    };
    let names = check()?;
    let has = |name: &str| names.iter().any(|v| v == name);
    let marker = root.join(ACTIVE);
    let imported = source_path.is_some();
    let previous = if has(ACTIVE) {
        read(&marker)?
    } else {
        Value::Null
    };
    if has(WITNESS_JOURNAL) && (previous["revision_witness"] != 1 || !has(WITNESS)) {
        return Err("Unexpected witness journal".into());
    }
    let sealed = imported && previous.get("file_seals").is_some();
    // Legacy manifests and interrupted publication always take the full path.
    // Recheck the seal under the owner lock before handing out the profile.
    let fast = if sealed {
        let expected = format!("{}!", source::file_digest(&marker)?);
        let owner = root.join(LOCK);
        if owner.metadata().map_err(err)?.len() > expected.len() as u64 {
            return Err("Invalid activation seal".into());
        }
        let bytes = fs::read(owner).map_err(err)?;
        if !expected.as_bytes().starts_with(&bytes) {
            return Err("Activation manifest seal mismatch".into());
        }
        bytes == expected.as_bytes()
    } else {
        false
    };
    let (snap, validate) = if fast {
        (None, Some(validate))
    } else {
        let snapshot = source.read()?;
        validate(&snapshot.projects)?;
        (Some(snapshot), None)
    };
    let digest = match &snap {
        Some(snapshot) => snapshot.digest.as_str(),
        None => previous["source_digest"]
            .as_str()
            .ok_or("Missing source digest")?,
    };
    if names.is_empty() {
        stage(root, source)?;
    } else {
        if !has(LOCK) || !has(PENDING) || !has("v3") || (has(ACTIVE) && has(TEMP)) {
            return Err("Incomplete activation layout".into());
        }
        // Stage owns its own short-lived locks. Never re-stage an active generation.
        if !has(ACTIVE) && !has(TEMP) {
            if root.join(LOCK).metadata().map_err(err)?.len() != 0 {
                return Err("Missing activation manifest".into());
            }
            let (pending, path) = layout(root, digest, imported)?;
            verify_backup(
                snap.as_ref().ok_or("Missing source snapshot")?,
                path.parent().unwrap(),
            )?;
            if pending["ready"] == true {
                inspect(&path)?;
            } else {
                // Refuse to re-stage any database with a live stamp or a hot journal.
                source::readonly(&path)?.query_row("SELECT 1 FROM profile WHERE singleton=1 AND revision=0 AND activated_at IS NULL AND first_write_revision IS NULL",[],|_|Ok(())).map_err(err)?;
            }
            stage(root, source)?;
        }
    }
    let mut lock = private_file(&root.join(LOCK), false)?;
    lock.try_lock().map_err(err)?;
    let names = check()?;
    let active = names.iter().any(|v| v == ACTIVE);
    if active != has(ACTIVE) {
        return Err("Activation changed during open".into());
    }
    let (pending, path) = layout(root, digest, imported)?;
    let dir = path.parent().ok_or("Missing generation directory")?;
    let seals = if sealed || (imported && !active) {
        Some(file_seals(source, dir)?)
    } else {
        None
    };
    let kind = if let Some(snapshot) = &snap {
        verify_backup(snapshot, dir)?;
        snapshot.kind
    } else {
        if previous["file_seals"] != *seals.as_ref().ok_or("Missing source seals")? {
            return Err("Sealed source or backup changed".into());
        }
        source.sealed_kind(&dir.join("source"))?
    };
    if pending["ready"] != true {
        return Err("Unverified generation".into());
    }
    let generation = crate::generation::lock(dir)?;
    let db = Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(err)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")
        .map_err(err)?;
    if hybrid::check_open(&db)?
        && (!active || (imported && (!fast || previous["revision_witness"] != 1)))
    {
        return Err("Unsealed memory activation".into());
    }
    let (identity,stamp):(Value,Option<i64>)=db.query_row("SELECT json_array(profile_id,generation_id,source_kind,source_digest,
        legacy_digest,migration_id,backup_ref,imported_at,created_at),activated_at FROM profile
        WHERE singleton=1 AND generation_id=? AND source_kind=? AND source_digest IS ?
        AND ((revision=0 AND first_write_revision IS NULL) OR (revision>0 AND first_write_revision=1))
        AND (SELECT foreign_keys FROM pragma_foreign_keys)=1
        AND (SELECT synchronous FROM pragma_synchronous)=2 AND (SELECT journal_mode FROM pragma_journal_mode)='delete'
        AND (SELECT trusted_schema FROM pragma_trusted_schema)=0
        AND (SELECT integrity_check FROM pragma_integrity_check)='ok' AND NOT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
        params![pending["generation_id"].as_str(),kind,imported.then_some(digest)],|r|Ok((r.get(0)?,r.get(1)?))).map_err(err)?;
    if stamp.is_none() {
        inspect(&path)?;
        if source.read()?.digest != digest {
            return Err("Source changed during activation".into());
        }
    }
    let at = if active {
        read(&marker)?["activated_at"]
            .as_i64()
            .filter(|v| *v > 0)
            .ok_or("Invalid activation timestamp")?
    } else {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(err)?
            .as_millis() as i64
    };
    let mut manifest = json!({"version":3,"sandbox":true,"generation_id":pending["generation_id"],"profile_id":identity[0],
        "identity_digest":hash(&identity),"source_path_digest":source_path,"source_digest":digest,"database_digest":pending["database_digest"],
        "pending_digest":source::file_digest(&root.join(PENDING))?,"activated_at":at});
    if let Some(seals) = seals {
        manifest["file_seals"] = seals;
    }
    if imported && (!active || previous.get("revision_witness").is_some()) {
        manifest["revision_witness"] = json!(1);
    }
    if manifest.get("revision_witness").is_some() {
        attach_witness(&db, root, &manifest, !active)?;
    } else {
        verify_witness(&db, root, &manifest)?;
    }
    if active {
        if read(&marker)? != manifest || stamp.is_some_and(|v| v != at) {
            return Err("Activation identity mismatch".into());
        }
    } else {
        if stamp.is_some() || lock.metadata().map_err(err)?.len() != 0 {
            return Err("Missing activation manifest".into());
        }
        if imported && file_seals(source, dir)? != manifest["file_seals"] {
            return Err("Source or backup changed during activation".into());
        }
        publish(root, &manifest)?;
    }
    #[cfg(test)]
    tests::cut("directory-sync");
    let seal = source::file_digest(&marker)?;
    let completed = format!("{seal}!");
    if lock.metadata().map_err(err)?.len() > completed.len() as u64 {
        return Err("Invalid activation seal".into());
    }
    let stored = fs::read(root.join(LOCK)).map_err(err)?;
    let done = stored == completed.as_bytes();
    if let Some(validate) = validate {
        if !done || stamp.is_none() {
            return Err("Incomplete sealed activation".into());
        }
        let paths: Value = db.query_row("SELECT json_group_array(json_object('cwd',workspace_path) ORDER BY position) FROM projects", [], |r|r.get(0)).map_err(err)?;
        validate(&paths)?;
    }
    if done && stamp.is_none() {
        return Err("Completed activation lost its database stamp".into());
    }
    if stamp.is_none() && seal.as_bytes().starts_with(&stored) {
        // Resume an interrupted seal write only after full pre-activation verification.
        lock.write_all(seal.as_bytes()).map_err(err)?;
        lock.sync_all().map_err(err)?;
    } else if !done && stored != seal.as_bytes() {
        return Err("Activation manifest seal mismatch".into());
    }
    #[cfg(test)]
    tests::cut("seal");
    if stamp.is_none() && db.execute("UPDATE profile SET activated_at=? WHERE singleton=1 AND activated_at IS NULL AND revision=0 AND first_write_revision IS NULL",[at]).map_err(err)?!=1{
        return Err("Activation conflict".into())
    }
    #[cfg(test)]
    tests::cut("stamp");
    // No writer may receive this profile before the stamp is durably acknowledged.
    if !done {
        lock.seek(SeekFrom::End(0)).map_err(err)?;
        lock.write_all(b"!").map_err(err)?;
        lock.sync_all().map_err(err)?;
    }
    #[cfg(test)]
    tests::cut("complete");
    hybrid::finish_open(Profile {
        db,
        #[cfg(unix)]
        review: None,
        _generation: Some(generation),
        _owner: crate::ProfileLock(lock),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Sandbox(PathBuf);
    impl Sandbox {
        fn new() -> Result<Self> {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir()
                .canonicalize()
                .map_err(err)?
                .join(format!(
                    "ion-rehearsal-{}-{}-{}",
                    NEXT.fetch_add(1, Ordering::Relaxed),
                    std::process::id(),
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_err(err)?
                        .as_nanos()
                ));
            fs::create_dir(&path).map_err(err)?;
            fs::create_dir(path.join("stage")).map_err(err)?;
            Ok(Self(path))
        }
    }
    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    static CUT: std::sync::OnceLock<String> = std::sync::OnceLock::new();

    pub(super) fn cut(point: &str) {
        if CUT.get().is_some_and(|p| p == point) {
            std::process::exit(73);
        }
    }

    #[test]
    fn activation_process_exits_preserve_history() -> Result<()> {
        const CHILD: &str = "ION_TEST_ACTIVATION_CUT";
        if let Ok(point) = std::env::var(CHILD) {
            let dir = std::env::current_dir().map_err(err)?;
            assert_eq!(
                dir.parent(),
                Some(std::env::temp_dir().canonicalize().map_err(err)?.as_path())
            );
            assert!(
                dir.file_name()
                    .unwrap()
                    .as_encoded_bytes()
                    .starts_with(b"ion-rehearsal-")
            );
            CUT.set(point).unwrap();
            open(
                &dir.join("stage"),
                Source::Sqlite(&dir.join("closed.sqlite3")),
            )?;
            panic!("activation missed the requested cut");
        }
        for point in [
            "before-rename",
            "after-rename",
            "directory-sync",
            "seal",
            "stamp",
            "complete",
        ] {
            let dir = Sandbox::new()?;
            let root = dir.0.join("stage");
            let path = dir.0.join("closed.sqlite3");
            Connection::open(&path)
                .map_err(err)?
                .execute_batch(include_str!("../../tests/fixtures/v3/v2.sql"))
                .map_err(err)?;
            let original = source::file_digest(&path)?;
            let src = Source::Sqlite(&path);
            let staged = stage(&root, src)?;
            let pending = read(&root.join(PENDING))?;
            let status = std::process::Command::new(std::env::current_exe().map_err(err)?)
                .args([
                    "--exact",
                    "v3::activation::tests::activation_process_exits_preserve_history",
                ])
                .current_dir(&dir.0)
                .env(CHILD, point)
                .status()
                .map_err(err)?;
            assert_eq!(status.code(), Some(73), "{point}");
            let held = point == "before-rename";
            assert_eq!(root.join(TEMP).exists(), held);
            assert_eq!(root.join(ACTIVE).exists(), !held);
            let marker = root.join(if held { TEMP } else { ACTIVE });
            let manifest = read(&marker)?;
            assert_eq!(manifest["generation_id"], pending["generation_id"]);
            let seal = source::file_digest(&marker)?;
            let expected = match point {
                "complete" => format!("{seal}!"),
                "stamp" | "seal" => seal,
                _ => String::new(),
            };
            assert_eq!(fs::read_to_string(root.join(LOCK)).map_err(err)?, expected);
            let stamp: Option<i64> = source::readonly(&staged)?
                .query_row("SELECT activated_at FROM profile", [], |r| r.get(0))
                .map_err(err)?;
            assert_eq!(
                stamp,
                matches!(point, "stamp" | "complete")
                    .then(|| manifest["activated_at"].as_i64().unwrap())
            );
            let before = source::file_digest(&staged)?;
            let witness = source::file_digest(&root.join(WITNESS))?;
            for _ in 0..2 {
                if held {
                    // The unpublished witness must not be overwritten on retry.
                    assert!(open(&root, src).is_err());
                    assert!(!root.join(ACTIVE).exists());
                    assert_eq!(source::file_digest(&staged)?, before);
                    assert_eq!(source::file_digest(&root.join(WITNESS))?, witness);
                    assert_eq!(read(&marker)?, manifest);
                } else {
                    let profile = open(&root, src)?;
                    assert!(open(&root, src).is_err());
                    let projects = desktop_read::load(&profile.db)?;
                    assert_eq!(projects[0]["tasks"][0]["turns"][0]["text"], "Median 18 ms");
                    assert_eq!(read(&marker)?, manifest);
                    assert_eq!(
                        fs::read_to_string(root.join(LOCK)).map_err(err)?,
                        format!("{}!", source::file_digest(&marker)?)
                    );
                }
                assert_eq!(read(&root.join(PENDING))?, pending);
                assert_eq!(source::file_digest(&path)?, original);
            }
        }
        Ok(())
    }

    #[test]
    fn activation_reopens_after_writes_and_checks_source() -> Result<()> {
        let dir = Sandbox::new()?;
        let root = &dir.0.join("stage");
        let path = dir.0.join("projects.json");
        fs::write(&path, "[]").map_err(err)?;
        let src = Source::Electron(&path);
        let mut profile = open(root, src)?;
        assert!(open(root, src).is_err());
        let generation_dir = root
            .join("v3")
            .join(read(&root.join(ACTIVE))?["generation_id"].as_str().unwrap());
        assert!(crate::generation::lock(&generation_dir).is_err());
        profile.roster(&json!([]))?;
        drop(profile);
        let busy = crate::generation::lock(&generation_dir)?;
        assert!(open(root, src).is_err());
        drop(busy);
        drop(open(root, src)?);
        assert!(open(root, Source::Empty).is_err());
        let other = dir.0.join("other.json");
        fs::copy(&path, &other).map_err(err)?;
        assert!(open(root, Source::Electron(&other)).is_err());
        fs::write(&path, "[ ]").map_err(err)?;
        assert!(open(root, src).is_err());
        fs::write(&path, "[]").map_err(err)?;
        let marker = root.join(ACTIVE);
        let mut bad = read(&marker)?;
        bad["profile_id"] = json!("changed");
        fs::write(marker, bad.to_string()).map_err(err)?;
        assert!(open(root, src).is_err());
        Ok(())
    }
    #[test]
    fn interrupted_stamp_rechecks_staged_bytes() -> Result<()> {
        let dir = Sandbox::new()?;
        let root = &dir.0.join("stage");
        let path = stage(root, Source::Empty)?;
        let staged = fs::read(&path).map_err(err)?;
        drop(open(root, Source::Empty)?);
        let seal = source::file_digest(&root.join(ACTIVE))?;
        fs::write(&path, &staged).map_err(err)?;
        fs::write(root.join(LOCK), b"wrong").map_err(err)?;
        assert!(open(root, Source::Empty).is_err());
        assert_eq!(fs::read(&path).map_err(err)?, staged);
        fs::write(root.join(LOCK), &seal[..8]).map_err(err)?;
        drop(open(root, Source::Empty)?);
        assert_eq!(
            fs::read_to_string(root.join(LOCK)).map_err(err)?,
            format!("{seal}!")
        );
        fs::write(root.join(LOCK), &seal).map_err(err)?;
        drop(open(root, Source::Empty)?);
        assert_eq!(
            fs::read_to_string(root.join(LOCK)).map_err(err)?,
            format!("{seal}!")
        );
        fs::write(root.join(LOCK), &seal).map_err(err)?;
        fs::write(&path, staged).map_err(err)?;
        Connection::open(&path)
            .map_err(err)?
            .execute("UPDATE profile SET admission_epoch='changed'", [])
            .map_err(err)?;
        assert!(open(root, Source::Empty).is_err());
        Ok(())
    }
    fn crashed_pair() -> Result<Sandbox> {
        const CHILD: &str = "ION_V3_REVISION_CRASH";
        if let Ok(nonce) = std::env::var(CHILD) {
            assert!(nonce.len() == 32 && nonce.bytes().all(|c| c.is_ascii_hexdigit()));
            let lab = std::env::temp_dir()
                .canonicalize()
                .map_err(err)?
                .join(format!("ion-witness-{nonce}"));
            fs::create_dir(&lab).map_err(err)?;
            let root = lab.join("stage");
            fs::create_dir(&root).map_err(err)?;
            let src = lab.join("projects.json");
            fs::write(
                &src,
                json!([{"id":"p","name":"Before","cwd":lab.join("workspace"),
                "bots":[],"departments":[],"tasks":[]}])
                .to_string(),
            )
            .map_err(err)?;
            let profile = open(&root, Source::Electron(&src))?;
            let main = Path::new(profile.db.path().unwrap());
            fs::copy(main, lab.join("main.before")).map_err(err)?;
            fs::copy(root.join(WITNESS), lab.join("guard.before")).map_err(err)?;
            profile
                .db
                .execute_batch(
                    "BEGIN IMMEDIATE; UPDATE profile SET revision=1,first_write_revision=1; UPDATE projects SET name='During';",
                )
                .map_err(err)?;
            // Spill the uncommitted pages to both files, then exit without
            // running SQLite destructors or completing the transaction.
            profile.db.cache_flush().map_err(err)?;
            std::process::exit(73)
        }
        let nonce: String = Connection::open_in_memory()
            .map_err(err)?
            .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))
            .map_err(err)?;
        let status = std::process::Command::new(std::env::current_exe().map_err(err)?)
            .args([
                "--exact",
                "v3::activation::tests::hot_witness_journal_recovers_with_main_database",
            ])
            .env(CHILD, &nonce)
            .status()
            .map_err(err)?;
        assert_eq!(status.code(), Some(73));
        let lab = Sandbox(
            std::env::temp_dir()
                .canonicalize()
                .map_err(err)?
                .join(format!("ion-witness-{nonce}")),
        );

        Ok(lab)
    }

    #[test]
    fn power_loss_torn_sectors_recover_from_both_hot_journals() -> Result<()> {
        let lab = crashed_pair()?;
        let root = lab.0.join("stage");
        let source = lab.0.join("projects.json");
        let main = root
            .join("v3")
            .join(read(&root.join(ACTIVE))?["generation_id"].as_str().unwrap())
            .join("ion.sqlite3");
        // Lose the 512-byte sector containing the first spilled change in
        // each database. Never touch the rollback journals for this case.
        for (path, before) in [(main, "main.before"), (root.join(WITNESS), "guard.before")] {
            let committed = fs::read(lab.0.join(before)).map_err(err)?;
            let dirty = fs::read(&path).map_err(err)?;
            let offset = dirty
                .iter()
                .zip(committed)
                .position(|(a, b)| *a != b)
                .expect("no dirty page spilled");
            let mut file = File::options().write(true).open(path).map_err(err)?;
            file.seek(SeekFrom::Start((offset / 512 * 512) as u64))
                .map_err(err)?;
            file.write_all(&[0xa5; 512]).map_err(err)?;
            file.sync_all().map_err(err)?;
        }
        for _ in 0..2 {
            let profile = open(&root, Source::Electron(&source))?;
            profile
                .db
                .query_row(
                    "SELECT 1 FROM profile,guard.revision_guard g,projects p
                WHERE profile.revision=0 AND first_write_revision IS NULL AND g.revision=0
                AND p.project_id='p' AND p.name='Before'",
                    [],
                    |_| Ok(()),
                )
                .map_err(err)?;
        }
        Ok(())
    }

    #[test]
    fn power_loss_missing_either_journal_blocks_split_revision() -> Result<()> {
        for lose_main in [true, false] {
            let lab = crashed_pair()?;
            let root = lab.0.join("stage");
            let source = lab.0.join("projects.json");
            let original = fs::read(&source).map_err(err)?;
            let main = root
                .join("v3")
                .join(read(&root.join(ACTIVE))?["generation_id"].as_str().unwrap())
                .join("ion.sqlite3-journal");
            let witness = root.join(WITNESS_JOURNAL);
            assert!(main.exists() && witness.exists());
            fs::remove_file(if lose_main { main } else { witness }).map_err(err)?;
            for _ in 0..2 {
                let error = open(&root, Source::Electron(&source))
                    .err()
                    .expect("split state reopened");
                assert!(error.contains("revision mismatch"), "{error}");
            }
            assert_eq!(fs::read(source).map_err(err)?, original);
        }
        Ok(())
    }

    #[test]
    fn hot_witness_journal_recovers_with_main_database() -> Result<()> {
        let lab = crashed_pair()?;
        let root = lab.0.join("stage");
        let path = lab.0.join("projects.json");
        let src = Source::Electron(&path);
        let generation = root
            .join("v3")
            .join(read(&root.join(ACTIVE))?["generation_id"].as_str().unwrap());
        let journal = generation.join("ion.sqlite3-journal");
        let guard = root.join(WITNESS_JOURNAL);
        assert!(journal.exists() && guard.exists());
        // Unknown super-journals may reference other databases. Preserve all
        // recovery files and refuse the entire generation in this case.
        let unknown = generation.join("ion.sqlite3-mjAABBCC9DD");
        fs::write(&unknown, b"unknown").map_err(err)?;
        assert!(open(&root, src).is_err());
        assert!(journal.exists() && guard.exists() && unknown.exists());
        fs::remove_file(unknown).map_err(err)?;
        let profile = open(&root, src)?;
        let revision: i64 = profile
            .db
            .query_row("SELECT revision FROM profile", [], |r| r.get(0))
            .map_err(err)?;
        assert_eq!(revision, 0);
        assert!(!journal.exists() && !guard.exists());
        Ok(())
    }

    #[test]
    fn unpublished_witness_and_substituted_schema_block_activation() -> Result<()> {
        let dir = Sandbox::new()?;
        let root = &dir.0.join("stage");
        let path = dir.0.join("projects.json");
        fs::write(&path, "[]").map_err(err)?;
        let src = Source::Electron(&path);
        let db_path = stage(root, src)?;
        let before = fs::read(&db_path).map_err(err)?;
        let witness = root.join(WITNESS);
        private_file(&witness, true)?;
        assert!(open(root, src).is_err());
        assert_eq!(fs::read(&db_path).map_err(err)?, before);
        assert!(!root.join(ACTIVE).exists());
        fs::remove_file(&witness).map_err(err)?;
        drop(open(root, src)?);
        Connection::open(&witness)
            .map_err(err)?
            .execute_batch("CREATE TABLE substitute(value TEXT)")
            .map_err(err)?;
        assert!(
            open(root, src)
                .err()
                .unwrap()
                .contains("Damaged revision witness")
        );
        Ok(())
    }

    #[test]
    fn revision_witness_is_atomic_and_rejects_an_older_stamped_copy() -> Result<()> {
        let dir = Sandbox::new()?;
        let root = &dir.0.join("stage");
        let path = dir.0.join("projects.json");
        fs::write(&path, "[]").map_err(err)?;
        let src = Source::Electron(&path);
        let mut profile = open(root, src)?;
        let db = PathBuf::from(profile.db.path().unwrap());
        let stamped = fs::read(&db).map_err(err)?;
        profile.roster(&json!([]))?;
        let older = fs::read(&db).map_err(err)?;
        assert!(
            profile
                .edit_chat("absent", &json!({"id":"missing","title":"missing"}))
                .is_err()
        );
        drop(profile);
        let mut profile = open(root, src)?;
        profile.roster(&json!([]))?;
        drop(profile);
        drop(open(root, src)?);
        let current = fs::read(&db).map_err(err)?;
        fs::write(&db, stamped).map_err(err)?;
        assert!(open(root, src).err().unwrap().contains("revision mismatch"));
        fs::write(&db, older).map_err(err)?;
        assert!(open(root, src).err().unwrap().contains("revision mismatch"));
        fs::write(&db, current).map_err(err)?;
        let witness = root.join(WITNESS);
        fs::write(&witness, b"corrupt").map_err(err)?;
        assert!(open(root, src).is_err());
        fs::remove_file(&witness).map_err(err)?;
        assert!(open(root, src).is_err());
        assert!(!witness.exists());
        Ok(())
    }

    #[test]
    fn completed_activation_rejects_restored_stage_after_write() -> Result<()> {
        let dir = Sandbox::new()?;
        let root = &dir.0.join("stage");
        let path = stage(root, Source::Empty)?;
        let staged = fs::read(&path).map_err(err)?;
        let mut profile = open(root, Source::Empty)?;
        profile.roster(&json!([]))?;
        drop(profile);
        fs::write(&path, &staged).map_err(err)?;
        assert!(
            open(root, Source::Empty)
                .err()
                .unwrap()
                .contains("lost its database stamp")
        );
        assert_eq!(fs::read(path).map_err(err)?, staged);
        Ok(())
    }
    #[test]
    fn validation_precedes_staging_and_unready_generation_is_verified() -> Result<()> {
        let dir = Sandbox::new()?;
        let root = &dir.0.join("stage");
        assert!(
            open_checked(root, Source::Empty, |projects| {
                assert_eq!(projects, &json!([]));
                Err("invalid projects".into())
            })
            .is_err()
        );
        assert_eq!(fs::read_dir(root).map_err(err)?.count(), 0);
        stage(root, Source::Empty)?;
        let marker = root.join(PENDING);
        let mut pending = read(&marker)?;
        pending["ready"] = json!(false);
        fs::write(&marker, pending.to_string()).map_err(err)?;
        drop(open(root, Source::Empty)?);
        assert_eq!(read(&marker)?["ready"], true);
        Ok(())
    }
    #[test]
    fn legacy_sqlite_histories_survive_activation_without_resuming_work() -> Result<()> {
        for fixture in [
            include_str!("../../tests/fixtures/v3/v1.sql"),
            include_str!("../../tests/fixtures/v3/v2.sql"),
        ] {
            let dir = Sandbox::new()?;
            let root = dir.0.join("stage");
            let path = dir.0.join("closed.sqlite3");
            Connection::open(&path)
                .map_err(err)?
                .execute_batch(fixture)
                .map_err(err)?;
            let digest = source::file_digest(&path)?;
            for _ in 0..2 {
                let profile = open(&root, Source::Sqlite(&path))?;
                let projects = desktop_read::load(&profile.db)?;
                let turns = &projects[0]["tasks"][0]["turns"];
                assert_eq!(turns[0]["text"], "Median 18 ms");
                assert_eq!(turns[1]["status"], "stopped");
                assert_eq!(
                    profile
                        .db
                        .query_row("SELECT count(*) FROM submissions", [], |row| row
                            .get::<_, usize>(0))
                        .map_err(err)?,
                    0
                );
            }
            assert_eq!(source::file_digest(&path)?, digest);
        }
        Ok(())
    }
    #[test]
    fn sqlite_rehearsal_preserves_copy_and_checks_backup() -> Result<()> {
        let dir = Sandbox::new()?;
        let root = &dir.0.join("stage");
        let path = dir.0.join("closed.sqlite3");
        let db = Connection::open(&path).map_err(err)?;
        db.execute_batch(include_str!("../../migrations/001.sql"))
            .map_err(err)?;
        db.execute_batch(include_str!("../../migrations/002.sql"))
            .map_err(err)?;
        drop(db);
        let before = source::file_digest(&path)?;
        let src = Source::Sqlite(&path);
        drop(open(root, src)?);
        drop(open(root, src)?);
        assert_eq!(source::file_digest(&path)?, before);
        let id = read(&root.join(ACTIVE))?["generation_id"]
            .as_str()
            .unwrap()
            .to_owned();
        fs::write(root.join("v3").join(id).join("source"), b"damaged").map_err(err)?;
        assert!(open(root, src).is_err());
        Ok(())
    }
    #[test]
    fn sealed_reopen_checks_active_paths_and_legacy_markers_use_full_source() -> Result<()> {
        let dir = Sandbox::new()?;
        let root = &dir.0.join("stage");
        let path = dir.0.join("projects.json");
        let original = json!([{"id":"p","name":"Sample","cwd":"/synthetic/sample","tasks":[]}]);
        fs::write(&path, original.to_string()).map_err(err)?;
        let src = Source::Electron(&path);
        let profile = open_checked(root, src, |projects| {
            assert_eq!(projects, &original);
            Ok(())
        })?;
        profile
            .db
            .execute(
                "UPDATE projects SET workspace_path='/synthetic/current'",
                [],
            )
            .map_err(err)?;
        drop(profile);
        drop(open_checked(root, src, |projects| {
            assert_eq!(projects, &json!([{"cwd":"/synthetic/current"}]));
            Ok(())
        })?);
        assert!(open_checked(root, src, |_| Err("workspace rejected".into())).is_err());
        let marker = root.join(ACTIVE);
        let mut legacy = read(&marker)?;
        let generation = root
            .join("v3")
            .join(legacy["generation_id"].as_str().unwrap());
        for name in ["source", "source.json"] {
            let path = generation.join(name);
            let bytes = fs::read(&path).map_err(err)?;
            let mut changed = bytes.clone();
            changed.push(b' ');
            fs::write(&path, changed).map_err(err)?;
            assert!(open(root, src).is_err());
            fs::write(path, bytes).map_err(err)?;
        }
        assert!(
            legacy
                .as_object_mut()
                .unwrap()
                .remove("file_seals")
                .is_some()
        );
        legacy.as_object_mut().unwrap().remove("revision_witness");
        fs::remove_file(root.join(WITNESS)).map_err(err)?;
        fs::write(&marker, legacy.to_string()).map_err(err)?;
        assert!(open(root, src).is_err());
        fs::write(
            root.join(LOCK),
            format!("{}!", source::file_digest(&marker)?),
        )
        .map_err(err)?;
        drop(open_checked(root, src, |projects| {
            assert_eq!(projects, &original);
            Ok(())
        })?);
        Ok(())
    }

    #[test]
    fn sealed_sqlite_rejects_sidecars_and_logically_identical_byte_changes() -> Result<()> {
        let dir = Sandbox::new()?;
        let root = &dir.0.join("stage");
        let path = dir.0.join("closed.sqlite3");
        Connection::open(&path)
            .map_err(err)?
            .execute_batch(include_str!("../../tests/fixtures/v3/v2.sql"))
            .map_err(err)?;
        let src = Source::Sqlite(&path);
        drop(open(root, src)?);
        let sidecar = dir.0.join("closed.sqlite3-wal");
        fs::write(&sidecar, []).map_err(err)?;
        assert!(open(root, src).is_err());
        fs::remove_file(sidecar).map_err(err)?;
        drop(open(root, src)?);
        let digest = src.read()?.digest;
        Connection::open(&path)
            .map_err(err)?
            .execute_batch("PRAGMA application_id=42")
            .map_err(err)?;
        assert_eq!(src.read()?.digest, digest);
        assert!(open(root, src).is_err());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn linked_manifest_is_rejected() -> Result<()> {
        let dir = Sandbox::new()?;
        let root = &dir.0.join("stage");
        drop(open(root, Source::Empty)?);
        let copy = dir.0.join("copy");
        fs::rename(root.join(ACTIVE), &copy).map_err(err)?;
        std::os::unix::fs::symlink(copy, root.join(ACTIVE)).map_err(err)?;
        assert!(open(root, Source::Empty).is_err());
        Ok(())
    }
}
