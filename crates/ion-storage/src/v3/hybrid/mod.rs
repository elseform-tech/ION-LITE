//! Explicit, offline Lab migration. No reader or settings action opts a profile in.
use super::{
    desktop_profile::{self, Profile},
    *,
};
use rusqlite::TransactionBehavior;

mod convert;
#[cfg(test)]
mod gates;
pub mod learning;
mod snapshot;
#[cfg(test)]
mod tests;

pub(super) const DIR: &str = "memory-v5";
const SQL: &str = include_str!("../../../migrations/005.sql");

fn version(db: &Connection) -> Result<i64> {
    db.query_row("PRAGMA main.user_version", [], |r| r.get(0))
        .map_err(err)
}

// A department deletion cascades into entries, proofs and suppression records.
pub(super) fn department_removed(db: &Connection, project: &str) -> Result<()> {
    if version(db)? == 5
        && db
            .execute(
                "UPDATE memory_settings SET content_revision=content_revision+1 WHERE project_id=?",
                [project],
            )
            .map_err(err)?
            != 0
    {
        snapshot::checkpoint(db)?;
    }
    Ok(())
}

pub(super) fn check_open(db: &Connection) -> Result<bool> {
    if version(db)? != 5 {
        return memory::check_schema(db);
    }
    let expected = Connection::open_in_memory().map_err(err)?;
    expected
        .execute_batch(include_str!("../../../migrations/003.sql"))
        .map_err(err)?;
    expected.execute_batch(SQL).map_err(err)?;
    if source::schema(db)? != source::schema(&expected)? {
        return Err("Unexpected v5 schema".into());
    }
    Ok(true)
}

fn path(db: &Connection) -> Result<&Path> {
    db.path()
        .map(Path::new)
        .filter(|p| p.ends_with("ion.sqlite3"))
        .ok_or_else(|| "Expected an active Lab database".into())
}

pub(super) fn finish_open(profile: Profile) -> Result<Profile> {
    let dir = path(&profile.db)?.parent().unwrap().join(DIR);
    if version(&profile.db)? == 5 {
        snapshot::finish(&profile.db, &dir)?;
    } else if dir.try_exists().map_err(err)? {
        snapshot::discard_staging(&dir)?;
    }
    Ok(profile)
}

fn identity(db: &Connection) -> Result<Value> {
    db.query_row(
        "SELECT json_array(profile_id,generation_id,revision,source_kind,activated_at)
        FROM profile WHERE singleton=1 AND activated_at IS NOT NULL
        AND ((revision=0 AND first_write_revision IS NULL) OR first_write_revision=1)
        AND (SELECT foreign_keys FROM pragma_foreign_keys)=1
        AND (SELECT journal_mode FROM pragma_journal_mode)='delete'
        AND (SELECT trusted_schema FROM pragma_trusted_schema)=0
        AND (SELECT integrity_check FROM pragma_integrity_check)='ok'
        AND NOT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
        [],
        |r| r.get(0),
    )
    .map_err(err)
}

fn verify_import(db: &Connection, manifest: &Value) -> Result<()> {
    let dir = path(db)?.parent().ok_or("Missing generation directory")?;
    let seals = &manifest["file_seals"];
    if manifest["revision_witness"] != 1
        || seals["backup"] != source::file_digest(&dir.join("source"))?
        || seals["manifest"] != source::file_digest(&dir.join("source.json"))?
    {
        return Err("Missing or changed sealed import".into());
    }
    Ok(())
}

fn authority(db: &Connection, root: &Path, id: &Value, sealed: bool) -> Result<()> {
    let lock = root.join("profile.lock");
    let expected = if sealed {
        let marker = root.join("active-profile.json");
        let manifest = activation::read(&marker)?;
        if manifest["profile_id"] != id[0]
            || manifest["generation_id"] != id[1]
            || manifest["activated_at"] != id[4]
        {
            return Err("Unsealed migration source".into());
        }
        if id[3] != "fresh" {
            verify_import(db, &manifest)?;
        }
        activation::verify_witness(db, root, &manifest)?;
        format!("{}!", source::file_digest(&marker)?)
    } else {
        json!(["desktop-sandbox-v3", id[0], id[1]]).to_string()
    };
    if lock.metadata().map_err(err)?.len() != expected.len() as u64
        || fs::read(lock).map_err(err)? != expected.as_bytes()
    {
        return Err("Migration source identity mismatch".into());
    }
    Ok(())
}

