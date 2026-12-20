mod generation;
pub mod v3;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub struct Store {
    db: Connection,
    dir: PathBuf,
    _lock: ProfileLock,
}

// Release explicitly after SQLite closes. A concurrent fork may briefly retain
// the descriptor until exec even when the descriptor has close-on-exec set.
struct ProfileLock(File);
impl Drop for ProfileLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn private_file(path: &Path, exclusive: bool) -> Result<File> {
    let mut options = OpenOptions::new();
    options
        .read(true)
        .write(true)
        .create(true)
        .create_new(exclusive);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map_err(err)
}

impl Store {
    pub fn open(home: &Path) -> Result<Self> {
        // A v3 rehearsal or activated generation must never look like an empty
        // v2 home, even when its manifest is damaged or a dangling link.
        for marker in [
            "pending-migration.json",
            "active-profile.json",
            "v3",
            "ion.sqlite3",
        ] {
            match home.join(marker).symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => return Err(err(e)),
                Ok(_) => {
                    return Err(
                        "Reserved profile or database directory. Use the original v2 home or inspect the staged copy."
                            .into(),
                    );
                }
            }
        }
        let dir = home.join("v2");
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir).map_err(err)?;
        let lock = private_file(&dir.join("profile.lock"), false)?;
        lock.try_lock()
            .map_err(|e| format!("Cannot lock Ion profile: {e}"))?;
        let path = dir.join("ion.sqlite3");
        if lock.metadata().map_err(err)?.len() > 0 && !path.is_file() {
            return Err("Missing profile database. Restore a verified backup.".into());
        }
        private_file(&path, false)?;
        let db = Connection::open(path).map_err(err)?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")
            .map_err(err)?;
        let version: i64 = db
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(err)?;
        match version {
            0 if lock.metadata().map_err(err)?.len() == 0 => db
                .execute_batch(include_str!("../migrations/001.sql"))
                .map_err(err)?,
            1 | 2 => (),
            _ => return Err("Unsupported or damaged profile schema".into()),
        }
        if version < 2 {
            db.execute_batch(include_str!("../migrations/002.sql"))
                .map_err(err)?;
        }
        if db
            .query_row("PRAGMA foreign_key_check", [], |_| Ok(()))
            .optional()
            .map_err(err)?
            .is_some()
        {
            return Err("Broken history relationships. Restore a verified backup.".into());
        }
        lock.set_len(1).map_err(err)?;
        lock.sync_all().map_err(err)?;
        let mut store = Self {
            db,
            dir,
            _lock: ProfileLock(lock),
        };
        let mut projects = store.load()?;
        if recover(&mut projects)? {
            store.save(&projects)?;
        }
        Ok(store)
    }

    pub fn load(&self) -> Result<Value> {
        read_rows(&self.db, 0, None)
    }

    pub fn save(&mut self, projects: &Value) -> Result<()> {
        let mut clean = projects.clone();
        sanitize(&mut clean);
        let tx = self.db.transaction().map_err(err)?;
        replace(&tx, &mut clean, false)?;
        mark_used(&tx)?;
        tx.commit().map_err(err)
    }

    /// Persist only the active task metadata and its current turn. Structural
    /// edits and turn completion must use save().
    pub fn save_active_turn(&mut self, project: &str, task: &Value) -> Result<()> {
        let task_id = task["id"].as_str().ok_or("Missing task id")?;
        let turns = task["turns"].as_array().ok_or("Missing turns")?;
        let current = turns.last().ok_or("Missing turn")?;
        let turn_id = current["id"].as_str().ok_or("Missing turn id")?;
        if current["status"] != "working" || task["archived"] == true {
            return Err("Inactive task or turn".into());
        }
        let mut metadata = Value::Object(
            task.as_object()
                .unwrap()
                .iter()
                .filter(|(k, _)| k.as_str() != "turns")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        );
        metadata["turns"] = serde_json::json!([]);
        sanitize(&mut metadata);
        let mut turn = current.clone();
        sanitize(&mut turn);
        let mut jobs = turn
            .get_mut("jobs")
            .map(|v| std::mem::replace(v, Value::Array(vec![])));

        let tx = self.db.transaction().map_err(err)?;
        if tx
            .execute(
                "UPDATE tasks SET body=?1 WHERE id=?2 AND project_id=?3 AND position=0",
                params![metadata, task_id, project],
            )
            .map_err(err)?
            != 1
            || tx
                .execute(
                    "UPDATE turns SET body=?1 WHERE id=?2 AND task_id=?3 AND position=?4
                     AND json_extract(body,'$.status')='working'
                     AND position=(SELECT max(position) FROM turns WHERE task_id=?3)",
                    params![turn, turn_id, task_id, turns.len() - 1],
                )
                .map_err(err)?
                != 1
        {
            return Err("Stale active task or turn".into());
        }
        tx.execute("DELETE FROM jobs WHERE turn_id=?1", [turn_id])
            .map_err(err)?;
        if let Some(rows) = jobs.as_mut() {
            insert_rows(&tx, rows, 3, Some(turn_id), false)?;
        }
        mark_used(&tx)?;
        tx.commit().map_err(err)
    }

    pub fn import_legacy(&mut self, source: &Path) -> Result<Value> {
        let path = if source.is_dir() {
            source.join("projects.json")
        } else {
            source.to_owned()
        };
        let used: bool = self
            .db
            .query_row("SELECT used FROM profile", [], |row| row.get(0))
            .map_err(err)?;
        if used {
            return Err("Legacy import requires an unused profile".into());
        }
        let bytes = fs::read(&path).map_err(err)?;
        let fingerprint = format!("{:x}", Sha256::digest(&bytes));
        let mut projects: Value = serde_json::from_slice(&bytes).map_err(err)?;
        sanitize(&mut projects);
        validate_import(&mut projects)?;
        let backup = serde_json::to_vec(&projects).map_err(err)?;
        recover(&mut projects)?;
        let name = format!(
            "legacy-{}.json",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(err)?
                .as_nanos()
        );
        let backup_path = self.dir.join(&name);
        let mut file = private_file(&backup_path, true)?;
        let outcome = (|| -> Result<()> {
            file.write_all(&backup).map_err(err)?;
            file.sync_all().map_err(err)?;
            if fs::read(&path).map_err(err)? != bytes {
                return Err("Legacy history changed during import".into());
            }
            let tx = self.db.transaction().map_err(err)?;
            replace(&tx, &mut projects, true)?;
            if read_rows(&tx, 0, None)? != projects {
                return Err("Import verification failed".into());
            }
            tx.execute(
                "UPDATE profile SET used=1, legacy_backup=?1, source_sha256=?2",
                [&name, &fingerprint],
            )
            .map_err(err)?;
            tx.commit().map_err(err)
        })();
        drop(file);
        if let Err(error) = outcome {
            // A failed commit can leave its outcome uncertain. Keep the copy
            // unless SQLite confirms that this profile does not reference it.
            let unreferenced = self.db.query_row(
                "SELECT legacy_backup IS NOT ?1 FROM profile WHERE id=1",
                [&name],
                |row| row.get::<_, bool>(0),
            );
            if matches!(unreferenced, Ok(true)) {
                fs::remove_file(backup_path)
                    .map_err(|e| format!("{error}. Backup cleanup failed: {e}"))?;
            }
            return Err(error);
        }
        Ok(projects)
    }

    pub fn claim(&mut self, key: &str, fingerprint: &str) -> Result<bool> {
        if key.trim().is_empty() || fingerprint.trim().is_empty() {
            return Err("Missing operation identity".into());
        }
        let tx = self.db.transaction().map_err(err)?;
        let inserted = tx
            .execute(
                "INSERT INTO operations(key,fingerprint) VALUES(?1,?2) ON CONFLICT(key) DO NOTHING",
                [key, fingerprint],
            )
            .map_err(err)?;
        if inserted == 0 {
            let same: bool = tx
                .query_row(
                    "SELECT fingerprint=?2 FROM operations WHERE key=?1",
                    [key, fingerprint],
                    |row| row.get(0),
                )
                .map_err(err)?;
            if !same {
                return Err("Operation fingerprint mismatch".into());
            }
        } else {
            mark_used(&tx)?;
        }
        tx.commit().map_err(err)?;
        Ok(inserted == 1)
    }

    pub fn finish(&mut self, key: &str, result: &Value) -> Result<()> {
        let mut value = result.clone();
        sanitize(&mut value);
        let text = value.to_string();
        let changed = self
            .db
            .execute(
                "UPDATE operations SET result=?2 WHERE key=?1 AND (result IS NULL OR result=?2)",
                [key, &text],
            )
            .map_err(err)?;
        if changed == 0 {
            return Err("Unclaimed operation or conflicting outcome".into());
        }
        Ok(())
    }

    pub fn result(&self, key: &str) -> Result<Option<Value>> {
        let text: Option<String> = self
            .db
            .query_row(
                "SELECT result FROM operations WHERE key=?1 AND result IS NOT NULL",
                [key],
                |row| row.get(0),
            )
            .optional()
            .map_err(err)?;
        text.map(|s| serde_json::from_str(&s).map_err(err))
            .transpose()
    }
}

