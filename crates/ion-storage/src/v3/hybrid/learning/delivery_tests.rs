use super::{
    Rule, Session,
    tests::{ACP, SCOPE, admit, begin, complete, fixture, project},
};
use crate::v3::{
    Result,
    admission::Admission,
    desktop_profile::Profile,
    dispatch::{self, Write},
    err,
    hybrid::tests::{Lab, count},
    turns::Outcome,
};
use serde_json::{Value, json};

const OTHER: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const PROMPT: &str = "Check runtime settings labels and dictation pauses.";
const DESIGN: &str = "Keep settings labels short from now on.";
const QA: &str = "Always test pauses during dictation.";

fn seeded(lab: &Lab) -> Result<(Session, String)> {
    let mut s = fixture(lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    let mut ids = Vec::new();
    for (department, key, content) in [
        (None, "runtime.protocol", ACP),
        (Some("d"), "settings.labels", DESIGN),
        (Some("q"), "dictation.pauses", QA),
    ] {
        ids.push(s.save_rule(
            "p",
            SCOPE,
            Rule {
                department,
                key,
                content,
                authority: "default",
            },
            3,
        )?);
    }
    Ok((s, ids.remove(0)))
}

fn open(lab: &Lab) -> Result<Session> {
    Session::open(Profile::open(&lab.0.join("profile"))?)
}

fn check(s: &mut Session, turn: &str, job: Option<&str>, expected: &[&str]) -> Result<()> {
    let plan = s.prepare_delivery(turn, job, SCOPE, None, 50)?;
    let mut got = s.handoff(plan, SCOPE, 51, |notes| Ok(notes.to_vec()))?;
    got.sort();
    let mut want = expected.to_vec();
    want.sort();
    assert_eq!(got, want, "turn {turn}, job {job:?}");
    Ok(())
}

fn write<'a>(s: &Session, turn: &'a str) -> Result<Write<'a>> {
    let revision = count(&s.profile.db, "SELECT revision FROM profile")?;
    Ok(Write {
        turn,
        revision,
        now: revision + 1,
    })
}

fn dispatch_jobs(
    s: &mut Session,
    roster: &Value,
    turn: &str,
    args: &Value,
) -> Result<dispatch::Receipt> {
    let jobs = ion_core::scheduler::plan(
        roster,
        &json!({"jobs":[]}),
        args,
        &json!([{"id":"test","efforts":["low"]}]),
    )?;
    let w = write(s, turn)?;
    let dispatch::Admission::Created(receipt) = dispatch::admit(&mut s.profile.db, w, args, &jobs)?
    else {
        panic!("Expected a new dispatch")
    };
    Ok(receipt)
}

fn start_job(s: &mut Session, turn: &str, receipt: &dispatch::Receipt, index: usize) -> Result<()> {
    let w = write(s, turn)?;
    dispatch::checkpoint(
        &mut s.profile.db,
        w,
        &receipt.operation_id,
        &receipt.job_ids[index],
    )
}

fn designer(s: &mut Session, roster: &Value, turn: &str) -> Result<String> {
    let args = json!({"operationId":"design","assignments":[{"botId":"designer","prompt":PROMPT,"readOnly":true}]});
    let receipt = dispatch_jobs(s, roster, turn, &args)?;
    start_job(s, turn, &receipt, 0)?;
    Ok(receipt.job_ids[0].clone())
}

#[test]
fn saved_mode_after_restart_scopes_chief_and_two_concurrent_workers() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, _) = seeded(&lab)?;
    s.configure("p", SCOPE, false, false, true)?;
    s.close()?;
    let mut s = open(&lab)?;
    begin(&mut s, "saved", PROMPT, &[], false)?;
    check(&mut s, "saved", None, &[ACP])?;
    let args = json!({"operationId":"team","assignments":[
        {"botId":"designer","prompt":PROMPT,"readOnly":true},
        {"botId":"tester","prompt":PROMPT,"readOnly":true}
    ]});
    let r = dispatch_jobs(&mut s, &project(&lab), "saved", &args)?;
    start_job(&mut s, "saved", &r, 0)?;
    start_job(&mut s, "saved", &r, 1)?;
    check(&mut s, "saved", Some(&r.job_ids[0]), &[ACP, DESIGN])?;
    check(&mut s, "saved", Some(&r.job_ids[1]), &[ACP, QA])?;
    s.close()
}

