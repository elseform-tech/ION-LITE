//! Offline debug candidate only. The caller must own the activated generation,
//! drain all work and verify the external deletion journal before export.
use super::{Snapshot, Source, desktop_read, normalize, write_generation};
use crate::{Result, err};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

#[cfg(unix)]
#[path = "sqlite_reverse.rs"]
mod sqlite_reverse;
#[cfg(unix)]
pub use sqlite_reverse::export_sqlite_v2;

const REFUSE: &str = "Cannot prove lossless Electron export. Keep v3 authoritative.";

/// Return frozen Electron history with current roster and chat metadata. Never switch profiles.
fn electron(db: &Connection) -> Result<Value> {
    export(db).map_err(|_| REFUSE.into())
}

pub(super) fn activation(db: &Connection) -> Result<(&Path, Value)> {
    if db
        .query_row("PRAGMA main.user_version", [], |r| r.get::<_, i64>(0))
        .map_err(err)?
        != 3
    {
        return Err("Recovery and reverse export require a v3 source profile".into());
    }
    let path = Path::new(db.path().ok_or(REFUSE)?);
    let dir = path.parent().ok_or(REFUSE)?;
    let tree = dir.parent().ok_or(REFUSE)?;
    let root = tree.parent().ok_or(REFUSE)?;
    if !path.ends_with("ion.sqlite3")
        || !tree.ends_with("v3")
        || path.canonicalize().map_err(err)? != path
    {
        return Err(REFUSE.into());
    }
    let marker = root.join("active-profile.json");
    let tx = db;
    let (identity,stamp):(Value,i64)=tx.query_row("SELECT json_array(profile_id,generation_id,source_kind,source_digest,
        legacy_digest,migration_id,backup_ref,imported_at,created_at),activated_at FROM profile WHERE singleton=1",[],|r|Ok((r.get(0)?,r.get(1)?))).map_err(err)?;
    let manifest: Value = serde_json::from_slice(&fs::read(&marker).map_err(err)?).map_err(err)?;
    if manifest["sandbox"] != true
        || manifest["version"] != 3
        || manifest["revision_witness"] != 1
        || manifest["activated_at"] != stamp
        || manifest["identity_digest"] != super::hash(&identity)
        || dir.file_name().and_then(|n| n.to_str()) != identity[1].as_str()
        || fs::read(root.join("profile.lock")).map_err(err)?
            != format!("{}!", super::source::file_digest(&marker)?).as_bytes()
    {
        return Err(REFUSE.into());
    }
    super::activation::verify_witness(tx, root, &manifest)?;
    if manifest["pending_digest"]
        != super::source::file_digest(&root.join("pending-migration.json"))?
        || manifest["file_seals"]["backup"] != super::source::file_digest(&dir.join("source"))?
        || manifest["file_seals"]["manifest"]
            != super::source::file_digest(&dir.join("source.json"))?
    {
        return Err(REFUSE.into());
    }
    Ok((dir, manifest))
}

fn export(db: &Connection) -> Result<Value> {
    let tx = db.unchecked_transaction().map_err(err)?;
    let (dir, manifest) = activation(&tx)?;
    let input = dir.join("source");
    let frozen = Source::Electron(&input).read()?;
    // Value parsing alone discards duplicate keys, including escaped aliases.
    let bytes = fs::read_to_string(input).map_err(err)?;
    if tx.query_row("SELECT EXISTS(SELECT 1 FROM json_tree(?) WHERE typeof(key)='text' GROUP BY parent,key HAVING count(*)>1)",[bytes],|r|r.get::<_,bool>(0)).map_err(err)?{
        return Err(REFUSE.into());
    }
    frozen.verify_backup(dir)?;
    let backup: Value =
        serde_json::from_slice(&fs::read(dir.join("source.json")).map_err(err)?).map_err(err)?;
    if backup
        != json!({"version":1,"kind":"electron","digest":frozen.digest,"prior":{},"backup_digest":frozen.digest})
        || manifest["source_digest"] != frozen.digest
    {
        return Err(REFUSE.into());
    }
    let candidate = project(&tx, frozen)?;
    tx.rollback().map_err(err)?;
    Ok(candidate)
}