// Renderer IDs occur in quoted HTML attributes. Provider activity IDs and transcript
// contents are opaque data and must not be rewritten as roster or DOM identifiers.
fn legacy_id(value: &Value) -> Result<&str> {
    value
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 128
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':' | b'.'))
        })
        .ok_or_else(|| "Invalid legacy identifier".into())
}

fn records<'a>(parent: &'a mut Value, key: &str) -> Result<&'a mut [Value]> {
    let rows = parent
        .as_object_mut()
        .ok_or("Invalid legacy record")?
        .entry(key)
        .or_insert_with(|| Value::Array(vec![]))
        .as_array_mut()
        .ok_or_else(|| format!("Expected {key} array"))?;
    for row in rows.iter() {
        if !row.is_object() {
            return Err(format!("Invalid {key} record"));
        }
        if let Some(id) = row.get("id") {
            legacy_id(id)?;
        }
    }
    Ok(rows)
}

fn validate_report(item: &mut Value) -> Result<()> {
    let obj = item.as_object_mut().ok_or("Invalid report")?;
    obj.entry("prompt").or_insert_with(|| "".into());
    for key in [
        "text",
        "prompt",
        "reviewSummary",
        "model",
        "effort",
        "status",
    ] {
        if obj.get(key).is_some_and(|v| !v.is_string() && !v.is_null()) {
            return Err(format!("Invalid report {key}"));
        }
    }
    if !obj["prompt"].is_string() {
        return Err("Invalid report prompt".into());
    }
    for key in [
        "activity",
        "messages",
        "exchanges",
        "openFindings",
        "fileChecks",
        "mentions",
        "departmentMentions",
    ] {
        if let Some(rows) = item.get(key) {
            for row in rows
                .as_array()
                .ok_or_else(|| format!("Expected {key} array"))?
            {
                if !row.is_object()
                    || ["text", "status", "finding"]
                        .iter()
                        .any(|&k| row.get(k).is_some_and(|v| !v.is_string() && !v.is_null()))
                {
                    return Err(format!("Invalid {key} record"));
                }
                if matches!(key, "mentions" | "departmentMentions") {
                    legacy_id(&row["id"])?;
                }
            }
        }
    }
    if let Some(group) = item.get("department").filter(|v| !v.is_null()) {
        legacy_id(&group["id"])?;
    }
    if let Some(bot) = item.get("botId") {
        legacy_id(bot)?;
    }
    for key in ["dependsOn", "editFiles", "criteria"] {
        if let Some(rows) = item.get(key) {
            for row in rows
                .as_array()
                .ok_or_else(|| format!("Expected {key} array"))?
            {
                if !row.is_string() {
                    return Err(format!("Invalid {key} entry"));
                }
                if key == "dependsOn" {
                    legacy_id(row)?;
                }
            }
        }
    }
    for key in ["quality", "regression"] {
        if let Some(report) = item.get(key).filter(|v| !v.is_null()) {
            if !report.is_object() {
                return Err(format!("Invalid {key} report"));
            }
            for field in [
                "checks",
                "stages",
                "criteria",
                "notes",
                "failed",
                "unverified",
            ] {
                let valid = if matches!(field, "checks" | "stages") {
                    Value::is_object
                } else {
                    Value::is_string
                };
                if let Some(values) = report.get(field)
                    && !values.as_array().is_some_and(|rows| rows.iter().all(valid))
                {
                    return Err(format!("Invalid {key} {field}"));
                }
            }
            for field in ["passed", "total", "reviews"] {
                if report.get(field).is_some_and(|v| !v.is_u64()) {
                    return Err(format!("Invalid {key} count"));
                }
            }
        }
    }
    Ok(())
}

