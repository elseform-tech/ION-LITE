//! Project a complete, validated desktop roster inside the caller's write transaction.
//! The caller owns revision checks, session revocation and rollback on any error.
use crate::{err, legacy_id};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::HashSet;

fn rows<'a>(row: &'a Value, key: &str) -> Result<&'a [Value], String> {
    row[key]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("Missing {key} list"))
}

fn text<'a>(row: &'a Value, key: &str) -> Result<&'a str, String> {
    row[key]
        .as_str()
        .filter(|s| !s.trim().is_empty() && !s.contains('\0'))
        .ok_or_else(|| format!("Invalid {key}"))
}

fn flag(row: &Value, key: &str) -> Result<bool, String> {
    match row.get(key) {
        None => Ok(false),
        Some(v) => v.as_bool().ok_or_else(|| format!("Invalid {key}")),
    }
}

// ion-core appends the promoted members in first-appearance order, using
// the last assignment for each repeated temporary actor.
fn promotion(db: &Connection, pid: &str, group: &Value, bots: &[Value]) -> Result<(), String> {
    let turn = text(group, "sourceTurnId")?;
    let temp = text(group, "sourceTemporaryId")?;
    let id = text(group, "id")?;
    let mut stmt = db
        .prepare(
            "SELECT actor_key,actor_snapshot FROM jobs JOIN turns USING(turn_id)
        JOIN tasks USING(task_id) WHERE project_id=? AND turn_id=? AND phase='terminal'
        AND temporary=1 AND actor_snapshot->>'$.department.temporary'=1
        AND actor_snapshot->>'$.department.id'=? ORDER BY jobs.seq",
        )
        .map_err(err)?;
    let mut actors = Vec::<(String, Value)>::new();
    for row in stmt
        .query_map(params![pid, turn, temp], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Value>(1)?))
        })
        .map_err(err)?
    {
        let (key, snapshot) = row.map_err(err)?;
        if let Some((_, prior)) = actors.iter_mut().find(|(k, _)| *k == key) {
            *prior = snapshot;
        } else {
            actors.push((key, snapshot));
        }
    }
    let members: Vec<_> = bots.iter().filter(|b| b["departmentId"] == id).collect();
    if actors.is_empty() || actors.len() != members.len() {
        return Err("Temporary department membership mismatch".into());
    }
    let mut mappings = Vec::new();
    let mut save = |kind: &str, origin: &str, permanent: &str| -> Result<(), String> {
        if db.prepare("SELECT 1 FROM turn_events e,json_each(e.payload,'$.mappings') m
            WHERE e.turn_id=? AND e.kind='promotion' AND m.value->>'$.kind'=? AND m.value->>'$.temporaryId'=?")
            .map_err(err)?.exists(params![turn,kind,origin]).map_err(err)? {
            return Err("Temporary identity already promoted".into())
        }
        let key = super::hash(&json!([1, pid, turn, kind, origin]));
        let sql = if kind == "department" {
            "UPDATE departments SET promotion_key=? WHERE project_id=? AND department_id=? AND promotion_key IS NULL"
        } else {
            "UPDATE members SET promotion_key=? WHERE project_id=? AND member_id=? AND promotion_key IS NULL"
        };
        if db.execute(sql, params![key, pid, permanent]).map_err(err)? != 1 {
            return Err("Invalid promotion target".into());
        }
        mappings.push(json!({"kind":kind,"temporaryId":origin,"permanentId":permanent}));
        Ok(())
    };
    save("department", temp, id)?;
    for ((actor, snapshot), member) in actors.iter().zip(members) {
        for k in ["name", "kind", "role"] {
            if text(snapshot, k)?.trim() != text(member, k)? {
                return Err("Temporary actor mismatch".into());
            }
        }
        save("member", actor, text(member, "id")?)?;
    }
    db.execute(
        "INSERT INTO turn_events(turn_id,event_seq,event_id,kind,actor_key,recorded_at,payload)
        SELECT ?1,coalesce(max(event_seq),0)+1,lower(hex(randomblob(16))),'promotion','user',
        CAST(unixepoch('subsec')*1000 AS INTEGER),?2 FROM turn_events WHERE turn_id=?1",
        params![turn, json!({"version":1,"mappings":mappings})],
    )
    .map_err(err)?;
    Ok(())
}

