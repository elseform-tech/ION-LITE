//! Offline migration and isolated desktop rehearsals.
//! Store::open remains v2. Migrated chat requires explicit activation in a disposable profile.
use crate::{Result, err, private_file};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
#[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
pub mod activation;
pub mod admission;
pub mod deletion;
#[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
mod desktop;
#[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
mod desktop_events;
#[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
pub mod desktop_profile;
#[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
pub mod desktop_read;
#[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
pub mod desktop_roster;
pub mod dispatch;
mod events;
pub mod evidence;
mod history;
#[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
pub mod hybrid;
#[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
pub mod memory;
pub mod pages;
pub mod promotion;
#[cfg(all(unix, any(debug_assertions, feature = "recovery-package")))]
pub mod recovery;
#[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
pub mod rollback;
pub mod sessions;
pub(crate) mod source;
pub mod turns;
use source::Snapshot;
pub use source::Source;

fn hash(v: &Value) -> String {
    format!("sha256:{:x}", Sha256::digest(v.to_string()))
}

fn normalize(s: &mut Snapshot) -> Result<()> {
    // v2 uses threads for ACP and nativeThreads for imported Codex references.
    // Validate the legacy tree separately so the v2 ACP references never get retyped.
    let mut tree = s.projects.clone();
    if s.kind != "electron" {
        for p in tree.as_array_mut().ok_or("Expected project array")? {
            for task in crate::records(p, "tasks")? {
                task.as_object_mut().unwrap().remove("threads");
                // v2 stop_activity used mutable indexing, materializing null for
                // a missing list. Only that historical spelling means no events.
                for turn in crate::records(task, "turns")? {
                    if turn.get("activity") == Some(&Value::Null) {
                        turn.as_object_mut().unwrap().remove("activity");
                    }
                    for job in crate::records(turn, "jobs")? {
                        if job.get("activity") == Some(&Value::Null) {
                            job.as_object_mut().unwrap().remove("activity");
                        }
                    }
                }
            }
        }
    }
    crate::validate_import(&mut tree)?;
    for (pi, p) in tree.as_array_mut().unwrap().iter_mut().enumerate() {
        if s.kind != "electron" {
            for (ti, t) in crate::records(p, "tasks")?.iter_mut().enumerate() {
                if let Some(threads) = s.projects[pi]["tasks"][ti].get("threads") {
                    if !threads.is_object() {
                        return Err("Invalid thread map".into());
                    }
                    t["threads"] = threads.clone()
                }
            }
        }
    }
    fn assign(values: &mut [Value], prefix: &str, depth: usize) -> Result<()> {
        for (pos, row) in values.iter_mut().enumerate() {
            // Dropping the prompt or assignment would change the meaning of this history.
            if !events::public(row) {
                let path = crate::TABLES[..=depth].join("[].");
                return Err(format!(
                    "Private history requires review at {path}[].private"
                ));
            }
            let key = format!("{prefix}/{pos}");
            if row.get("id").is_none() {
                row["id"] = hash(&json!(key)).into()
            }
            if depth < 3 {
                let children = crate::records(row, crate::TABLES[depth + 1])?;
                assign(children, &key, depth + 1)?;
            }
        }
        Ok(())
    }
    assign(tree.as_array_mut().unwrap(), &s.digest, 0)?;
    crate::recover(&mut tree)?;
    s.projects = tree;
    Ok(())
}

fn write_generation(db: &Connection, s: &Snapshot, id: &str) -> Result<()> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(err)?
        .as_millis() as i64;
    let imported = s.kind != "fresh";
    let legacy = match s.kind {
        "electron" => Some(s.digest.clone()),
        _ => s.prior["legacy"].as_str().map(|d| format!("sha256:{d}")),
    };
    db.execute("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,source_digest,legacy_digest,migration_id,backup_ref,imported_at,created_at)
        VALUES(1,lower(hex(randomblob(16))),?,0,lower(hex(randomblob(16))),?,?,?,?,?,?,?)",
        params![id,s.kind,imported.then_some(&s.digest),legacy,imported.then_some(id),imported.then_some("source.json"),imported.then_some(now),now]).map_err(err)?;
    history::insert(db, s)
}