fn validate_import(projects: &mut Value) -> Result<()> {
    let mut roots = std::collections::HashSet::new();
    let home = std::env::home_dir().and_then(|path| path.canonicalize().ok());
    for project in projects.as_array_mut().ok_or("Expected a projects array")? {
        if let Some(id) = project.get("id") {
            legacy_id(id)?;
        }
        let path = Path::new(project["cwd"].as_str().ok_or("Missing workspace path")?);
        if !path.is_absolute()
            || path.parent().is_none()
            || path.as_os_str().as_encoded_bytes().contains(&0)
            || path.components().any(|c|c==std::path::Component::ParentDir)
            // Archived projects can outlive their folders. Admission rechecks the live path.
            || path.metadata().is_ok_and(|m|!m.is_dir())
            || path.canonicalize().is_ok_and(|resolved|resolved!=path)
            || home.as_deref() == Some(path)
            || !roots.insert(path.to_owned())
        {
            return Err("Expected distinct absolute workspace paths. Root and home are not project folders.".into());
        }
        let mut ids = std::collections::HashSet::new();
        for field in ["bots", "departments"] {
            for entry in records(project, field)? {
                if !ids.insert(legacy_id(&entry["id"])?.to_owned()) {
                    return Err("Duplicate roster identity".into());
                }
                if let Some(group) = entry.get("departmentId") {
                    legacy_id(group)?;
                }
                if !entry["name"].as_str().is_some_and(|s| !s.trim().is_empty())
                    || ["role", "description", "model", "effort"]
                        .iter()
                        .any(|&k| entry.get(k).is_some_and(|v| !v.is_string()))
                {
                    return Err("Invalid roster entry".into());
                }
            }
        }
        for task in records(project, "tasks")? {
            let object = task.as_object_mut().unwrap();
            if !object
                .entry("title")
                .or_insert_with(|| "Untitled".into())
                .is_string()
            {
                return Err("Invalid chat title".into());
            }
            // Only sessions created by the current runtime may be resumed.
            object.remove("sessionBindings");
            if let Some(threads) = object.remove("threads")
                && object.insert("nativeThreads".into(), threads).is_some()
            {
                return Err("Ambiguous native session identifiers".into());
            }
            if let Some(threads) = object.get("nativeThreads")
                && !threads
                    .as_object()
                    .is_some_and(|m| m.values().all(Value::is_string))
            {
                return Err("Invalid legacy session references".into());
            }
            for turn in records(task, "turns")? {
                validate_report(turn)?;
                for job in records(turn, "jobs")? {
                    validate_report(job)?;
                }
            }
        }
    }
    Ok(())
}

