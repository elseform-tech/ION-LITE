//! A closed snapshot and a durable pending seal precede the SQLite commit.
//! On reopen the database version decides whether to discard or publish the seal.
use super::*;

const BACKUP: &str = "before.sqlite3";
const PENDING: &str = "pending.json";
const COMMITTED: &str = "committed.json";

fn sync(dir: &Path) -> Result<()> {
    File::open(dir)
        .and_then(|file| file.sync_all())
        .map_err(err)
}

fn inventory(dir: &Path) -> Result<Vec<String>> {
    if !dir.symlink_metadata().map_err(err)?.is_dir() {
        return Err("Invalid v5 recovery directory".into());
    }
    desktop_profile::inventory(dir, &[BACKUP, PENDING, COMMITTED], &[])
}

pub(super) fn discard_staging(dir: &Path) -> Result<()> {
    let files = inventory(dir)?;
    if files.iter().any(|name| name == COMMITTED) {
        return Err("Committed v5 generation cannot be downgraded".into());
    }
    for file in files {
        fs::remove_file(dir.join(file)).map_err(err)?;
    }
    fs::remove_dir(dir).map_err(err)?;
    sync(dir.parent().unwrap())
}

#[cfg(unix)]
fn space(parent: &Path, size: u64) -> Result<()> {
    let stat = rustix::fs::statvfs(parent).map_err(err)?;
    let free = stat.f_bavail as u128 * stat.f_frsize as u128;
    // Allow room for the snapshot, rollback journal and rebuilt tables.
    if free < 3 * size as u128 + 1024 * 1024 {
        return Err("Insufficient space for SQLite v5 backup and migration".into());
    }
    Ok(())
}

#[cfg(not(unix))]
fn space(_: &Path, _: u64) -> Result<()> {
    Err("SQLite v5 space check unavailable on this platform".into())
}

pub(super) fn prepare(dir: &Path, input: &mut File, id: &Value, from: i64) -> Result<Value> {
    let parent = dir.parent().unwrap();
    let size = input.metadata().map_err(err)?.len();
    space(parent, size)?;
    desktop_profile::create(dir)?;
    sync(parent)?;
    let path = dir.join(BACKUP);
    copy(input, &path, size)?;
    sync(dir)?;
    let receipt = inspect(&path)?;
    if receipt["before"] != *id || receipt["from"] != from {
        return Err("Backup identity mismatch".into());
    }
    Ok(receipt)
}

fn inspect(path: &Path) -> Result<Value> {
    let old = source::readonly(path)?;
    memory::check_schema(&old)?;
    let before = identity(&old)?;
    let after = before[2]
        .as_i64()
        .and_then(|n| n.checked_add(1))
        .ok_or("Invalid backup revision")?;
    Ok(
        json!({"before":before,"from":version(&old)?,"to":5,"after":after,
        "backup":source::file_digest(path)?}),
    )
}

// Stream the four converted inventories, including forgotten values and scope keys.
// Only the digest is stored outside SQLite.
fn digest(db: &Connection) -> Result<String> {
    let mut hash = Sha256::new();
    for table in [
        "memory_settings",
        "memory_entries",
        "memory_sources",
        "forgotten_facts",
    ] {
        let columns = db
            .prepare(&format!("SELECT * FROM {table}"))
            .map_err(err)?
            .column_names()
            .join(",");
        let mut stmt = db
            .prepare(&format!(
                "SELECT json_array({columns}) FROM {table} ORDER BY rowid"
            ))
            .map_err(err)?;
        hash.update(table);
        let mut rows = stmt.query([]).map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            hash.update(row.get::<_, String>(0).map_err(err)?);
        }
    }
    Ok(format!("sha256:{:x}", hash.finalize()))
}

pub(super) fn seal(dir: &Path, db: &Connection, mut receipt: Value) -> Result<()> {
    if source::file_digest(&dir.join(BACKUP))? != receipt["backup"] {
        return Err("Backup changed during migration".into());
    }
    receipt["inventory"] = digest(db)?.into();
    let mut marker = private_file(&dir.join(PENDING), true)?;
    marker
        .write_all(receipt.to_string().as_bytes())
        .map_err(err)?;
    marker.sync_all().map_err(err)?;
    sync(dir)
}

pub(super) fn finish(db: &Connection, dir: &Path) -> Result<()> {
    db.pragma_update(None, "query_only", true).map_err(err)?;
    let files = inventory(dir)?;
    let pending = files.iter().any(|name| name == PENDING);
    if files.len() != 2 || !files.iter().any(|name| name == BACKUP) {
        return Err("Missing or ambiguous v5 migration witness".into());
    }
    let marker = dir.join(if pending { PENDING } else { COMMITTED });
    let mut receipt = inspect(&dir.join(BACKUP))?;
    receipt["inventory"] = digest(db)?.into();
    let mut expected = receipt["before"].clone();
    expected[2] = receipt["after"].clone();
    if identity(db)? != expected || activation::read(&marker)? != receipt {
        return Err("SQLite v5 backup, inventory or revision mismatch".into());
    }
    if pending {
        fs::rename(marker, dir.join(COMMITTED)).map_err(err)?;
        sync(dir)?;
    }
    Ok(())
}

fn copy(input: &mut File, path: &Path, size: u64) -> Result<()> {
    let mut backup = private_file(path, true)?;
    if std::io::copy(input, &mut backup).map_err(err)? != size {
        return Err("Incomplete v5 backup".into());
    }
    backup.sync_all().map_err(err)?;
    drop(backup);
    Ok(())
}