fn roster(db: &Connection, p: &Value, pid: &str) -> Result<(), String> {
    let groups = rows(p, "departments")?;
    let bots = rows(p, "bots")?;
    let mut promoted = Vec::new();
    for group in groups {
        if group["sourceTurnId"]
            .as_str()
            .is_some_and(|v| !v.is_empty())
            && group["sourceTemporaryId"]
                .as_str()
                .is_some_and(|v| !v.is_empty())
            && !db
                .prepare_cached("SELECT 1 FROM departments WHERE project_id=? AND department_id=?")
                .map_err(err)?
                .exists(params![pid, text(group, "id")?])
                .map_err(err)?
        {
            for member in bots.iter().filter(|b| b["departmentId"] == group["id"]) {
                if db
                    .prepare_cached("SELECT 1 FROM members WHERE project_id=? AND member_id=?")
                    .map_err(err)?
                    .exists(params![pid, text(member, "id")?])
                    .map_err(err)?
                {
                    return Err("Promotion must create new members".into());
                }
            }
            promoted.push(group);
        }
    }
    // Park old rows outside the final position and name ranges so swaps and
    // reviewer reassignment never violate the immediate unique constraints.
    db.execute(
        "UPDATE departments SET position=position+?2+(SELECT max(position)+1 FROM departments WHERE project_id=?1),
        name_key='d'||char(0)||department_id WHERE project_id=?1",
        params![pid, groups.len()],
    )
    .map_err(err)?;
    db.execute(
        "UPDATE members SET position=position+?2+(SELECT max(position)+1 FROM members WHERE project_id=?1),
        name_key='m'||char(0)||member_id,is_reviewer=0 WHERE project_id=?1",
        params![pid, bots.len()],
    )
    .map_err(err)?;
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    for (group, entries) in [(true, groups), (false, bots)] {
        for (pos, row) in entries.iter().enumerate() {
            let id = legacy_id(&row["id"])?;
            let name = text(row, "name")?.trim();
            let key = name.to_lowercase();
            if !ids.insert(id)
                || !names.insert(key.clone())
                || matches!(key.as_str(), "chief" | "ion" | "ion chief")
            {
                return Err("Duplicate or reserved roster identity".into());
            }
            let model = row["model"].as_str().filter(|v| !v.is_empty());
            let effort = row["effort"].as_str().filter(|v| !v.is_empty());
            if group {
                db.execute("INSERT INTO departments(project_id,department_id,position,name,name_key,purpose,model_pin,effort_pin)
                    VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(project_id,department_id) DO UPDATE SET
                    (position,name,name_key,purpose,model_pin,effort_pin)=
                    (excluded.position,excluded.name,excluded.name_key,excluded.purpose,excluded.model_pin,excluded.effort_pin)",
                    params![pid,id,pos,name,key,row["description"].as_str().unwrap_or_default(),model,effort]).map_err(err)?;
            } else {
                let kind = text(row, "kind")?;
                let dept = match row.get("departmentId") {
                    None | Some(Value::Null) => None,
                    Some(id) => Some(legacy_id(id)?),
                };
                db.execute("INSERT INTO members(project_id,member_id,position,department_id,name,name_key,kind,role,avatar_key,is_reviewer,model_pin,effort_pin)
                    VALUES(?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(project_id,member_id) DO UPDATE SET
                    (position,department_id,name,name_key,kind,role,avatar_key,is_reviewer,model_pin,effort_pin)=
                    (excluded.position,excluded.department_id,excluded.name,excluded.name_key,excluded.kind,excluded.role,excluded.avatar_key,excluded.is_reviewer,excluded.model_pin,excluded.effort_pin)",
                    params![pid,id,pos,dept,name,key,kind,text(row,"role")?,kind,flag(row,"reviewer")?,model,effort]).map_err(err)?;
            }
        }
    }
    for group in promoted {
        promotion(db, pid, group, bots)?;
    }
    remove_absent(db, pid, bots.len(), groups.len())
}

fn remove_absent(
    db: &Connection,
    pid: &str,
    members: usize,
    departments: usize,
) -> Result<(), String> {
    db.execute(
        "DELETE FROM members WHERE project_id=? AND position>=?",
        params![pid, members],
    )
    .map_err(err)?;
    let deleted = db
        .execute(
            "DELETE FROM departments WHERE project_id=? AND position>=?",
            params![pid, departments],
        )
        .map_err(err)?;
    if deleted > 0 {
        super::hybrid::department_removed(db, pid)?;
    }
    Ok(())
}

pub fn sync(db: &Connection, projects: &Value) -> Result<(), String> {
    reconcile(db, projects, true)
}

// A bounded sidebar is not the complete task catalog. Only a full import may
// replace task positions. The desktop updates an individual chat by ID.
pub(super) fn sync_projects(db: &Connection, projects: &Value) -> Result<(), String> {
    reconcile(db, projects, false)
}

fn reconcile(db: &Connection, projects: &Value, full: bool) -> Result<(), String> {
    if db.is_autocommit()
        || !db
            .pragma_query_value(None, "foreign_keys", |r| r.get::<_, bool>(0))
            .map_err(err)?
    {
        return Err("Roster sync needs an active transaction and foreign keys".into());
    }
    let all = projects.as_array().ok_or("Missing projects")?;
    let mut project_ids = HashSet::new();
    let mut task_ids = HashSet::new();
    db.execute(
        "UPDATE projects SET position=position+?1+(SELECT max(position)+1 FROM projects)",
        [all.len()],
    )
    .map_err(err)?;
    for (pos, p) in all.iter().enumerate() {
        let pid = legacy_id(&p["id"])?;
        let cwd = text(p, "cwd")?;
        if !project_ids.insert(pid) || !std::path::Path::new(cwd).is_absolute() {
            return Err("Invalid project identity".into());
        }
        let res = &p["resources"];
        let mode = res["mode"].as_str().unwrap_or("auto");
        let (max, width) = match mode {
            "lean" => (3, 2),
            "balanced" => (6, 3),
            "custom" => (0, 0),
            _ => (12, 6),
        };
        let max = res["maxAgents"].as_u64().unwrap_or(max);
        let width = res["parallel"].as_u64().unwrap_or(width.min(max));
        if db.execute("INSERT INTO projects(project_id,profile_slot,position,workspace_path,workspace_key,name,resource_mode,max_agents,parallel_limit,preferences)
            VALUES(?,1,?,?,?,?,?,?,?,'{\"version\":1}') ON CONFLICT(project_id) DO UPDATE SET
            (position,name,resource_mode,max_agents,parallel_limit)=
            (excluded.position,excluded.name,excluded.resource_mode,excluded.max_agents,excluded.parallel_limit)
            WHERE projects.workspace_path=excluded.workspace_path",
            params![pid,pos,cwd,format!("path:{cwd}"),text(p,"name")?,mode,max,width]).map_err(err)?!=1{
            return Err("Project workspace changed".into())
        }
        roster(db, p, pid)?;
        if !full {
            continue;
        }
        let tasks = rows(p, "tasks")?;
        db.execute(
            "UPDATE tasks SET position=position+?2+(SELECT max(position)+1 FROM tasks WHERE project_id=?1) WHERE project_id=?1",
            params![pid, tasks.len()],
        )
        .map_err(err)?;
        for (index, t) in tasks.iter().enumerate() {
            let id = legacy_id(&t["id"])?;
            if !task_ids.insert(id) {
                return Err("Duplicate task ID".into());
            }
            if db.execute("INSERT INTO tasks(task_id,project_id,position,title,archived,pinned,defaults)
                VALUES(?,?,?,?,?,?,'{\"version\":1}') ON CONFLICT(task_id) DO UPDATE SET
                (position,title,archived,pinned)=(excluded.position,excluded.title,excluded.archived,excluded.pinned)
                WHERE tasks.project_id=excluded.project_id",
                params![id,pid,index,t["title"].as_str().ok_or("Missing task title")?,flag(t,"archived")?,flag(t,"pinned")?]).map_err(err)?!=1{
                return Err("Task cannot change projects".into())
            }
        }
    }
    if !db
        .query_row(
            "SELECT (SELECT count(*) FROM projects)=? AND (NOT ? OR (SELECT count(*) FROM tasks)=?)",
            params![all.len(), full,task_ids.len()],
            |r| r.get::<_, bool>(0),
        )
        .map_err(err)?
    {
        return Err("Project or chat deletion requires the deletion journal".into());
    }
    Ok(())
}

#[test]
fn roster_edits_preserve_history_and_origins() -> Result<(), String> {
    use serde_json::json;
    let mut db = Connection::open_in_memory().map_err(err)?;
    db.execute_batch("PRAGMA foreign_keys=ON").map_err(err)?;
    db.execute_batch(include_str!("../../migrations/003.sql"))
        .map_err(err)?;
    db.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at,activated_at)
        VALUES(1,'local','g1',0,'epoch','fresh',0,1)").map_err(err)?;
    let mut projects = json!([{"id":"p","cwd":"/sample","name":"Sample",
        "departments":[{"id":"d","name":"Docs","model":"small"}],
        "bots":[{"id":"a","name":"Ada","kind":"design","role":"Design","departmentId":"d","reviewer":true},
                {"id":"b","name":"Bob","kind":"research","role":"Read"}],
        "tasks":[{"id":"t","title":"First"},{"id":"u","title":"Next"}]}]);
    let tx = db.transaction().map_err(err)?;
    sync(&tx, &projects)?;
    tx.execute_batch("UPDATE members SET promotion_key='origin' WHERE member_id='a';
        INSERT INTO turns(turn_id,task_id,seq,prompt,recipients,limits,access,route,routing,phase,outcome,review_requirement,review_state,verification_policy,origin)
        VALUES('r','t',1,'saved','{}','{}','approval','legacy','{}','terminal','done','none','none','{}','sqlite2')").map_err(err)?;
    projects[0]["bots"][0]["reviewer"] = json!(false);
    projects[0]["bots"][1]["reviewer"] = json!(true);
    projects[0]["bots"][0]["departmentId"] = Value::Null;
    projects[0]["departments"] = json!([]);
    projects[0]["bots"].as_array_mut().unwrap().reverse();
    projects[0]["tasks"].as_array_mut().unwrap().reverse();
    sync(&tx, &projects)?;
    tx.commit().map_err(err)?;
    assert!(db.query_row("SELECT (SELECT is_reviewer AND position=0 FROM members WHERE member_id='b')
        AND (SELECT promotion_key='origin' AND department_id IS NULL FROM members WHERE member_id='a')
        AND NOT EXISTS(SELECT 1 FROM departments) AND (SELECT position=1 FROM tasks WHERE task_id='t')",
        [],|r|r.get::<_,bool>(0)).map_err(err)?);
    projects[0]["tasks"].as_array_mut().unwrap().pop();
    let tx = db.transaction().map_err(err)?;
    assert!(sync(&tx, &projects).unwrap_err().contains("journal"));
    tx.rollback().map_err(err)?;
    assert!(
        db.query_row(
            "SELECT prompt='saved' FROM turns WHERE turn_id='r'",
            [],
            |r| r.get::<_, bool>(0)
        )
        .map_err(err)?
    );
    Ok(())
}

#[test]
fn promotion_survives_reload_and_cannot_replay() -> Result<(), String> {
    let mut db = Connection::open_in_memory().map_err(err)?;
    db.execute_batch("PRAGMA foreign_keys=ON").map_err(err)?;
    db.execute_batch(include_str!("../../migrations/003.sql"))
        .map_err(err)?;
    db.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at,activated_at)
        VALUES(1,'local','g1',0,'epoch','fresh',0,1)").map_err(err)?;
    db.execute_batch(include_str!("../../tests/fixtures/v3/graph.sql"))
        .map_err(err)?;
    db.execute_batch(
        r#"UPDATE jobs SET temporary=1,
        actor_snapshot=json_object('kind','research','name','Agent '||job_id,'role','Read '||job_id,
        'department',json('{"id":"temp:docs","temporary":true,"name":"Docs"}')),
        status='done',ended_at=2;
        UPDATE turns SET phase='terminal',outcome='done',ended_at=3;
        INSERT INTO turn_events(turn_id,event_seq,event_id,kind,actor_key,payload)
        VALUES('u',2,'old','promotion','user','{"version":1,"mappings":[]}');"#,
    )
    .map_err(err)?;
    let mut projects = super::desktop_read::load(&db)?;
    let request = json!({"project":"p","turnId":"u","temporaryId":"temp:docs","name":"Docs"});
    ion_core::update(&mut projects, "/api/department", &request, &json!([]))?;
    let tx = db.transaction().map_err(err)?;
    sync(&tx, &projects)?;
    tx.commit().map_err(err)?;
    let mut restored = super::desktop_read::load(&db)?;
    assert_eq!(restored[0]["departments"][1]["sourceTurnId"], "u");
    assert_eq!(
        restored[0]["departments"][1]["sourceTemporaryId"],
        "temp:docs"
    );
    assert_eq!(restored[0]["bots"][2]["sourceTemporaryId"], "research");
    assert_eq!(restored[0]["bots"][3]["sourceTemporaryId"], "qa");
    restored[0]["departments"][1]["name"] = json!("Guides");
    let tx = db.transaction().map_err(err)?;
    sync(&tx, &restored)?;
    tx.commit().map_err(err)?;
    assert!(
        db.query_row(
            "SELECT (SELECT count(promotion_key) FROM departments)=1
        AND (SELECT count(promotion_key) FROM members)=2
        AND (SELECT count(*) FROM turn_events WHERE kind='promotion')=2",
            [],
            |r| r.get::<_, bool>(0)
        )
        .map_err(err)?
    );
    assert!(ion_core::update(&mut restored, "/api/department", &request, &json!([])).is_err());
    // A stale caller supplying fresh permanent IDs cannot reassign the same origin.
    projects[0]["departments"][1]["id"] = json!("replacement");
    for idx in [2, 3] {
        projects[0]["bots"][idx]["id"] = json!(format!("replacement{idx}"));
        projects[0]["bots"][idx]["departmentId"] = json!("replacement");
    }
    let tx = db.transaction().map_err(err)?;
    assert!(
        sync(&tx, &projects)
            .unwrap_err()
            .contains("already promoted")
    );
    tx.rollback().map_err(err)?;
    assert_eq!(super::desktop_read::load(&db)?, restored);
    Ok(())
}