fn mark_used(db: &Connection) -> Result<()> {
    db.execute("UPDATE profile SET used=1,changed_since_import=1", [])
        .map_err(err)?;
    Ok(())
}

const TABLES: [&str; 4] = ["projects", "tasks", "turns", "jobs"];
const PARENTS: [&str; 4] = ["", "project_id", "task_id", "turn_id"];

fn read_rows(db: &Connection, depth: usize, parent: Option<&str>) -> Result<Value> {
    let filter = if parent.is_some() {
        format!("WHERE {}=?1", PARENTS[depth])
    } else {
        String::new()
    };
    let sql = format!(
        "SELECT id,body FROM {} {filter} ORDER BY position",
        TABLES[depth]
    );
    let mut statement = db.prepare_cached(&sql).map_err(err)?;
    let mut rows = statement
        .query(rusqlite::params_from_iter(parent))
        .map_err(err)?;
    let mut values = Vec::new();
    while let Some(row) = rows.next().map_err(err)? {
        let id: String = row.get(0).map_err(err)?;
        let mut body: Value = row.get(1).map_err(err)?;
        if let Some(&child) = TABLES.get(depth + 1)
            && body.get(child).is_some()
        {
            body[child] = read_rows(db, depth + 1, Some(&id))?;
        }
        values.push(body);
    }
    Ok(Value::Array(values))
}

fn replace(db: &Connection, projects: &mut Value, legacy: bool) -> Result<()> {
    db.execute("DELETE FROM projects", []).map_err(err)?;
    insert_rows(db, projects, 0, None, legacy)
}

