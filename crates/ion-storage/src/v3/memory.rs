//! Optional v4 desktop extension. Recovery and reverse export still require exact v3.
use super::{Result, err, hash, source};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::{Value, json};

const SQL: &str = include_str!("../../migrations/004.sql");
const LIMIT: i64 = 200;
const TTL: i64 = 30 * 86_400_000;
const INVALID: &str = "Invalid department memory request";

fn enabled(db: &Connection) -> Result<bool> {
    match db
        .query_row("PRAGMA main.user_version", [], |r| r.get::<_, i64>(0))
        .map_err(err)?
    {
        3 => Ok(false),
        4 => Ok(true),
        _ => Err("Unsupported desktop schema".into()),
    }
}

pub(super) fn check_schema(db: &Connection) -> Result<bool> {
    let v4 = enabled(db)?;
    let expected = Connection::open_in_memory().map_err(err)?;
    expected
        .execute_batch(include_str!("../../migrations/003.sql"))
        .map_err(err)?;
    if v4 {
        expected.execute_batch(SQL).map_err(err)?;
    }
    if source::schema(db)? != source::schema(&expected)? {
        return Err("Unexpected desktop schema".into());
    }
    if v4 {
        db.query_row("SELECT 1 FROM profile WHERE singleton=1 AND activated_at IS NOT NULL AND revision>0 AND first_write_revision=1",[], |_|Ok(())).map_err(err)?;
    }
    Ok(v4)
}

pub fn settings(db: &Connection, project: &str) -> Result<(String, String)> {
    if enabled(db)?
        && let Some(row) = db
            .query_row(
                "SELECT mode,scope_key FROM memory_settings WHERE project_id=?",
                [project],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(err)?
    {
        return Ok(row);
    }
    Ok(("off".into(), String::new()))
}

const ORDERED: &str =
    "SELECT entry_id,department_id,content,pinned,source_job,fact_key,digest,updated_at
    FROM department_memory WHERE project_id=?1 AND department_id=?2
    AND (source_job IS NULL OR pinned OR updated_at>?3)
    ORDER BY pinned DESC, updated_at DESC, entry_id LIMIT ?4";

fn entries(
    db: &Connection,
    project: &str,
    department: &str,
    now: i64,
    valid: Option<&dyn Fn(&Value) -> bool>,
) -> Result<Vec<Value>> {
    let mut stmt = db.prepare_cached(ORDERED).map_err(err)?;
    let mut result = Vec::new();
    let mut remaining = 2048;
    let mut rows = stmt
        .query(params![project, department, now.saturating_sub(TTL), LIMIT])
        .map_err(err)?;
    while let Some(row) = rows.next().map_err(err)? {
        let text = |i| row.get::<_, String>(i).map_err(err);
        let mut entry = json!({"id":text(0)?,"department":text(1)?,"text":text(2)?,
            "pinned":row.get::<_,bool>(3).map_err(err)?,"key":text(5)?,"updatedAt":row.get::<_,i64>(7).map_err(err)?});
        if let Some(job) = row.get::<_, Option<String>>(4).map_err(err)? {
            entry["sourceJob"] = job.into();
            entry["digest"] = text(6)?.into();
        }
        if let Some(accept) = valid {
            if !accept(&entry) {
                continue;
            }
            let bytes = entry.to_string().len() + 1 + usize::from(result.is_empty());
            if bytes > remaining {
                continue;
            }
            remaining -= bytes;
        }
        result.push(entry);
        if valid.is_some() && result.len() == 3 {
            break;
        }
    }
    Ok(result)
}

/// Local management view. The host keeps scopeKey out of renderer payloads.
pub fn overview(db: &Connection, project: &str, department: &str, now: i64) -> Result<Value> {
    let (mode, scope) = settings(db, project)?;
    let list = if scope.is_empty() || department.is_empty() {
        vec![]
    } else {
        entries(db, project, department, now, None)?
    };
    Ok(json!({"mode":mode,"scopeKey":scope,"entries":list,"limit":LIMIT}))
}

pub fn relevant(
    db: &Connection,
    project: &str,
    department: &str,
    now: i64,
    scope: &str,
    valid: impl Fn(&Value) -> bool,
) -> Result<Value> {
    let (mode, stored) = settings(db, project)?;
    if mode == "off" || stored != scope || !digest(scope) {
        return Ok(json!([]));
    }
    Ok(Value::Array(entries(
        db,
        project,
        department,
        now,
        Some(&valid),
    )?))
}

fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn content(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 512 && !s.chars().any(char::is_control))
}