// Compare the independent source hierarchy to relational keys and order. The
// importer's extra event/session rows are verified by the generation seal.
fn verify_history(db: &Connection, s: &Snapshot) -> Result<()> {
    let mut totals = [0usize; 6];
    for (pos, p) in s.projects.as_array().unwrap().iter().enumerate() {
        totals[0] += 1;
        db.query_row(
            "SELECT 1 FROM projects WHERE project_id=? AND position=? AND workspace_path=?",
            params![p["id"].as_str(), pos, p["cwd"].as_str()],
            |_| Ok(()),
        )
        .map_err(err)?;
        for (n, field, table, key) in [
            (1, "departments", "departments", "department_id"),
            (2, "bots", "members", "member_id"),
        ] {
            for (i, row) in p[field].as_array().unwrap().iter().enumerate() {
                totals[n] += 1;
                db.query_row(&format!("SELECT 1 FROM {table} WHERE project_id=? AND {key}=? AND position=? AND name=?"),
                    params![p["id"].as_str(),row["id"].as_str(),i,row["name"].as_str()],|_|Ok(())).map_err(err)?;
            }
        }
        for (i, t) in p["tasks"].as_array().unwrap().iter().enumerate() {
            totals[3] += 1;
            db.query_row(
                "SELECT 1 FROM tasks WHERE project_id=? AND task_id=? AND position=? AND title=?",
                params![p["id"].as_str(), t["id"].as_str(), i, t["title"].as_str()],
                |_| Ok(()),
            )
            .map_err(err)?;
            for (j, u) in t["turns"].as_array().unwrap().iter().enumerate() {
                totals[4] += 1;
                db.query_row("SELECT 1 FROM turns WHERE task_id=? AND turn_id=? AND seq=? AND prompt=? AND phase='terminal'",
                    params![t["id"].as_str(),u["id"].as_str(),j+1,u["prompt"].as_str()],|_|Ok(())).map_err(err)?;
                if let Some(text) = events::report(u).0 {
                    db.query_row("SELECT 1 FROM turn_events WHERE turn_id=? AND job_id IS NULL AND kind='message' AND json_extract(payload,'$.channel')='final' AND json_extract(payload,'$.text')=?",
                       params![u["id"].as_str(),text],|_|Ok(())).map_err(err)?;
                }
                for (k, a) in u["jobs"].as_array().unwrap().iter().enumerate() {
                    totals[5] += 1;
                    db.query_row("SELECT 1 FROM jobs WHERE turn_id=? AND job_id=? AND seq=? AND assignment=? AND report IS ? AND status IN ('done','skipped','failed','stopped')",
                        params![u["id"].as_str(),a["id"].as_str(),k+1,a["prompt"].as_str(),events::report(a).0],|_|Ok(())).map_err(err)?;
                }
            }
        }
    }
    for (table, count) in [
        "projects",
        "departments",
        "members",
        "tasks",
        "turns",
        "jobs",
    ]
    .into_iter()
    .zip(totals)
    .chain([("operations", s.operations.len()), ("submissions", 0)])
    {
        let got: usize = db
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .map_err(err)?;
        if got != count {
            return Err(format!("Unexpected row count in {table}"));
        }
    }
    Ok(())
}

/// Stage a **closed synthetic copy** in a separate, absolute, empty directory.
/// Passing the same inputs again re-verifies the pending generation. Any changed
/// source or damaged stage is an error. This API never switches the active profile.
pub fn stage(root: &Path, source: Source<'_>) -> Result<PathBuf> {
    if root.join("v2").try_exists().map_err(err)? {
        return Err("Supply a separate staging directory outside the v2 profile".into());
    }
    let mut snapshot = source.read()?;
    normalize(&mut snapshot)?;
    let s = &snapshot;
    let reference = Connection::open_in_memory().map_err(err)?;
    reference
        .execute_batch(include_str!("../../migrations/003.sql"))
        .map_err(err)?;
    let expected = source::schema(&reference)?;
    crate::generation::stage(
        root,
        &s.digest,
        |dir| source.freeze(dir, s),
        |db, id| {
            write_generation(db, s, id)?;
            verify_history(db, s)
        },
        |db, id| {
            let dir = root.join("v3").join(id);
            if source.read()?.digest != s.digest {
                return Err("Source changed during migration".into());
            }
            s.verify_backup(&dir)?;
            if s.kind != "fresh" {
                let path = dir.join("source.json");
                if !path.symlink_metadata().map_err(err)?.is_file() {
                    return Err("Invalid backup manifest".into());
                }
                let info: Value =
                    serde_json::from_slice(&fs::read(path).map_err(err)?).map_err(err)?;
                if info["kind"] != s.kind
                    || info["digest"] != s.digest
                    || info["prior"] != s.prior
                    || info["backup_digest"] != source::file_digest(&dir.join("source"))?
                {
                    return Err("Backup provenance mismatch".into());
                }
            }
            if source::schema(db)? != expected {
                return Err("Unexpected staged schema".into());
            }
            db.query_row("SELECT 1 FROM profile WHERE singleton=1 AND revision=0 AND source_kind=? AND source_digest IS ?",
            params![s.kind,(s.kind!="fresh").then_some(&s.digest)],|_|Ok(())).map_err(err)?;
            verify_history(db, s)
        },
    )
}

/// Open the exact, verified rehearsal artifact for bounded, read-only projections.
pub fn inspect(path: &Path) -> Result<Connection> {
    let db = source::readonly(path)?;
    let dir = path.parent().ok_or("Missing generation directory")?;
    let root = dir
        .parent()
        .and_then(Path::parent)
        .ok_or("Missing profile root")?;
    let marker = root.join("pending-migration.json");
    if !marker.symlink_metadata().map_err(err)?.is_file() {
        return Err("Invalid pending record".into());
    }
    let record: Value = serde_json::from_slice(&fs::read(marker).map_err(err)?).map_err(err)?;
    let id = dir
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or("Invalid generation path")?;
    if path != root.join("v3").join(id).join("ion.sqlite3")
        || record["ready"] != true
        || record["version"] != 3
        || record["generation_id"] != id
        || record["database_digest"] != source::file_digest(path)?
    {
        return Err("Generation has not passed verification or has changed".into());
    }
    db.query_row("SELECT 1 FROM profile WHERE singleton=1 AND generation_id=? AND activated_at IS NULL AND first_write_revision IS NULL",[id],|_|Ok(())).map_err(err)?;
    Ok(db)
}
