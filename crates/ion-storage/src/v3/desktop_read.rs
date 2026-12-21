//! Cold desktop projection. Bindings and executable requests require separate live checks.
use super::pages;
use crate::err;
use rusqlite::{Connection, Params};
use serde_json::{Value, json};

fn rows(db: &Connection, sql: &str, params: impl Params) -> Result<Vec<Value>, String> {
    db.prepare_cached(sql)
        .map_err(err)?
        .query_map(params, |r| r.get(0))
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)
}

fn fields(dst: &mut Value, src: &Value, keys: &[&str]) {
    for &key in keys {
        if src[key].is_string() || src[key].is_boolean() || src[key].is_number() {
            dst[key] = src[key].clone();
        }
    }
}

fn routing(record: &mut Value) {
    let source = record.as_object_mut().unwrap().remove("routing").unwrap();
    fields(
        record,
        &source,
        &[
            "model",
            "effort",
            "modelReason",
            "effortReason",
            "modelPinned",
            "effortPinned",
            "modelSource",
            "effortSource",
        ],
    );
}

fn jobs(db: &Connection, turn: &str) -> Result<Vec<Value>, String> {
    let mut list = rows(db, "SELECT json_object(
        'id',j.job_id,'operationId',o.logical_id,'botId',j.actor_key,'snapshot',json(j.actor_snapshot),
        'routing',json(j.routing),'prompt',j.assignment,'temporary',j.temporary,'review',j.kind='reviewer',
        'peer',j.kind='peer','readOnly',j.access='read_only','status',
        CASE WHEN j.status IN ('queued','running','waiting') THEN 'stopped' ELSE j.status END,
        'text','','report',j.report,'error',j.error_code,'reviewSummary',j.review_summary,
        'reviewState',nullif(j.review_state,'none'),'integration',nullif(j.integration,'none'),
        'queuedAt',j.queued_at,'startedAt',j.started_at,'endedAt',j.ended_at,
        'dependsOn',json((SELECT json_group_array(p.actor_key ORDER BY p.seq)
            FROM job_dependencies d JOIN jobs p ON d.prerequisite_id=p.job_id
            WHERE d.turn_id=j.turn_id AND d.job_id=j.job_id)))
        FROM jobs j LEFT JOIN operations o ON j.dispatch_id=o.operation_id
        WHERE j.turn_id=? ORDER BY j.seq", [turn])?;
    for j in &mut list {
        routing(j);
        let actor = j.as_object_mut().unwrap().remove("snapshot").unwrap();
        fields(
            j,
            &actor,
            &["name", "kind", "role", "roleReason", "departmentId"],
        );
        if actor["department"].is_object() {
            fields(
                &mut j["department"],
                &actor["department"],
                &["id", "name", "description", "temporary"],
            );
        }
        for k in ["temporary", "review", "peer", "readOnly"] {
            j[k] = json!(j[k] == 1);
        }
        j["reviewOnly"] = j["readOnly"].clone();
        j["superseded"] = json!(j["reviewState"] == "superseded");
    }
    Ok(list)
}

/// A continuation carries only appendable display fields. Scope is checked in
/// the same snapshot as the keyset read, even when the requested page is empty.
pub fn activity(
    db: &Connection,
    project: &str,
    task: &str,
    turn: &str,
    after: i64,
) -> Result<Value, String> {
    if after < 0 {
        return Err("Invalid activity cursor".into());
    }
    let _snapshot = snapshot(db)?;
    db.query_row(
        "SELECT 1 FROM turns JOIN tasks USING(task_id)
        WHERE project_id=? AND task_id=? AND turn_id=?",
        [project, task, turn],
        |_| Ok(()),
    )
    .map_err(err)?;
    let mut chunk = json!({"id":turn,"jobs":[],"messages":[],"activity":[]});
    events(db, &mut chunk, Some(after), true)?;
    Ok(chunk)
}

