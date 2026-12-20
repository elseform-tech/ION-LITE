use super::*;
use rusqlite::{
    OpenFlags,
    backup::{Backup, StepResult},
};

#[derive(Clone, Copy)]
pub enum Source<'a> {
    Empty,
    Electron(&'a Path),
    Sqlite(&'a Path),
}

pub(super) struct Snapshot {
    pub kind: &'static str,
    pub projects: Value,
    pub operations: Vec<(String, String, Option<Value>)>,
    pub prior: Value,
    pub digest: String,
}

fn regular(path: &Path) -> Result<()> {
    if !path.symlink_metadata().map_err(err)?.is_file() {
        return Err("Supply a closed, regular source file".into());
    }
    Ok(())
}

pub(crate) fn file_digest(path: &Path) -> Result<String> {
    regular(path)?;
    let mut hash = Sha256::new();
    let mut file = File::open(path).map_err(err)?;
    std::io::copy(&mut file, &mut hash).map_err(err)?;
    Ok(format!("sha256:{:x}", hash.finalize()))
}

pub(super) fn readonly(path: &Path) -> Result<Connection> {
    regular(path)?;
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut sidecar = path.as_os_str().to_owned();
        sidecar.push(suffix);
        match Path::new(&sidecar).symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => return Err("Use a closed snapshot without recovery sidecars".into()),
        }
    }
    let db = Connection::open_with_flags(
        path.canonicalize().map_err(err)?,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(err)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; PRAGMA foreign_keys=ON;")
        .map_err(err)?;
    Ok(db)
}

pub(super) fn schema(db: &Connection) -> Result<Vec<(String, String)>> {
    let mut stmt = db
        .prepare("SELECT name,sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY name")
        .map_err(err)?;
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)
}

fn checked_sqlite(path: &Path) -> Result<(Connection, &'static str)> {
    let db = readonly(path)?;
    db.execute_batch("BEGIN").map_err(err)?;
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(err)?;
    let reference = Connection::open_in_memory().map_err(err)?;
    reference
        .execute_batch(include_str!("../../migrations/001.sql"))
        .map_err(err)?;
    let kind = match version {
        1 => "sqlite1",
        2 => {
            reference
                .execute_batch(include_str!("../../migrations/002.sql"))
                .map_err(err)?;
            "sqlite2"
        }
        _ => return Err("Expected SQLite schema 1 or 2".into()),
    };
    if schema(&db)? != schema(&reference)?
        || db
            .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
            .map_err(err)?
            != "ok"
        || db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
                [],
                |r| r.get::<_, bool>(0),
            )
            .map_err(err)?
    {
        return Err("Damaged or unrecognized SQLite source".into());
    }
    Ok((db, kind))
}

fn sqlite(path: &Path) -> Result<Snapshot> {
    let (db, kind) = checked_sqlite(path)?;
    let legacy = (kind == "sqlite2").then_some("source_sha256");
    let prior:Value=db.query_row(&format!("SELECT json_object('used',used,'changed',changed_since_import,'backup',legacy_backup,'legacy',{}) FROM profile WHERE id=1",legacy.unwrap_or("NULL")),[],|r|r.get(0)).map_err(err)?;
    // A missing child placeholder must never make the existing recursive v2 reader drop rows.
    for (depth, table) in crate::TABLES.iter().enumerate() {
        let guard = if let Some(child) = crate::TABLES.get(depth + 1) {
            format!(
                " OR (json_type(body,'$.{child}') IS NOT NULL AND json_extract(body,'$.{child}') IS NOT '[]') OR (json_type(body,'$.{child}') IS NULL AND EXISTS (SELECT 1 FROM {child} c WHERE c.{}=parent.id))",
                crate::PARENTS[depth + 1]
            )
        } else {
            String::new()
        };
        let check = format!(
            "SELECT EXISTS(SELECT 1 FROM {table} parent WHERE json_extract(body,'$.id') IS NOT id OR position<0 {guard})"
        );
        if db
            .query_row(&check, [], |r| r.get::<_, bool>(0))
            .map_err(err)?
        {
            return Err(format!("Ambiguous {table} body or identity"));
        }
    }
    let projects = crate::read_rows(&db, 0, None)?;
    let operations = db
        .prepare("SELECT key,fingerprint,result FROM operations ORDER BY key")
        .map_err(err)?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<(String, String, Option<Value>)>>>()
        .map_err(err)?;
    let digest = hash(&json!([kind, prior, projects, operations]));
    Ok(Snapshot {
        kind,
        prior,
        projects,
        operations,
        digest,
    })
}

