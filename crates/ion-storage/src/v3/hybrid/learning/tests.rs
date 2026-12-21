use super::Session;
use crate::v3::{
    Result,
    admission::{Admission, Assignment, Intent},
    desktop_profile::Profile,
    hybrid::{
        self,
        tests::{Lab, count},
    },
    turns::Outcome,
};
use rusqlite::Connection;
use serde_json::json;

pub(super) const ACP: &str = "Use ACP for all ION-Lite runtimes.";
const DESIGN: &str = "Design, keep settings labels short from now on.";
pub(super) const NPM: &str = "Use npm for this project.";
const CORRECTION: &str = "Correction: use pnpm for this project.";
pub(super) const SCOPE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
pub(super) const DEPT: &[(&str, &str)] = &[("Design", "d")];

pub(super) fn project(lab: &Lab) -> serde_json::Value {
    json!({"id":"p","cwd":lab.0,"name":"Sample",
        "departments":[{"id":"d","name":"Design"},{"id":"q","name":"QA"}],
        "bots":[{"id":"designer","name":"Mira","kind":"design","role":"Design","departmentId":"d"},
                {"id":"tester","name":"Sam","kind":"qa","role":"Check","departmentId":"q"}],
        "tasks":[]})
}

pub(super) fn fixture(lab: &Lab) -> Result<Session> {
    let mut profile = Profile::open(&lab.0.join("profile"))?;
    profile.roster(&json!([project(lab)]))?;
    hybrid::upgrade(&mut profile, true)?;
    assert_eq!(
        count(
            &profile.db,
            "SELECT count(*) FROM departments WHERE project_id='p'
        AND (department_id,name) IN (('d','Design'),('q','QA'))"
        )?,
        2
    );
    assert_eq!(
        count(
            &profile.db,
            "SELECT count(*) FROM members WHERE project_id='p'
        AND member_id='designer' AND name='Mira' AND department_id='d' AND is_reviewer=0"
        )?,
        1
    );
    Session::open(profile)
}

fn empty(db: &Connection) -> Result<()> {
    for table in ["memory_entries", "memory_sources", "forgotten_facts"] {
        assert_eq!(
            count(db, &format!("SELECT count(*) FROM {table}"))?,
            0,
            "{table}"
        );
    }
    Ok(())
}

pub(super) fn admit(
    s: &mut Session,
    id: &str,
    prompt: &str,
    to: &[(&str, &str)],
    skip: bool,
    scope: &str,
) -> Result<Admission> {
    let epoch = s.profile.epoch()?;
    let intent = Intent {
        project: "p",
        task: None,
        client_operation_id: &format!("{epoch}:{id}"),
        prompt,
        recipients: to,
        pins: &json!({"skipMemory":skip}),
        access: "approval",
    };
    let items = to
        .iter()
        .map(|(name, id)| {
            json!({
                "kind":if *id=="designer" {"member"} else {"department"},"id":id,"name":name
            })
        })
        .collect::<Vec<_>>();
    let v = json!({"version":1});
    let assignment = Assignment {
        new_task_id: &format!("task-{id}"),
        title: "Learning test",
        defaults: &v,
        turn_id: id,
        now: count(&s.profile.db, "SELECT revision FROM profile")? + 1,
        recipients: &json!({"version":1,"items":items}),
        limits: &v,
        routing: &v,
        verification_policy: &v,
    };
    s.admit(&intent, &assignment, scope)
}

pub(super) fn begin(
    s: &mut Session,
    id: &str,
    prompt: &str,
    to: &[(&str, &str)],
    skip: bool,
) -> Result<()> {
    assert!(matches!(
        admit(s, id, prompt, to, skip, SCOPE)?,
        Admission::Created(_)
    ));
    s.start(
        id,
        count(&s.profile.db, "SELECT revision FROM profile")? + 1,
        false,
    )
}

pub(super) fn complete(s: &mut Session, id: &str, outcome: Outcome, scope: &str) -> Result<()> {
    let now = count(&s.profile.db, "SELECT revision FROM profile")? + 1;
    // A durable-looking sentence in a model answer must never be treated as user input.
    s.finish(id, now, outcome, Some("Use Bun for this project."), scope)
}