// Decisions and resolutions decorate their original row across page boundaries.
// Private rows and final answers never consume the 100 visible history slots.
fn events(
    db: &Connection,
    turn: &mut Value,
    after: Option<i64>,
    continuation: bool,
) -> Result<(), String> {
    let id = turn["id"].as_str().unwrap().to_owned();
    let mut list = rows(
        db,
        "SELECT json_object('seq',e.event_seq,'id',e.event_id,'job',e.job_id,
        'kind',e.kind,'at',e.recorded_at,'data',json(e.payload),
        'resolved',CASE WHEN e.kind='help' THEN EXISTS(
            SELECT 1 FROM turn_events r WHERE r.turn_id=e.turn_id AND r.relates_to_id=e.event_id
            AND r.kind='resolution' AND coalesce(r.payload->>'$.private',0)=0) END,
        'decision',CASE WHEN e.kind='activity' THEN (
            SELECT d.payload->>'$.decision' FROM turn_events d
            WHERE d.turn_id=e.turn_id AND d.event_seq=e.event_seq+1 AND d.kind='decision'
            AND d.job_id IS e.job_id AND d.recorded_at IS e.recorded_at
            AND d.payload->>'$.scope' IS e.payload->>'$.summary'
            AND coalesce(d.payload->>'$.private',0)=0) END)
        FROM turn_events e WHERE e.turn_id=? AND e.event_seq>?
        AND e.kind IN ('activity','help','finding','legacy','message','progress')
        AND coalesce(e.payload->>'$.private',0)=0
        AND (e.kind NOT IN ('message','progress') OR (json_type(e.payload,'$.text')='text' AND coalesce(e.payload->>'$.channel','')<>'final'))
        ORDER BY e.event_seq LIMIT ?",
        rusqlite::params![
            id,
            after.unwrap_or(0),
            if after.is_some() { 101 } else { -1 }
        ],
    )?;
    if after.is_some() {
        turn["activityAfter"] = if list.len() > 100 {
            list.pop();
            list[99]["seq"].clone()
        } else {
            Value::Null
        };
    }
    let mut exchanges = Vec::new();
    for e in list {
        let p = &e["data"];
        if p["private"] == true {
            continue;
        }
        let kind = e["kind"].as_str().unwrap();
        match kind {
            "help" | "finding" | "legacy" => {
                let mut x = json!({"id":e["id"],"job":e["job"],"at":e["at"],"kind":kind});
                fields(&mut x, p, &["id", "from", "to", "question", "status"]);
                if kind == "legacy" && p["kind"] == "peer" {
                    x["kind"] = json!("peer");
                }
                if kind == "finding" && p["finding"].is_string() {
                    x["answer"] = p["finding"].clone();
                }
                if x["question"].is_null() && p["summary"].is_string() {
                    x["question"] = p["summary"].clone()
                }
                if x["status"] == "pending" {
                    x["status"] = json!("stopped")
                }
                if x["question"].is_string() {
                    if e["resolved"] == 1 {
                        x["status"] = json!("resolved");
                    }
                    exchanges.push(x)
                }
            }
            "message" | "progress" | "activity" => {
                let target = if e["job"].is_null() {
                    &mut *turn
                } else {
                    if continuation
                        && !turn["jobs"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|j| j["id"] == e["job"])
                    {
                        append(
                            turn,
                            "jobs",
                            json!({"id":e["job"],"activity":[],"messages":[]}),
                        );
                    }
                    turn["jobs"]
                        .as_array_mut()
                        .unwrap()
                        .iter_mut()
                        .find(|j| j["id"] == e["job"])
                        .ok_or("Missing event job")?
                };
                if kind == "activity" {
                    let mut a = json!({"id":e["id"],"startedAt":e["at"],"title":p["summary"]});
                    if p["activityId"].is_string() {
                        a["id"] = p["activityId"].clone();
                    }
                    fields(&mut a, p, &["kind", "status", "decision"]);
                    if a["decision"].is_null() {
                        fields(&mut a, &e, &["decision"]);
                    }
                    if !matches!(
                        a["status"].as_str(),
                        Some("completed" | "failed" | "declined" | "done")
                    ) {
                        a["status"] = json!("stopped")
                    }
                    if a["decision"] != "accept" && a["decision"] != "decline" {
                        a.as_object_mut().unwrap().remove("decision");
                    }
                    append(target, "activity", a);
                } else if let Some(text) = p["text"].as_str() {
                    append(target, "messages", json!({"at":e["at"],"text":text}));
                }
            }
            _ => {}
        }
    }
    turn["exchanges"] = Value::Array(exchanges);
    Ok(())
}

fn answers(db: &Connection, turn: &mut Value) -> Result<(), String> {
    // Read final parts separately so a long activity log cannot hide the answer.
    let mut stmt = db
        .prepare_cached(
            "SELECT job_id,payload->>'$.text' FROM turn_events
        WHERE turn_id=? AND kind IN ('message','progress') AND payload->>'$.channel'='final'
        AND coalesce(payload->>'$.private',0)=0 AND json_type(payload,'$.text')='text'
        ORDER BY event_seq",
        )
        .map_err(err)?;
    let mut parts = stmt.query([turn["id"].as_str().unwrap()]).map_err(err)?;
    while let Some(row) = parts.next().map_err(err)? {
        let target = if let Some(id) = row.get::<_, Option<String>>(0).map_err(err)? {
            turn["jobs"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|j| j["id"] == id)
                .ok_or("Missing answer job")?
        } else {
            &mut *turn
        };
        if let Value::String(text) = &mut target["text"] {
            text.push_str(&row.get::<_, String>(1).map_err(err)?);
        }
    }
    for job in turn["jobs"].as_array_mut().unwrap() {
        if let Some(Value::String(text)) = job.as_object_mut().unwrap().remove("report")
            && !text.is_empty()
        {
            job["text"] = Value::String(text);
        }
    }
    Ok(())
}

fn append(target: &mut Value, key: &str, v: Value) {
    if target[key].is_null() {
        target[key] = json!([])
    }
    target[key].as_array_mut().unwrap().push(v);
}