fn prune(tx: &Transaction<'_>, project: &str, now: i64) -> Result<()> {
    tx.execute("DELETE FROM department_memory WHERE project_id=? AND source_job IS NOT NULL AND pinned=0 AND updated_at<=?",
        params![project,now.saturating_sub(TTL)]).map_err(err)?;
    Ok(())
}

pub(super) fn edit(
    tx: &Transaction<'_>,
    project: &str,
    body: &Value,
    now: i64,
    scope: &str,
) -> Result<()> {
    let fields = body.as_object().ok_or(INVALID)?;
    let only = |allowed: &[&str]| {
        fields
            .keys()
            .all(|k| k == "project" || allowed.contains(&k.as_str()))
    };
    if now < 0 || fields.get("project").is_some_and(|p| p != project) {
        return Err(INVALID.into());
    }
    if !enabled(tx)? {
        if !matches!(body["mode"].as_str(), Some("auto" | "saved")) {
            return Err("Enable department memory first".into());
        }
        check_schema(tx)?;
        // Historical imports without an attached revision witness cannot be upgraded.
        tx.query_row(
            "SELECT 1 FROM profile WHERE singleton=1 AND (source_kind='fresh' OR
            EXISTS(SELECT 1 FROM pragma_database_list WHERE name='guard'))",
            [],
            |_| Ok(()),
        )
        .map_err(err)?;
        tx.execute_batch(SQL).map_err(err)?;
    }
    prune(tx, project, now)?;
    let (mode, stored) = settings(tx, project)?;
    if let Some(value) = fields.get("mode") {
        if !only(&["mode"]) {
            return Err(INVALID.into());
        }
        let key = match value.as_str() {
            Some("auto" | "saved") if digest(scope) => scope,
            Some("off") if !stored.is_empty() => &stored,
            _ => return Err(INVALID.into()),
        };
        tx.execute(
            "INSERT INTO memory_settings VALUES(?,?,?) ON CONFLICT(project_id) DO UPDATE SET
            mode=excluded.mode,scope_key=excluded.scope_key",
            params![project, value.as_str(), key],
        )
        .map_err(err)?;
        return Ok(());
    }
    let dept = body["department"].as_str().ok_or(INVALID)?;
    let id = fields
        .get("id")
        .map(|v| v.as_str().ok_or(INVALID))
        .transpose()?;
    let clear = body["clear"] == true && only(&["department", "clear"]);
    let changed = if clear || (id.is_some() && body["delete"] == true && only(&["department", "id", "delete"])) {
        tx.execute(
            "INSERT INTO forgotten_facts SELECT project_id,department_id,fact_key,digest
             FROM department_memory WHERE project_id=? AND department_id=? AND (? OR entry_id=?)
             AND source_job IS NOT NULL ON CONFLICT(project_id,department_id,fact_key)
             DO UPDATE SET digest=excluded.digest",
            params![project, dept, clear, id],
        ).map_err(err)?;
        tx.execute(
            "DELETE FROM department_memory WHERE project_id=? AND department_id=? AND (? OR entry_id=?)",
            params![project, dept, clear, id],
        )
    } else {
        if mode == "off" || stored != scope || !digest(scope)
            || !only(&["department", "id", "text", "pinned"])
        {
            return Err(INVALID.into());
        }
        let pinned = fields.get("pinned").map(|v| v.as_bool().ok_or(INVALID)).transpose()?;
        let text = fields.get("text").map(|v| content(v).ok_or(INVALID)).transpose()?;
        let key = text.map(|s| hash(&json!(s)));
        if let Some(id) = id {
            if pinned.is_none() && text.is_none() {
                return Err(INVALID.into());
            }
            // Editing an automatic fact reserves its key as a manual override.
            tx.execute(
                "UPDATE department_memory SET pinned=coalesce(?1,pinned),content=coalesce(?2,content),
                source_job=CASE WHEN ?2 IS NULL OR ?2=content THEN source_job END,
                digest=CASE WHEN ?2 IS NULL OR ?2=content THEN digest END,updated_at=?3,
                fact_key=CASE WHEN fact_key LIKE 'sha256:%' THEN coalesce(?7,fact_key) ELSE fact_key END
                WHERE project_id=?4 AND department_id=?5 AND entry_id=?6",
                params![pinned,text,now,project,dept,id,key],
            )
        } else {
            tx.execute(
                "INSERT INTO department_memory(project_id,department_id,fact_key,content,pinned,updated_at)
                SELECT ?1,?2,?3,?4,?5,?6 WHERE (SELECT count(*) FROM department_memory WHERE project_id=?1 AND department_id=?2)<?7",
                params![project,dept,key,text.ok_or(INVALID)?,pinned.unwrap_or(true),now,LIMIT],
            )
        }
    }.map_err(err)?;
    if changed == 0 {
        return Err("Missing memory entry or department limit reached".into());
    }
    Ok(())
}