impl Source<'_> {
    // A byte-identical sealed file has already passed logical import checks.
    // Still validate each SQLite container and refuse recovery sidecars.
    #[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
    pub(super) fn sealed_kind(self, backup: &Path) -> Result<&'static str> {
        match self {
            Self::Electron(_) => Ok("electron"),
            Self::Sqlite(path) => {
                let (_, kind) = checked_sqlite(path)?;
                if checked_sqlite(backup)?.1 != kind {
                    return Err("Backup schema mismatch".into());
                }
                Ok(kind)
            }
            Self::Empty => Err("Missing sealed source".into()),
        }
    }

    pub(super) fn read(self) -> Result<Snapshot> {
        let mut s = Snapshot {
            kind: "fresh",
            projects: json!([]),
            operations: vec![],
            prior: json!({}),
            digest: hash(&json!("fresh")),
        };
        match self {
            Self::Empty => (),
            Self::Sqlite(path) => return sqlite(path),
            Self::Electron(path) => {
                regular(path)?;
                let bytes = fs::read(path).map_err(err)?;
                s.kind = "electron";
                s.projects = serde_json::from_slice(&bytes).map_err(err)?;
                s.digest = format!("sha256:{:x}", Sha256::digest(&bytes));
            }
        }
        Ok(s)
    }

    pub(super) fn freeze(self, dir: &Path, s: &Snapshot) -> Result<()> {
        let backup = dir.join("source");
        match self {
            Self::Empty => return Ok(()),
            Self::Electron(path) => {
                let mut file = private_file(&backup, true)?;
                std::io::copy(&mut File::open(path).map_err(err)?, &mut file).map_err(err)?;
                file.sync_all().map_err(err)?;
            }
            Self::Sqlite(path) => {
                let original = readonly(path)?;
                private_file(&backup, true)?;
                let mut frozen =
                    Connection::open_with_flags(&backup, OpenFlags::SQLITE_OPEN_READ_WRITE)
                        .map_err(err)?;
                if !matches!(
                    Backup::new(&original, &mut frozen)
                        .map_err(err)?
                        .step(-1)
                        .map_err(err)?,
                    StepResult::Done
                ) {
                    return Err("Could not freeze SQLite source".into());
                }
                frozen.close().map_err(|(_, e)| err(e))?;
            }
        }
        s.verify_backup(dir)?;
        let mut manifest = private_file(&dir.join("source.json"), true)?;
        let info = json!({"version":1,"kind":s.kind,"digest":s.digest,"prior":s.prior,"backup_digest":file_digest(&backup)?});
        manifest
            .write_all(info.to_string().as_bytes())
            .map_err(err)?;
        manifest.sync_all().map_err(err)?;
        File::open(dir).and_then(|d| d.sync_all()).map_err(err)
    }
}

impl Snapshot {
    pub(super) fn verify_backup(&self, dir: &Path) -> Result<()> {
        let backup = dir.join("source");
        let digest = match self.kind {
            "fresh" => return Ok(()),
            "electron" => file_digest(&backup)?,
            _ => sqlite(&backup)?.digest,
        };
        if digest != self.digest {
            return Err("Frozen backup differs from source".into());
        }
        Ok(())
    }
}
