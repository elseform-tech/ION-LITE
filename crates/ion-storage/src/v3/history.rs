//! Translate validated historical records field by field. Never copy a source object verbatim.
use super::*;
use std::collections::{HashMap, HashSet};

fn list<'a>(item: &'a Value, key: &str) -> &'a [Value] {
    item[key].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn label<'a>(row: &'a Value, key: &str) -> Option<&'a str> {
    row[key].as_str().filter(|s| !s.trim().is_empty())
}

fn selected(row: &Value, fields: &[&str]) -> Value {
    let mut result = json!({"version":1});
    for &k in fields {
        if let Some(v) = row
            .get(k)
            .filter(|v| v.is_string() || v.is_boolean() || v.is_u64() || v.is_null())
        {
            result[k] = v.clone()
        }
    }
    result
}

fn flag(value: &Value) -> Result<bool> {
    if value.is_null() {
        Ok(false)
    } else {
        value.as_bool().ok_or_else(|| "Expected a boolean".into())
    }
}

fn project(db: &Connection, p: &Value, position: usize) -> Result<()> {
    let pid = crate::legacy_id(&p["id"])?;
    let cwd = p["cwd"].as_str().ok_or("Missing workspace")?;
    let key = if Path::new(cwd).is_dir() {
        format!("path:{cwd}")
    } else {
        format!("offline:{pid}")
    };
    let res = &p["resources"];
    let mode = label(res, "mode").unwrap_or("auto");
    let (agents, width) = match mode {
        "lean" => (3, 2),
        "balanced" => (6, 3),
        "custom" => (0, 0),
        _ => (12, 6),
    };
    let agents = res["maxAgents"].as_u64().unwrap_or(agents);
    let width = res["parallel"].as_u64().unwrap_or(width.min(agents));
    let name = label(p, "name")
        .or_else(|| Path::new(cwd).file_name()?.to_str())
        .ok_or("Missing project name")?;
    db.execute("INSERT INTO projects(project_id,profile_slot,position,workspace_path,workspace_key,name,resource_mode,max_agents,parallel_limit,preferences,created_at,updated_at)
        VALUES(?1,1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        params![pid,position,cwd,key,name,mode,agents,width,selected(p,&["model","effort"]),p["createdAt"].as_i64(),p["updatedAt"].as_i64()]).map_err(err)?;
    let mut names = HashSet::new();
    for field in ["departments", "bots"] {
        for (pos, row) in list(p, field).iter().enumerate() {
            let id = crate::legacy_id(&row["id"])?;
            let name = label(row, "name").ok_or("Missing roster name")?;
            let key = name.trim().to_lowercase();
            if !names.insert(key.clone()) {
                return Err("Duplicate roster name".into());
            }
            let model = label(row, "model");
            let effort = label(row, "effort");
            if field == "departments" {
                db.execute("INSERT INTO departments(project_id,department_id,position,name,name_key,purpose,model_pin,effort_pin)
                    VALUES(?,?,?,?,?,?,?,?)",params![pid,id,pos,name,key,label(row,"description").or_else(||label(row,"purpose")).unwrap_or_default(),model,effort]).map_err(err)?;
            } else {
                let kind = label(row, "kind").unwrap_or("custom");
                db.execute("INSERT INTO members(project_id,member_id,position,department_id,name,name_key,kind,role,avatar_key,is_reviewer,model_pin,effort_pin)
                    VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
                    params![pid,id,pos,label(row,"departmentId"),name,key,kind,row["role"].as_str().unwrap_or_default(),label(row,"avatar").unwrap_or(kind),flag(&row["reviewer"])?,model,effort]).map_err(err)?;
            }
        }
    }
    Ok(())
}

fn routing(v: &Value) -> Value {
    selected(
        v,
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
    )
}

fn review(v: &Value) -> &'static str {
    if v["superseded"] == true {
        return "superseded";
    }
    match v["reviewState"].as_str() {
        Some("changes") => "changes",
        None | Some("none" | "") => "none",
        _ => "incomplete", // historical passes have no independently verified inputs
    }
}

fn turn(db: &Connection, tid: &str, t: &Value, seq: usize, origin: &str) -> Result<()> {
    let id = crate::legacy_id(&t["id"])?;
    let mut recipients = vec![];
    for (field, kind) in [("mentions", "member"), ("departmentMentions", "department")] {
        for item in list(t, field) {
            let mut r = selected(item, &["id", "name"]);
            r["kind"] = kind.into();
            recipients.push(r);
        }
    }
    let req = match t["reviewRequired"].as_bool() {
        Some(true) => "required",
        Some(false) => "none",
        None => "undetermined",
    };
    let outcome = match label(t, "status") {
        Some("done" | "partial" | "failed" | "stopped") => t["status"].as_str().unwrap(),
        Some("waiting" | "reviewing" | "pending") => "stopped",
        None if label(t, "text").is_some() => "done",
        None => "stopped",
        _ => return Err("Unrecognized historical turn status".into()),
    };
    db.execute("INSERT INTO turns(turn_id,task_id,seq,prompt,recipients,limits,access,route,routing,phase,outcome,review_requirement,review_state,verification_policy,created_at,started_at,ended_at,origin)
        VALUES(?,?,?,?,?,?,?,'legacy',?,'terminal',?,?,?,'{\"version\":1}',?,?,?,?)",
        params![id,tid,seq,t["prompt"].as_str().unwrap_or_default(),json!({"version":1,"items":recipients}),
        selected(&t["resources"],&["mode","maxAgents","parallel"]),label(t,"access").unwrap_or("legacy_unknown"),
        routing(t),outcome,req,review(t),t["at"].as_i64(),t["startedAt"].as_i64(),t["endedAt"].as_i64(),origin]).map_err(err)?;
    Ok(())
}

// Electron used reviewOnly for read-only assignments. A reviewer is identified
// separately by review. Never infer a verdict from the access flag.
pub(super) fn read_only(job: &Value) -> Result<bool> {
    let read = job.get("readOnly");
    let review = job.get("reviewOnly");
    if read.is_some() && review.is_some() && read != review {
        return Err("Conflicting legacy job access".into());
    }
    flag(read.or(review).unwrap_or(&Value::Null))
}

fn jobs(db: &Connection, t: &Value, origin: &str) -> Result<()> {
    let tid = crate::legacy_id(&t["id"])?;
    let mut previous: HashMap<(&str, &str), &str> = HashMap::new();
    for (pos, j) in list(t, "jobs").iter().enumerate() {
        let id = crate::legacy_id(&j["id"])?;
        let actor = label(j, "botId").unwrap_or(id);
        let batch = label(j, "operationId");
        let dispatch:Option<String>=db.query_row("SELECT operation_id FROM operations WHERE turn_id=? AND principal_key='chief' AND logical_id=?",params![tid,batch],|r|r.get(0)).optional().map_err(err)?;
        let kind = if j["review"] == true {
            "reviewer"
        } else if j["peer"] == true {
            "peer"
        } else {
            "worker"
        };
        let mut snapshot = selected(j, &["name", "role", "kind", "roleReason", "departmentId"]);
        if j["department"].is_object() {
            snapshot["department"] = selected(&j["department"], &["name", "id"])
        }
        let access = if read_only(j)? {
            "read_only"
        } else {
            label(j, "access").unwrap_or("legacy_unknown")
        };
        let integration = label(j, "integration").unwrap_or("none");
        let work = label(j, "workRef");
        if let Some(path) = work
            && Path::new(path)
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err("Unsupported retained workspace reference".into());
        }
        let deps = list(j, "dependsOn");
        let inert = if batch.is_none() && !deps.is_empty() {
            Some(json!({"version":1,"dependsOn":deps}))
        } else {
            None
        };
        let status = match label(j, "status") {
            Some("waiting" | "pending") | None => "stopped",
            Some(v) => v,
        };
        db.execute("INSERT INTO jobs(job_id,turn_id,seq,dispatch_id,actor_key,temporary,kind,actor_snapshot,routing,assignment,access,execution_scope,status,report,review_state,review_summary,work_ref,integration,legacy_refs,origin,queued_at,started_at,ended_at)
            VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",params![id,tid,pos+1,dispatch,actor,flag(&j["temporary"])?||actor.starts_with("temp:"),kind,snapshot,routing(j),j["prompt"].as_str().unwrap_or_default(),access,json!({"version":1}),status,events::report(j).0,review(j),j["reviewSummary"].as_str(),work,integration,inert,origin,j["queuedAt"].as_i64(),j["startedAt"].as_i64(),j["endedAt"].as_i64()]).map_err(err)?;
        if let Some(batch) = batch {
            for dep in deps {
                let prior = previous
                    .get(&(batch, crate::legacy_id(dep)?))
                    .ok_or("Missing or forward prerequisite in dispatch")?;
                db.execute(
                    "INSERT INTO job_dependencies(turn_id,job_id,prerequisite_id) VALUES(?,?,?)",
                    params![tid, id, prior],
                )
                .map_err(err)?;
            }
            if previous.insert((batch, actor), id).is_some() {
                return Err("Ambiguous dispatch participant".into());
            }
        }
    }
    events::import(db, t)
}

pub(super) fn insert(db: &Connection, s: &Snapshot) -> Result<()> {
    for (i, p) in s
        .projects
        .as_array()
        .ok_or("Missing projects")?
        .iter()
        .enumerate()
    {
        project(db, p, i)?;
        let pid = crate::legacy_id(&p["id"])?;
        for (j, task) in list(p, "tasks").iter().enumerate() {
            let tid = crate::legacy_id(&task["id"])?;
            let turns = list(task, "turns");
            let last = turns.last().and_then(|t| t["at"].as_i64());
            db.execute("INSERT INTO tasks(task_id,project_id,position,title,archived,pinned,last_read_seq,last_activity_at,created_at,defaults)
                VALUES(?,?,?,?,?,?,?,?,?,?)",params![tid,pid,j,task["title"].as_str().ok_or("Missing title")?,flag(&task["archived"])?,flag(&task["pinned"])?,if task["unread"]==true{0}else{turns.len()},last,task["createdAt"].as_i64(),selected(task,&["model","effort","access"])]).map_err(err)?;
            sessions::import(db, pid, task, s.kind)?;
            for (seq, t) in turns.iter().enumerate() {
                turn(db, tid, t, seq + 1, s.kind)?;
            }
        }
    }
    for (key, fingerprint, result) in &s.operations {
        let [project, turn, principal, logical]: [String; 4] =
            serde_json::from_str(key).map_err(|_| "Unrecognized operation identity")?;
        if principal != "chief" || logical.trim().is_empty() || fingerprint.trim().is_empty() {
            return Err("Unresolved legacy caller".into());
        }
        let (state, receipt) = match result {
            Some(r) => (
                "legacy_receipt",
                Some(
                    json!({"version":1,"success":r["success"].as_bool().ok_or("Unrecognized legacy receipt")?}),
                ),
            ),
            None => ("unknown", None),
        };
        let count=db.execute("INSERT INTO operations(operation_id,task_id,turn_id,principal_key,logical_id,tool_name,args_digest,state,result)
        SELECT ?,t.task_id,t.turn_id,'chief',?,'ion_dispatch',?,?,? FROM turns t JOIN tasks c USING(task_id) WHERE t.turn_id=? AND c.project_id=?",
            params![hash(&json!([project,turn,principal,logical])),logical,format!("legacy:{fingerprint}"),state,receipt,turn,project]).map_err(err)?;
        if count != 1 {
            return Err("Operation does not match the owning project and turn".into());
        }
    }
    for p in s.projects.as_array().unwrap() {
        for task in list(p, "tasks") {
            for t in list(task, "turns") {
                jobs(db, t, s.kind)?
            }
        }
    }
    Ok(())
}

#[test]
fn legacy_job_final_roundtrip() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("../../migrations/003.sql"))
        .unwrap();
    db.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at)
        VALUES(1,'local','g1',0,'epoch','fresh',0)").unwrap();
    db.execute_batch(include_str!("../../tests/fixtures/v3/graph.sql"))
        .unwrap();
    db.execute("DELETE FROM turn_events WHERE turn_id='v'", [])
        .unwrap();
    let turn = json!({"id":"v","jobs":[
        {"id":"legacy-a","messages":[{"phase":"final_answer","text":"answer"},{"phase":"final_answer","text":"hidden","private":true}]},
        {"id":"legacy-b","text":"same","messages":[{"phase":"commentary","text":"same"},{"phase":"final_answer","text":"same"}]}
    ]});
    jobs(&db, &turn, "electron").unwrap();
    let projects = desktop_read::load(&db).unwrap();
    let reports = &projects[1]["tasks"][0]["turns"][0]["jobs"];
    assert_eq!(reports[0]["text"], "answer");
    assert!(reports[0]["messages"].is_null());
    assert_eq!(reports[1]["text"], "same");
    assert_eq!(reports[1]["messages"].as_array().unwrap().len(), 1);
    assert_eq!(reports[1]["messages"][0]["text"], "same");
}
