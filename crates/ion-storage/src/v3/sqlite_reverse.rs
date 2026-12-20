//! Offline SQLite v2 candidate. Never write to the source or switch authority.
use super::{activation, apply_metadata, compare_generation, publication_guard};
use crate::{
    Result, err,
    v3::{Source, deletion::Head, desktop_profile::Profile, source},
};
use rusqlite::{Connection, params};
use serde_json::Value;
use std::{
    fs::{self, File},
    os::unix::fs::DirBuilderExt,
    path::Path,
};

const REFUSE: &str = "Cannot prove lossless SQLite v2 export. Keep v3 authoritative.";

/// Publish a new v2 home only after the closed candidate reproduces every v3 domain row.
pub fn export_sqlite_v2(
    profile: &Profile,
    original: &Path,
    destination: &Path,
    head: &Head,
) -> Result<()> {
    let _journal = publication_guard(profile, original, destination, head)?;
    let tx = profile.db.unchecked_transaction().map_err(err)?;
    let (dir, manifest) = activation(&tx)?;
    let backup = dir.join("source");
    let mut frozen = Source::Sqlite(&backup).read()?;
    if frozen.kind != "sqlite2"
        || manifest["source_digest"] != frozen.digest
        || Source::Sqlite(original).read()?.digest != frozen.digest
        || !frozen.prior["backup"].is_null()
        || !frozen.prior["legacy"].is_null()
        || crate::recover(&mut frozen.projects)?
    {
        return Err(REFUSE.into());
    }
    let mut sanitized = frozen.projects.clone();
    crate::sanitize(&mut sanitized);
    if sanitized != frozen.projects {
        return Err(REFUSE.into());
    }
    tx.query_row(
        "SELECT 1 FROM profile WHERE singleton=1 AND source_kind='sqlite2'
        AND activated_at>0 AND revision>0 AND first_write_revision=1
        AND migration_id=generation_id AND backup_ref='source.json' AND imported_at IS NOT NULL
        AND source_digest=? AND (SELECT user_version FROM pragma_user_version)=3
        AND NOT EXISTS(SELECT 1 FROM sessions) AND NOT EXISTS(SELECT 1 FROM submissions)
        AND NOT EXISTS(SELECT 1 FROM operations WHERE state!='legacy_receipt')
        AND NOT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
        [&frozen.digest],
        |_| Ok(()),
    )
    .map_err(|_| REFUSE)?;
    validate_source(&backup)?;
    // Reuse the strict legacy allowlist. Preserve whether each empty thread map
    // existed in v2 without ever copying a binding into the candidate.
    let original_projects = sanitized;
    apply_metadata(&tx, &mut frozen).map_err(|_| REFUSE)?;
    for (pi, project) in frozen
        .projects
        .as_array_mut()
        .ok_or(REFUSE)?
        .iter_mut()
        .enumerate()
    {
        for (ti, task) in project["tasks"]
            .as_array_mut()
            .ok_or(REFUSE)?
            .iter_mut()
            .enumerate()
        {
            if original_projects[pi]["tasks"][ti].get("threads").is_some() {
                task["threads"] = serde_json::json!({});
            }
        }
    }
    super::publish(&tx, destination, |stage| {
        let v2 = stage.join("v2");
        fs::DirBuilder::new().mode(0o700).create(&v2).map_err(err)?;
        let tmp = v2.join("ion.sqlite3");
        rebuild(&tmp, &mut frozen)?;
        let candidate = Source::Sqlite(&tmp).read()?;
        frozen.prior["used"] = 1.into();
        frozen.prior["changed"] = 1.into();
        if candidate.kind != "sqlite2"
            || candidate.prior != frozen.prior
            || candidate.projects != frozen.projects
            || candidate.operations != frozen.operations
        {
            return Err(REFUSE.into());
        }
        compare_generation(&tx, candidate)?;
        super::super::activation::verify_witness(
            &tx,
            dir.ancestors().nth(2).ok_or(REFUSE)?,
            &manifest,
        )?;
        if source::file_digest(original)? != manifest["file_seals"]["source"] {
            return Err(REFUSE.into());
        }
        File::open(&tmp).and_then(|f| f.sync_all()).map_err(err)?;
        File::open(v2).and_then(|f| f.sync_all()).map_err(err)
    })
}