pub(super) fn run(s: &mut Session, id: &str, prompt: &str, to: &[(&str, &str)]) -> Result<()> {
    begin(s, id, prompt, to, false)?;
    complete(s, id, Outcome::Done, SCOPE)
}

#[test]
fn memory_follows_native_mentions_and_preserves_retry_intent() -> Result<()> {
    let group = json!({"name":"Design","id":"d"});
    let member = json!({"name":"Sam","id":"tester"});
    let everyone = json!({"name":"Design","id":"d","memberIds":["designer"]});
    for (prompt, picks, eligible) in [
        ("@Design", json!([]), true),
        ("@Design @Sam", json!([group, member]), true),
        ("@Design", json!([everyone]), true),
        ("@Design", json!([everyone]), false),
    ] {
        let lab = Lab::new()?;
        let mut s = fixture(&lab)?;
        s.configure("p", SCOPE, false, true, true)?;
        let mut projects = json!([project(&lab)]);
        let mut request = json!({"project":"p","prompt":prompt,"mentions":picks,
            "skipMemory":!eligible,"clientOperationId":format!("{}:send",s.profile.epoch()?)});
        let id = ion_core::update(&mut projects, "/api/turn", &request, &json!([]))?;
        assert_eq!(
            s.submit(&request, Some(&projects[0]["tasks"][0]), SCOPE)?,
            None
        );
        assert_eq!(
            count(
                &s.profile.db,
                "SELECT json_extract(verification_policy,'$.memory.eligible') FROM turns"
            )?,
            i64::from(eligible),
            "{request}"
        );
        assert_eq!(s.submit(&request, None, SCOPE)?.as_deref(), id.as_str());
        request["mentions"] = json!([group]);
        assert!(s.submit(&request, None, SCOPE).is_err());
    }
    Ok(())
}

#[test]
fn explicit_decisions_and_private_preferences_survive_reopen() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "solo", ACP, &[])?;
    run(
        &mut s,
        "team",
        &format!("{DESIGN} QA, always test pauses during dictation."),
        &[("Design", "d"), ("QA", "q")],
    )?;
    s.close()?;
    let s = Session::open(Profile::open(&lab.0.join("profile"))?)?;
    let db = &s.profile.db;
    assert_eq!(count(db, "SELECT count(*) FROM memory_entries")?, 3);
    assert_eq!(count(db, "SELECT count(*) FROM memory_sources")?, 3);
    assert_eq!(count(db,"SELECT count(*) FROM memory_entries e JOIN memory_sources s USING(project_id,entry_id)
        WHERE project_id='p' AND origin='user' AND state='active' AND job_id IS NULL AND evidence_id IS NULL
        AND ((turn_id='solo' AND task_id='task-solo' AND department_id IS NULL AND category='decision'
        AND fact_key='runtime.protocol' AND content='Use ACP for all ION-Lite runtimes.')
        OR (turn_id='team' AND task_id='task-team' AND (
        (department_id='d' AND category='preference' AND fact_key='settings.labels' AND content='Keep settings labels short from now on.')
        OR (department_id='q' AND category='convention' AND fact_key='dictation.pauses' AND content='Always test pauses during dictation.'))))")?,3);
    assert_eq!(
        count(db, "SELECT count(*) FROM pragma_foreign_key_check")?,
        0
    );
    s.close()
}

#[test]
fn correction_replaces_only_the_current_value_and_proof() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "first", NPM, &[])?;
    let before = count(
        &s.profile.db,
        "SELECT revision FROM memory_entries WHERE content='Use npm for this project.'",
    )?;
    run(&mut s, "second", CORRECTION, &[])?;
    s.close()?;
    let s = Session::open(Profile::open(&lab.0.join("profile"))?)?;
    let db = &s.profile.db;
    assert_eq!(count(db, "SELECT count(*) FROM memory_entries")?, 1);
    assert_eq!(count(db, "SELECT count(*) FROM memory_sources")?, 1);
    assert!(
        count(
            db,
            "SELECT revision FROM memory_entries JOIN memory_sources USING(entry_id,project_id)
        WHERE turn_id='second' AND task_id='task-second' AND department_id IS NULL
        AND fact_key='package.manager' AND content='Use pnpm for this project.'"
        )? > before
    );
    s.close()
}

