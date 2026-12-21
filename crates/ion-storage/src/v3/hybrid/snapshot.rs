//! A closed snapshot and a durable pending seal precede the SQLite commit.
//! On reopen the database version decides whether to discard or publish the seal.
use super::*;

const INIT: &str = "learning.init";
const INIT_JOURNAL: &str = "learning.init-journal";
const HEAD: &str = "learning.sqlite3";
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
    desktop_profile::inventory(
        dir,
        &[
            BACKUP,
            PENDING,
            COMMITTED,
            HEAD,
            "learning.sqlite3-journal",
            INIT,
            INIT_JOURNAL,
        ],
        &[],
    )
}

pub(super) fn discard_staging(dir: &Path) -> Result<()> {
    let files = inventory(dir)?;
    if files.iter().any(|name| name != PENDING && name != BACKUP) {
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
fn digest(db: &Connection, witness: Option<(&Connection, &str)>) -> Result<String> {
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
            .collect::<Vec<_>>()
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
    if let Some((side, schema)) = witness {
        hash_policies(&mut hash, side, schema)?;
    }
    Ok(format!("sha256:{:x}", hash.finalize()))
}

// Empty policy tables contribute no bytes, preserving legacy and migration digests.
fn hash_policies(hash: &mut Sha256, db: &Connection, schema: &str) -> Result<()> {
    for (name, columns, key) in [
        (
            "account_policy",
            "scope_key,mode,learn_files,learn_feedback,share_project,policy_revision,use_open",
            "scope_key",
        ),
        ("project_exclusions", "project_id", "project_id"),
    ] {
        let sql = format!("SELECT json_array({columns}) FROM {schema}.{name} ORDER BY {key}");
        let mut stmt = db.prepare(&sql).map_err(err)?;
        let mut rows = stmt.query([]).map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            hash.update(name);
            hash.update(row.get::<_, String>(0).map_err(err)?);
        }
    }
    Ok(())
}

pub(super) fn seal(dir: &Path, db: &Connection, mut receipt: Value) -> Result<()> {
    if source::file_digest(&dir.join(BACKUP))? != receipt["backup"] {
        return Err("Backup changed during migration".into());
    }
    receipt["inventory"] = digest(db, None)?.into();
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
    let has = |file: &str| files.iter().any(|name| name == file);
    if !has(BACKUP) || has(PENDING) == has(COMMITTED) || (has(PENDING) && files.len() != 2) {
        return Err("Missing or ambiguous v5 migration witness".into());
    }
    let pending = has(PENDING);
    let marker = dir.join(if pending { PENDING } else { COMMITTED });
    let receipt = activation::read(&marker)?;
    verify_head(db, dir, &receipt, &files)?;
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

// Keep the migration receipt immutable. Subsequent writes use an attached
// DELETE-journal witness so the profile and its latest revision commit together.
const HEAD_SQL: &str = "CREATE TABLE learning_head(
    singleton INTEGER PRIMARY KEY CHECK(singleton=1), seal TEXT NOT NULL,
    revision INTEGER NOT NULL, inventory TEXT NOT NULL) STRICT";

const ACCOUNT_SQL: &str = "CREATE TABLE account_policy(
    scope_key TEXT PRIMARY KEY CHECK(length(scope_key)=64 AND instr(scope_key,char(0))=0 AND scope_key NOT GLOB '*[^a-fA-F0-9]*'),
    mode TEXT NOT NULL CHECK(mode IN ('off','saved','auto')),
    learn_files INTEGER NOT NULL DEFAULT 0 CHECK(learn_files IN (0,1)),
    learn_feedback INTEGER NOT NULL DEFAULT 0 CHECK(learn_feedback IN (0,1)),
    share_project INTEGER NOT NULL DEFAULT 0 CHECK(share_project IN (0,1)),
    policy_revision INTEGER NOT NULL CHECK(policy_revision>0),
    use_open INTEGER NOT NULL DEFAULT 0 CHECK(use_open IN (0,1)),
    CHECK((mode='auto') = (learn_files OR learn_feedback)),
    CHECK(mode<>'off' OR use_open=0)) STRICT";
const EXCLUSIONS_SQL: &str = "CREATE TABLE project_exclusions(project_id TEXT PRIMARY KEY) STRICT";

fn verify_head(db: &Connection, dir: &Path, receipt: &Value, files: &[String]) -> Result<()> {
    let mut original = inspect(&dir.join(BACKUP))?;
    original["inventory"] = receipt["inventory"].clone();
    if original != *receipt {
        return Err("SQLite v5 migration receipt mismatch".into());
    }
    let mut expected = original["before"].clone();
    expected[2] = original["after"].clone();
    let mut witness = None;
    let mut inventory = original["inventory"].clone();
    if files.iter().any(|name| name == HEAD) {
        let (revision, checksum, side) = read_head(dir, receipt)?;
        witness = side;
        if revision < original["after"].as_i64().ok_or("Missing revision")? {
            return Err("Stale learning witness".into());
        }
        expected[2] = revision.into();
        inventory = checksum.into();
    } else if files.iter().any(|name| name == "learning.sqlite3-journal") {
        return Err("Incomplete learning witness".into());
    }
    if identity(db)? != expected
        || inventory != digest(db, witness.as_ref().map(|side| (side, "main")))?
    {
        return Err("SQLite v5 backup, inventory or revision mismatch".into());
    }
    Ok(())
}