fn insert_rows(
    db: &Connection,
    values: &mut Value,
    depth: usize,
    parent: Option<&str>,
    legacy: bool,
) -> Result<()> {
    let table = TABLES[depth];
    let sql = if parent.is_some() {
        format!(
            "INSERT INTO {table}(id,position,body,{}) VALUES(?1,?2,?3,?4)",
            PARENTS[depth]
        )
    } else {
        "INSERT INTO projects(id,position,body) VALUES(?1,?2,?3)".into()
    };
    let mut insert = db.prepare_cached(&sql).map_err(err)?;
    for (pos, value) in values
        .as_array_mut()
        .ok_or_else(|| format!("Expected {table} array"))?
        .iter_mut()
        .enumerate()
    {
        let object = value
            .as_object_mut()
            .ok_or_else(|| format!("Invalid {table} record"))?;
        if legacy && !object.contains_key("id") {
            let id: String = db
                .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))
                .map_err(err)?;
            object.insert("id".into(), id.into());
        }
        let id = object
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| format!("Missing {table} id"))?
            .to_owned();
        if depth == 1 && value["archived"] == true && value["pinned"] == true {
            return Err("Archived task cannot be pinned".into());
        }
        let children = TABLES.get(depth + 1).and_then(|&field| {
            value
                .get_mut(field)
                .map(|v| (field, std::mem::replace(v, Value::Array(vec![]))))
        });
        if let Some(key) = parent {
            insert.execute(params![id, pos, *value, key]).map_err(err)?;
        } else {
            insert.execute(params![id, pos, *value]).map_err(err)?;
        }
        if let Some((field, mut nested)) = children {
            insert_rows(db, &mut nested, depth + 1, Some(&id), legacy)?;
            value[field] = nested;
        }
    }
    Ok(())
}

fn sanitize(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(sanitize),
        Value::Object(map) => map.retain(|key, value| {
            let normalized = key.to_ascii_lowercase().replace(['_', '-'], "");
            match normalized.as_str() {
                "token" | "accesstoken" | "refreshtoken" | "idtoken" | "apikey" | "password"
                | "secret" | "clientsecret" | "credentials" | "authorization" | "cookie"
                | "request" | "requests" | "pendingapproval" | "grants" | "fulltasks"
                | "livegrant" | "bearertoken" | "privatekey" | "sessiontoken"
                | "fullaccessgranted" | "pendingrequests" | "pendingapprovals" | "auth"
                | "secrets" | "credential" => false,
                "grant" => matches!(value.as_str(), Some("Allowed" | "Declined")),
                _ => {
                    sanitize(value);
                    true
                }
            }
        }),
        _ => (),
    }
}