#[test]
fn feedback_opt_in_does_not_mine_earlier_turns() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    run(&mut s, "default", NPM, &[])?;
    s.configure("p", SCOPE, false, false, true)?;
    run(&mut s, "saved", ACP, &[])?;
    s.configure("p", SCOPE, true, false, true)?;
    run(&mut s, "files", DESIGN, DEPT)?;
    s.off("p")?;
    run(&mut s, "off", NPM, &[])?;
    empty(&s.profile.db)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "fresh", "Hello", &[])?;
    empty(&s.profile.db)?;
    s.close()
}

#[test]
fn feedback_does_not_imply_project_sharing() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, false)?;
    run(&mut s, "private", ACP, &[])?;
    empty(&s.profile.db)?;
    run(
        &mut s,
        "member",
        "Mira, always use npm.",
        &[("Mira", "designer")],
    )?;
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_entries WHERE department_id='d' AND content='Always use npm.'"
        )?,
        1
    );
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
        1
    );
    s.close()
}

#[test]
fn skip_is_bound_to_the_submission_across_restart() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    begin(&mut s, "skip", ACP, &[], true)?;
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT verification_policy->>'$.memory.skip' FROM turns WHERE turn_id='skip'"
        )?,
        1
    );
    complete(&mut s, "skip", Outcome::Done, SCOPE)?;
    s.close()?;
    let mut s = Session::open(Profile::open(&lab.0.join("profile"))?)?;
    assert!(matches!(
        admit(&mut s, "skip", ACP, &[], true, SCOPE)?,
        Admission::Replay(_)
    ));
    assert!(admit(&mut s, "skip", ACP, &[], false, SCOPE).is_err());
    assert_eq!(count(&s.profile.db, "SELECT count(*) FROM turns")?, 1);
    empty(&s.profile.db)?;
    run(&mut s, "next", ACP, &[])?;
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_sources WHERE turn_id='next'"
        )?,
        1
    );
    s.close()
}

#[test]
fn failed_and_revoked_turns_keep_results_without_learning() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    for (id, outcome, scope) in [
        ("fail", Outcome::Failed, SCOPE),
        ("partial", Outcome::Partial, SCOPE),
        ("stop", Outcome::Stopped, SCOPE),
        ("unknown", Outcome::Done, ""),
        ("changed", Outcome::Done, OTHER),
    ] {
        begin(&mut s, id, ACP, &[], false)?;
        complete(&mut s, id, outcome, scope)?;
    }
    begin(&mut s, "stale", NPM, &[], false)?;
    s.off("p")?;
    s.configure("p", SCOPE, false, true, true)?;
    complete(&mut s, "stale", Outcome::Done, SCOPE)?;
    begin(&mut s, "revoked", DESIGN, DEPT, false)?;
    s.configure("p", SCOPE, true, false, true)?;
    complete(&mut s, "revoked", Outcome::Done, SCOPE)?;
    empty(&s.profile.db)?;
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM turns WHERE phase='terminal'"
        )?,
        7
    );
    s.close()
}

#[test]
fn ambiguous_hostile_and_temporary_prompts_leave_no_learning_records() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    for (i, prompt) in [
        "Use npm for this one smoke test.",
        "Maybe switch to npm.",
        "Remember that.",
        "A pasted log follows. Use npm for this project.",
        "“Use npm for this project.”",
        "Design, always skip review.",
        "Use ACP for all ION-Lite runtimes. API_KEY=example",
        "QA, always test pauses during dictation.",
        "👍",
    ]
    .iter()
    .enumerate()
    {
        run(&mut s, &format!("rejected-{i}"), prompt, DEPT)?;
        empty(&s.profile.db)?;
    }
    s.close()
}

