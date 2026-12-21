// The peer never invokes tools or records the coordinator's MCP configuration.
use crate::{
    memory,
    state::{Desktop, Reply, Shared, id, text},
    turns,
};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    sync::{Arc, Mutex},
};

const DECISION: &str = "Use npm for this project.";
const AGENT: &str = r#"
import json,sys,uuid
def emit(**args):
    print(json.dumps(dict(jsonrpc="2.0",**args)),flush=True)
checks=0
for line in sys.stdin:
    r=json.loads(line)
    m,p=r["method"],r["params"]
    if m=="initialize":
        result=dict(protocolVersion=1,agentInfo=dict(name="offline"),agentCapabilities=dict(auth=dict(status={}),sessionCapabilities=dict(options={})))
    elif m=="auth/status":
        checks+=1
        result=dict(state="authenticated",accounts=[dict(active=True,email="local@example.invalid")])
    elif m=="session/new":
        assert "sessionId" not in p
        sid=str(uuid.uuid4())
        result=dict(sessionId=sid,configOptions=[dict(id=o["configId"],currentValue=o["value"]) for o in p["configOptions"]])
    elif m=="session/prompt":
        assert p["sessionId"]==sid
        blocks=p["prompt"]
        if blocks[-1]["text"].startswith("ION_ROUTE"):
            assert len(blocks)==1
            reply=json.dumps(dict(direct=False,reviewRequired=False))
        else:
            assert checks==2 and blocks[-1]["text"].startswith("You are Chief")
            with open("chief.jsonl","a") as out:
                print(json.dumps([sid,blocks]),file=out)
            reply="Checked"
        emit(method="session/update",params=dict(sessionId=sid,update=dict(sessionUpdate="agent_message_chunk",content=dict(type="text",text=reply))))
        result=dict(stopReason="end_turn")
    else:
        raise AssertionError(m)
    emit(id=r["id"],result=result)
"#;

struct Lab(PathBuf);
impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn setup() -> Result<(Lab, Shared, Value), String> {
    let lab = Lab(std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("ion-desktop-memory-{}", id())));
    fs::DirBuilder::new().mode(0o700).create(&lab.0).unwrap();
    let cwd = lab.0.join("workspace");
    fs::create_dir(&cwd).unwrap();
    let connection = json!({"cwd":cwd,"executable":"/usr/bin/python3","args":["-I","-B","-c",AGENT],"requestTimeoutSeconds":10});
    let mut d = Desktop::hybrid(&lab.0.join("profile"), connection, "upgrade")?;
    d.models = json!([{"id":"test","name":"Test","efforts":["low"]}]);
    let project = d.command("/api/project", &json!({"cwd":cwd}))?;
    Ok((lab, Arc::new(Mutex::new(d)), project))
}

fn admit(
    state: &Shared,
    project: &Value,
    prompt: &str,
    skip: bool,
) -> Result<(Value, crate::state::Run), String> {
    let (task, run) = {
        let mut d = state.lock().unwrap();
        let epoch = d.snapshot(None)["projects"][0]["admissionEpoch"].clone();
        d.send(state,&json!({"project":project,"prompt":prompt,"access":"approval","model":"test","effort":"low",
            "skipMemory":skip,"clientOperationId":format!("{}:{}",text(&epoch),id())}))?
    };
    Ok((task, run.expect("Fresh chat")))
}
fn submit(state: &Shared, project: &Value, prompt: &str, skip: bool) -> Reply {
    let (task, run) = admit(state, project, prompt, skip)?;
    let result = turns::execute(&run);
    run.finish(result.clone());
    assert_eq!(result?, "Checked");
    let d = state.lock().unwrap();
    let chat = &d.project(text(project))?["tasks"][0];
    assert_eq!(chat["id"], task);
    assert_eq!(chat["turns"][0]["status"], "done");
    Ok(task)
}

fn captured(lab: &Lab) {
    let raw = fs::read_to_string(lab.0.join("workspace/chief.jsonl")).unwrap();
    let calls: Vec<Value> = raw
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(calls.len(), 4);
    let mut ids = std::collections::HashSet::new();
    for (i, call) in calls.iter().enumerate() {
        assert!(ids.insert(call[0].as_str().unwrap()));
        let blocks = call[1].as_array().unwrap();
        assert_eq!(blocks.len(), if i == 1 { 3 } else { 1 });
        if i == 1 {
            assert_eq!(blocks[1]["text"], json!([DECISION]).to_string());
        }
        if i > 0 {
            assert!(!text(&blocks.last().unwrap()["text"]).contains(DECISION));
        }
    }
}