fn project(db: &Connection, mut frozen: Snapshot) -> Result<Value> {
    db.query_row(
        "SELECT 1 FROM profile WHERE singleton=1 AND source_kind='electron'
      AND activated_at>0 AND revision>0 AND first_write_revision=1
      AND migration_id=generation_id AND backup_ref='source.json' AND imported_at IS NOT NULL
      AND (SELECT user_version FROM pragma_user_version)=3
      AND source_digest=?1 AND legacy_digest=?1
      AND NOT EXISTS(SELECT 1 FROM sessions) AND NOT EXISTS(SELECT 1 FROM operations)
      AND NOT EXISTS(SELECT 1 FROM submissions)
      AND NOT EXISTS(SELECT 1 FROM job_dependencies) AND NOT EXISTS(SELECT 1 FROM evidence)
      AND NOT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
        [&frozen.digest],
        |_| Ok(()),
    )
    .map_err(|_| REFUSE)?;
    apply_metadata(db, &mut frozen)?;
    let mut candidate = frozen.projects.clone();
    // The old runtime dereferences task.threads.chief. Never substitute ACP IDs.
    for p in candidate.as_array_mut().ok_or(REFUSE)? {
        for t in p["tasks"].as_array_mut().ok_or(REFUSE)? {
            t["threads"] = json!({});
        }
    }
    compare_generation(db, frozen)?;
    Ok(candidate)
}