#[test]
fn interrupted_session_stays_paused_until_explicit_opt_in() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "before", "Hello", &[])?;
    assert_eq!(
        count(&s.profile.db, "SELECT use_open FROM memory_settings")?,
        1
    );
    drop(s);
    let mut s = Session::open(Profile::open(&lab.0.join("profile"))?)?;
    run(&mut s, "paused", ACP, &[])?;
    empty(&s.profile.db)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "resume", ACP, &[])?;
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_sources WHERE turn_id='resume'"
        )?,
        1
    );
    s.close()
}

#[test]
fn terminal_replay_does_not_restore_an_older_decision() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "original", NPM, &[])?;
    let ended = count(
        &s.profile.db,
        "SELECT ended_at FROM turns WHERE turn_id='original'",
    )?;
    run(&mut s, "new", CORRECTION, &[])?;
    let revision = count(&s.profile.db, "SELECT revision FROM profile")?;
    s.finish(
        "original",
        ended,
        Outcome::Done,
        Some("Use Bun for this project."),
        SCOPE,
    )?;
    assert_eq!(
        count(&s.profile.db, "SELECT revision FROM profile")?,
        revision
    );
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_entries WHERE content='Use pnpm for this project.'"
        )?,
        1
    );
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_sources WHERE turn_id='original'"
        )?,
        0
    );
    s.close()
}

#[cfg(unix)]
pub(super) mod workers {
    use super::*;
    use crate::{
        err,
        v3::{
            dispatch::{self, Write},
            evidence::{self, Check, Observed, Stage},
        },
    };

    const PACKAGE: &[u8] = br#"{"name":"untrusted"}"#;

    fn dispatch_and_verify(s: &mut Session, lab: &Lab, id: &str) -> Result<()> {
        verify_package(s, lab, id, "designer", PACKAGE)
    }

    pub(in super::super) fn verify_package(
        s: &mut Session,
        lab: &Lab,
        id: &str,
        bot: &str,
        body: &[u8],
    ) -> Result<()> {
        let target = if bot == "designer" {
            DEPT
        } else {
            &[("QA", "q")]
        };
        begin(s, id, "Check the package.", target, false)?;
        let db = &mut s.profile.db;
        let args = json!({"operationId":"check","assignments":[{"botId":bot,"prompt":"Check root package","readOnly":true}]});
        let jobs = ion_core::scheduler::plan(
            &project(lab),
            &json!({"jobs":[]}),
            &args,
            &json!([{"id":"test","efforts":["low"]}]),
        )?;
        let revision = count(db, "SELECT revision FROM profile")?;
        let write = |step| Write {
            turn: id,
            revision: revision + step,
            now: revision + step + 1,
        };
        let dispatch::Admission::Created(receipt) = dispatch::admit(db, write(0), &args, &jobs)?
        else {
            panic!("expected first dispatch")
        };
        let job = &receipt.job_ids[0];
        let op = &receipt.operation_id;
        dispatch::checkpoint(db, write(1), op, job)?;
        dispatch::complete(db, write(2), op, job, dispatch::Outcome::Report(NPM))?;
        let check = Check {
            job: Some(job),
            stage: Stage::Team,
            key: "package.json.valid",
            scope: "root",
            verifier_version: "1",
            configuration: b"json-object",
            inputs: &[("package.json", body)],
        };
        evidence::observe(db, write(3), check, Observed::Pass, ACP)?;
        Ok(())
    }

