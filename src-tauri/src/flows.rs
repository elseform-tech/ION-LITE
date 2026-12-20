// Build the stdio helper with cargo build -p ion-lite before running these tests.
use crate::{connection, state::*, turns};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

struct Profile(PathBuf);
impl Drop for Profile {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn fixture() -> (Profile, Shared, Value) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let nonce = id();
    let dir = std::env::temp_dir().join(format!("ion-flow-{nonce}"));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let home = Profile(dir);
    let cwd = home.0.join("work");
    fs::create_dir(&cwd).unwrap();
    fs::write(cwd.join(".ion-fixture"), &nonce).unwrap();
    fs::write(cwd.join("badge.txt"), "fixture badge").unwrap();
    let config = json!({"cwd":cwd,"executable":root.join("tests/fixtures/agent.mjs"),"args":[nonce],
        "helper":root.join("target/debug/ion-lite")});
    let state = Arc::new(Mutex::new(Desktop::open(&home.0, config.clone()).unwrap()));
    connection::setup(&state, "status", None, || unreachable!()).unwrap();
    let project = state
        .lock()
        .unwrap()
        .command("/api/project", &json!({"cwd":cwd}))
        .unwrap();
    (home, state, project)
}

#[cfg(debug_assertions)]
#[test]
fn migrated_chat_checks_account_before_routing_or_resuming() {
    let (lab, original, project) = fixture();
    let task = {
        let mut d = original.lock().unwrap();
        let task = d
            .command(
                "/api/turn",
                &json!({"project":project,"prompt":"Legacy question","access":"approval"}),
            )
            .unwrap();
        let run = Run::begin(&original, &mut d, text(&project), text(&task)).unwrap();
        drop(d);
        run.finish(Ok(json!("Legacy answer")));
        task
    };
    let mut config = original.lock().unwrap().connection.clone();
    let models = original.lock().unwrap().models.clone();
    drop(original);
    config["args"]
        .as_array_mut()
        .unwrap()
        .push(json!("--account"));
    let root = lab.0.canonicalize().unwrap();
    let source = root.join("closed.sqlite3");
    fs::copy(root.join("v2/ion.sqlite3"), &source).unwrap();
    let home = root.join("profile");
    fs::DirBuilder::new().mode(0o700).create(&home).unwrap();
    let open = || {
        let mut d = Desktop::migrated(&home, config.clone(), &source).unwrap();
        d.models = models.clone();
        Arc::new(Mutex::new(d))
    };
    let account = root.join("work/account");
    let log = root.join("work/routing.log");
    let mut ordinal = 0;
    let mut send = |app: &Shared, task: &Value, prompt: &str| {
        ordinal += 1;
        let mut d = app.lock().unwrap();
        let epoch = d.snapshot(None)["projects"][0]["admissionEpoch"].clone();
        let access = if d.full.contains(text(task)) {
            "full"
        } else {
            "approval"
        };
        let req = json!({"project":project,"task":task,"prompt":prompt,"access":access,
            "clientOperationId":format!("{}:{}",text(&epoch),id())});
        let (task, run) = d
            .send(app, &req)
            .unwrap_or_else(|_| panic!("Migrated chat send {ordinal} refused"));
        drop(d);
        let run = run.unwrap();
        let answer = turns::execute(&run);
        run.finish(answer.clone());
        (task, answer)
    };
    fs::write(&account, "alice").unwrap();
    let app = open();
    let (_, answer) = send(&app, &task, "Private first question");
    answer.unwrap();
    send(&app, &task, "Second question").1.unwrap();
    send(&app, &task, "Router failure probe").1.unwrap();
    let trace = fs::read_to_string(&log).unwrap();
    assert!(trace.contains("session/load") && !trace.contains("Legacy question"));
    fs::write(&log, "").unwrap();
    fs::write(&account, "bob").unwrap();
    app.lock().unwrap().full.insert(text(&task).to_owned());
    let err = send(&app, &task, "Do not transmit this").1.unwrap_err();
    assert!(err.contains("original ACP account"), "{err}");
    assert!(!app.lock().unwrap().full.contains(text(&task)));
    let retry = send(&app, &task, "Still private").1.unwrap_err();
    assert_eq!(retry, ion_acp::ACCOUNT_UNVERIFIED);
    assert!(!app.lock().unwrap().full.contains(text(&task)));
    let live = app.lock().unwrap().snapshot(None);
    assert_eq!(
        live["projects"][0]["tasks"][0]["turns"][5]["error"],
        "account_unverified"
    );
    let trace = fs::read_to_string(&log).unwrap();
    assert!(
        trace.contains("auth bob") && trace.lines().all(|l| l == "auth bob"),
        "{trace}"
    );
    drop(app);
    for _ in 0..2 {
        let app = open();
        let page = app
            .lock()
            .unwrap()
            .command("/api/history", &json!({"project":project,"task":task}))
            .unwrap();
        assert_eq!(page["turns"][0]["text"], "Legacy answer");
        assert_eq!(page["turns"][1]["prompt"], "Private first question");
        assert_eq!(page["turns"][3]["status"], "done");
        for i in [4, 5] {
            assert_eq!(page["turns"][i]["status"], "failed");
            assert_eq!(page["turns"][i]["error"], "account_unverified");
        }
        assert_eq!(fs::read_to_string(&log).unwrap(), trace);
    }
    let app = open();
    send(&app, &task, "Fresh question").1.unwrap();
    let trace = fs::read_to_string(log).unwrap();
    assert!(trace.contains("Fresh question") && !trace.contains("session/load"));
    for prior in [
        "Legacy question",
        "Legacy answer",
        "Private first question",
        "Second question",
        "Router failure probe",
        "Do not transmit this",
        "Still private",
    ] {
        assert!(!trace.contains(prior));
    }
}