fn recover(projects: &mut Value) -> Result<bool> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(err)?
        .as_millis() as u64;
    let mut changed = false;
    fn items<'a>(v: &'a mut Value, key: &str) -> &'a mut [Value] {
        v.get_mut(key)
            .and_then(Value::as_array_mut)
            .map(Vec::as_mut_slice)
            .unwrap_or_default()
    }
    for p in projects.as_array_mut().ok_or("Expected projects array")? {
        for task in items(p, "tasks") {
            for turn in items(task, "turns") {
                for exchange in items(turn, "exchanges") {
                    if matches!(exchange["status"].as_str(), Some("working" | "assigned")) {
                        exchange["status"] = "stopped".into();
                        changed = true;
                    }
                }
                let mut stop = |item: &mut Value| {
                    for activity in items(item, "activity") {
                        if activity["endedAt"].is_null()
                            && matches!(
                                activity["status"].as_str(),
                                Some("waiting" | "pending" | "inProgress")
                            )
                        {
                            activity["status"] = "stopped".into();
                            activity["endedAt"] = now.into();
                            changed = true;
                        }
                    }
                    if matches!(
                        item["status"].as_str(),
                        Some("working" | "queued" | "staged" | "running")
                    ) {
                        if item["integration"] == "isolated" {
                            item["integration"] = "recovery".into();
                        }
                        item["status"] = "stopped".into();
                        item["error"] = "Ion restarted during this task.".into();
                        changed = true;
                    }
                };
                stop(turn);
                items(turn, "jobs").iter_mut().for_each(stop);
            }
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    struct Home(PathBuf);
    impl Home {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "ion-test-{:?}-{}-{}",
                std::thread::current().id(),
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Home {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn active_turn_write_is_scoped_and_atomic() {
        let home = Home::new();
        let mut store = Store::open(&home.0).unwrap();
        let mut expected = json!([{"id":"p","tasks":[
            {"id":"t","turns":[{"id":"old","status":"working","jobs":[{"id":"prior"}]},
                {"id":"now","status":"working","jobs":[{"id":"remove"}]}]},
            {"id":"other","turns":[{"id":"untouched"}]}]}]);
        store.save(&expected).unwrap();
        let task = &mut expected[0]["tasks"][0];
        task["threads"] = json!({"chief":"s"});
        task["turns"][1]["jobs"] = json!([{"id":"new"}]);
        let mut update = task.clone();
        update["token"] = json!("redacted");
        update["turns"][1]["jobs"][0]["api_key"] = json!("redacted");
        store.save_active_turn("p", &update).unwrap();
        assert_eq!(store.load().unwrap(), expected);
        update["threads"] = json!({});
        assert!(store.save_active_turn("wrong", &update).is_err());
        update["turns"][1]["jobs"][0]["id"] = json!("prior");
        assert!(store.save_active_turn("p", &update).is_err());
        update["turns"].as_array_mut().unwrap().pop();
        update["turns"][0]["status"] = json!("working");
        assert!(store.save_active_turn("p", &update).is_err());
        assert_eq!(store.load().unwrap(), expected);
        let stale = expected[0]["tasks"][0].clone();
        expected[0]["tasks"][0]["turns"][1]["status"] = json!("done");
        store.save(&expected).unwrap();
        assert!(store.save_active_turn("p", &stale).is_err());
        assert_eq!(store.load().unwrap(), expected);
    }

    #[test]
    fn exclusive_atomic_profile() {
        let home = Home::new();
        let mut store = Store::open(&home.0).unwrap();
        assert!(Store::open(&home.0).is_err());
        assert_eq!(store.load().unwrap(), json!([]));
        let projects = json!([{"id":"b","tasks":[{"id":"t","threads":{"chief":"acp"},"turns":[{"id":"a","jobs":[]}]}]},{"id":"a"}]);
        store.save(&projects).unwrap();
        assert!(store.save(&json!([{"id":"x"},{"id":"x"}])).is_err());
        assert!(store.save(&json!([{"id":"x","tasks":"bad"}])).is_err());
        assert_eq!(store.load().unwrap(), projects);
        drop(store);
        assert_eq!(Store::open(&home.0).unwrap().load().unwrap(), projects);
        fs::remove_file(home.0.join("v2/ion.sqlite3")).unwrap();
        assert!(Store::open(&home.0).is_err());
    }

    #[test]
    fn import_is_sanitized_and_one_time() {
        let home = Home::new();
        let source = home.0.join("projects.json");
        let mut store = Store::open(&home.0).unwrap();
        fs::write(&source, "broken").unwrap();
        assert!(store.import_legacy(&source).is_err());
        let original = json!([{"id":"p","cwd":home.0.canonicalize().unwrap(),"api_key":"sentinel","request":{"question":"sentinel"},"tasks":[{"threads":{"chief":"native"},"turns":[{"status":"working","jobs":[{"status":"staged","integration":"isolated","extra":{"future":true},"grant":true}]}]}]}]);
        fs::write(&source, json!([{"id":"p","cwd":home.0.canonicalize().unwrap(),"bots":[{"id":"x","name":"One"},{"id":"x","name":"Two"}]}]).to_string()).unwrap();
        assert!(store.import_legacy(&source).is_err());
        fs::write(&source, original.to_string()).unwrap();
        let data = store.import_legacy(&source).unwrap();
        assert_eq!(fs::read_to_string(&source).unwrap(), original.to_string());
        assert!(!data.to_string().contains("sentinel"));
        let task = &data[0]["tasks"][0];
        assert_eq!(task["nativeThreads"]["chief"], "native");
        assert!(task.get("threads").is_none());
        let job = &task["turns"][0]["jobs"][0];
        assert_eq!(job["status"], "stopped");
        assert_eq!(job["integration"], "recovery");
        assert_eq!(job["extra"]["future"], true);
        assert!(job.get("grant").is_none());
        assert!(store.import_legacy(&source).is_err());
        let backup = fs::read_dir(&store.dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|s| s == "json"))
            .unwrap();
        assert!(!fs::read_to_string(&backup).unwrap().contains("sentinel"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(backup.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
        drop(store);
        assert_eq!(Store::open(&home.0).unwrap().load().unwrap(), data);
    }

    #[test]
    fn legacy_renderer_boundary_and_session_isolation() {
        let home = Home::new();
        let source = home.0.join("projects.json");
        let mut store = Store::open(&home.0).unwrap();
        let original = json!([{"id":"project","cwd":home.0.join("archived-workspace"),
            "bots":[{"id":"qa","name":"QA","role":"Test"}],
            "tasks":[{"id":"task","sessionBindings":{"chief":"acp-sentinel"},"threads":{"chief":"native-id"},
            "turns":[{"id":"turn","grant":"Allowed","text":"<quoted> & text","jobs":[{"id":"job","botId":"temp:writer","prompt":"Review"}]}]}]}]);
        for (pointer, value) in [
            ("/0/cwd", json!("relative/path")),
            ("/0/cwd", json!("/")),
            ("/0/cwd", json!("/missing/..")),
            ("/0/id", json!("bad\" id")),
            ("/0/bots/0/id", json!("<unsafe>")),
            ("/0/tasks/0/id", json!("chat\" extra")),
            ("/0/tasks/0/turns/0/jobs", json!({})),
            ("/0/tasks/0/turns/0/jobs/0", json!({"activity":[null]})),
            (
                "/0/tasks/0/turns/0/jobs/0",
                json!({"regression":{"passed":"<invalid>"}}),
            ),
        ] {
            let mut bad = original.clone();
            *bad.pointer_mut(pointer).unwrap() = value;
            fs::write(&source, bad.to_string()).unwrap();
            assert!(store.import_legacy(&source).is_err(), "{pointer}");
            assert_eq!(store.load().unwrap(), json!([]));
        }
        fs::write(&source, original.to_string()).unwrap();
        let imported = store.import_legacy(&source).unwrap();
        let task = &imported[0]["tasks"][0];
        assert_eq!(task["turns"][0]["text"], "<quoted> & text");
        assert_eq!(task["turns"][0]["grant"], "Allowed");
        assert_eq!(task["nativeThreads"]["chief"], "native-id");
        assert!(task.get("threads").is_none() && task.get("sessionBindings").is_none());
        assert_eq!(store.load().unwrap(), imported);
        for entry in fs::read_dir(&store.dir).unwrap().flatten() {
            if entry.path().extension().is_some_and(|ext| ext == "json") {
                assert!(
                    !fs::read_to_string(entry.path())
                        .unwrap()
                        .contains("acp-sentinel")
                );
            }
        }
    }

    #[test]
    fn crash_never_reclaims_unknown_effect() {
        let home = Home::new();
        let mut store = Store::open(&home.0).unwrap();
        assert!(store.claim("op", " ").is_err());
        assert!(store.claim(" ", "abc").is_err());
        assert!(store.claim("op", "abc").unwrap());
        store.save(&json!([{"id":"p","tasks":[{"id":"t","turns":[{"id":"a","status":"working","activity":[{"status":"waiting"}],"exchanges":[{"status":"assigned"}]}]}]}])).unwrap();
        drop(store);
        let mut store = Store::open(&home.0).unwrap();
        let turn = &store.load().unwrap()[0]["tasks"][0]["turns"][0];
        assert_eq!(turn["status"], "stopped");
        assert_eq!(turn["activity"][0]["status"], "stopped");
        assert_eq!(turn["exchanges"][0]["status"], "stopped");
        assert!(!store.claim("op", "abc").unwrap());
        assert!(store.claim("op", "different").is_err());
        assert_eq!(store.result("op").unwrap(), None);
        assert!(store.finish("other", &json!(1)).is_err());
        store.finish("op", &Value::Null).unwrap();
        assert!(store.finish("op", &json!(2)).is_err());
        drop(store);
        assert_eq!(
            Store::open(&home.0).unwrap().result("op").unwrap(),
            Some(Value::Null)
        );
    }
}