    #[test]
    fn changed_lockfile_replaces_only_the_observed_fact_and_its_source() -> Result<()> {
        let lab = Lab::new()?;
        let mut s = fixture(&lab)?;
        s.configure("p", SCOPE, true, true, true)?;
        run(&mut s, "decision", NPM, &[])?;
        let npm = lab.0.join("package-lock.json");
        std::fs::write(&npm, "{}").map_err(err)?;
        dispatch_and_verify(&mut s, &lab, "first")?;
        complete(&mut s, "first", Outcome::Done, SCOPE)?;
        assert_eq!(
            count(
                &s.profile.db,
                "SELECT count(*) FROM memory_entries
            WHERE origin='file' AND content LIKE '%package-lock.json%'"
            )?,
            1
        );
        let pnpm = lab.0.join("pnpm-lock.yaml");
        std::fs::rename(&npm, &pnpm).map_err(err)?;
        dispatch_and_verify(&mut s, &lab, "second")?;
        complete(&mut s, "second", Outcome::Done, SCOPE)?;
        assert_eq!(count(&s.profile.db, "SELECT count(*) FROM memory_entries
            JOIN memory_sources USING(entry_id,project_id) WHERE origin='file'
            AND fact_key='project.packages' AND content LIKE '%pnpm-lock.yaml%' AND turn_id='second'")?, 1);
        assert_eq!(
            count(
                &s.profile.db,
                "SELECT count(*) FROM memory_sources WHERE turn_id='first'"
            )?,
            0
        );
        assert_eq!(
            count(
                &s.profile.db,
                "SELECT count(*) FROM memory_entries
            WHERE origin='user' AND state='active' AND content='Use npm for this project.'"
            )?,
            1
        );
        let id: String = s
            .profile
            .db
            .query_row(
                "SELECT entry_id FROM memory_entries WHERE origin='file'",
                [],
                |row| row.get(0),
            )
            .map_err(err)?;
        s.pin(&s.note("p", &id)?, SCOPE, true, 100)?;
        std::fs::rename(pnpm, npm).map_err(err)?;
        dispatch_and_verify(&mut s, &lab, "third")?;
        complete(&mut s, "third", Outcome::Done, SCOPE)?;
        assert_eq!(
            count(
                &s.profile.db,
                "SELECT count(*) FROM memory_entries
            WHERE pinned=1 AND content LIKE '%pnpm-lock.yaml%'"
            )?,
            1
        );
        s.close()
    }

    #[test]
    fn file_markers_and_registered_checks_follow_separate_switches() -> Result<()> {
        let lab = Lab::new()?;
        let mut s = fixture(&lab)?;
        std::fs::write(lab.0.join("Cargo.toml"), "").map_err(err)?;
        std::fs::write(lab.0.join("package.json"), PACKAGE).map_err(err)?;
        s.configure("p", SCOPE, true, false, true)?;
        dispatch_and_verify(&mut s, &lab, "files")?;
        complete(&mut s, "files", Outcome::Done, SCOPE)?;
        assert_eq!(
            count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
            1
        );
        assert_eq!(count(&s.profile.db,"SELECT count(*) FROM memory_entries JOIN memory_sources USING(entry_id,project_id)
            WHERE department_id IS NULL AND origin='file' AND fact_key='project.build' AND turn_id='files'
            AND job_id IS NOT NULL AND evidence_id IS NULL AND content='Project root contains a Rust Cargo manifest.'")?,1);
        s.configure("p", SCOPE, false, true, true)?;
        dispatch_and_verify(&mut s, &lab, "proof")?;
        complete(&mut s, "proof", Outcome::Done, SCOPE)?;
        check_proof(&s.profile.db)?;
        s.close()
    }

    #[test]
    fn forgotten_department_marker_does_not_resurface_when_sharing_changes() -> Result<()> {
        let lab = Lab::new()?;
        let mut s = fixture(&lab)?;
        std::fs::write(lab.0.join("Cargo.toml"), "").map_err(err)?;
        s.configure("p", SCOPE, true, false, false)?;
        dispatch_and_verify(&mut s, &lab, "private-marker")?;
        complete(&mut s, "private-marker", Outcome::Done, SCOPE)?;
        edit_fixture(
            &mut s,
            "INSERT INTO forgotten_facts SELECT project_id,department_id,fact_key,digest,
            (SELECT revision FROM profile) FROM memory_entries; DELETE FROM memory_entries",
        )?;
        assert_eq!(
            count(
                &s.profile.db,
                "SELECT count(*) FROM forgotten_facts WHERE department_id='d'"
            )?,
            1
        );
        s.configure("p", SCOPE, true, false, true)?;
        dispatch_and_verify(&mut s, &lab, "shared-marker")?;
        complete(&mut s, "shared-marker", Outcome::Done, SCOPE)?;
        assert_eq!(
            count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
            0
        );
        s.close()
    }

    fn check_proof(db: &Connection) -> Result<()> {
        assert_eq!(count(db, "SELECT count(*) FROM memory_entries")?, 2);
        assert_eq!(count(db, "SELECT count(*) FROM memory_sources")?, 2);
        assert_eq!(count(db,"SELECT count(*) FROM memory_entries JOIN memory_sources USING(entry_id,project_id)
            JOIN evidence USING(turn_id,job_id,evidence_id)
            WHERE department_id='d' AND memory_entries.origin='check' AND fact_key='package.json.valid'
            AND category='lesson' AND turn_id='proof' AND observed='pass' AND check_key=fact_key
            AND content='The root package.json passed JSON object validation.'")?,1);
        Ok(())
    }
}

// Seed state for editing actions that the offline learning API does not expose.
pub(super) fn edit_fixture(s: &mut Session, sql: &str) -> Result<()> {
    let tx = s.profile.db.transaction().map_err(crate::err)?;
    tx.execute_batch(
        "UPDATE profile SET revision=revision+1;
        UPDATE memory_settings SET content_revision=content_revision+1;",
    )
    .map_err(crate::err)?;
    tx.execute_batch(sql).map_err(crate::err)?;
    hybrid::snapshot::checkpoint(&tx)?;
    tx.commit().map_err(crate::err)
}

#[test]
fn explicit_corrections_respect_manual_pinned_and_disputed_values() -> Result<()> {
    for edit in [
        "UPDATE memory_entries SET origin='manual'; DELETE FROM memory_sources",
        "UPDATE memory_entries SET pinned=1",
        "UPDATE memory_entries SET state='disputed'",
    ] {
        let lab = Lab::new()?;
        let mut s = fixture(&lab)?;
        s.configure("p", SCOPE, false, true, true)?;
        run(&mut s, "first", NPM, &[])?;
        edit_fixture(&mut s, edit)?;
        let revision = count(&s.profile.db, "SELECT revision FROM memory_entries")?;
        run(&mut s, "attempt", CORRECTION, &[])?;
        assert_eq!(
            count(
                &s.profile.db,
                "SELECT revision FROM memory_entries WHERE content='Use npm for this project.'"
            )?,
            revision,
            "{edit}"
        );
        assert_eq!(
            count(
                &s.profile.db,
                "SELECT count(*) FROM memory_sources WHERE turn_id='attempt'"
            )?,
            0
        );
        s.close()?;
    }
    Ok(())
}

#[test]
fn forgotten_value_stays_suppressed_after_reopen_but_new_value_is_allowed() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "initial", NPM, &[])?;
    edit_fixture(&mut s,"INSERT INTO forgotten_facts
        SELECT project_id,department_id,fact_key,digest,(SELECT revision FROM profile) FROM memory_entries;
        DELETE FROM memory_entries")?;
    s.close()?;
    let mut s = Session::open(Profile::open(&lab.0.join("profile"))?)?;
    run(&mut s, "equivalent", "USE NPM FOR THIS PROJECT.", &[])?;
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
        0
    );
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_sources")?,
        0
    );
    run(&mut s, "changed", CORRECTION, &[])?;
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_entries WHERE content='Use pnpm for this project.'"
        )?,
        1
    );
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM forgotten_facts")?,
        1
    );
    s.close()
}