fn workflow(prompt: &str, access: &str, decision: Option<&str>) -> Value {
    run_workflow(fixture(), prompt, access, decision)
}

fn run_workflow(
    (home, state, project): (Profile, Shared, Value),
    prompt: &str,
    access: &str,
    decision: Option<&str>,
) -> Value {
    let cwd = home.0.join("work");
    let config = state.lock().unwrap().connection.clone();
    let run = {
        let mut d = state.lock().unwrap();
        let task = d
            .command(
                "/api/turn",
                &json!({"project":project,"prompt":prompt,"access":access}),
            )
            .unwrap();
        Run::begin(&state, &mut d, text(&project), text(&task)).unwrap()
    };
    let project = run.project.clone();
    let turn = run.turn.clone();
    let task = run.task.clone();
    let worker = thread::spawn(move || run.finish(turns::execute(&run)));
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut acted = false;
    while !worker.is_finished() {
        {
            let mut d = state.lock().unwrap();
            if Instant::now() >= deadline {
                let _ = d.cancel(&project);
                drop(d);
                worker.join().unwrap();
                panic!("Timed out while running {prompt}");
            }
            if !acted && let Some(action) = decision {
                let p = &d.snapshot(None)["projects"][0];
                if action == "stop" && p["tasks"][0]["turns"][0]["text"] == "Waiting" {
                    d.command("/api/stop", &json!({"project":project,"turn":turn}))
                        .unwrap();
                    acted = true;
                } else if !p["request"].is_null() {
                    let request = &p["request"];
                    if access == "full" {
                        assert_eq!(request["kind"], "full");
                        assert_eq!(request["cwd"], p["cwd"]);
                        assert!(!d.full.contains(&task));
                    } else if action == "answer" {
                        assert_eq!(request["kind"], "question");
                        assert_eq!(request["questions"][0]["question"], "Which channel?");
                    } else {
                        assert!(!cwd.join("approved.txt").exists());
                        assert_eq!(request["command"], "/bin/cp -n badge.txt approved.txt");
                        for invalid in [
                            json!("allow_always"),
                            json!(["accept", "decline"]),
                            json!(true),
                        ] {
                            let data =
                                json!({"project":project,"id":request["id"],"decision":invalid});
                            assert!(d.command("/api/decision", &data).is_err());
                            assert_eq!(d.snapshot(None)["projects"][0]["request"], *request);
                        }
                    }
                    let mut data = json!({"project":project,"id":request["id"],"decision":action});
                    if action == "answer" {
                        data["answers"] = json!({"answer":{"answers":["Pilot"]}});
                    }
                    d.command("/api/decision", &data).unwrap();
                    assert!(d.command("/api/decision", &data).is_err());
                    acted = true;
                }
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    worker.join().unwrap();
    assert_eq!(acted, decision.is_some());
    let saved = {
        let mut d = state.lock().unwrap();
        assert!(d.runs.is_empty());
        assert_eq!(
            d.full.contains(&task),
            access == "full" && decision == Some("accept")
        );
        assert!(d.snapshot(None)["projects"][0]["request"].is_null());
        d.projects.clone()
    };
    drop(Arc::into_inner(state).expect("A background task retained the desktop"));
    let mut reopened = Desktop::open(&home.0, config).unwrap();
    assert_eq!(reopened.projects, saved);
    assert!(reopened.full.is_empty());
    let snapshot = reopened.snapshot(None);
    let p = &snapshot["projects"][0];
    assert!(p["request"].is_null());
    assert!(p["tasks"][0]["threads"].is_null());
    let result = &p["tasks"][0]["turns"][0];
    assert_eq!(result["id"], turn);
    if decision == Some("accept") && access == "approval" {
        assert_eq!(
            fs::read_to_string(cwd.join("approved.txt")).unwrap(),
            "fixture badge"
        );
    } else {
        assert!(!cwd.join("approved.txt").try_exists().unwrap());
    }
    if prompt.contains("dispatch write") {
        assert_eq!(
            fs::read_to_string(cwd.join("release.txt")).unwrap(),
            prompt.split_whitespace().last().unwrap()
        );
    } else {
        assert!(!cwd.join("release.txt").try_exists().unwrap());
    }
    result.clone()
}

#[test]
fn pinned_direct_edit_discards_unprompted_coordinator() {
    let turn = pinned_routing("Test pinned edit", false);
    assert_eq!(turn["status"], "done");
    assert_eq!(turn["text"], "Direct edit selected");
}

#[test]
fn pinned_edit_survives_failed_coordinator_setup() {
    let turn = pinned_routing("Test pinned setup failure", false);
    assert_eq!(turn["status"], "done");
    assert_eq!(turn["text"], "Direct edit selected");
}

#[test]
fn pinned_review_requirement_overrides_direct_and_survives_restart() {
    let turn = pinned_routing("Test pinned review", true);
    assert_eq!(turn["status"], "partial");
    assert_eq!(turn["text"], "No review supplied");
}

fn pinned_routing(prompt: &str, review: bool) -> Value {
    let (home, state, project) = fixture();
    let cwd = home.0.join("work").canonicalize().unwrap();
    if prompt == "Test pinned setup failure" {
        fs::write(cwd.join("fail-setup"), "").unwrap();
    }
    let run = {
        let mut d = state.lock().unwrap();
        d.connection["codexPath"] = json!(cwd.join("fixture-codex"));
        let data = json!({"project":project,"prompt":prompt,"access":"approval",
            "model":"gpt-6.3-sol","effort":"high"});
        let task = d.command("/api/turn", &data).unwrap();
        Run::begin(&state, &mut d, text(&project), text(&task)).unwrap()
    };
    run.finish(turns::execute(&run));
    drop(run);
    let desktop = Arc::into_inner(state).unwrap().into_inner().unwrap();
    let config = desktop.connection.clone();
    drop(desktop);
    let reopened = Desktop::open(&home.0, config).unwrap();
    let turn = &reopened.projects[0]["tasks"][0]["turns"][0];
    assert_eq!(turn["reviewRequired"], review, "{turn}");
    assert_eq!(turn["direct"], !review);
    assert_eq!(turn["jobs"], json!([]));
    let log = fs::read_to_string(cwd.join("routing.log")).unwrap();
    let mut actual: Vec<_> = log.lines().collect();
    let mut expected = vec![
        "launch",
        "launch",
        "prepare router read-only gpt-6.3-sol low",
        "prepare chief read-only gpt-6.3-sol high",
        "prompt router read-only",
    ];
    if review {
        expected.push("prompt chief read-only");
    } else {
        expected.extend([
            "launch",
            "prepare chief workspace-write gpt-6.3-sol high",
            "prompt chief workspace-write",
        ]);
    }
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
    turn.clone()
}

#[test]
fn one_time_permissions() {
    for (decision, answer) in [("decline", "Denied"), ("accept", "Approved")] {
        let turn = workflow("Test approval", "approval", Some(decision));
        assert_eq!(turn["status"], "done", "{turn}");
        assert_eq!(turn["text"], answer);
        assert_eq!(turn["activity"][0]["decision"], decision);
        assert_eq!(
            turn["activity"][0]["status"],
            if decision == "accept" {
                "authorized"
            } else {
                "declined"
            }
        );
    }
}

#[test]
fn stop_streaming_turn() {
    let turn = workflow("Test stop", "approval", Some("stop"));
    assert_eq!(turn["status"], "stopped", "{turn}");
}

#[test]
fn named_dispatch_retry_through_stdio_creates_one_job() {
    let turn = workflow("@Engineering Test dispatch", "approval", None);
    assert_eq!(turn["status"], "done", "{turn}");
    assert_eq!(turn["text"], "Dispatch complete");
    assert_eq!(turn["mentions"][0]["id"], "engineering");
    assert_eq!(list(&turn["jobs"]).len(), 1);
    let job = &turn["jobs"][0];
    assert_eq!(job["botId"], "engineering");
    assert_eq!(job["readOnly"], true);
    assert_eq!(job["status"], "done");
    assert_eq!(job["text"], "Counted archives", "{job}");
}

#[test]
fn temporary_department_through_stdio_retains_both_members_after_restart() {
    let turn = workflow("Test temporary department", "approval", None);
    assert_eq!(turn["status"], "done", "{turn}");
    let jobs = list(&turn["jobs"]);
    assert_eq!(jobs.len(), 2);
    let group = json!({"id":"temp:localization","name":"Localization",
        "description":"Check translations","temporary":true});
    for (id, name) in [("temp:french", "French"), ("temp:spanish", "Spanish")] {
        let job = jobs.iter().find(|job| job["botId"] == id).unwrap();
        assert_eq!(job["name"], name);
        assert_eq!(job["temporary"], true);
        assert_eq!(job["department"], group);
        assert_eq!(job["status"], "done");
        assert_eq!(job["text"], format!("Checked {name}"));
    }
}

#[test]
fn temporary_department_without_prefix_is_partial_without_jobs() {
    let turn = workflow("Test temporary department missing prefix", "approval", None);
    assert_eq!(turn["status"], "partial", "{turn}");
    assert_eq!(turn["text"], "Invalid department rejected");
    assert!(!text(&turn["dispatchError"]).is_empty());
    assert_eq!(turn["jobs"], json!([]));
}

#[test]
fn full_access_requires_confirmation_and_expires_on_restart() {
    let declined = workflow("Count files", "full", Some("decline"));
    assert_eq!(declined["status"], "stopped");
    assert_eq!(declined["text"], "");
    assert!(list(&declined["jobs"]).is_empty());
    let approved = workflow("Count files", "full", Some("accept"));
    assert_eq!(approved["status"], "done", "{approved}");
    assert_eq!(approved["text"], "Counted archives");
}

#[test]
fn read_only_worker_cannot_copy() {
    let turn = workflow("@Engineering Test dispatch copy", "approval", None);
    assert_eq!(turn["status"], "done", "{turn}");
    let job = &turn["jobs"][0];
    assert_eq!(job["readOnly"], true);
    assert_eq!(job["text"], "Denied");
}

#[test]
fn independent_review_reads_worker_output() {
    for (contents, verdict, status) in [("ready", "pass", "done"), ("draft", "changes", "partial")]
    {
        let turn = workflow(
            &format!("@Engineering Test dispatch write {contents}"),
            "approval",
            None,
        );
        assert_eq!(turn["status"], status, "{turn}");
        assert_eq!(turn["reviewState"], verdict);
        let jobs = list(&turn["jobs"]);
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0]["botId"], "engineering");
        assert_eq!(jobs[0]["readOnly"], false);
        assert_eq!(jobs[0]["status"], "done");
        assert_eq!(jobs[1]["botId"], "qa");
        assert_eq!(jobs[1]["review"], true);
        assert_eq!(jobs[1]["readOnly"], true);
        assert_eq!(
            jobs[1]["reviewSummary"],
            format!("Read release.txt: {contents}")
        );
    }
}

#[test]
fn question_returns_answer_over_mcp() {
    let turn = workflow("Test question", "approval", Some("answer"));
    assert_eq!(turn["status"], "done", "{turn}");
    assert_eq!(turn["text"], "Pilot");
}

#[test]
fn failed_turn_insert_never_launches_and_retry_commits_once() {
    let (home, state, project) = fixture();
    let sql = |statement: &str| {
        let output = Command::new("sqlite3")
            .arg("-batch")
            .arg("-init")
            .arg("/dev/null")
            .arg(home.0.join("v2/ion.sqlite3"))
            .arg(statement)
            .output()
            .expect("SQLite CLI required for fault injection");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    let launches = home.0.join("work/launches");
    let mut d = state.lock().unwrap();
    // Count actual ACP subprocess starts after catalog discovery.
    let agent = d.connection["executable"].clone();
    d.connection["executable"] = json!("/bin/sh");
    d.connection["args"] = json!([
        "-c",
        r#"echo launch >> launches; exec "$@""#,
        "fixture",
        agent
    ]);
    let config = d.connection.clone();
    let before = d.projects.clone();
    drop(d);
    let submit = || -> Result<Run, String> {
        let mut d = state.lock().unwrap();
        let task = d.command(
            "/api/turn",
            &json!({"project":project,"prompt":"Count files"}),
        )?;
        Run::begin(&state, &mut d, text(&project), text(&task))
    };
    sql(
        "CREATE TRIGGER fail_turn BEFORE INSERT ON turns BEGIN SELECT RAISE(ABORT,'fixture write failure'); END;",
    );
    let error = submit().err().unwrap();
    assert_eq!(
        error,
        "Could not save Ion history. Check disk space and permissions."
    );
    {
        let mut d = state.lock().unwrap();
        assert!(d.runs.is_empty());
        assert_eq!(d.projects, before);
        assert_eq!(d.snapshot(None)["saveError"], error);
    }
    assert_eq!(
        sql("SELECT count(*) FROM tasks; SELECT count(*) FROM turns;"),
        "0\n0\n"
    );
    assert!(!launches.try_exists().unwrap());

    sql("DROP TRIGGER fail_turn;");
    let run = submit().unwrap();
    assert!(state.lock().unwrap().snapshot(None)["saveError"].is_null());
    run.finish(turns::execute(&run));
    assert_eq!(
        fs::read_to_string(launches).unwrap(),
        "launch\nlaunch\n",
        "one router and one Chief"
    );
    drop(run);
    drop(Arc::into_inner(state).expect("A background task retained the desktop"));
    let reopened = Desktop::open(&home.0, config).unwrap();
    let tasks = list(&reopened.projects[0]["tasks"]);
    assert_eq!(tasks.len(), 1);
    let turns = list(&tasks[0]["turns"]);
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0]["status"], "done", "{}", turns[0]);
    assert_eq!(turns[0]["text"], "Counted archives");
}