fn apply_metadata(db: &Connection, frozen: &mut Snapshot) -> Result<()> {
    let live = desktop_read::load(db)?;
    let projects = frozen.projects.as_array_mut().ok_or(REFUSE)?;
    if projects.len() != live.as_array().ok_or(REFUSE)?.len() {
        return Err(REFUSE.into());
    }
    for (p, current) in projects.iter_mut().zip(live.as_array().unwrap()) {
        if p["id"] != current["id"] {
            return Err(REFUSE.into());
        }
        // Check both sides before replacement. Re-import cannot detect fields
        // discarded by the original legacy projection.
        for roster in [&*p, current] {
            for bot in roster["bots"].as_array().ok_or(REFUSE)? {
                simple(
                    bot,
                    "id name role kind reviewer departmentId model effort",
                    "",
                )?;
            }
            for group in roster["departments"].as_array().ok_or(REFUSE)? {
                simple(group, "id name description model effort", "")?;
            }
        }
        for key in ["bots", "departments"] {
            p[key] = current[key].clone();
        }
        simple(p, "id name cwd", "bots departments tasks")?;
        let tasks = p["tasks"].as_array_mut().ok_or(REFUSE)?;
        let current_tasks = current["tasks"].as_array().ok_or(REFUSE)?;
        if tasks.len() != current_tasks.len() {
            return Err(REFUSE.into());
        }
        for (task, live_task) in tasks.iter_mut().zip(current_tasks) {
            if task["id"] != live_task["id"] || task.get("threads").is_some_and(|v| v != &json!({}))
            {
                return Err(REFUSE.into());
            }
            task.as_object_mut().ok_or(REFUSE)?.remove("threads");
            let scalars = "id title pinned archived unread createdAt";
            simple(task, scalars, "turns")?;
            if task["title"] != live_task["title"] {
                let title = live_task["title"].as_str().ok_or(REFUSE)?;
                if title.is_empty()
                    || title.trim() != title
                    || title.starts_with('\u{feff}')
                    || title.ends_with('\u{feff}')
                    || title.encode_utf16().count() > 120
                {
                    return Err(REFUSE.into());
                }
                task["title"] = live_task["title"].clone();
            }
            // Keep absent legacy flags absent unless their effective value changed.
            for flag in ["pinned", "archived"] {
                if (task[flag] == true) != live_task[flag].as_bool().ok_or(REFUSE)? {
                    task[flag] = live_task[flag].clone();
                }
            }
            if task["pinned"] == true && task["archived"] == true {
                return Err(REFUSE.into());
            }
            simple(task, scalars, "turns")?;
            for turn in task["turns"].as_array().ok_or(REFUSE)? {
                simple(
                    turn,
                    "id at prompt access status text startedAt endedAt model effort modelReason effortReason modelPinned effortPinned resources",
                    "jobs mentions departmentMentions",
                )?;
                // Recipients describe the original turn, even after roster edits.
                let mut ids = std::collections::HashSet::new();
                for field in ["mentions", "departmentMentions"] {
                    for item in turn[field].as_array().into_iter().flatten() {
                        simple(item, "id name", "")?;
                        if item["name"].as_str().is_none_or(|s| s.trim().is_empty())
                            || !ids.insert(crate::legacy_id(&item["id"])?)
                        {
                            return Err(REFUSE.into());
                        }
                    }
                }
                let jobs = turn["jobs"].as_array().ok_or(REFUSE)?;
                let text = turn["text"].as_str().ok_or(REFUSE)?;
                if !turn["prompt"].is_string() {
                    return Err(REFUSE.into());
                }
                // Only an explicit stop in the frozen source qualifies. Import also
                // maps pending work to stopped, and a v2 receipt can outlive its job.
                match turn["status"].as_str() {
                    Some("done") => {}
                    Some("stopped")
                        if turn["access"] == "approval"
                            && jobs.is_empty()
                            && !text.trim().is_empty() =>
                    {
                        db.query_row(
                            "SELECT 1 WHERE NOT EXISTS (SELECT 1 FROM operations WHERE turn_id=?)",
                            [crate::legacy_id(&turn["id"])?],
                            |_| Ok(()),
                        )
                        .map_err(|_| REFUSE)?;
                    }
                    _ => return Err(REFUSE.into()),
                }
                for job in jobs {
                    // Preserve the frozen actor and report. Never rebuild them from
                    // today's roster or turn an incomplete edit into settled history.
                    simple(
                        job,
                        "id botId operationId name role kind roleReason prompt text status readOnly reviewOnly review temporary queuedAt startedAt endedAt model effort modelReason effortReason modelPinned effortPinned",
                        "dependsOn criteria",
                    )?;
                    if frozen.kind == "sqlite2" {
                        let operation = job.get("operationId").ok_or(REFUSE)?;
                        db.query_row(
                            "SELECT 1 FROM operations WHERE turn_id=?1 AND logical_id=?2
                             AND principal_key='chief' AND state='legacy_receipt'
                             AND json_extract(result,'$.success')=1",
                            [crate::legacy_id(&turn["id"])?, crate::legacy_id(operation)?],
                            |_| Ok(()),
                        )
                        .map_err(|_| REFUSE)?;
                    } else if job.get("operationId").is_some() || job["reviewOnly"] != true {
                        return Err(REFUSE.into());
                    }
                    if job["status"] != "done"
                        || !super::history::read_only(job)?
                        || job["temporary"] == true
                        || job["review"] == true
                        || ["dependsOn", "criteria"]
                            .iter()
                            .any(|k| job[*k].as_array().is_some_and(|items| !items.is_empty()))
                        || job["botId"]
                            .as_str()
                            .is_some_and(|s| s.starts_with("temp:"))
                        || ["id", "botId", "name", "role", "kind", "prompt", "text"]
                            .iter()
                            .any(|k| job[*k].as_str().is_none_or(|s| s.trim().is_empty()))
                    {
                        return Err(REFUSE.into());
                    }
                }
            }
        }
    }
    Ok(())
}

fn compare_generation(db: &Connection, mut frozen: Snapshot) -> Result<()> {
    normalize(&mut frozen)?;
    let check = Connection::open_in_memory().map_err(err)?;
    check
        .execute_batch(include_str!("../../migrations/003.sql"))
        .map_err(err)?;
    if super::source::schema(db)? != super::source::schema(&check)? {
        return Err(REFUSE.into());
    }
    write_generation(&check, &frozen, "candidate")?;
    // Compare every domain row. Profile metadata stays with the generation.
    same_rows(
        db,
        &check,
        &[
            "projects",
            "members",
            "departments",
            "tasks",
            "turns",
            "turn_events",
            "operations",
            "submissions",
            "jobs",
            "job_dependencies",
            "sessions",
            "evidence",
        ],
    )
}

