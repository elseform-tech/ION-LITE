use super::{run, tests::*};
use ion_storage::v3::turns::Outcome;
use serde_json::{Value, json};
use std::{
    fs,
    sync::atomic::AtomicBool,
    thread,
    time::{Duration, Instant},
};

fn send(lab: &Lab, job: Option<&str>) -> Result<Value, String> {
    let plan = lab
        .session
        .lock()
        .unwrap()
        .prepare_delivery("turn", job, &lab.scope, None, 1100)?;
    run(
        &lab.session,
        &lab.connection,
        &lab.account,
        plan,
        &AtomicBool::new(false),
        &mut |_, _| {
            assert!(lab.session.try_lock().is_ok(), "Streaming held the writer");
            Value::Null
        },
    )
}

fn prompts(lab: &Lab) -> Vec<Value> {
    requests(lab)
        .into_iter()
        .filter(|r| r["method"] == "session/prompt")
        .collect()
}

fn plain(frame: &Value, prompt: &str) {
    assert_eq!(
        frame["params"]["prompt"],
        json!([{"type":"text","text":prompt}])
    );
}

const DECISION: &str = "Use npm for this project.";
const NOTE: &str = "Use the local fixtures.";

fn paused_worker(lab: &Lab, id: &str) -> Result<(), String> {
    fs::write(lab.root.join("pause"), "").unwrap();
    thread::scope(|scope| {
        let worker = scope.spawn(|| send(lab, Some(id)));
        let start = Instant::now();
        while !lab.root.join("paused").exists() {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "Peer never received session/new"
            );
            thread::sleep(Duration::from_millis(10));
        }
        let mut s = lab.session.try_lock().expect("ACP setup held the writer");
        s.off("p")?;
        s.configure("p", &lab.scope, false, true, true)?;
        drop(s);
        fs::remove_file(lab.root.join("pause")).unwrap();
        worker.join().unwrap()?;
        Ok(())
    })
}

#[test]
fn off_during_acp_setup_revokes_worker_retry_and_learning() -> Result<(), String> {
    let lab = Lab::new()?;
    lab.session
        .lock()
        .unwrap()
        .configure("p", &lab.scope, false, true, true)?;
    save(&lab, None, "pref.shared", NOTE, 20)?;
    save(&lab, Some("d"), "pref.secret", "Private", 21)?;
    start(&lab, "turn", DECISION, false)?;
    send(&lab, None)?;
    let id = worker(&lab)?;
    paused_worker(&lab, &id)?;
    send(&lab, Some(&id))?;
    let frames = prompts(&lab);
    assert_eq!(frames.len(), 3);
    check(&frames[0], DECISION, &[NOTE]);
    plain(&frames[1], WORK);
    plain(&frames[2], WORK);
    let mut s = lab.session.lock().unwrap();
    let running = json!({"id":"turn","jobs":[{"id":id,"status":"working"}]});
    let done = json!({"id":"turn","jobs":[{"id":id,"status":"done","text":"Checked"}]});
    s.update(&running, &done, None, 1200)?;
    s.finish("turn", 1201, Outcome::Done, Some("Checked"), &lab.scope)?;
    assert_eq!(
        s.effective_rule("p", &lab.scope, None, "package.manager", None, 1300)?,
        None
    );
    Ok(())
}

#[test]
fn changes_during_setup_stop_before_the_first_prompt() -> Result<(), String> {
    for flag in ["switch", "mode-change", "account"] {
        let lab = Lab::new()?;
        save(&lab, None, "pref.shared", NOTE, 20)?;
        begin(&lab)?;
        fs::write(lab.root.join(flag), "another@example.invalid").unwrap();
        assert_eq!(send(&lab, None).unwrap_err(), ion_acp::ACCOUNT_UNVERIFIED);
        assert!(prompts(&lab).is_empty());
    }
    Ok(())
}

#[test]
fn skipped_chief_and_worker_receive_only_the_assignment() -> Result<(), String> {
    let lab = Lab::new()?;
    save(&lab, None, "pref.shared", NOTE, 20)?;
    save(&lab, Some("d"), "pref.secret", "Private", 21)?;
    start(&lab, "turn", PROMPT, true)?;
    send(&lab, None)?;
    let job = worker(&lab)?;
    send(&lab, Some(&job))?;
    let frames = prompts(&lab);
    assert_eq!(frames.len(), 2);
    plain(&frames[0], PROMPT);
    plain(&frames[1], WORK);
    Ok(())
}

#[test]
fn fresh_chat_delivers_only_verified_learned_decision() -> Result<(), String> {
    let lab = Lab::new()?;
    lab.session
        .lock()
        .unwrap()
        .configure("p", &lab.scope, false, true, true)?;
    start(&lab, "prior", DECISION, false)?;
    lab.session.lock().unwrap().finish(
        "prior",
        1002,
        Outcome::Done,
        Some("Use Yarn for this project."),
        &lab.scope,
    )?;
    begin(&lab)?;
    send(&lab, None)?;
    let frames = prompts(&lab);
    assert_eq!(frames.len(), 1);
    check(&frames[0], PROMPT, &[DECISION]);
    Ok(())
}

#[test]
fn temporary_and_review_assignments_are_plain_even_with_matching_members() -> Result<(), String> {
    let lab = Lab::new()?;
    save(&lab, None, "pref.shared", NOTE, 20)?;
    save(&lab, Some("d"), "pref.secret", "Private", 21)?;
    begin(&lab)?;
    let args = json!({"operationId":"independent","assignments":[
        {"botId":"temp:reader","name":"Reader","role":"Read","roleReason":"Specialist","prompt":"Read","readOnly":true}
    ],"review":{"botId":"designer","prompt":"Check"}});
    let jobs = ion_core::scheduler::plan(
        &project(&lab.root),
        &json!({"jobs":[]}),
        &args,
        &json!([{"id":"test","efforts":["low"]}]),
    )?;
    let mut state = json!({"id":"turn","jobs":jobs});
    lab.session.lock().unwrap().update(
        &json!({"id":"turn","jobs":[]}),
        &state,
        Some(&args),
        1002,
    )?;
    for (i, (index, status)) in [(0, "working"), (0, "done"), (1, "working")]
        .iter()
        .enumerate()
    {
        let old = state.clone();
        let job = &mut state["jobs"][*index];
        job["status"] = json!(status);
        if *status == "done" {
            job["text"] = json!("Checked");
        }
        lab.session
            .lock()
            .unwrap()
            .update(&old, &state, None, 1003 + i as i64)?;
        if *status == "working" {
            send(&lab, Some(state["jobs"][*index]["id"].as_str().unwrap()))?;
        }
    }
    let frames = prompts(&lab);
    assert_eq!(frames.len(), 2);
    plain(&frames[0], "Read");
    plain(&frames[1], "Check");
    Ok(())
}