#[test]
fn ambiguous_or_persistent_permission_options_fail_closed() {
    // Change only the offered options on the fixture's outbound JSON-RPC frame.
    let shim = r#"
        const write = process.stdout.write.bind(process.stdout)
        process.stdout.write = line => {
            const frame = JSON.parse(line)
            if (frame.method === 'session/request_permission') {
                const [allow, deny] = frame.params.options
                if (process.argv[3] === 'duplicate') deny.optionId = allow.optionId
                else allow.kind = 'allow_always'
            }
            return write(JSON.stringify(frame) + '\n')
        }
        await import(process.argv[1])
    "#;
    for variant in ["duplicate", "persistent"] {
        let f = fixture();
        {
            let mut d = f.1.lock().unwrap();
            let c = &mut d.connection;
            c["args"] = json!([
                "node",
                "--input-type=module",
                "-e",
                shim,
                c["executable"],
                c["args"][0],
                variant
            ]);
            c["executable"] = json!("/usr/bin/env");
        }
        let turn = run_workflow(f, "Test approval", "approval", None);
        assert_eq!(turn["status"], "done", "{variant}: {turn}");
        assert_eq!(turn["text"], "Denied");
        assert_eq!(turn["activity"][0]["decision"], "decline");
    }
}

#[test]
fn stream_snapshots_coalesce_and_reset_at_durable_boundaries() {
    let (_home, state, project) = fixture();
    let older = json!({"id":"prior","status":"done","text":"Earlier answer","jobs":[]});
    let run = {
        let mut d = state.lock().unwrap();
        let mut next = d.projects.clone();
        next[0]["tasks"] = json!([{
            "id":"chat", "threads":{"chief":"private-session"},
            "nativeThreads":{"chief":"private-native"}, "sessionBindings":{"chief":"private-binding"},
            "turns":[older,{"id":"head","status":"working","text":"","jobs":[]}]
        }]);
        d.commit(next).unwrap();
        Run::begin(&state, &mut d, text(&project), "chat").unwrap()
    };
    let snapshot = |tag| {
        let value = state.lock().unwrap().snapshot(tag);
        assert!(!value.to_string().contains("private-"));
        value
    };
    let full = snapshot(None);
    for key in ["threads", "nativeThreads", "sessionBindings"] {
        assert!(full["projects"][0]["tasks"][0].get(key).is_none());
    }
    let tag = |v: &Value| Some(text(&v["version"]).to_owned());
    assert_eq!(snapshot(tag(&full)), Value::Null);
    for chunk in ["First", "First and second"] {
        run.change(false, |task| {
            last(task)["text"] = json!(chunk);
            Ok(())
        })
        .unwrap();
    }
    // Skip the first notification. A single replacement must reconstruct the latest head.
    let delta = snapshot(tag(&full));
    let updates = list(&delta["projects"]["updates"]);
    assert_eq!(updates.len(), 1);
    let mut rebuilt = full["projects"].clone();
    rebuilt[0]["tasks"][0]["turns"][1]["text"] = json!("First and second");
    assert_eq!(
        updates[0],
        json!({"project":project,"turn":rebuilt[0]["tasks"][0]["turns"][1],"request":null})
    );
    for invalid in [
        None,
        Some("invalid".into()),
        Some("0".into()),
        Some(u64::MAX.to_string()),
    ] {
        assert_eq!(snapshot(invalid)["projects"], rebuilt);
    }
    for durable in [false, true] {
        assert!(
            run.change(durable, |task| {
                last(task)["text"] = json!("must not publish");
                Err("rejected".into())
            })
            .is_err()
        );
        assert_eq!(snapshot(tag(&delta)), Value::Null);
        assert_eq!(snapshot(None)["projects"], rebuilt);
    }
    run.change(true, |task| {
        task["threads"]["worker"] = json!("private-worker");
        last(task)["text"] = json!("Saved");
        Ok(())
    })
    .unwrap();
    {
        let d = state.lock().unwrap();
        assert_eq!(d.store.load().unwrap(), d.projects);
        let task = &d.projects[0]["tasks"][0];
        assert_eq!(task["threads"]["worker"], "private-worker");
        assert_eq!(task["threads"]["chief"], "private-session");
        assert_eq!(task["sessionBindings"]["chief"], "private-binding");
    }
    let saved = snapshot(tag(&delta));
    let turns = &saved["projects"][0]["tasks"][0]["turns"];
    assert_eq!(turns[0], older);
    assert_eq!(turns[1]["text"], "Saved");
    assert_eq!(snapshot(tag(&full)), saved);
    state.lock().unwrap().cancel(&run.project).unwrap();
    run.finish(Err("cancelled".into()));
    let stopped = snapshot(tag(&saved));
    assert_eq!(
        stopped["projects"][0]["tasks"][0]["turns"][1]["status"],
        "stopped"
    );
    for durable in [false, true] {
        assert!(
            run.change(durable, |_| panic!("late callback ran"))
                .is_err()
        );
    }
    assert_eq!(snapshot(tag(&stopped)), Value::Null);
    assert_eq!(snapshot(None), stopped);
    assert_eq!(
        state.lock().unwrap().store.load().unwrap()[0]["tasks"][0]["turns"],
        stopped["projects"][0]["tasks"][0]["turns"]
    );
}

#[test]
fn failed_active_save_keeps_published_task_and_history() {
    let (_home, state, project) = fixture();
    let run = {
        let mut d = state.lock().unwrap();
        let task = d
            .command(
                "/api/turn",
                &json!({"project":project,"prompt":"test","access":"approval"}),
            )
            .unwrap();
        Run::begin(&state, &mut d, text(&project), text(&task)).unwrap()
    };
    let before = state.lock().unwrap().projects.clone();
    assert!(
        run.change(true, |task| {
            task["threads"] = json!({"chief":"unsaved"});
            last(task)["jobs"] = json!([{"id":"duplicate"},{"id":"duplicate"}]);
            Ok(())
        })
        .is_err()
    );
    let d = state.lock().unwrap();
    assert!(run.stopped() && d.failure.is_some());
    assert_eq!(d.projects, before);
    assert_eq!(d.store.load().unwrap(), before);
}

#[test]
fn progress_is_separate_from_the_final_answer() {
    let turn = workflow("Test progress", "approval", None);
    assert_eq!(turn["messages"][0]["text"], "Counting");
    assert_eq!(turn["text"], "Counted archives");
}