#[test]
fn desktop_learns_then_recalls_in_fresh_chat_and_honors_skip_and_off() -> Result<(), String> {
    let (lab, state, p) = setup()?;
    let read = || memory::manage(&state, &json!({"project":p,"read":true}));
    enable(&state, &p)?;
    let first = submit(&state, &p, DECISION, false)?;
    let learned = read()?;
    assert_eq!(learned["entries"][0]["text"], DECISION);
    assert_eq!(learned["entries"][0]["origin"], "user");
    let second = submit(&state, &p, "What is the convention?", false)?;
    assert_ne!(first, second);
    submit(&state, &p, "Use Vitest for this project.", true)?;
    assert_eq!(read()?["entries"], learned["entries"]);
    let off = memory::manage(&state, &json!({"project":p,"mode":"off"}))?;
    assert_eq!(off["mode"], "off");
    submit(&state, &p, "Use pnpm for this project.", false)?;
    assert_eq!(read()?["entries"], learned["entries"]);
    captured(&lab);
    Ok(())
}

fn enable(state: &Shared, p: &Value) -> Result<(), String> {
    let initial = memory::manage(state, &json!({"project":p,"read":true}))?;
    assert_eq!(initial["mode"], "off");
    let enabled = memory::manage(
        state,
        &json!({"project":p,"mode":"auto","files":false,"feedback":true,"share":true,"policyRevision":initial["policyRevision"]}),
    )?;
    assert_eq!(enabled["mode"], "auto");
    Ok(())
}

#[test]
fn failed_busy_off_blocks_the_admitted_chat_before_retry() -> Result<(), String> {
    let (lab, state, p) = setup()?;
    enable(&state, &p)?;
    submit(&state, &p, DECISION, false)?;
    let (_, run) = admit(&state, &p, "Use Vitest for this project.", false)?;
    let query_only = |value: bool| -> Result<(), String> {
        state
            .lock()
            .unwrap()
            .session()?
            .profile()
            .db
            .pragma_update(None, "query_only", value)
            .map_err(|e| e.to_string())
    };
    let off = || memory::manage(&state, &json!({"project":p,"mode":"off"}));
    query_only(true)?;
    let refused = off();
    query_only(false)?;
    assert!(refused.is_err());
    let paused = memory::manage(&state, &json!({"project":p,"read":true}))?;
    assert_eq!(paused["busy"], true);
    assert_eq!(paused["paused"], true);
    assert_eq!(paused["offFailed"], true);
    let result = turns::execute(&run)?;
    let saved = off()?;
    assert_eq!(saved["mode"], "off");
    assert_eq!(saved["busy"], true);
    assert_eq!(saved["offFailed"], false);
    run.finish(Ok(result));
    let after = memory::manage(&state, &json!({"project":p,"read":true}))?;
    assert_eq!(after["entries"], paused["entries"]);
    let raw = fs::read_to_string(lab.0.join("workspace/chief.jsonl")).unwrap();
    assert_eq!(raw.lines().count(), 2);
    let last: Value = serde_json::from_str(raw.lines().last().unwrap()).unwrap();
    assert_eq!(last[1].as_array().unwrap().len(), 1);
    assert!(!text(&last[1][0]["text"]).contains(DECISION));
    Ok(())
}

#[test]
fn future_projects_inherit_and_keep_notes_and_exclusions_after_restart() -> Result<(), String> {
    let (lab, state, first) = setup()?;
    enable(&state, &first)?;
    let other = lab.0.join("other/workspace");
    fs::create_dir_all(&other).unwrap();
    let second = state
        .lock()
        .unwrap()
        .command("/api/project", &json!({"cwd":other}))?;
    assert_ne!(first, second);
    let saved = memory::manage(
        &state,
        &json!({"project":first,"text":"First project only"}),
    )?;
    let entry = &saved["entries"][0];
    let read = |project: &Value| memory::manage(&state, &json!({"read":true,"project":project}));
    let (_, active) = admit(&state, &first, "Check the first workspace", false)?;
    assert_eq!(read(&first)?["busy"], true);
    let pristine = read(&second)?;
    assert_eq!(pristine["busy"], false);
    assert_eq!(pristine["mode"], "auto");
    assert_eq!(pristine["entries"], json!([]));
    assert!(
        memory::manage(
            &state,
            &json!({"project":second,"id":entry["id"],"revision":entry["revision"],"delete":true})
        )
        .is_err()
    );
    let retained = read(&first)?;
    assert_eq!(retained["mode"], "auto");
    assert_eq!(&retained["entries"][0], entry);
    let excluded = memory::manage(&state, &json!({"project":first,"exclude":true}))?;
    assert_eq!(excluded["excluded"], true);
    assert_eq!(read(&second)?["mode"], "auto");
    active.finish(Err("Test complete".into()));
    drop(active);
    memory::manage(&state, &json!({"project":first,"mode":"off"}))?;
    assert_eq!(read(&second)?["mode"], "off");
    enable(&state, &second)?;
    let state = reopen(&lab, state)?;
    let read = |project: &Value| memory::manage(&state, &json!({"read":true,"project":project}));
    let restored = read(&first)?;
    assert_eq!(restored["excluded"], true);
    assert_eq!(restored["entries"], saved["entries"]);
    assert_eq!(read(&second)?["paused"], false);
    assert!(memory::manage(&state, &json!({"project":first,"text":"blocked"})).is_err());
    assert!(
        memory::manage(
            &state,
            &json!({"project":first,"exclude":false,"policyRevision":excluded["policyRevision"]})
        )
        .is_err()
    );
    memory::manage(
        &state,
        &json!({"project":first,"exclude":false,"policyRevision":restored["policyRevision"]}),
    )?;
    memory::manage(&state, &json!({"project":first,"text":"allowed"}))?;
    assert_eq!(read(&second)?["entries"], json!([]));
    Ok(())
}