pub(super) fn snapshot(db: &Connection) -> Result<Option<rusqlite::Transaction<'_>>, String> {
    db.is_autocommit()
        .then(|| db.unchecked_transaction())
        .transpose()
        .map_err(err)
}

fn project_turns(
    db: &Connection,
    task: &str,
    upper: i64,
    bounded: bool,
) -> Result<(Vec<Value>, Value), String> {
    let mut turns=rows(db,"SELECT json_object('seq',seq,'id',turn_id,'at',created_at,'startedAt',started_at,
                'endedAt',ended_at,'prompt',prompt,'access',access,'direct',route='solo',
                'routing',json(routing),'resources',json(limits),'recipients',json(recipients),
                'status',coalesce(outcome,'stopped'),'error',reason_code,'text','',
                'unknownDispatches',json((SELECT json_group_array(o.operation_id)
                    FROM operations o WHERE turns.origin='native' AND o.turn_id=turns.turn_id
                    AND o.principal_key='chief' AND o.tool_name='ion_dispatch' AND o.state='unknown')),
                'reviewRequired',review_requirement='required','reviewState',nullif(review_state,'none'))
                FROM turns WHERE task_id=? AND seq<=? ORDER BY seq DESC LIMIT ?",
                rusqlite::params![task,upper,if bounded{11}else{-1}])?;
    let more = bounded && turns.len() > 10;
    if more {
        turns.pop();
    }
    turns.reverse();
    let before = if more {
        turns[0]["seq"].clone()
    } else {
        Value::Null
    };
    for t in &mut turns {
        if !bounded {
            t.as_object_mut().unwrap().remove("seq");
        }
        // An inspection retains history only. Never expose the receipt or infer success.
        let unknown = t
            .as_object_mut()
            .unwrap()
            .remove("unknownDispatches")
            .unwrap();
        if let Some(ops) = unknown.as_array().filter(|v| !v.is_empty()) {
            #[cfg(unix)]
            let retained = ops.iter().all(|op| {
                op.as_str().is_some_and(|id| {
                    super::recovery::inspection::retained(db, id).unwrap_or(false)
                })
            });
            #[cfg(not(unix))]
            let retained = {
                let _ = ops;
                false
            };
            t["effectState"] = json!(if retained { "retained" } else { "pending" });
        }
        routing(t);
        for k in ["direct", "reviewRequired"] {
            t[k] = json!(t[k] == 1);
        }
        let recipients = t.as_object_mut().unwrap().remove("recipients").unwrap();
        t["mentions"] = json!([]);
        t["departmentMentions"] = json!([]);
        for recipient in recipients["items"].as_array().into_iter().flatten() {
            let k = match recipient["kind"].as_str() {
                Some("department") => "departmentMentions",
                Some("member") => "mentions",
                _ => continue,
            };
            append(t, k, json!({"id":recipient["id"],"name":recipient["name"]}));
        }
        t["jobs"] = Value::Array(jobs(db, t["id"].as_str().unwrap())?);
        events(db, t, bounded.then_some(0), false)?;
        answers(db, t)?;
    }

    Ok((turns, before))
}

pub fn chat(
    db: &Connection,
    project: &str,
    task: &str,
    before: Option<i64>,
) -> Result<Value, String> {
    let _snapshot = snapshot(db)?;
    let mut result = db
        .query_row(
            "SELECT title,pinned,archived,EXISTS(SELECT 1 FROM turns WHERE task_id=?2)
         FROM tasks WHERE project_id=?1 AND task_id=?2",
            [project, task],
            |r| {
                Ok(
                    json!({"id":task,"title":r.get::<_,String>(0)?,"pinned":r.get::<_,bool>(1)?,
            "archived":r.get::<_,bool>(2)?,"hasHistory":r.get::<_,bool>(3)?}),
                )
            },
        )
        .map_err(err)?;
    let (turns, before) = project_turns(
        db,
        task,
        before.map_or(i64::MAX, |v| v.saturating_sub(1)),
        true,
    )?;
    result["turns"] = Value::Array(turns);
    result["before"] = before;
    Ok(result)
}

fn summaries(
    db: &Connection,
    project: &str,
    archived: bool,
    after: &str,
) -> Result<(Vec<Value>, bool), String> {
    let cursor = if after.is_empty() {
        None
    } else {
        Some(
            db.query_row(
                "SELECT pinned,position FROM tasks WHERE project_id=? AND archived=? AND task_id=?",
                rusqlite::params![project, archived, after],
                |r| {
                    Ok(pages::SidebarCursor {
                        pinned: r.get(0)?,
                        position: r.get(1)?,
                        task_id: after.into(),
                    })
                },
            )
            .map_err(err)?,
        )
    };
    let page = pages::sidebar_limit(db, project, archived, cursor.as_ref(), 51).map_err(err)?;
    let more = page.len() > 50;
    let tasks = page
        .into_iter()
        .take(50)
        .map(|row| {
            json!({"id":row.cursor.task_id,"title":row.title,"lastActivityAt":row.last_activity_at,
        "archived":archived,"pinned":row.cursor.pinned,"hasHistory":row.latest_status.is_some(),
        "threads":{},"turns":[]})
        })
        .collect();
    Ok((tasks, more))
}