fn idle(db: &Connection) -> Result<()> {
    db.query_row(
        "SELECT 1 WHERE (SELECT synchronous FROM pragma_synchronous)=2
        AND NOT EXISTS(SELECT 1 FROM turns WHERE phase<>'terminal')
        AND NOT EXISTS(SELECT 1 FROM operations WHERE state IN ('admitted','running','unknown'))
        AND NOT EXISTS(SELECT 1 FROM jobs WHERE status IN ('queued','running','waiting')
            OR integration IN ('staged','checking','recovery'))",
        [],
        |_| Ok(()),
    )
    .map_err(|_| "Migration requires an idle, durable writer".into())
}

fn install(tx: &rusqlite::Transaction<'_>, v4: bool, next: i64) -> Result<()> {
    if v4 {
        tx.execute_batch(
            "ALTER TABLE memory_settings RENAME TO old_memory_settings;
            ALTER TABLE department_memory RENAME TO old_department_memory;
            ALTER TABLE forgotten_facts RENAME TO old_forgotten_facts;
            DROP INDEX memory_order; DROP INDEX memory_expiry;",
        )
        .map_err(err)?;
    }
    tx.execute_batch(SQL).map_err(err)?;
    if v4 {
        convert::copy(tx, next)?;
        tx.execute_batch(
            "DROP TABLE old_department_memory; DROP TABLE old_forgotten_facts;
            DROP TABLE old_memory_settings;",
        )
        .map_err(err)?;
    }
    tx.execute(
        "UPDATE profile SET revision=?1, first_write_revision=coalesce(first_write_revision,?1)
        WHERE singleton=1 AND revision=?1-1",
        [next],
    )
    .map_err(err)?;
    if version(tx)? != 5 || identity(tx)?[2] != next {
        return Err("Invalid migration result".into());
    }
    check_open(tx)?;
    Ok(())
}

/// Format consent is database-wide. It grants no new memory or sharing permissions.
/// A converted profile opens read-only. Only the offline learning session enables writes.
pub fn upgrade(profile: &mut Profile, consent: bool) -> Result<()> {
    if !consent {
        return Err("Explicit SQLite v5 format consent required".into());
    }
    #[cfg(unix)]
    if profile.review.is_some() {
        return Err("Cannot upgrade a recovery profile".into());
    }
    let db = &mut profile.db;
    let file = path(db)?.to_owned();
    let dir = file.parent().unwrap().join(DIR);
    if version(db)? == 5 {
        check_open(db)?;
        return snapshot::finish(db, &dir);
    }
    if dir.try_exists().map_err(err)? {
        return Err("Reopen the Lab to verify existing v5 migration files".into());
    }
    commit(db, &file, &dir, profile._generation.is_some())?;
    snapshot::finish(db, &dir)
}

fn commit(db: &mut Connection, file: &Path, dir: &Path, sealed: bool) -> Result<()> {
    let root = file.ancestors().nth(3).ok_or("Missing Lab root")?;
    // Closing a second descriptor on Unix can release SQLite's process locks.
    // Keep this handle alive until the reserved write transaction has ended.
    let mut input = File::open(file).map_err(err)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    if let Err(failure) = migrate(&tx, dir, &mut input, root, sealed) {
        // SQLITE_FULL may already have rolled back the transaction.
        if !tx.is_autocommit() {
            tx.rollback().map_err(err)?;
        }
        if dir.try_exists().map_err(err)? {
            snapshot::discard_staging(dir)?;
        }
        return Err(failure);
    }
    #[cfg(test)]
    gates::cut("before");
    tx.commit().map_err(err)?;
    #[cfg(test)]
    gates::cut("after");
    Ok(())
}

fn migrate(
    tx: &rusqlite::Transaction<'_>,
    dir: &Path,
    input: &mut File,
    root: &Path,
    sealed: bool,
) -> Result<()> {
    let v4 = memory::check_schema(tx)?;
    let id = identity(tx)?;
    authority(tx, root, &id, sealed)?;
    idle(tx)?;
    let next = id[2]
        .as_i64()
        .and_then(|r| r.checked_add(1))
        .ok_or("Revision exhausted")?;
    let receipt = snapshot::prepare(dir, input, &id, version(tx)?)?;
    install(tx, v4, next)?;
    authority(tx, root, &identity(tx)?, sealed)?;
    snapshot::seal(dir, tx, receipt)
}