#[test]
fn desktop_preview_rechecks_department_and_revision_before_sharing() -> Result<(), String> {
    let (_lab, state, p) = setup()?;
    enable(&state, &p)?;
    let bot = state.lock().unwrap().project(text(&p))?["bots"][0]["id"].clone();
    let dept = state.lock().unwrap().command(
        "/api/department",
        &json!({"project":p,"name":"Testing","memberIds":[bot]}),
    )?;
    assert!(dept.is_string());
    let command = |mut data: Value| {
        data["project"] = p.clone();
        data["viewDepartment"] = dept.clone();
        memory::manage(&state, &data)
    };
    let first = command(json!({"text":"First note"}))?;
    let entry = &first["entries"][0];
    let select = |mut data: Value| {
        data["id"] = entry["id"].clone();
        data["revision"] = entry["revision"].clone();
        command(data)
    };
    let old = select(json!({"preview":true}))?;
    assert_eq!(old["text"], "First note");
    command(json!({"text":"Second note"}))?;
    assert!(select(json!({"confirmShare":old["preview"]})).is_err());
    let preview = select(json!({"preview":true}))?;
    select(json!({"confirmShare":preview["preview"]}))?;
    let pinned = select(json!({"pinned":true}))?;
    assert_eq!(pinned["entries"].as_array().unwrap().len(), 2);
    let note = &pinned["entries"][0];
    assert_eq!(note["pinned"], true);
    memory::manage(&state, &json!({"project":p,"mode":"off"}))?;
    command(json!({"delete":true,"id":note["id"],"revision":note["revision"]}))?;
    let shared = memory::manage(&state, &json!({"project":p,"read":true}))?;
    assert_eq!(shared["entries"][0]["text"], "First note");
    Ok(())
}

#[test]
fn settings_omit_note_bodies_and_recheck_the_account_on_confirmation() -> Result<(), String> {
    let (_lab, state, p) = setup()?;
    enable(&state, &p)?;
    memory::manage(&state, &json!({"project":p,"text":"Local only"}))?;
    let read = || memory::manage(&state, &json!({"project":p,"preferences":true,"read":true}));
    let prefs = read()?;
    assert!(prefs.get("entries").is_none() && prefs.get("undoRevision").is_none());
    let switch = |name: &str| {
        state.lock().unwrap().connection["args"][3] = json!(AGENT.replace("local@example", name))
    };
    switch("second@example");
    assert_eq!(read()?["paused"], true);
    let mut save = json!({"project":p,"preferences":true,"mode":"saved","share":true,"policyRevision":prefs["policyRevision"]});
    let token = memory::manage(&state, &save)?["confirmScope"].clone();
    assert!(token.is_string());
    save["confirmScope"] = token.clone();
    switch("third@example");
    let new_token = memory::manage(&state, &save)?["confirmScope"].clone();
    assert!(new_token.is_string() && token != new_token);
    assert_eq!(read()?["paused"], true);
    save["confirmScope"] = new_token;
    let confirmed = memory::manage(&state, &save)?;
    assert_eq!(confirmed["paused"], false);
    assert_eq!(confirmed["mode"], "saved");
    assert!(confirmed.get("entries").is_none());
    Ok(())
}

fn reopen(lab: &Lab, state: Shared) -> Result<Shared, String> {
    let (connection, account) = {
        let mut d = state.lock().unwrap();
        d.session()?.mark_clean()?;
        (d.connection.clone(), d.memory_account.clone())
    };
    drop(state);
    let mut desktop = Desktop::hybrid(&lab.0.join("profile"), connection, "1")?;
    desktop.memory_account = account;
    Ok(Arc::new(Mutex::new(desktop)))
}