pub fn sidebar(
    db: &Connection,
    project: &str,
    archived: bool,
    after: &str,
) -> Result<Value, String> {
    let _snapshot = snapshot(db)?;
    let (tasks, more) = summaries(db, project, archived, after)?;
    Ok(json!({"tasks":tasks,"more":more}))
}

/// Search all chats in project order, including archived and unloaded history.
/// ponytail: sparse matches can scan the project under the writer lock. Move to
/// a cancellable read connection if search stalls interactive work.
/// SQLite streams individual display fields. Only final-message fragments within
/// a single answer are joined, matching the display's worker-report precedence.
pub fn search(
    db: &Connection,
    project: &str,
    query: &str,
    after: Option<&str>,
) -> Result<Value, String> {
    let _snapshot = snapshot(db)?;
    let query = query.trim().to_lowercase();
    let after = after.unwrap_or_default();
    let position = if after.is_empty() {
        -1
    } else {
        db.query_row(
            "SELECT position FROM tasks WHERE project_id=? AND task_id=?",
            [project, after],
            |r| r.get::<_, i64>(0),
        )
        .map_err(err)?
    };
    let mut tasks = db
        .prepare_cached(
            "SELECT task_id,title,pinned,archived,
        EXISTS(SELECT 1 FROM turns WHERE task_id=t.task_id)
        FROM tasks t WHERE project_id=? AND (position,task_id)>(?,?)
        ORDER BY position,task_id",
        )
        .map_err(err)?;
    let mut candidates = tasks
        .query(rusqlite::params![project, position, after])
        .map_err(err)?;
    let mut fields=db.prepare_cached("SELECT prompt FROM turns WHERE task_id=?1
        UNION ALL SELECT j.assignment FROM turns t JOIN jobs j USING(turn_id) WHERE t.task_id=?1
        UNION ALL SELECT j.report FROM turns t JOIN jobs j USING(turn_id)
            WHERE t.task_id=?1 AND j.report IS NOT NULL
        UNION ALL SELECT e.payload->>'$.text' FROM turns t JOIN turn_events e USING(turn_id)
            WHERE t.task_id=?1 AND e.kind IN ('message','progress')
            AND coalesce(e.payload->>'$.private',0)=0 AND json_type(e.payload,'$.text')='text'
            AND coalesce(e.payload->>'$.channel','')<>'final'
        UNION ALL SELECT (SELECT group_concat(e.payload->>'$.text','' ORDER BY e.event_seq)
            FROM turn_events e WHERE e.turn_id=t.turn_id AND e.job_id IS NULL
            AND e.kind IN ('message','progress') AND e.payload->>'$.channel'='final'
            AND coalesce(e.payload->>'$.private',0)=0 AND json_type(e.payload,'$.text')='text')
            FROM turns t WHERE t.task_id=?1
        UNION ALL SELECT (SELECT group_concat(e.payload->>'$.text','' ORDER BY e.event_seq)
            FROM turn_events e WHERE e.turn_id=j.turn_id AND e.job_id=j.job_id
            AND e.kind IN ('message','progress') AND e.payload->>'$.channel'='final'
            AND coalesce(e.payload->>'$.private',0)=0 AND json_type(e.payload,'$.text')='text')
            FROM turns t JOIN jobs j USING(turn_id) WHERE t.task_id=?1 AND coalesce(j.report,'')=''").map_err(err)?;
    let mut found = Vec::new();
    let matches = |text: &str| text.to_lowercase().contains(&query);
    'task: while let Some(row) = candidates.next().map_err(err)? {
        let id = row.get::<_, String>(0).map_err(err)?;
        let title = row.get::<_, String>(1).map_err(err)?;
        let history = row.get::<_, bool>(4).map_err(err)?;
        if !matches(&title) {
            if !history {
                continue;
            }
            let mut values = fields.query([&id]).map_err(err)?;
            loop {
                let Some(field) = values.next().map_err(err)? else {
                    continue 'task;
                };
                if let rusqlite::types::ValueRef::Text(bytes) = field.get_ref(0).map_err(err)?
                    && matches(std::str::from_utf8(bytes).map_err(err)?)
                {
                    break;
                }
            }
        }
        if found.len() == 50 {
            return Ok(json!({"tasks":found,"more":true}));
        }
        found.push(json!({"id":id,"title":title,"pinned":row.get::<_,bool>(2).map_err(err)?,
            "archived":row.get::<_,bool>(3).map_err(err)?,"hasHistory":history,"threads":{},"turns":[]}));
    }
    Ok(json!({"tasks":found,"more":false}))
}