pub(super) fn same_rows(db: &Connection, check: &Connection, tables: &[&str]) -> Result<()> {
    for table in tables {
        let sql = format!("SELECT * FROM {table} ORDER BY 1,2,3");
        let mut a = db.prepare(&sql).map_err(err)?;
        let mut b = check.prepare(&sql).map_err(err)?;
        let n = a.column_count();
        if n != b.column_count() {
            return Err(REFUSE.into());
        }
        let mut left = a.query([]).map_err(err)?;
        let mut right = b.query([]).map_err(err)?;
        loop {
            match (left.next().map_err(err)?, right.next().map_err(err)?) {
                (None, None) => break,
                (Some(x), Some(y))
                    if (0..n).all(|i| x.get_ref_unwrap(i) == y.get_ref_unwrap(i)) => {}
                _ => return Err(REFUSE.into()),
            }
        }
    }
    Ok(())
}

// Electron 0.1.0 stores the resolved budget, not just the preset name.
fn turn_limits(value: &Value) -> bool {
    let (Some(mode), Some(max), Some(width)) = (
        value["mode"].as_str(),
        value["maxAgents"].as_u64(),
        value["parallel"].as_u64(),
    ) else {
        return false;
    };
    value.as_object().is_some_and(|o| o.len() == 3)
        && match mode {
            "auto" | "custom" => (1..=12).contains(&max) && (1..=max.min(6)).contains(&width),
            "lean" => (max, width) == (3, 2),
            "balanced" => (max, width) == (6, 3),
            "swarm" => (max, width) == (12, 6),
            _ => false,
        }
}

fn simple(row: &Value, scalars: &str, arrays: &str) -> Result<()> {
    for (key, value) in row.as_object().ok_or(REFUSE)? {
        let valid = match key.as_str() {
            "reviewer" | "archived" | "pinned" | "unread" | "review" | "temporary" | "readOnly"
            | "reviewOnly" | "modelPinned" | "effortPinned" => value.is_boolean(),
            "at" | "createdAt" | "queuedAt" | "startedAt" | "endedAt" => {
                value.as_u64().is_some_and(|n| n <= 9_007_199_254_740_991)
            }
            "access" => matches!(value.as_str(), Some("approval" | "full")),
            "resources" => turn_limits(value),
            "id" | "botId" | "operationId" | "departmentId" | "kind" => crate::legacy_id(value)
                .is_ok_and(|s| !matches!(s, "__proto__" | "prototype" | "constructor")),
            "model" | "effort" => value.as_str().is_some_and(|s| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            }),
            _ => value.as_str().is_some_and(|s| !s.contains('\0')),
        };
        if (scalars.split_whitespace().any(|k| k == key) && valid)
            || (arrays.split_whitespace().any(|k| k == key) && value.is_array())
        {
            continue;
        }
        return Err(REFUSE.into());
    }
    Ok(())
}