#[test]
fn temporary_workers_and_independent_reviewers_receive_nothing() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, _) = seeded(&lab)?;
    begin(&mut s, "restricted", PROMPT, &[], false)?;
    check(&mut s, "restricted", None, &[ACP])?;
    let args = json!({"operationId":"review","assignments":[
        {"botId":"temp:reader","name":"Reader","role":"Read","roleReason":"Specialist","prompt":PROMPT,"readOnly":true}
    ],"review":{"botId":"tester","prompt":PROMPT}});
    let r = dispatch_jobs(&mut s, &project(&lab), "restricted", &args)?;
    start_job(&mut s, "restricted", &r, 0)?;
    check(&mut s, "restricted", Some(&r.job_ids[0]), &[])?;
    let w = write(&s, "restricted")?;
    dispatch::complete(
        &mut s.profile.db,
        w,
        &r.operation_id,
        &r.job_ids[0],
        dispatch::Outcome::Report("Ready"),
    )?;
    start_job(&mut s, "restricted", &r, 1)?;
    check(&mut s, "restricted", Some(&r.job_ids[1]), &[])?;
    s.close()
}

#[test]
fn moved_worker_loses_pending_access_and_cannot_switch_departments_in_place() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, _) = seeded(&lab)?;
    let mut roster = project(&lab);
    begin(&mut s, "move", PROMPT, &[], false)?;
    let id = designer(&mut s, &roster, "move")?;
    check(&mut s, "move", Some(&id), &[ACP, DESIGN])?;
    let plan = s.prepare_delivery("move", Some(&id), SCOPE, None, 52)?;
    roster["bots"][0]["departmentId"] = json!("q");
    s.profile.edit_projects(&json!([roster]))?;
    assert!(s.handoff(plan, SCOPE, 53, |notes| Ok(notes.is_empty()))?);
    check(&mut s, "move", Some(&id), &[])?;
    s.close()
}

#[test]
fn ungrouped_permanent_worker_gets_only_shared_notes() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, _) = seeded(&lab)?;
    let mut roster = project(&lab);
    roster["bots"][0]["departmentId"] = Value::Null;
    s.profile.edit_projects(&json!([roster]))?;
    begin(&mut s, "solo", PROMPT, &[], false)?;
    let id = designer(&mut s, &roster, "solo")?;
    check(&mut s, "solo", Some(&id), &[ACP])?;
    s.close()
}

#[test]
fn disabling_project_sharing_preserves_department_delivery_only() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, _) = seeded(&lab)?;
    s.configure("p", SCOPE, false, false, false)?;
    begin(&mut s, "private", PROMPT, &[], false)?;
    check(&mut s, "private", None, &[])?;
    let id = designer(&mut s, &project(&lab), "private")?;
    check(&mut s, "private", Some(&id), &[DESIGN])?;
    s.close()
}

#[test]
fn off_then_on_never_rearms_an_older_request() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, _) = seeded(&lab)?;
    begin(&mut s, "old", PROMPT, &[], false)?;
    check(&mut s, "old", None, &[ACP])?;
    let plan = s.prepare_delivery("old", None, SCOPE, None, 52)?;
    s.off("p")?;
    check(&mut s, "old", None, &[])?;
    s.configure("p", SCOPE, false, true, true)?;
    assert!(s.handoff(plan, SCOPE, 53, |notes| Ok(notes.is_empty()))?);
    check(&mut s, "old", None, &[])?;
    complete(&mut s, "old", Outcome::Done, SCOPE)?;
    begin(&mut s, "fresh", PROMPT, &[], false)?;
    check(&mut s, "fresh", None, &[ACP])?;
    s.close()
}

#[test]
fn unsuccessful_off_blocks_the_pending_callback_and_reopen() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, _) = seeded(&lab)?;
    begin(&mut s, "old", PROMPT, &[], false)?;
    let plan = s.prepare_delivery("old", None, SCOPE, None, 50)?;
    s.profile
        .db
        .execute_batch(
            "CREATE TEMP TRIGGER fail_off BEFORE UPDATE ON main.memory_settings
        WHEN NEW.mode='off' BEGIN SELECT RAISE(ABORT,'denied Off'); END;",
        )
        .map_err(err)?;
    assert!(s.off("p").is_err());
    assert!(s.handoff(plan, SCOPE, 51, |notes| Ok(notes.is_empty()))?);
    complete(&mut s, "old", Outcome::Done, SCOPE)?;
    s.close()?;
    let mut s = open(&lab)?;
    begin(&mut s, "paused", PROMPT, &[], false)?;
    check(&mut s, "paused", None, &[])?;
    s.close()
}