fn origins(db: &Connection, project: &mut Value, id: &str) -> Result<(), String> {
    // Only promoted rosters need event provenance. Never materialize transcript text.
    if !db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM members WHERE project_id=?1 AND promotion_key IS NOT NULL)
        OR EXISTS(SELECT 1 FROM departments WHERE project_id=?1 AND promotion_key IS NOT NULL)",
            [id],
            |r| r.get::<_, bool>(0),
        )
        .map_err(err)?
    {
        return Ok(());
    }
    for p in rows(
        db,
        "SELECT json_object('turn',e.turn_id,'mappings',json_extract(e.payload,'$.mappings'))
        FROM tasks t JOIN turns u USING(task_id) JOIN turn_events e USING(turn_id)
        WHERE t.project_id=? AND e.kind='promotion' AND coalesce(e.payload->>'$.private',0)=0",
        [id],
    )? {
        for m in p["mappings"].as_array().into_iter().flatten() {
            let collection = match m["kind"].as_str() {
                Some("department") => "departments",
                Some("member") => "bots",
                _ => continue,
            };
            if let Some(item) = project[collection]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|row| row["id"] == m["permanentId"])
            {
                item["sourceTurnId"] = p["turn"].clone();
                item["sourceTemporaryId"] = m["temporaryId"].clone();
            }
        }
    }
    Ok(())
}

pub fn overview(db: &Connection) -> Result<Value, String> {
    projects(db, true)
}

pub fn load(db: &Connection) -> Result<Value, String> {
    projects(db, false)
}