fn validate_source(path: &Path) -> Result<()> {
    let tx = source::readonly(path)?;
    // Check raw receipt spelling before Value decoding can collapse duplicate
    // keys (including escaped aliases). Only accept what the v2 writer emits.
    if tx
        .query_row(
            r#"SELECT EXISTS(SELECT 1 FROM operations
        WHERE result IS NULL OR result NOT IN ('{"success":true}','{"success":false}'))"#,
            [],
            |r| r.get::<_, bool>(0),
        )
        .map_err(err)?
    {
        return Err(REFUSE.into());
    }
    for table in ["projects", "tasks", "turns", "jobs"] {
        if tx
            .query_row(
                &format!(
                    "SELECT EXISTS(SELECT 1 FROM {table} t,json_tree(t.body) j
          WHERE typeof(j.key)='text' GROUP BY t.id,j.parent,j.key HAVING count(*)>1)"
                ),
                [],
                |r| r.get::<_, bool>(0),
            )
            .map_err(err)?
        {
            return Err(REFUSE.into());
        }
    }
    Ok(())
}

// Build from allowlisted values only. Copying SQLite pages would retain old
// titles, dropped rows and unrelated data in unused space.
fn rebuild(path: &Path, frozen: &mut crate::v3::Snapshot) -> Result<()> {
    crate::private_file(path, true)?;
    let mut db = Connection::open(path).map_err(err)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")
        .map_err(err)?;
    db.execute_batch(include_str!("../../migrations/001.sql"))
        .map_err(err)?;
    db.execute_batch(include_str!("../../migrations/002.sql"))
        .map_err(err)?;
    let tx = db.transaction().map_err(err)?;
    crate::replace(&tx, &mut frozen.projects, false)?;
    for (key, fingerprint, result) in &frozen.operations {
        let ids: [String; 4] = serde_json::from_str(key).map_err(err)?;
        if ids[2] != "chief"
            || crate::legacy_id(&Value::String(ids[3].clone())).is_err()
            || serde_json::to_string(&ids).map_err(err)? != *key
            || fingerprint.len() != 64
            || !fingerprint.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(REFUSE.into());
        }
        let receipt = result
            .as_ref()
            .and_then(|v| v.as_object())
            .filter(|v| v.len() == 1)
            .and_then(|v| v.get("success"))
            .and_then(Value::as_bool)
            .ok_or(REFUSE)?;
        tx.execute(
            "INSERT INTO operations VALUES(?,?,?)",
            params![key, fingerprint, serde_json::json!({"success":receipt})],
        )
        .map_err(err)?;
    }
    crate::mark_used(&tx)?;
    tx.commit().map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v3::{activation, deletion};
    use serde_json::json;

    fn sandbox() -> Result<std::path::PathBuf> {
        let home = std::env::temp_dir()
            .canonicalize()
            .map_err(err)?
            .join(format!(
                "v2-export-{}-{:?}-{}",
                std::process::id(),
                std::thread::current().id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let root = home.join("stage");
        let journal = home.join("journal");
        for dir in [&home, &root, &journal] {
            fs::DirBuilder::new().mode(0o700).create(dir).map_err(err)?;
        }
        Ok(home)
    }

    #[test]
    fn v1_never_publishes_a_v2_candidate() -> Result<()> {
        let home = sandbox()?;
        let original = home.join("closed.sqlite3");
        Connection::open(&original)
            .map_err(err)?
            .execute_batch(include_str!("../../migrations/001.sql"))
            .map_err(err)?;
        let mut profile = activation::open(&home.join("stage"), Source::Sqlite(&original))?;
        let head = deletion::initialize(&profile.db, &home.join("journal"))?;
        profile.roster(&json!([]))?;
        let destination = home.join("candidate");
        assert!(export_sqlite_v2(&profile, &original, &destination, &head).is_err());
        assert!(!destination.exists());
        drop(profile);
        fs::remove_dir_all(home).map_err(err)
    }

    fn seed(original: &Path) -> Result<Connection> {
        let db = Connection::open(original).map_err(err)?;
        db.execute_batch(include_str!("../../tests/fixtures/v3/v2.sql"))
            .map_err(err)?;
        db.execute_batch(r#"UPDATE turns SET body=json_set(body,'$.status','done','$.text','Second answer') WHERE id='u2';
          UPDATE jobs SET body=json_set(json_remove(body,'$.department'),'$.kind','research','$.operationId','req');
          UPDATE tasks SET body=json_set(body,'$.title','DO_NOT_COPY_OLD_TITLE');
          INSERT INTO operations VALUES('["p1","u1","chief","req"]',lower(hex(zeroblob(32))),'{"success":true}');"#).map_err(err)?;
        Ok(db)
    }

    #[test]
    fn contradictory_job_access_blocks_activation() -> Result<()> {
        let home = sandbox()?;
        let source = home.join("closed.sqlite3");
        seed(&source)?
            .execute_batch("UPDATE jobs SET body=json_set(body,'$.reviewOnly',json('false'))")
            .map_err(err)?;
        let root = home.join("stage");
        let before = fs::read(&source).map_err(err)?;
        assert_eq!(
            activation::open(&root, Source::Sqlite(&source))
                .err()
                .as_deref(),
            Some("Conflicting legacy job access")
        );
        assert!(!root.join("active-profile.json").exists());
        assert_eq!(fs::read(&source).map_err(err)?, before);
        fs::remove_dir_all(home).map_err(err)
    }

    #[test]
    fn refuses_unsupported_fields_and_ambiguous_receipts() -> Result<()> {
        for sql in [
            r#"UPDATE turns SET body=json_set(body,'$.status','stopped') WHERE id='u2';
               INSERT INTO operations VALUES('["p1","u2","chief","old"]',lower(hex(zeroblob(32))),'{"success":true}');"#,
            "UPDATE jobs SET body=json_remove(body,'$.operationId')",
            "UPDATE jobs SET body=json_set(body,'$.operationId','other')",
            "UPDATE jobs SET body=json_set(body,'$.private',json('false'))",
            r#"UPDATE operations SET result='{"success":false}'"#,
            r#"UPDATE operations SET result='{"success":true,"token":"private"}'"#,
            r#"UPDATE operations SET result='{"success":true,"extra":false}'"#,
            r#"UPDATE operations SET result='{"success":false,"success":true}'"#,
            r#"UPDATE operations SET result='{"success":false,"succ\u0065ss":true}'"#,
            "UPDATE tasks SET body=json_set(body,'$.future','private')",
            "UPDATE turns SET body=json_set(body,'$.private',json('false'))",
            "UPDATE projects SET body=json_set(body,'$.token','private')",
            "UPDATE projects SET body=json_set(body,'$.opaque','private')",
        ] {
            let home = sandbox()?;
            let source = home.join("closed.sqlite3");
            seed(&source)?.execute_batch(sql).map_err(err)?;
            let mut profile = activation::open(&home.join("stage"), Source::Sqlite(&source))?;
            let head = deletion::initialize(&profile.db, &home.join("journal"))?;
            profile.edit_chat("p1", &json!({"id":"t1","title":"Edited"}))?;
            let destination = home.join("candidate");
            assert!(
                export_sqlite_v2(&profile, &source, &destination, &head).is_err(),
                "{sql}"
            );
            assert!(!destination.exists());
            drop(profile);
            fs::remove_dir_all(home).map_err(err)?;
        }
        Ok(())
    }

    #[test]
    fn v2_metadata_roundtrip_preserves_history_and_receipts() -> Result<()> {
        let home = sandbox()?;
        let root = home.join("stage");
        let journal = home.join("journal");
        let original = home.join("closed.sqlite3");
        let db = seed(&original)?;
        db.execute_batch(
            "PRAGMA secure_delete=OFF;
            CREATE TABLE discarded(data TEXT);
            INSERT INTO discarded VALUES(replace(hex(zeroblob(8192)),'00','RESIDUAL_SECRET'));
            DROP TABLE discarded;",
        )
        .map_err(err)?;
        drop(db);
        let before = fs::read(&original).map_err(err)?;
        let residual = b"RESIDUAL_SECRET";
        assert!(before.windows(residual.len()).any(|w| w == residual));
        let mut profile = activation::open(&root, Source::Sqlite(&original))?;
        let head = deletion::initialize(&profile.db, &journal)?;
        let out = home.join("candidate");
        assert!(export_sqlite_v2(&profile, &original, &out, &head).is_err());
        assert!(!out.exists());
        profile.edit_chat(
            "p1",
            &json!({"id":"t1","title":"Edited","pinned":true,"archived":false}),
        )?;
        let mut roster = crate::v3::desktop_read::load(&profile.db)?;
        roster[0]["bots"][0]["role"] = json!("Inspect");
        profile.roster(&roster)?;
        let existing = home.join("existing");
        fs::create_dir(&existing).map_err(err)?;
        assert!(export_sqlite_v2(&profile, &original, &existing, &head).is_err());
        assert_eq!(fs::read_dir(existing).map_err(err)?.count(), 0);
        let other = home.join("copy.sqlite3");
        fs::copy(&original, &other).map_err(err)?;
        assert!(export_sqlite_v2(&profile, &other, &out, &head).is_err());
        Connection::open(&original)
            .map_err(err)?
            .execute_batch("PRAGMA application_id=23")
            .map_err(err)?;
        assert!(export_sqlite_v2(&profile, &original, &out, &head).is_err());
        assert!(!out.exists());
        fs::write(&original, &before).map_err(err)?;
        export_sqlite_v2(&profile, &original, &out, &head)?;
        assert!(export_sqlite_v2(&profile, &original, &out, &head).is_err());
        assert_eq!(fs::read(&original).map_err(err)?, before);
        let store = crate::Store::open(&out)?;
        let restored = store.load()?;
        let task = &restored[0]["tasks"][0];
        assert_eq!(task["title"], "Edited");
        assert_eq!(task["pinned"], true);
        assert_eq!(task["archived"], false);
        let bytes = fs::read(out.join("v2/ion.sqlite3")).map_err(err)?;
        assert!(!bytes.windows(residual.len()).any(|w| w == residual));
        assert!(
            !bytes
                .windows(b"DO_NOT_COPY_OLD_TITLE".len())
                .any(|w| w == b"DO_NOT_COPY_OLD_TITLE")
        );
        assert_eq!(restored[0]["bots"][0]["role"], "Inspect");
        assert_eq!(
            task["turns"],
            Source::Sqlite(&original).read()?.projects[0]["tasks"][0]["turns"]
        );
        store.db.query_row("SELECT 1 FROM profile,operations WHERE used=1 AND changed_since_import=1 AND fingerprint=lower(hex(zeroblob(32))) AND result=?",[r#"{"success":true}"#],|_|Ok(())).map_err(err)?;
        drop(store);
        let denied = home.join("denied");
        profile
            .db
            .execute("UPDATE turns SET prompt='drift' WHERE turn_id='u1'", [])
            .map_err(err)?;
        assert!(export_sqlite_v2(&profile, &original, &denied, &head).is_err());
        assert!(!denied.exists());
        drop(profile);
        fs::remove_dir_all(home).map_err(err)
    }
}