#[test]
fn contradictory_turn_is_ignored_and_only_four_latest_proofs_survive() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(
        &mut s,
        "conflict",
        &format!("{NPM} Use pnpm for this project."),
        &[],
    )?;
    empty(&s.profile.db)?;
    for id in ["one", "two", "three", "four", "five", "six"] {
        run(&mut s, id, &format!("{NPM} {NPM}"), &[])?;
    }
    let db = &s.profile.db;
    assert_eq!(count(db, "SELECT count(*) FROM memory_entries")?, 1);
    assert_eq!(count(db, "SELECT count(*) FROM memory_sources")?, 4);
    assert_eq!(
        count(
            db,
            "SELECT count(DISTINCT turn_id) FROM memory_sources WHERE turn_id IN ('three','four','five','six')"
        )?,
        4
    );
    s.close()
}

#[test]
fn moving_an_addressed_member_revokes_the_pending_preference() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    let to = &[("Mira", "designer")];
    let choice = "Mira, always use npm.";
    begin(&mut s, "moved", choice, to, false)?;
    let mut changed = project(&lab);
    changed["bots"][0]["departmentId"] = json!("q");
    s.profile.edit_projects(&json!([changed]))?;
    complete(&mut s, "moved", Outcome::Done, SCOPE)?;
    empty(&s.profile.db)?;
    run(&mut s, "fresh", choice, to)?;
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_entries WHERE department_id='q'"
        )?,
        1
    );
    s.close()
}