#[test]
fn skipped_admission_cannot_be_replayed_without_skip_or_delegate_memory() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, _) = seeded(&lab)?;
    begin(&mut s, "skip", PROMPT, &[], true)?;
    assert!(matches!(
        admit(&mut s, "skip", PROMPT, &[], true, SCOPE)?,
        Admission::Replay(_)
    ));
    assert!(admit(&mut s, "skip", PROMPT, &[], false, SCOPE).is_err());
    check(&mut s, "skip", None, &[])?;
    let id = designer(&mut s, &project(&lab), "skip")?;
    check(&mut s, "skip", Some(&id), &[])?;
    s.close()
}

#[test]
fn account_must_match_at_preparation_and_handoff() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, _) = seeded(&lab)?;
    begin(&mut s, "account", PROMPT, &[], false)?;
    for (prepare, send) in [(SCOPE, OTHER), (OTHER, SCOPE), (SCOPE, ""), ("", SCOPE)] {
        let plan = s.prepare_delivery("account", None, prepare, None, 50)?;
        assert!(s.handoff(plan, send, 51, |notes| Ok(notes.is_empty()))?);
    }
    check(&mut s, "account", None, &[ACP])?;
    s.close()
}

#[test]
fn edited_or_forgotten_notes_never_escape_an_already_prepared_plan() -> Result<()> {
    for forget in [false, true] {
        let lab = Lab::new()?;
        let (mut s, id) = seeded(&lab)?;
        begin(&mut s, "stale", PROMPT, &[], false)?;
        check(&mut s, "stale", None, &[ACP])?;
        let plan = s.prepare_delivery("stale", None, SCOPE, None, 52)?;
        let note = s.note("p", &id)?;
        if forget {
            s.forget(&note)?;
        } else {
            s.edit(&note, SCOPE, "New runtime policy.", 53)?;
        }
        assert!(s.handoff(plan, SCOPE, 54, |notes| Ok(notes.is_empty()))?);
        s.close()?;
    }
    Ok(())
}

#[test]
fn queued_and_completed_jobs_cannot_reuse_running_worker_access() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, _) = seeded(&lab)?;
    begin(&mut s, "state", PROMPT, &[], false)?;
    let args = json!({"operationId":"state","assignments":[{"botId":"designer","prompt":PROMPT,"readOnly":true}]});
    let r = dispatch_jobs(&mut s, &project(&lab), "state", &args)?;
    let id = &r.job_ids[0];
    assert_eq!(
        s.prepare_delivery("state", Some(id), SCOPE, None, 49)
            .err()
            .as_deref(),
        Some("Inactive native assignment")
    );
    start_job(&mut s, "state", &r, 0)?;
    check(&mut s, "state", Some(id), &[ACP, DESIGN])?;
    let plan = s.prepare_delivery("state", Some(id), SCOPE, None, 52)?;
    let w = write(&s, "state")?;
    dispatch::complete(
        &mut s.profile.db,
        w,
        &r.operation_id,
        id,
        dispatch::Outcome::Report("Done"),
    )?;
    let result: Result<()> = s.handoff(plan, SCOPE, 53, |_| panic!("Completed job reached sender"));
    assert_eq!(result.unwrap_err(), "Inactive native assignment");
    assert_eq!(
        s.prepare_delivery("state", Some(id), SCOPE, None, 55)
            .err()
            .as_deref(),
        Some("Inactive native assignment")
    );
    s.close()
}

