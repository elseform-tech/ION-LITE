#![cfg(unix)]
use ion_acp::{inspect, run};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

const SCRIPT: &str = r#"
import json,sys,time
case=sys.argv[1]
def read(): return json.loads(input())
def send(**msg): print(json.dumps(dict(jsonrpc="2.0",**msg)),flush=True)
def reply(result): send(id=req["id"],result=result)
def chunk(text):
    send(method="session/update",params=dict(sessionId="s",update=dict(sessionUpdate="agent_message_chunk",content=dict(type="text",text=text))))
req=read()
assert req["method"]=="initialize" and req["params"]["protocolVersion"]==1
resume=case.startswith("resume")
caps=dict(auth=dict(status={}),loadSession=case!="resume-only",sessionCapabilities=dict(options={}))
if resume: caps["sessionCapabilities"]["resume"]={}
reply(dict(protocolVersion=1,agentInfo=dict(name="fixture",version="1"),agentCapabilities=caps))
req=read()
if req["method"]=="auth/status":
    assert req["params"]=={}
    if case=="resume-warm":
        reply(dict(state="unknown"))
        req=read()
        assert req["method"]=="auth/status"
    reply(json.loads(sys.argv[2]))
    req=read()
assert req["method"]==("session/resume" if resume else "session/load" if case=="load" else "session/new")
p=req["params"]
if resume or case=="load": assert p["sessionId"]=="s"
assert p["mcpServers"]==[dict(name="ion",command="/bin/false",args=[],env=[])]
if resume: assert p["_meta"]["mcpStartupAwaitTimeoutMs"]==10000
opts={x["configId"]:x["value"] for x in p["configOptions"]}
assert opts==dict(model="m",reasoning_effort="low",mode="workspace-write")
if case=="resume-error":
    send(id=req["id"],error=dict(code=-32603,message="failed"))
    sys.exit(0)
if case in ("unsafe","resume-unsafe"): opts["mode"]="agent"
if case=="load": chunk("history")
result=dict(configOptions=[dict(id=k,currentValue=v) for k,v in opts.items()])
if case=="resume-wrong": result["sessionId"]="another"
elif not resume and case!="load": result["sessionId"]="s"
reply(result)
req=read()
assert req["method"]=="session/prompt" and req["params"]["sessionId"]=="s"
chunk("one")
if case=="cancel":
    assert read()["method"]=="session/cancel"
    open(sys.argv[2],"w").close()
    time.sleep(20)
send(id="question",method="session/request_permission",params=dict(sessionId="s",options=[dict(optionId="yes",kind="allow_once")]))
response=read()
assert response["id"]=="question"
if case=="late":
    assert read()["method"]=="session/cancel"
    with open(sys.argv[2],"x") as marker:
        marker.write(response["result"]["outcome"]["outcome"])
    sys.exit(0)
assert response["result"]["outcome"]["outcome"]==("cancelled" if case=="deny" else "selected")
chunk("two")
reply(dict(stopReason="end_turn"))
"#;
fn config(case: &str) -> Value {
    let mut c = json!({"executable":"/usr/bin/env","args":["python3","-c",SCRIPT,case],"cwd":std::env::temp_dir(),
        "model":"m","effort":"low","access":"approval","prompt":"test","mcpServers":[{"name":"ion","command":"/bin/false","args":[],"env":[]}]});
    if case == "load" || case.starts_with("resume") {
        c["sessionId"] = json!("s");
    }
    if case.starts_with("resume") {
        c["codexPath"] = json!("/bin/false");
    }
    c
}

#[test]
fn stream_and_authorize_once() {
    for case in ["new", "load", "resume", "resume-only", "deny"] {
        let mut events = vec![];
        let result=run(&config(case),&AtomicBool::new(false),&mut |e|{
            events.push(e["method"].clone());
            json!({"outcome":{"outcome":"selected","optionId":if case=="deny"{"unlisted"}else{"yes"}}})
        }).unwrap();
        assert_eq!(
            events,
            [
                "session/update",
                "session/request_permission",
                "session/update"
            ]
        );
        assert_eq!(
            result,
            json!({"sessionId":"s","text":"onetwo","stopReason":"end_turn"})
        );
    }
}
#[test]
fn rejects_invalid_setup_without_retrying_load() {
    for (case, expected) in [
        ("unsafe", "confirm mode"),
        ("resume-unsafe", "confirm mode"),
        ("resume-wrong", "Unexpected session identity"),
        ("resume-error", "session/resume failed"),
    ] {
        let err = run(&config(case), &AtomicBool::new(false), &mut |_| panic!()).unwrap_err();
        assert!(err.contains(expected), "{case}: {err}");
    }
}
#[test]
fn expired_approval_is_cancelled_at_the_peer() {
    let marker = std::env::temp_dir().join(format!("ion-acp-late-{}", std::process::id()));
    let mut c = config("late");
    c["requestTimeoutSeconds"] = json!(1);
    c["args"].as_array_mut().unwrap().push(json!(marker));
    let reply = ion_acp::run_when_ready(
        &c,
        &AtomicBool::new(false),
        || Ok(true),
        &mut |event, deadline| {
            if event["method"] == "session/request_permission" {
                let remaining = deadline.saturating_duration_since(Instant::now());
                assert!(remaining <= std::time::Duration::from_secs(1));
                std::thread::sleep(remaining + std::time::Duration::from_millis(50));
            }
            json!({"outcome":{"outcome":"selected","optionId":"yes"}})
        },
    );
    assert_eq!(reply.unwrap_err(), "ACP timeout at session/prompt");
    let observed = std::fs::read_to_string(&marker).unwrap();
    std::fs::remove_file(marker).unwrap();
    assert_eq!(observed, "cancelled");
}