// Only the host constructs facts. Never copy a report, prompt or assignment from history.
pub(super) fn learn(tx: &Transaction<'_>, turn: &Value, now: i64) -> Result<()> {
    let (Some(id), Some(facts), Some(scope)) = (
        turn["id"].as_str(),
        turn["memoryFacts"].as_array(),
        turn["memoryScope"].as_str(),
    ) else {
        return Ok(());
    };
    if facts.is_empty() || !digest(scope) || !enabled(tx)? {
        return Ok(());
    }
    let Some(project)=tx.query_row("SELECT project_id FROM turns JOIN tasks USING(task_id)
        JOIN memory_settings USING(project_id) WHERE turn_id=? AND phase='terminal' AND outcome='done'
        AND origin='native' AND mode='auto' AND scope_key=?",params![id,scope],|r|r.get::<_,String>(0)).optional().map_err(err)? else {return Ok(())};
    prune(tx, &project, now)?;
    for fact in facts.iter().take(48) {
        let (Some(job), Some(key), Some(text), Some(d)) = (
            fact["job"].as_str(),
            fact["key"].as_str(),
            content(&fact["text"]),
            fact["digest"].as_str(),
        ) else {
            continue;
        };
        if !digest(d)
            || key.len() > 96
            || !(matches!(
                key,
                "project.packages" | "project.tests" | "project.build" | "project.checks"
            ) || key.strip_prefix("pref.").is_some_and(|s| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
            }))
        {
            continue;
        }
        tx.execute("INSERT INTO department_memory(project_id,department_id,fact_key,content,pinned,source_job,digest,updated_at)
            SELECT ?1,m.department_id,?2,?3,0,j.job_id,?4,?5 FROM jobs j
            JOIN members m ON m.project_id=?1 AND m.member_id=j.actor_key
            JOIN operations o ON o.operation_id=j.dispatch_id AND o.turn_id=j.turn_id
            WHERE j.turn_id=?6 AND j.job_id=?7 AND j.kind='worker' AND j.origin='native' AND j.temporary=0
            AND j.status='done' AND j.integration IN ('none','installed')
            AND o.state='succeeded' AND o.tool_name='ion_dispatch' AND o.principal_key='chief'
            AND j.actor_snapshot->>'$.department.id'=m.department_id
            AND coalesce(j.actor_snapshot->>'$.department.temporary',0)=0
            AND NOT EXISTS (SELECT 1 FROM forgotten_facts WHERE project_id=?1 AND department_id=m.department_id
                            AND fact_key=?2 AND digest=?4)
            AND (SELECT count(*) FROM department_memory WHERE project_id=?1 AND department_id=m.department_id AND fact_key<>?2)<?8
            ON CONFLICT(project_id,department_id,fact_key) DO UPDATE SET
            content=excluded.content,source_job=excluded.source_job,digest=excluded.digest,updated_at=excluded.updated_at
            WHERE pinned=0 AND source_job IS NOT NULL AND updated_at<=excluded.updated_at",
            params![project,key,text,d,now,id,job,LIMIT]).map_err(err)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v3::{Source, activation, desktop_profile::Profile};
    use std::{fs, path::PathBuf, time::SystemTime};

    struct Lab(PathBuf);
    impl Lab {
        fn new() -> Result<Self> {
            let path = std::env::temp_dir()
                .canonicalize()
                .map_err(err)?
                .join(format!(
                    "ion-memory-{:?}-{}-{}",
                    std::thread::current().id(),
                    std::process::id(),
                    SystemTime::now()
                        .duration_since(SystemTime::UNIX_EPOCH)
                        .unwrap()
                        .as_nanos()
                ));
            fs::create_dir(&path).map_err(err)?;
            Ok(Self(path))
        }
    }
    impl Drop for Lab {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn memory_upgrade_sealed_reopen_and_witness() -> Result<()> {
        let lab = Lab::new()?;
        let root = lab.0.join("profile");
        fs::create_dir(&root).map_err(err)?;
        let source = lab.0.join("closed.sqlite3");
        Connection::open(&source)
            .map_err(err)?
            .execute_batch(include_str!("../../tests/fixtures/v3/v2.sql"))
            .map_err(err)?;
        let open = || activation::open(&root, Source::Sqlite(&source));
        let mut p = open()?;
        let scope = "a".repeat(64);
        let mode = json!({"mode":"saved"});
        assert!(p.edit_memory("p1", &mode, 1, "").is_err());
        assert!(!check_schema(&p.db)?);
        let witness = root.join("revision.witness");
        let before = fs::read(&witness).map_err(err)?;
        p.edit_memory("p1", &mode, 2, &scope)?;
        p.edit_memory(
            "p1",
            &json!({"department":"d1","text":"Local note"}),
            3,
            &scope,
        )?;
        drop(p);
        for _ in 0..2 {
            let p = open()?;
            assert!(check_schema(&p.db)?);
            assert!(crate::v3::rollback::activation(&p.db).is_err());
            assert_eq!(
                relevant(&p.db, "p1", "d1", 4, &scope, |_| true)?[0]["text"],
                "Local note"
            );
            assert!(
                p.db.query_row(
                    "SELECT revision=2 AND first_write_revision=1 FROM profile",
                    [],
                    |r| r.get::<_, bool>(0)
                )
                .map_err(err)?
            );
        }
        fs::write(&witness, before).map_err(err)?;
        assert!(open().is_err());
        Ok(())
    }

    #[test]
    fn memory_terminal_scope_expiry_and_deletion() -> Result<()> {
        let lab = Lab::new()?;
        let mut p = Profile::open(&lab.0)?;
        p.db.execute_batch(include_str!("../../tests/fixtures/v3/graph.sql"))
            .map_err(err)?;
        let scope = "b".repeat(64);
        let other = "c".repeat(64);
        p.edit_memory("p", &json!({"mode":"auto"}), 1, &scope)?;
        let mut p = {
            drop(p);
            Profile::open(&lab.0)?
        };
        p.db.execute_batch(
            r#"DELETE FROM evidence;
            UPDATE operations SET state='succeeded',result='{}';
            UPDATE jobs SET status='done',ended_at=2,report='PRIVATE',
                actor_snapshot='{"department":{"id":"dept","temporary":false}}';"#,
        )
        .map_err(err)?;
        let fact =
            json!({"job":"one","key":"project.build","text":"Use Cargo","digest":"d".repeat(64)});
        let mut turn = json!({"id":"u","status":"done","text":"Answer","memoryScope":scope,
            "memoryFacts":[fact,fact,{"job":"two","key":"project.tests","text":"Wrong member","digest":"e".repeat(64)}]});
        p.terminal(&turn, 3)?;
        let read = |p: &Profile, now| relevant(&p.db, "p", "dept", now, &scope, |_| true);
        let entries = read(&p, 3)?;
        assert_eq!(entries.as_array().unwrap().len(), 1);
        assert_eq!(entries[0]["sourceJob"], "one");
        assert!(!entries.to_string().contains("PRIVATE"));
        assert_eq!(read(&p, 3 + TTL)?, json!([]));
        assert_eq!(
            relevant(&p.db, "q", "dept", 4, &scope, |_| true)?,
            json!([])
        );
        assert_eq!(
            relevant(&p.db, "p", "dept", 4, &other, |_| true)?,
            json!([])
        );
        let pin = json!({"department":"dept","id":entries[0]["id"],"pinned":true});
        assert!(p.edit_memory("p", &pin, 4, &other).is_err());
        p.edit_memory("p", &pin, 4, &scope)?;
        turn["memoryFacts"][0]["text"] = json!("Replacement");
        turn["memoryFacts"].as_array_mut().unwrap().truncate(1);
        let tx = p.db.transaction().map_err(err)?;
        learn(&tx, &turn, 5)?;
        tx.commit().map_err(err)?;
        assert_eq!(read(&p, 5 + TTL)?[0]["text"], "Use Cargo");
        turn["memoryFacts"][0]["key"] = json!("project.tests");
        turn["memoryScope"] = json!(other);
        let tx = p.db.transaction().map_err(err)?;
        learn(&tx, &turn, 6)?;
        tx.commit().map_err(err)?;
        assert_eq!(read(&p, 6)?.as_array().unwrap().len(), 1);
        p.edit_memory("p", &json!({"mode":"auto"}), 7, &other)?;
        assert_eq!(read(&p, 7)?, json!([]));
        let tx = p.db.transaction().map_err(err)?;
        learn(&tx, &turn, 8)?;
        tx.commit().map_err(err)?;
        let list = relevant(&p.db, "p", "dept", 8, &other, |_| true)?;
        assert_eq!(list.as_array().unwrap().len(), 2);
        p.edit_memory(
            "p",
            &json!({"department":"dept","id":list[1]["id"],"text":"Manual","pinned":false}),
            9,
            &other,
        )?;
        let tx = p.db.transaction().map_err(err)?;
        learn(&tx, &turn, 10)?;
        tx.commit().map_err(err)?;
        assert_eq!(
            relevant(&p.db, "p", "dept", 10, &other, |_| true)?[1]["text"],
            "Manual"
        );
        p.db.execute_batch("DELETE FROM tasks WHERE task_id='t'")
            .map_err(err)?;
        let remaining = relevant(&p.db, "p", "dept", 11, &other, |_| true)?;
        assert_eq!(remaining.as_array().unwrap().len(), 1);
        assert_eq!(remaining[0]["text"], "Manual");
        assert_eq!(remaining[0]["key"], "project.tests");
        assert!(remaining[0].get("sourceJob").is_none());
        Ok(())
    }

    #[test]
    fn memory_forget_blocks_same_input_across_reopen() -> Result<()> {
        let lab = Lab::new()?;
        let mut p = Profile::open(&lab.0)?;
        p.db.execute_batch(include_str!("../../tests/fixtures/v3/graph.sql"))
            .map_err(err)?;
        let scope = "a".repeat(64);
        p.edit_memory("p", &json!({"mode":"auto"}), 1, &scope)?;
        p.db.execute_batch(r#"DELETE FROM evidence;
            UPDATE operations SET state='succeeded',result='{}';
            UPDATE jobs SET status='done',ended_at=2,report='PRIVATE',
                actor_snapshot='{"kind":"research","department":{"id":"dept","name":"Metrics","version":1}}';"#).map_err(err)?;
        let mut turn = json!({"id":"u","status":"done","text":"Reply","memoryScope":scope,
            "memoryFacts":[{"job":"one","key":"pref.display","text":"Keep activity collapsed","digest":"f".repeat(64)}]});
        p.terminal(&turn, 3)?;
        let entry = overview(&p.db, "p", "dept", 3)?["entries"][0].clone();
        assert_eq!(entry["sourceJob"], "one");
        p.edit_memory(
            "p",
            &json!({"department":"dept","id":entry["id"],"delete":true}),
            4,
            "",
        )?;
        drop(p);
        let mut p = Profile::open(&lab.0)?;
        let replay = |p: &mut Profile, turn: &Value, now| -> Result<Value> {
            let tx = p.db.transaction().map_err(err)?;
            learn(&tx, turn, now)?;
            tx.commit().map_err(err)?;
            relevant(&p.db, "p", "dept", now, &scope, |_| true)
        };
        assert_eq!(replay(&mut p, &turn, 5)?, json!([]));
        turn["memoryFacts"][0]["digest"] = json!("d".repeat(64));
        assert_eq!(replay(&mut p, &turn, 6)?[0]["key"], "pref.display");
        p.edit_memory("p", &json!({"department":"dept","clear":true}), 7, "")?;
        assert_eq!(replay(&mut p, &turn, 8)?, json!([]));
        assert_eq!(overview(&p.db, "p", "dept", 8)?["entries"], json!([]));
        Ok(())
    }

    #[test]
    fn memory_validates_before_budget_and_seeks_one_department() -> Result<()> {
        let lab = Lab::new()?;
        let mut p = Profile::open(&lab.0)?;
        p.db.execute_batch(include_str!("../../tests/fixtures/v3/graph.sql"))
            .map_err(err)?;
        let scope = "e".repeat(64);
        p.edit_memory("p", &json!({"mode":"auto"}), 1, &scope)?;
        p.db.execute_batch(
            "INSERT INTO departments(project_id,department_id,position,name,name_key,purpose)
            VALUES('p','other',1,'Other','other','Other')",
        )
        .map_err(err)?;
        for i in 1..=8 {
            p.edit_memory(
                "p",
                &json!({"department":"dept","text":format!("Note {i}")}),
                i,
                &scope,
            )?;
        }
        p.edit_memory(
            "p",
            &json!({"department":"other","text":"Unrelated"}),
            9,
            &scope,
        )?;
        assert_eq!(overview(&p.db, "p", "", 10)?["entries"], json!([]));
        let other = overview(&p.db, "p", "other", 10)?;
        assert_eq!(other["entries"].as_array().unwrap().len(), 1);
        assert_eq!(other["entries"][0]["text"], "Unrelated");
        let checked = std::cell::Cell::new(0);
        let result = relevant(&p.db, "p", "dept", 10, &scope, |e| {
            checked.set(checked.get() + 1);
            e["updatedAt"].as_i64().unwrap() <= 5
        })?;
        assert_eq!(checked.get(), 6);
        assert_eq!(
            result
                .as_array()
                .unwrap()
                .iter()
                .map(|e| &e["text"])
                .collect::<Vec<_>>(),
            ["Note 5", "Note 4", "Note 3"]
        );
        let mut plan =
            p.db.prepare(&format!("EXPLAIN QUERY PLAN {ORDERED}"))
                .map_err(err)?;
        let details = plan
            .query_map(params!["p", "dept", 0, LIMIT], |r| r.get::<_, String>(3))
            .map_err(err)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(err)?
            .join(" ");
        assert!(
            details.contains("SEARCH department_memory USING INDEX memory_order")
                && !details.contains("TEMP B-TREE"),
            "{details}"
        );
        Ok(())
    }

    #[test]
    fn memory_manual_bounds_and_offline_management() -> Result<()> {
        let lab = Lab::new()?;
        let mut p = Profile::open(&lab.0)?;
        p.db.execute_batch(include_str!("../../tests/fixtures/v3/graph.sql"))
            .map_err(err)?;
        let scope = "d".repeat(64);
        p.edit_memory("p", &json!({"mode":"saved"}), 1, &scope)?;
        for i in 0..200 {
            p.edit_memory(
                "p",
                &json!({"department":"dept","text":format!("{}-{i}","x".repeat(508))}),
                2 + i,
                &scope,
            )?;
        }
        assert!(
            p.edit_memory(
                "p",
                &json!({"department":"dept","text":"Extra"}),
                224,
                &scope
            )
            .is_err()
        );
        let all = overview(&p.db, "p", "dept", 225)?;
        assert_eq!(all["limit"], 200);
        assert_eq!(all["entries"].as_array().unwrap().len(), 200);
        let list = relevant(&p.db, "p", "dept", 225, &scope, |_| true)?;
        assert_eq!(list.as_array().unwrap().len(), 2);
        assert!(list.to_string().len() <= 2048);
        p.edit_memory("p", &json!({"mode":"off"}), 226, "")?;
        assert_eq!(
            relevant(&p.db, "p", "dept", 226, &scope, |_| true)?,
            json!([])
        );
        p.edit_memory(
            "p",
            &json!({"department":"dept","id":list[0]["id"],"delete":true}),
            227,
            "",
        )?;
        p.edit_memory("p", &json!({"department":"dept","clear":true}), 228, "")?;
        assert_eq!(overview(&p.db, "p", "dept", 228)?["entries"], json!([]));
        p.db.execute_batch("DROP INDEX memory_source")
            .map_err(err)?;
        drop(p);
        assert!(Profile::open(&lab.0).is_err());
        Ok(())
    }
}