#[test]
fn roster_and_chat_metadata_roundtrip_or_refuse() -> Result<()> {
    let report = json!({"id":"job-qa","botId":"qa","name":"QA","role":"Check","kind":"qa","roleReason":"Requested by you.",
            "prompt":"Check the release list","criteria":[],"model":"fixture","effort":"low","modelPinned":false,"effortPinned":false,"modelReason":"Selected for checks","effortReason":"Short task","reviewOnly":true,"status":"done","text":"Three checks passed"});
    let original = json!([{"id":"p","name":"Demo","cwd":"/offline-demo","departments":[],"bots":[
        {"id":"qa","name":"QA","role":"Check","kind":"qa","reviewer":true}],
        "tasks":[{"id":"archive","title":"Original history","turns":[{"id":"baseline","at":1,
        "prompt":"Original history","mentions":[],"departmentMentions":[],"resources":{"mode":"auto","maxAgents":12,"parallel":6},
          "access":"approval","status":"done","text":"Archived answer","jobs":[report]}]}]}]);
    let source = || Snapshot {
        kind: "electron",
        digest: super::hash(&original),
        projects: original.clone(),
        operations: vec![],
        prior: json!({}),
    };
    let db = Connection::open_in_memory().map_err(err)?;
    db.execute_batch(include_str!("../../migrations/003.sql"))
        .map_err(err)?;
    let mut snapshot = source();
    normalize(&mut snapshot)?;
    write_generation(&db, &snapshot, "fixture")?;
    assert!(project(&db, source()).is_err());
    let tx = db.unchecked_transaction().map_err(err)?;
    tx.execute_batch("UPDATE profile SET revision=1,first_write_revision=1,activated_at=1")
        .map_err(err)?;
    let mut roster = desktop_read::load(&tx)?;
    roster[0]["bots"][0]["role"] = json!("Inspect");
    super::desktop_roster::sync(&tx, &roster)?;
    tx.commit().map_err(err)?;
    let result = project(&db, source())?;
    assert_eq!(
        result[0]["tasks"][0]["turns"],
        original[0]["tasks"][0]["turns"]
    );
    assert_eq!(result[0]["tasks"][0]["threads"], json!({}));
    assert_eq!(result[0]["bots"][0]["role"], "Inspect");
    assert!(result[0]["tasks"][0].get("pinned").is_none());
    let job = &desktop_read::load(&db)?[0]["tasks"][0]["turns"][0]["jobs"][0];
    assert_eq!(job["role"], "Check");
    assert_eq!(job["text"], "Three checks passed");
    assert_eq!(job["readOnly"], true);
    assert_eq!(job["review"], false);
    // Test the allowlist directly so a later row mismatch cannot mask an unsafe status.
    let mut stopped = source();
    let turn = &mut stopped.projects[0]["tasks"][0]["turns"][0];
    turn["status"] = json!("stopped");
    turn["text"] = json!("Partial response");
    assert!(
        apply_metadata(&db, &mut stopped).is_err(),
        "stopped with jobs"
    );
    for (field, bad) in [
        ("status", json!("waiting")),
        ("status", json!("running")),
        ("status", json!("unknown")),
        ("access", json!("full")),
        ("access", Value::Null),
        ("text", json!("  ")),
        ("private", json!(true)),
        ("unsupported", json!("discarded")),
    ] {
        let mut invalid = source();
        let turn = &mut invalid.projects[0]["tasks"][0]["turns"][0];
        turn["status"] = json!("stopped");
        turn["text"] = json!("Partial response");
        turn["jobs"] = json!([]);
        if bad.is_null() {
            turn.as_object_mut().unwrap().remove(field);
        } else {
            turn[field] = bad;
        }
        assert!(apply_metadata(&db, &mut invalid).is_err(), "{field}");
    }
    // Unknown nested data can disappear during reimport. Reject it before comparison.
    for (field, bad) in [
        (
            "resources",
            json!({"mode":"auto","maxAgents":12,"parallel":6,"token":"private"}),
        ),
        (
            "resources",
            json!({"mode":"lean","maxAgents":12,"parallel":6}),
        ),
        (
            "resources",
            json!({"mode":"custom","maxAgents":2,"parallel":3}),
        ),
        ("resources", json!({"mode":"auto","maxAgents":12})),
        (
            "mentions",
            json!([{"id":"qa","name":"QA","answer":"private"}]),
        ),
        (
            "mentions",
            json!([{"id":"qa","name":"QA"},{"id":"qa","name":"QA"}]),
        ),
        (
            "departmentMentions",
            json!([{"id":"__proto__","name":"Old"}]),
        ),
        ("departmentMentions", json!([{"id":"team"}])),
        ("departmentMentions", json!({})),
    ] {
        let mut invalid = source();
        invalid.projects[0]["tasks"][0]["turns"][0][field] = bad;
        assert!(apply_metadata(&db, &mut invalid).is_err(), "{field}");
    }
    for (field, bad) in [
        ("readOnly", json!(false)),
        ("reviewOnly", json!(false)),
        ("botId", json!("__proto__")),
        ("text", json!("  ")),
        ("private", json!(true)),
        ("status", json!("failed")),
        ("dependsOn", json!(["prior"])),
        ("criteria", json!(["unverified"])),
        ("operationId", json!("missing")),
        ("review", json!(true)),
        ("temporary", json!(true)),
        ("workRef", json!("recovery")),
    ] {
        let mut invalid = source();
        invalid.projects[0]["tasks"][0]["turns"][0]["jobs"][0][field] = bad;
        assert!(project(&db, invalid).is_err(), "{field}");
    }
    let mut invalid = source();
    invalid.projects[0]["tasks"][0]["title"] = json!({"unknown":true});
    assert!(project(&db, invalid).is_err());
    let mut missing = source();
    missing.projects[0]["tasks"][0]["turns"][0]
        .as_object_mut()
        .unwrap()
        .remove("jobs");
    assert!(project(&db, missing).is_err());
    for (field, bad) in [
        ("token", json!("private")),
        ("reviewer", json!("yes")),
        ("role", json!({"answer":"private"})),
    ] {
        let mut invalid = source();
        invalid.projects[0]["bots"][0][field] = bad;
        assert!(project(&db, invalid).is_err());
    }
    for sql in [
        "UPDATE members SET kind='<script>',avatar_key='<script>'",
        "UPDATE members SET kind='__proto__'",
        "UPDATE profile SET backup_ref='other'",
        "UPDATE profile SET migration_id='other'",
        "DELETE FROM tasks",
        "UPDATE tasks SET title='invalid'||char(0)",
        "UPDATE tasks SET title=' '",
        "UPDATE tasks SET title='valid'||char(65279)",
        "UPDATE tasks SET defaults='{}'",
        "UPDATE tasks SET position=3",
        "UPDATE turn_events SET payload='{}'",
        "UPDATE turns SET prompt='changed'",
        "UPDATE jobs SET report='changed'",
        "UPDATE jobs SET actor_snapshot=json_set(actor_snapshot,'$.role','Inspect')",
        "INSERT INTO sessions(session_id,project_id,task_id,role_key,id_kind,provider_session_id,state)
          VALUES('s','p','archive','chief','acp','runtime','unverified')",
        "INSERT INTO submissions(project_id,client_operation_id,request_digest,task_id,turn_id,accepted_at)
          VALUES('p','send','digest','archive','baseline',1)",
    ]{
        let tx=db.unchecked_transaction().map_err(err)?;
        tx.execute_batch(sql).map_err(err)?;
        assert!(project(&tx,source()).is_err());
    }
    Ok(())
}