#[test]
fn sends_cancel_before_reaping() {
    let marker = std::env::temp_dir().join(format!("ion-acp-cancel-{}", std::process::id()));
    let mut c = config("cancel");
    c["args"].as_array_mut().unwrap().push(json!(marker));
    let flag = AtomicBool::new(false);
    let start = Instant::now();
    assert_eq!(
        run(&c, &flag, &mut |_| {
            flag.store(true, Ordering::Release);
            Value::Null
        })
        .unwrap_err(),
        "Cancelled"
    );
    assert!(start.elapsed().as_secs() < 5);
    std::fs::remove_file(marker).unwrap();
}
#[test]
#[ignore = "set ION_TEST_ADAPTER and run with isolated HOME"]
fn inspect_adapter() {
    let info=inspect(&json!({"executable":std::env::var("ION_TEST_ADAPTER").unwrap(),"cwd":std::env::current_dir().unwrap()})).unwrap();
    assert_eq!(info["agentInfo"]["version"], "2.16.1");
    assert_eq!(info["agentCapabilities"]["loadSession"], true);
}

#[test]
fn catalog_uses_only_trusted_overrides_and_empty_servers() {
    let mut c = config("catalog");
    c["codexPath"] = json!("/bin/false");
    c["codexConfig"] = json!({"features":{"multi_agent":false}});
    c["args"][2] = json!(
        r#"
import os,json
assert os.environ["CODEX_PATH"]=="/bin/false"
assert json.loads(os.environ["CODEX_CONFIG"])=={"features":{"multi_agent":False}}
for method in ["initialize","session/new"]:
    r=json.loads(input())
    assert r["method"]==method
    if method=="session/new": assert r["params"]["mcpServers"]==[]
    print(json.dumps(dict(jsonrpc="2.0",id=r["id"],result=dict(protocolVersion=1) if method=="initialize" else dict(configOptions=[]))),flush=True)
"#
    );
    assert_eq!(ion_acp::catalog(&c).unwrap(), json!({"configOptions":[]}));
    c["codexConfig"] = json!("invalid");
    assert!(ion_acp::catalog(&c).is_err());
}

#[test]
fn bound_sessions_require_the_same_single_active_account() {
    let execute = |case: &str, status: Value, scope: Value| {
        let mut c = config(case);
        c["bindAccount"] = json!(true);
        c["args"]
            .as_array_mut()
            .unwrap()
            .push(json!(status.to_string()));
        c["accountScope"] = scope;
        run(
            &c,
            &AtomicBool::new(false),
            &mut |_| json!({"outcome":{"outcome":"selected","optionId":"yes"}}),
        )
    };
    let account = json!({"active":true,"email":"a@example.invalid","organization":"example-team"});
    let status = json!({"state":"authenticated","accounts":[account,{"active":false}]});
    let fresh = execute("new", status.clone(), Value::Null).unwrap();
    let scope = fresh["accountScope"].clone();
    assert_eq!(scope.as_str().unwrap().len(), 64);
    assert!(!fresh.to_string().contains("example"));
    assert_eq!(
        execute("new", status.clone(), scope.clone()).unwrap(),
        fresh
    );
    assert!(execute("new", status.clone(), json!("other")).is_err());
    for method in ["load", "resume", "resume-warm"] {
        assert_eq!(
            execute(method, status.clone(), scope.clone()).unwrap(),
            fresh
        );
        assert!(execute(method, status.clone(), Value::Null).is_err());
        for key in ["organization", "email"] {
            let mut changed = status.clone();
            changed["accounts"][0][key] = json!("changed");
            assert!(execute(method, changed, scope.clone())
                .unwrap_err()
                .contains("original ACP account"));
        }
    }
    for unknown in [
        json!({"state":"authenticated","accounts":[account,account]}),
        json!({"state":"unauthenticated","accounts":[account]}),
        json!({"state":"authenticated","accounts":[{"active":true}]}),
    ] {
        assert!(execute("new", unknown.clone(), scope.clone()).is_err());
        assert!(execute("new", unknown.clone(), Value::Null)
            .unwrap()
            .get("accountScope")
            .is_none());
        assert!(execute("load", unknown, Value::Null)
            .unwrap_err()
            .contains("original ACP account"));
    }
}