fn projects(db: &Connection, bounded: bool) -> Result<Value, String> {
    let snapshot = snapshot(db)?;
    let mut projects=rows(db,"SELECT json_object('id',project_id,'cwd',workspace_path,'name',name,
        'resources',json_object('mode',resource_mode,'maxAgents',max_agents,'parallel',parallel_limit))
        FROM projects ORDER BY position",[])?;
    for p in &mut projects {
        let id = p["id"].as_str().unwrap().to_owned();
        p["departments"] = Value::Array(rows(
            db,
            "SELECT json_patch('{}',json_object('id',department_id,
            'name',name,'description',purpose,'model',model_pin,'effort',effort_pin))
            FROM departments WHERE project_id=? ORDER BY position",
            [&id],
        )?);
        let mut bots=rows(db,"SELECT json_patch('{}',json_object('id',member_id,'name',name,'role',role,
            'kind',kind,'reviewer',is_reviewer,'departmentId',department_id,'model',model_pin,'effort',effort_pin))
            FROM members WHERE project_id=? ORDER BY position",[&id])?;
        for b in &mut bots {
            b["reviewer"] = json!(b["reviewer"] == 1);
        }
        p["bots"] = Value::Array(bots);
        origins(db, p, &id)?;
        if bounded {
            let (mut tasks, active) = summaries(db, &id, false, "")?;
            let (archived, more) = summaries(db, &id, true, "")?;
            tasks.extend(archived);
            p["tasks"] = Value::Array(tasks);
            p["moreActive"] = json!(active);
            p["moreArchived"] = json!(more);
            continue;
        }
        let mut tasks = rows(
            db,
            "SELECT json_object('id',task_id,'title',title,'pinned',pinned,'archived',archived,
            'threads',json_object()) FROM tasks WHERE project_id=? ORDER BY position",
            [&id],
        )?;
        for task in &mut tasks {
            for k in ["pinned", "archived"] {
                task[k] = json!(task[k] == 1);
            }
            let (turns, _) = project_turns(db, task["id"].as_str().unwrap(), i64::MAX, false)?;
            task["turns"] = Value::Array(turns);
        }
        p["tasks"] = Value::Array(tasks);
    }
    if let Some(snapshot) = snapshot {
        snapshot.commit().map_err(err)?;
    }
    Ok(Value::Array(projects))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("../../migrations/003.sql"))
            .unwrap();
        db.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at,activated_at)
            VALUES(1,'local','g1',0,'epoch','fresh',0,1)").unwrap();
        db.execute_batch(include_str!("../../tests/fixtures/v3/graph.sql"))
            .unwrap();
        db
    }
    #[test]
    fn only_unknown_native_chief_dispatches_show_effect_state() {
        let db = fixture();
        let turn = || chat(&db, "p", "t", None).unwrap()["turns"][0].clone();
        assert!(turn().get("effectState").is_none());
        db.execute_batch(
            "UPDATE operations SET state='unknown',reconciliation='{}';
            UPDATE turns SET phase='terminal',outcome='stopped',ended_at=3;
            UPDATE jobs SET status='stopped',ended_at=3",
        )
        .unwrap();
        let t = turn();
        assert_eq!(t["effectState"], "pending");
        assert!(t.get("unknownDispatches").is_none());
        assert!(t.get("reconciliation").is_none());
        db.execute_batch("UPDATE turns SET origin='sqlite2' WHERE turn_id='u'")
            .unwrap();
        assert!(turn().get("effectState").is_none());
        db.execute_batch("INSERT INTO operations(operation_id,task_id,turn_id,principal_key,logical_id,tool_name,args_digest,state)
            VALUES('other-op','other','v','chief','run','other','opaque','unknown')").unwrap();
        assert!(
            chat(&db, "q", "other", None).unwrap()["turns"][0]
                .get("effectState")
                .is_none()
        );
    }

    #[cfg(unix)]
    #[test]
    fn retained_effect_survives_checkpoint_without_workspace() -> Result<(), String> {
        use crate::v3::{Source, activation, deletion, recovery};
        use std::{
            fs,
            os::unix::fs::DirBuilderExt,
            time::{Duration, SystemTime, UNIX_EPOCH},
        };
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(err)?
            .as_nanos();
        let lab = std::env::temp_dir()
            .canonicalize()
            .map_err(err)?
            .join(format!("ion-effect-{}-{nonce}", std::process::id()));
        let root = lab.join("profile");
        let journal = lab.join("journal");
        let work = lab.join("work");
        for dir in [&lab, &root, &journal, &work] {
            fs::DirBuilder::new().mode(0o700).create(dir).map_err(err)?;
        }
        let source = lab.join("projects.json");
        fs::write(&source, "[]").map_err(err)?;
        let input = Source::Electron(&source);
        let mut profile = activation::open(&root, input)?;
        let head = deletion::initialize(&profile.db, &journal)?;
        profile
            .db
            .execute_batch(include_str!("../../tests/fixtures/v3/graph.sql"))
            .map_err(err)?;
        profile
            .db
            .execute_batch(
                "UPDATE profile SET revision=1,first_write_revision=1;
            UPDATE turns SET phase='terminal',outcome='stopped',ended_at=3;
            UPDATE jobs SET status='stopped',ended_at=3;
            UPDATE operations SET state='unknown',ended_at=3",
            )
            .map_err(err)?;
        profile
            .db
            .execute(
                "UPDATE projects SET workspace_path=?1,workspace_key=?1 WHERE project_id='p'",
                [work.to_str().unwrap()],
            )
            .map_err(err)?;
        let observation =
            recovery::inspection::inspect_absence(&profile, &head, "op", "missing.txt")?;
        recovery::inspection::retain_history(&mut profile, &head, &observation)?;
        let projected = chat(&profile.db, "p", "t", None)?;
        assert_eq!(projected["turns"][0]["effectState"], "retained");
        assert!(!projected.to_string().contains("missing.txt"));
        let proof = recovery::capture(
            &profile,
            input,
            &head,
            SystemTime::now() + Duration::from_secs(300),
        )?;
        let main = std::path::PathBuf::from(profile.db.path().unwrap());
        drop(profile);
        fs::rename(main, lab.join("detached")).map_err(err)?;
        fs::remove_dir(&work).map_err(err)?;
        let preview = recovery::open(&lab, &proof, &head)?;
        assert_eq!(preview.chat("p", "t", None)?, projected);
        assert_eq!(
            preview.history()?[0]["tasks"][0]["turns"][0]["effectState"],
            "retained"
        );
        drop(preview);
        let restored = recovery::restore(&lab, &proof, &head)?;
        assert_eq!(
            restored.history()?[0]["tasks"][0]["turns"][0]["effectState"],
            "retained"
        );
        drop(restored);
        fs::remove_dir_all(lab).map_err(err)
    }
    #[test]
    fn search_streams_unloaded_visible_fields_and_pages_in_project_order() {
        let db = fixture();
        db.execute_batch(r#"WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<51)
            INSERT INTO tasks(task_id,project_id,position,title,archived,pinned,defaults)
            SELECT 'task'||i,'p',i,'Résumé '||i,i=51,i=50,'{}' FROM n;
            UPDATE tasks SET position=52,archived=1 WHERE task_id='t';
            UPDATE turns SET prompt='Plan flight' WHERE turn_id='u';
            UPDATE jobs SET assignment='Locate receipt', report='MÜNCHEN' WHERE job_id='one';
            INSERT INTO turn_events(turn_id,event_seq,event_id,job_id,kind,actor_key,payload) VALUES
            ('u',102,'private',NULL,'message','chief','{"private":true,"text":"secret"}'),
            ('u',103,'private-final',NULL,'message','chief','{"channel":"final","private":true,"text":"secret"}'),
            ('u',104,'note','one','message','research','{"channel":"progress","text":"Checking"}'),
            ('u',105,'answer',NULL,'message','chief','{"channel":"final","text":"Ready"}'),
            ('u',106,'end',NULL,'message','chief','{"channel":"final","text":" now"}'),
            ('u',107,'hidden','one','message','research','{"channel":"final","text":"secret"}'),
            ('u',108,'worker','two','message','qa','{"channel":"final","text":"confirmed"}');"#).unwrap();
        for term in [
            "FIRST",
            "flight",
            "receipt",
            " münchen ",
            "ready now",
            "checking",
            "confirmed",
        ] {
            let result = search(&db, "p", term, None).unwrap();
            assert_eq!(result["tasks"][0]["id"], "t", "{term}");
            assert_eq!(result["tasks"][0]["turns"], json!([]));
        }
        for term in ["secret", "%", "_"] {
            assert_eq!(search(&db, "p", term, None).unwrap()["tasks"], json!([]));
        }
        let page = search(&db, "p", "résumé", None).unwrap();
        assert_eq!(page["more"], true);
        assert_eq!(page["tasks"][49]["id"], "task50");
        let next = search(&db, "p", "résumé", Some("task50")).unwrap();
        assert_eq!(next["more"], false);
        assert_eq!(next["tasks"][0]["id"], "task51");
        assert_eq!(next["tasks"][0]["archived"], true);
        assert!(search(&db, "p", "", Some("other")).is_err());
        assert_eq!(
            search(&db, "q", "münchen", None).unwrap()["tasks"],
            json!([])
        );
    }
    #[test]
    fn sidebar_pages_cross_pin_boundary_and_isolate_archives() {
        let db = fixture();
        db.execute_batch(
            "WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<102)
            INSERT INTO tasks(task_id,project_id,position,title,archived,pinned,defaults)
            SELECT 'task'||i,'p',i,'Chat '||i,i>51,i=51,'{}' FROM n",
        )
        .unwrap();
        let data = overview(&db).unwrap();
        let p = &data[0];
        let tasks = p["tasks"].as_array().unwrap();
        assert_eq!(tasks.len(), 100);
        assert_eq!(tasks[0]["id"], "task51");
        assert_eq!(tasks[0]["hasHistory"], false);
        assert_eq!(tasks[1]["id"], "t");
        assert_eq!(tasks[1]["hasHistory"], true);
        assert_eq!(tasks[1]["turns"], json!([]));
        assert_eq!(tasks[50]["id"], "task52");
        assert_eq!(p["moreActive"], true);
        assert_eq!(p["moreArchived"], true);
        assert_eq!(
            sidebar(&db, "p", false, "task51").unwrap()["tasks"][0]["id"],
            "t"
        );
        for (index, archive, count, last) in [(49, false, 2, "task50"), (99, true, 1, "task102")] {
            let page = sidebar(&db, "p", archive, tasks[index]["id"].as_str().unwrap()).unwrap();
            assert_eq!(page["more"], false);
            assert_eq!(page["tasks"].as_array().unwrap().len(), count);
            assert_eq!(page["tasks"][count - 1]["id"], last);
        }
        assert!(sidebar(&db, "q", false, "t").is_err());
        assert!(sidebar(&db, "p", true, "t").is_err());
    }
    #[test]
    fn chat_reads_only_requested_page_with_complete_job_history() {
        let db = fixture();
        db.execute_batch("WITH RECURSIVE n(i) AS (VALUES(3) UNION ALL SELECT i+1 FROM n WHERE i<12)
            INSERT INTO turns(turn_id,task_id,seq,prompt,recipients,limits,access,route,routing,phase,outcome,review_requirement,review_state,verification_policy,origin)
            SELECT 'u'||i,'t',i,'Prompt','{}','{}','approval','legacy','{}','terminal','done','none','none','{}','sqlite2' FROM n;
            INSERT INTO turn_events(turn_id,event_seq,event_id,job_id,kind,actor_key,payload)
            VALUES('u',2,'msg','one','message','research',json_object('channel','final','text','Report'))").unwrap();
        let page = chat(&db, "p", "t", None).unwrap();
        assert_eq!(page["title"], "First");
        assert_eq!(page["hasHistory"], true);
        assert_eq!(page["turns"].as_array().unwrap().len(), 10);
        assert_eq!(page["turns"][0]["seq"], 3);
        assert_eq!(page["turns"][9]["seq"], 12);
        assert_eq!(page["before"], 3);
        let older = chat(&db, "p", "t", Some(3)).unwrap();
        assert_eq!(older["turns"].as_array().unwrap().len(), 1);
        assert_eq!(older["turns"][0]["jobs"][0]["text"], "Report");
        assert!(older["before"].is_null());
        assert!(chat(&db, "q", "t", None).is_err());
    }
    #[test]
    fn activity_pages_keep_late_finals_private_rows_and_relations_separate() {
        let db = fixture();
        db.execute_batch(r#"WITH RECURSIVE n(i) AS (VALUES(2) UNION ALL SELECT i+1 FROM n WHERE i<101)
            INSERT INTO turn_events(turn_id,event_seq,event_id,kind,actor_key,payload)
            SELECT 'u',i,'event'||i,'activity','chief',json_object('summary','read','status','completed') FROM n;
            INSERT INTO turn_events(turn_id,event_seq,event_id,job_id,kind,actor_key,payload) VALUES
            ('u',102,'decision',NULL,'decision','chief','{"scope":"read","decision":"decline"}'),
            ('u',103,'private',NULL,'activity','chief','{"private":true,"summary":"secret"}'),
            ('u',104,'note','one','message','research','{"channel":"progress","text":"Checking"}'),
            ('u',105,'answer',NULL,'message','chief','{"channel":"final","text":"Ready"}'),
            ('u',106,'hidden',NULL,'message','chief','{"channel":"final","text":"secret","private":true}'),
            ('u',107,'job-answer','one','message','research','{"channel":"final","text":"Report"}'),
            ('u',108,'end',NULL,'message','chief','{"channel":"final","text":"!"}');"#).unwrap();
        let initial = chat(&db, "p", "t", None).unwrap();
        let t = &initial["turns"][0];
        assert_eq!(t["activity"].as_array().unwrap().len(), 100);
        assert_eq!(t["activity"][99]["decision"], "decline");
        assert_eq!(t["text"], "Ready!");
        assert_eq!(t["jobs"][0]["text"], "Report");
        assert_eq!(t["activityAfter"], 101);
        assert!(t["jobs"][0]["messages"].is_null());
        let next = activity(&db, "p", "t", "u", 101).unwrap();
        assert_eq!(next["activity"], json!([]));
        assert_eq!(next["jobs"][0]["id"], "one");
        assert_eq!(
            next["jobs"][0]["messages"],
            json!([{"text":"Checking","at":null}])
        );
        assert!(next["activityAfter"].is_null());
        assert!(!next.to_string().contains("Report"));
        assert!(!next.to_string().contains("secret"));
        assert!(activity(&db, "q", "t", "u", 101).is_err());
        assert!(activity(&db, "p", "t", "v", 101).is_err());
        let full = load(&db).unwrap();
        let t = &full[0]["tasks"][0]["turns"][0];
        assert_eq!(t["jobs"][0]["messages"], next["jobs"][0]["messages"]);
        assert!(t.get("activityAfter").is_none());
    }
    #[test]
    fn cold_projection_is_scoped_and_inert() {
        let db = fixture();
        db.execute_batch(r#"UPDATE turns SET routing='{"model":"demo","effort":"high"}' WHERE turn_id='u';
            UPDATE jobs SET actor_snapshot='{"department":{"id":"dept","name":"Metrics"}}' WHERE job_id='one';
            INSERT INTO turn_events(turn_id,event_seq,event_id,kind,actor_key,payload) VALUES
            ('u',2,'a','message','chief','{"channel":"final","text":"Hello"}'),
            ('u',3,'b','message','chief','{"channel":"final","text":"hidden","private":true}'),
            ('u',4,'c','message','chief','{"channel":"final","text":"!"}');"#).unwrap();
        db.execute_batch(r#"UPDATE jobs SET kind='reviewer',review_state='changes',review_summary='Fix totals',
            actor_snapshot='{"name":"QA","departmentId":"dept"}',
            routing='{"model":"checker","modelPinned":true,"effortReason":"Review"}' WHERE job_id='two';
            UPDATE jobs SET report='Stored' WHERE job_id='one';
            INSERT INTO turn_events(turn_id,event_seq,event_id,job_id,kind,actor_key,payload) VALUES
            ('u',5,'d','two','message','qa','{"channel":"progress","text":"Checking"}'),
            ('u',6,'e','two','activity','qa','{"summary":"read","status":"completed"}'),
            ('u',7,'f','two','decision','qa','{"scope":"read","decision":"accept"}'),
            ('u',8,'g','two','message','qa','{"channel":"final","text":"Fix"}'),
            ('u',9,'h','two','message','qa','{"channel":"final","text":" totals"}'),
            ('u',10,'i','one','message','research','{"channel":"final","text":"Stored"}'),
            ('u',11,'j','one','legacy','research','{"kind":"peer","summary":"How many?"}');"#).unwrap();
        let projects = load(&db).unwrap();
        assert!(db.is_autocommit());
        let tx = db.unchecked_transaction().unwrap();
        assert_eq!(load(&tx).unwrap(), projects);
        assert!(!tx.is_autocommit());
        tx.rollback().unwrap();
        let task = &projects[0]["tasks"][0];
        let turn = &task["turns"][0];
        assert_eq!(task["threads"], json!({}));
        assert_eq!(turn["status"], "stopped");
        assert_eq!(turn["model"], "demo");
        assert_eq!(turn["effort"], "high");
        assert_eq!(turn["text"], "Hello!");
        assert_eq!(turn["jobs"][0]["department"]["name"], "Metrics");
        assert_eq!(turn["jobs"][0]["text"], "Stored");
        assert_eq!(turn["exchanges"][0]["kind"], "peer");
        let reviewer = &turn["jobs"][1];
        assert_eq!(reviewer["review"], true);
        assert_eq!(reviewer["reviewState"], "changes");
        assert_eq!(reviewer["reviewSummary"], "Fix totals");
        assert_eq!(reviewer["departmentId"], "dept");
        assert_eq!(reviewer["model"], "checker");
        assert_eq!(reviewer["modelPinned"], true);
        assert_eq!(reviewer["effortReason"], "Review");
        assert_eq!(reviewer["activity"][0]["decision"], "accept");
        assert_eq!(reviewer["messages"][0]["text"], "Checking");
        assert_eq!(reviewer["text"], "Fix totals");
        assert_eq!(turn["jobs"][1]["dependsOn"], json!(["research"]));
        assert_eq!(projects[1]["bots"].as_array().unwrap().len(), 1);
        assert!(!projects.to_string().contains("runtime"));
    }
}