fn learn_from_turns(lab: &Lab) -> Result<Session> {
    let mut s = fixture(lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    super::tests::run(&mut s, "project-choice", ACP, &[])?;
    super::tests::run(
        &mut s,
        "private-choices",
        "Design, keep settings labels short from now on. QA, always test pauses during dictation.",
        &[("Design", "d"), ("QA", "q")],
    )?;
    assert_eq!(count(&s.profile.db,"SELECT count(*) FROM memory_entries JOIN memory_sources
        USING(project_id,entry_id) WHERE origin='user' AND turn_id IN ('project-choice','private-choices')")?,3);
    Ok(s)
}

#[test]
fn learned_notes_reach_only_their_audiences_after_two_cold_opens() -> Result<()> {
    let lab = Lab::new()?;
    learn_from_turns(&lab)?.close()?;
    for turn in ["fresh-one", "fresh-two"] {
        let mut s = open(&lab)?;
        begin(&mut s, turn, PROMPT, &[], false)?;
        check(&mut s, turn, None, &[ACP])?;
        check_learned_workers(&mut s, &lab, turn)?;
        complete(&mut s, turn, Outcome::Done, SCOPE)?;
        assert_eq!(
            count(&s.profile.db, "SELECT count(*) FROM memory_sources")?,
            3
        );
        s.close()?;
    }
    Ok(())
}

fn check_learned_workers(s: &mut Session, lab: &Lab, turn: &str) -> Result<()> {
    let args = json!({"operationId":"check","assignments":[
        {"botId":"designer","prompt":PROMPT,"readOnly":true},
        {"botId":"tester","prompt":PROMPT,"readOnly":true}
    ]});
    let receipt = dispatch_jobs(s, &project(lab), turn, &args)?;
    for (i, text) in [DESIGN, QA].iter().enumerate() {
        let id = &receipt.job_ids[i];
        start_job(s, turn, &receipt, i)?;
        let plan = s.prepare_delivery(turn, Some(id), SCOPE, None, 49)?;
        assert!(s.handoff(plan, OTHER, 50, |notes| Ok(notes.is_empty()))?);
        check(s, turn, Some(id), &[ACP, text])?;
        let w = write(s, turn)?;
        dispatch::complete(
            &mut s.profile.db,
            w,
            &receipt.operation_id,
            id,
            dispatch::Outcome::Report("Done"),
        )?;
    }
    Ok(())
}

#[test]
fn same_account_and_roster_names_cannot_cross_project_boundaries() -> Result<()> {
    use crate::v3::admission::{Assignment, Intent};
    let lab = Lab::new()?;
    let mut s = learn_from_turns(&lab)?;
    let mut other = project(&lab);
    other["id"] = json!("second");
    other["cwd"] = json!(lab.0.join("second"));
    s.profile.edit_projects(&json!([project(&lab), other]))?;
    s.configure("second", SCOPE, false, true, true)?;
    s.close()?;
    let mut s = open(&lab)?;
    let v = json!({"version":1});
    let intent = Intent {
        project: "second",
        task: None,
        client_operation_id: &format!("{}:separate", s.profile.epoch()?),
        prompt: PROMPT,
        recipients: &[],
        pins: &v,
        access: "approval",
    };
    let assignment = Assignment {
        new_task_id: "other-chat",
        turn_id: "other-turn",
        title: "Separate",
        now: 20,
        defaults: &v,
        recipients: &json!({"version":1,"items":[]}),
        limits: &v,
        routing: &v,
        verification_policy: &v,
    };
    assert!(matches!(
        s.admit(&intent, &assignment, SCOPE)?,
        Admission::Created(_)
    ));
    s.start("other-turn", 21, false)?;
    check(&mut s, "other-turn", None, &[])?;
    let id = designer(&mut s, &other, "other-turn")?;
    check(&mut s, "other-turn", Some(&id), &[])?;
    s.close()
}

#[test]
fn same_id_with_changed_role_cannot_use_an_old_assignment() -> Result<()> {
    let lab = Lab::new()?;
    let (mut s, _) = seeded(&lab)?;
    let mut roster = project(&lab);
    begin(&mut s, "role", PROMPT, &[], false)?;
    let id = designer(&mut s, &roster, "role")?;
    let plan = s.prepare_delivery("role", Some(&id), SCOPE, None, 50)?;
    roster["bots"][0]["role"] = json!("New role");
    s.profile.edit_projects(&json!([roster]))?;
    assert!(s.handoff(plan, SCOPE, 51, |notes| Ok(notes.is_empty()))?);
    check(&mut s, "role", Some(&id), &[])?;
    s.close()
}

#[cfg(unix)]
#[test]
fn changed_workspace_proofs_drop_both_notes_before_submission() -> Result<()> {
    use std::fs;
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    let manifest = lab.0.join("Cargo.toml");
    let package = lab.0.join("package.json");
    fs::write(&manifest, "").map_err(err)?;
    fs::write(&package, "{}").map_err(err)?;
    s.configure("p", SCOPE, true, true, true)?;
    super::tests::workers::verify_package(&mut s, &lab, "proof", "designer", b"{}")?;
    complete(&mut s, "proof", Outcome::Done, SCOPE)?;
    begin(&mut s, "follow", PROMPT, &[], false)?;
    let id = designer(&mut s, &project(&lab), "follow")?;
    check(
        &mut s,
        "follow",
        Some(&id),
        &[
            "Project root contains a Rust Cargo manifest.",
            super::observations::BODY,
        ],
    )?;
    let plan = s.prepare_delivery("follow", Some(&id), SCOPE, None, 52)?;
    fs::remove_file(manifest).map_err(err)?;
    fs::write(package, b"{ }").map_err(err)?;
    assert!(s.handoff(plan, SCOPE, 53, |notes| Ok(notes.is_empty()))?);
    Ok(())
}