#[test]
fn export_requires_intact_activation_and_backup() -> Result<()> {
    let dir = std::env::temp_dir()
        .canonicalize()
        .map_err(err)?
        .join(format!(
            "ion-export-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir(&dir).map_err(err)?;
    let root = dir.join("stage");
    fs::create_dir(&root).map_err(err)?;
    let path = dir.join("projects.json");
    let mut expected = json!([{"id":"p","name":"Sample","cwd":"/offline-demo","bots":[],"departments":[],
        "tasks":[{"id":"t","title":"Before","pinned":false,"threads":{},"turns":[
            {"id":"u","prompt":"Read","status":"done","text":"Saved","jobs":[]},
            {"id":"stopped","prompt":"Continue","access":"approval","status":"stopped","text":"Partial response","jobs":[]}]}]}]);
    fs::write(&path, expected.to_string()).map_err(err)?;
    let mut profile = super::activation::open(&root, Source::Electron(&path))?;
    #[cfg(unix)]
    let head = {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).map_err(err)?;
        let journal = dir.join("journal");
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&journal)
            .map_err(err)?;
        super::deletion::initialize(&profile.db, &journal)?
    };
    profile.roster(&expected)?;
    expected[0]["tasks"][0]["title"] = json!("Renamed");
    expected[0]["tasks"][0]["pinned"] = json!(true);
    profile.edit_chat("p", &expected[0]["tasks"][0])?;
    drop(profile);
    let mut profile = super::activation::open(&root, Source::Electron(&path))?;
    assert_eq!(electron(&profile.db)?, expected);
    expected[0]["tasks"][0]["archived"] = json!(true);
    expected[0]["tasks"][0]["pinned"] = json!(false);
    profile.edit_chat("p", &expected[0]["tasks"][0])?;
    #[cfg(unix)]
    {
        let out = dir.join("candidate");
        assert!(export_electron(&profile, &path, &dir.join(".ion-lite"), &head).is_err());
        let log = dir.join("journal/deletions.jsonl");
        let held = dir.join("held");
        fs::rename(&log, &held).map_err(err)?;
        assert!(export_electron(&profile, &path, &out, &head).is_err());
        assert!(!out.exists());
        fs::rename(&held, &log).map_err(err)?;
        export_electron(&profile, &path, &out, &head)?;
        assert_eq!(
            Source::Electron(&out.join("projects.json"))
                .read()?
                .projects,
            expected
        );
        assert!(export_electron(&profile, &path, &out, &head).is_err());
    }
    assert_eq!(electron(&profile.db)?, expected);
    let witness = root.join("revision.witness");
    let held = dir.join("held-witness");
    fs::rename(&witness, &held).map_err(err)?;
    assert_eq!(electron(&profile.db).unwrap_err(), REFUSE);
    fs::rename(&held, &witness).map_err(err)?;
    let db = Path::new(profile.db.path().unwrap());
    fs::write(db.with_file_name("source.json"), "{}").map_err(err)?;
    assert_eq!(electron(&profile.db).unwrap_err(), REFUSE);
    drop(profile);
    fs::remove_dir_all(dir).map_err(err)
}