fn read_head(dir: &Path, receipt: &Value) -> Result<(i64, String, Option<Connection>)> {
    use rusqlite::OpenFlags;
    let db = Connection::open_with_flags(
        dir.join(HEAD),
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(err)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;")
        .map_err(err)?;
    let schema = source::schema(&db)?;
    let head = ("learning_head".to_owned(), HEAD_SQL.to_owned());
    let legacy = schema == [head.clone()];
    if !legacy
        && schema
            != [
                ("account_policy".to_owned(), ACCOUNT_SQL.to_owned()),
                head,
                ("project_exclusions".to_owned(), EXCLUSIONS_SQL.to_owned()),
            ]
    {
        return Err("Invalid learning witness".into());
    }
    let (revision, checksum): (i64, String) = db
        .query_row(
            "SELECT revision,inventory FROM learning_head WHERE singleton=1 AND seal=?
        AND (SELECT integrity_check FROM pragma_integrity_check)='ok'",
            [hash(receipt)],
            |row| row.try_into(),
        )
        .map_err(err)?;
    Ok((revision, checksum, (!legacy).then_some(db)))
}

fn upgrade_witness(db: &Connection) -> Result<()> {
    let tx = db.unchecked_transaction().map_err(err)?;
    let legacy: bool = tx
        .query_row(
            "SELECT count(*)=1 FROM learning.sqlite_schema WHERE sql IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .map_err(err)?;
    if legacy {
        for sql in [ACCOUNT_SQL, EXCLUSIONS_SQL] {
            tx.execute_batch(&sql.replacen("CREATE TABLE ", "CREATE TABLE learning.", 1))
                .map_err(err)?;
        }
        tx.execute(
            "INSERT INTO learning.project_exclusions(project_id)
            SELECT project_id FROM main.memory_settings WHERE mode='off'",
            [],
        )
        .map_err(err)?;
        checkpoint(&tx)?;
    }
    tx.commit().map_err(err)
}

pub(super) fn attach(db: &Connection) -> Result<()> {
    let dir = path(db)?.parent().unwrap().join(DIR);
    finish(db, &dir)?;
    let file = dir.join(HEAD);
    let receipt = activation::read(&dir.join(COMMITTED))?;
    if !file.try_exists().map_err(err)? {
        publish(&dir, &receipt)?;
    }
    db.pragma_update(None, "query_only", false).map_err(err)?;
    db.execute(
        "ATTACH DATABASE ? AS learning",
        [file.to_str().ok_or("Invalid Lab path")?],
    )
    .map_err(err)?;
    db.execute_batch("PRAGMA learning.synchronous=FULL;
        CREATE TEMP TRIGGER advance_learning AFTER UPDATE OF revision ON main.profile BEGIN
        UPDATE learning_head SET revision=NEW.revision WHERE revision=OLD.revision AND NEW.revision=OLD.revision+1;
        SELECT CASE WHEN changes()<>1 THEN RAISE(ABORT,'Learning revision mismatch') END;
        END;").map_err(err)?;
    db.query_row("SELECT 1 FROM learning.learning_head WHERE seal=? AND revision=(SELECT revision FROM main.profile)
        AND (SELECT journal_mode FROM pragma_journal_mode('learning'))='delete'",[hash(&receipt)],|_|Ok(())).map_err(err)?;
    upgrade_witness(db)
}

// A crash can leave only an unpublished, disposable file. A published head
// always has a complete revision and cannot be replaced by an older snapshot.
fn publish(dir: &Path, receipt: &Value) -> Result<()> {
    for name in [INIT_JOURNAL, INIT] {
        let path = dir.join(name);
        if path.try_exists().map_err(err)? {
            fs::remove_file(path).map_err(err)?;
        }
    }
    let staging = dir.join(INIT);
    create_head(&staging, receipt)?;
    sync(&staging)?;
    #[cfg(test)]
    gates::cut("head-ready");
    fs::rename(staging, dir.join(HEAD)).map_err(err)?;
    sync(dir)
}

fn create_head(file: &Path, receipt: &Value) -> Result<()> {
    private_file(file, true)?;
    let mut db = Connection::open(file).map_err(err)?;
    let tx = db.transaction().map_err(err)?;
    tx.execute_batch(HEAD_SQL).map_err(err)?;
    #[cfg(test)]
    gates::cut("head-creating");
    tx.execute(
        "INSERT INTO learning_head VALUES(1,?,?,?)",
        params![
            hash(receipt),
            receipt["after"],
            receipt["inventory"].as_str()
        ],
    )
    .map_err(err)?;
    tx.commit().map_err(err)
}

pub(super) fn checkpoint(db: &Connection) -> Result<()> {
    // The offline rehearsal hashes the full inventory on memory changes only.
    if db.execute("UPDATE learning.learning_head SET inventory=? WHERE revision=(SELECT revision FROM profile)",
        [digest(db, Some((db, "learning")))?]).map_err(err)?!=1 {
        return Err("Missing learning witness".into());
    }
    Ok(())
}