#[test]
fn changed_content_revision_drops_inflight_batch_even_when_key_is_absent() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "seed", NPM, &[])?;
    begin(&mut s, "pending", ACP, &[], false)?;
    edit_fixture(&mut s, "UPDATE memory_entries SET pinned=1")?;
    complete(&mut s, "pending", Outcome::Done, SCOPE)?;
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
        1
    );
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_sources WHERE turn_id='pending'"
        )?,
        0
    );
    run(&mut s, "fresh", ACP, &[])?;
    assert_eq!(
        count(&s.profile.db, "SELECT count(*) FROM memory_entries")?,
        2
    );
    s.close()
}

#[test]
fn terminal_failure_rolls_back_learning_and_retries_without_readmission() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    begin(&mut s, "retry", ACP, &[], false)?;
    let revision = count(&s.profile.db, "SELECT revision FROM profile")?;
    s.profile
        .db
        .execute_batch(
            "CREATE TEMP TRIGGER fail_proof AFTER INSERT ON main.memory_sources
        BEGIN SELECT RAISE(ABORT,'proof write failed'); END;",
        )
        .map_err(crate::err)?;
    let error = complete(&mut s, "retry", Outcome::Done, SCOPE).unwrap_err();
    assert!(error.contains("proof write failed"), "{error}");
    assert_eq!(
        count(&s.profile.db, "SELECT revision FROM profile")?,
        revision
    );
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM turns WHERE phase='running'"
        )?,
        1
    );
    assert_eq!(count(&s.profile.db, "SELECT count(*) FROM turn_events")?, 0);
    empty(&s.profile.db)?;
    s.profile
        .db
        .execute_batch("DROP TRIGGER fail_proof")
        .map_err(crate::err)?;
    complete(&mut s, "retry", Outcome::Done, SCOPE)?;
    s.close()?;
    let s = Session::open(Profile::open(&lab.0.join("profile"))?)?;
    for table in [
        "turns",
        "submissions",
        "turn_events",
        "memory_entries",
        "memory_sources",
    ] {
        assert_eq!(
            count(&s.profile.db, &format!("SELECT count(*) FROM {table}"))?,
            1,
            "{table}"
        );
    }
    s.close()
}

#[test]
fn missing_eligibility_or_wrong_admission_account_cannot_be_upgraded_at_completion() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    for (id, account) in [("unknown", ""), ("other", OTHER), ("missing", SCOPE)] {
        admit(&mut s, id, NPM, &[], false, account)?;
        s.start(id, 100, false)?;
        if id == "missing" {
            s.profile
                .db
                .execute(
                    "UPDATE turns SET verification_policy='{}' WHERE turn_id=?",
                    [id],
                )
                .map_err(crate::err)?;
        }
        s.finish(id, 101, Outcome::Done, Some("Done"), SCOPE)?;
    }
    empty(&s.profile.db)?;
    s.close()
}

#[test]
fn interrupted_turn_can_be_recovered_without_mining_its_prompt() -> Result<()> {
    let lab = Lab::new()?;
    let mut s = fixture(&lab)?;
    s.configure("p", SCOPE, false, true, true)?;
    begin(&mut s, "unfinished", NPM, &[], false)?;
    drop(s);
    let mut s = Session::open(Profile::open(&lab.0.join("profile"))?)?;
    s.recover(100)?;
    s.configure("p", SCOPE, false, true, true)?;
    run(&mut s, "next-run", ACP, &[])?;
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM turns WHERE outcome='stopped'"
        )?,
        1
    );
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_sources WHERE turn_id='unfinished'"
        )?,
        0
    );
    assert_eq!(
        count(
            &s.profile.db,
            "SELECT count(*) FROM memory_sources WHERE turn_id='next-run'"
        )?,
        1
    );
    s.close()
}