/// Publish a candidate only to a new sibling in the isolated rehearsal.
/// A migrated sandbox does not permit deletes. Reject any unrecognized journal
/// or other sidecar; the complete frozen history must still match the live DB.
#[cfg(unix)]
pub fn export_electron(
    profile: &super::desktop_profile::Profile,
    original: &Path,
    destination: &Path,
    head: &super::deletion::Head,
) -> Result<()> {
    use std::io::Write;
    let _journal = publication_guard(profile, original, destination, head)?;
    let candidate = electron(&profile.db)?;
    publish(&profile.db, destination, |stage| {
        let mut out = crate::private_file(&stage.join("projects.json"), true)?;
        out.write_all(candidate.to_string().as_bytes())
            .map_err(err)?;
        out.sync_all().map_err(err)?;
        let (_, manifest) = activation(&profile.db)?;
        if manifest["file_seals"]["source"] != super::source::file_digest(original)? {
            return Err(REFUSE.into());
        }
        Ok(())
    })
}

// Older readers ignore the v3 marker. A complete directory must appear in
// one step, without replacing even an empty directory owned by someone else.
#[cfg(unix)]
pub(super) fn publish(
    db: &Connection,
    destination: &Path,
    prepare: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    use std::{fs::File, os::unix::fs::DirBuilderExt};
    let parent = destination.parent().ok_or(REFUSE)?;
    let nonce: String = db
        .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))
        .map_err(err)?;
    let stage = parent.join(format!(".rehearsal-{nonce}"));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&stage)
        .map_err(err)?;
    let result = prepare(&stage).and_then(|_| {
        File::open(&stage).and_then(|f| f.sync_all()).map_err(err)?;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            use rustix::fs::{CWD, RenameFlags, renameat_with};
            #[cfg(test)]
            if publication_fault("before") {
                std::process::exit(71);
            }
            renameat_with(CWD, &stage, CWD, destination, RenameFlags::NOREPLACE).map_err(err)?;
            #[cfg(test)]
            if publication_fault("after") {
                std::process::exit(72);
            }
            Ok(())
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        Err("Exclusive publication unavailable".into())
    });
    if result.is_err() {
        fs::remove_dir_all(&stage).map_err(err)?;
    }
    result?;
    File::open(parent)
        .and_then(|f| {
            #[cfg(test)]
            if publication_fault("sync") {
                return Err(std::io::Error::other("Injected parent sync failure"));
            }
            f.sync_all()
        })
        .map_err(|_| {
            "Publication durability uncertain. Preserve the candidate for offline verification."
                .into()
        })
}

#[cfg(unix)]
fn publication_guard(
    profile: &super::desktop_profile::Profile,
    original: &Path,
    destination: &Path,
    head: &super::deletion::Head,
) -> Result<crate::ProfileLock> {
    use std::os::unix::fs::PermissionsExt;
    let db = &profile.db;
    let root = Path::new(db.path().ok_or(REFUSE)?)
        .ancestors()
        .nth(3)
        .ok_or(REFUSE)?;
    let parent = root.parent().ok_or(REFUSE)?;
    if destination.parent() != Some(parent)
        || destination.file_name().is_none()
        || destination.ends_with(".ion-lite")
        || parent.metadata().map_err(err)?.permissions().mode() & 0o777 != 0o700
    {
        return Err(REFUSE.into());
    }
    super::desktop_profile::inventory(
        root,
        &[
            "profile.lock",
            "pending-migration.json",
            "active-profile.json",
            "revision.witness",
        ],
        &["v3"],
    )?;
    // This subset can only prove equivalence before any deletion. Keep the
    // external journal locked through publication, even for sequence zero.
    let (_journal, entries) = super::deletion::verified(db, &parent.join("journal"), head, true)?;
    if !entries.is_empty() {
        return Err(REFUSE.into());
    }

    // Reject a drifted or substituted source even if the backup still matches.
    use sha2::{Digest, Sha256};
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("active-profile.json")).map_err(err)?)
            .map_err(err)?;
    if original.canonicalize().map_err(err)? != original
        || manifest["source_path_digest"]
            != format!(
                "sha256:{:x}",
                Sha256::digest(original.as_os_str().as_encoded_bytes())
            )
        || manifest["file_seals"]["source"] != super::source::file_digest(original)?
    {
        return Err(REFUSE.into());
    }
    Ok(_journal)
}

#[cfg(all(test, unix))]
fn publication_fault(point: &str) -> bool {
    std::env::var("ION_TEST_PUBLISH_POINT").as_deref() == Ok(point)
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
#[test]
fn publication_fault_boundaries() -> Result<()> {
    use std::{io::Write, os::unix::fs::DirBuilderExt, process::Command};
    const CHILD: &str = "ION_TEST_PUBLISH_NONCE";
    let db = Connection::open_in_memory().map_err(err)?;
    let directory = |nonce: &str| std::env::temp_dir().join(format!("ion-publish-{nonce}"));
    let prepare = |stage: &Path| -> Result<()> {
        for (name, bytes) in [("projects.json", "[]"), ("verified", "complete")] {
            let mut file = crate::private_file(&stage.join(name), true)?;
            file.write_all(bytes.as_bytes()).map_err(err)?;
            file.sync_all().map_err(err)?;
        }
        Ok(())
    };
    if let Ok(nonce) = std::env::var(CHILD) {
        assert!(nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()));
        let root = directory(&nonce);
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .map_err(err)?;
        let result = publish(&db, &root.join("candidate"), prepare);
        // Only a directory-sync failure returns to the caller.
        assert!(publication_fault("sync"));
        let error = result.unwrap_err();
        assert!(error.contains("durability uncertain") && error.contains("Preserve the candidate"));
        return Ok(());
    }
    for (point, code) in [("before", 71), ("after", 72), ("sync", 0)] {
        let nonce: String = db
            .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))
            .map_err(err)?;
        let root = directory(&nonce);
        let status = Command::new(std::env::current_exe().map_err(err)?)
            .args(["--exact", "v3::rollback::publication_fault_boundaries"])
            .env(CHILD, &nonce)
            .env("ION_TEST_PUBLISH_POINT", point)
            .status()
            .map_err(err)?;
        assert_eq!(status.code(), Some(code), "{point}");
        let out = root.join("candidate");
        let entries = fs::read_dir(&root)
            .map_err(err)?
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(err)?;
        assert_eq!(entries.len(), 1);
        if point == "before" {
            assert!(!out.try_exists().map_err(err)?);
            assert!(
                entries[0]
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".rehearsal-")
            );
            let partial = publish(&db, &out, |stage| {
                fs::write(stage.join("projects.json"), "[").map_err(err)?;
                Err("Interrupted preparation".into())
            });
            assert_eq!(partial.unwrap_err(), "Interrupted preparation");
            assert!(!out.try_exists().map_err(err)?);
            assert_eq!(fs::read_dir(&root).map_err(err)?.count(), 1);
            // A new attempt publishes only its own verified staging directory.
            publish(&db, &out, prepare)?;
        } else {
            assert_eq!(entries[0].path(), out);
        }
        let count = fs::read_dir(&root).map_err(err)?.count();
        assert!(
            publish(&db, &out, |stage| fs::write(
                stage.join("projects.json"),
                "replacement"
            )
            .map_err(err))
            .is_err()
        );
        assert_eq!(fs::read_dir(&root).map_err(err)?.count(), count);
        assert_eq!(fs::read(out.join("projects.json")).map_err(err)?, b"[]");
        assert_eq!(fs::read(out.join("verified")).map_err(err)?, b"complete");
        fs::remove_dir_all(&root).map_err(err)?;
    }
    Ok(())
}
