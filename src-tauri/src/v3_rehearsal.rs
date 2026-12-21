use crate::state::{Desktop, Run, id, text};
use ion_storage::v3::{self, Source, pages};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    sync::{Arc, Mutex},
};

struct Lab(PathBuf);
impl Drop for Lab {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn desktop_history_stages_without_switching_the_v2_profile() {
    let path = std::env::temp_dir().join(format!("ion-rehearsal-{}", id()));
    fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
    let lab = Lab(path.canonicalize().unwrap());
    let cwd = lab.0.join("workspace");
    let stage = lab.0.join("stage");
    fs::create_dir(&cwd).unwrap();
    fs::create_dir(&stage).unwrap();
    let mut desktop = Desktop::open(&lab.0, json!({})).unwrap();
    desktop.models = json!([{"id":"fixture","efforts":["low"]}]);
    let project = desktop
        .command("/api/project", &json!({"cwd":cwd}))
        .unwrap();
    let state = Arc::new(Mutex::new(desktop));
    let mut task = Value::Null;
    // Cross a real page boundary. Only the provider's final reply is synthetic.
    for n in 1..=11 {
        let run = {
            let mut d = state.lock().unwrap();
            let request = json!({"project":project,"task":task,"prompt":format!("Sample {n}"),"access":"approval"});
            task = d.command("/api/turn", &request).unwrap();
            Run::begin(&state, &mut d, text(&project), text(&task)).unwrap()
        };
        run.finish(Ok(json!(format!("Report {n}"))));
    }
    let history = state.lock().unwrap().projects.clone();
    drop(Arc::into_inner(state).unwrap());
    let original = lab.0.join("v2/ion.sqlite3");
    let copy = lab.0.join("closed.sqlite3");
    fs::copy(&original, &copy).unwrap();
    let out = v3::stage(&stage, Source::Sqlite(&copy)).unwrap();
    let db = v3::inspect(&out).unwrap();
    let (p, t) = (text(&project), text(&task));
    let sidebar = pages::sidebar(&db, p, false, None).unwrap();
    assert_eq!(sidebar.len(), 1);
    assert_eq!(sidebar[0].cursor.task_id, t);
    let recent = pages::chat(&db, p, t, None).unwrap();
    assert_eq!(recent.len(), 10);
    let mut turns = pages::chat(&db, p, t, Some(recent[0].seq)).unwrap();
    turns.extend(recent);
    assert_eq!(turns.len(), 11);
    for (index, turn) in turns.iter().enumerate() {
        let n = index + 1;
        assert_eq!(turn.seq, n as i64);
        assert_eq!(turn.prompt, format!("Sample {n}"));
        assert_eq!(turn.outcome.as_deref(), Some("done"));
        let events = pages::events(&db, p, t, &turn.turn_id, 0).unwrap();
        assert!(
            events
                .iter()
                .any(|e| e.kind == "message" && e.display_text == Some(format!("Report {n}")))
        );
    }
    drop(db);
    #[cfg(debug_assertions)]
    {
        use crate::state::Database;
        let frozen = fs::read(&copy).unwrap();
        let mut d = Desktop::migrated(&stage, json!({}), &copy).unwrap();
        assert_eq!(
            d.command("/api/project", &json!({"cwd":cwd})).unwrap(),
            project
        );
        assert!(d.command("/api/project", &json!({"cwd":stage})).is_err());
        assert_eq!(d.projects[0]["tasks"][0]["turns"], json!([]));
        let page = d
            .command("/api/history", &json!({"project":project,"task":task}))
            .unwrap();
        assert_eq!(page["turns"][9]["text"], "Report 11");
        assert_eq!(page["before"], 2);
        let Database::V3(profile) = &d.store else {
            panic!()
        };
        assert_eq!(
            profile
                .db
                .query_row(
                    "SELECT revision,first_write_revision FROM profile",
                    [],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?))
                )
                .unwrap(),
            (0, None)
        );
        // No provider ran and no deletion occurred. Rehearse pre-write fallback on
        // a separate copy, so neither the original nor the staged input is opened for writes.
        drop(d);
        assert_eq!(fs::read(&copy).unwrap(), frozen);
        let fallback = lab.0.join("fallback");
        fs::create_dir_all(fallback.join("v2")).unwrap();
        fs::copy(&copy, fallback.join("v2/ion.sqlite3")).unwrap();
        assert_eq!(
            Desktop::open(&fallback, json!({})).unwrap().projects,
            history
        );
        let mut d = Desktop::migrated(&stage, json!({}), &copy).unwrap();
        d.models = json!([{"id":"fixture","efforts":["low"]}]);
        let epoch = d.snapshot(None)["projects"][0]["admissionEpoch"]
            .as_str()
            .unwrap()
            .to_owned();
        let req = json!({"project":project,"task":task,"clientOperationId":format!("{epoch}:next"),"prompt":"Continue migrated history","access":"approval"});
        let app = Arc::new(Mutex::new(d));
        let (saved, run) = app.lock().unwrap().send(&app, &req).unwrap();
        assert_eq!(saved, task);
        let run = run.unwrap();
        run.change(true, |task| {
            let t = crate::state::last(task);
            t["startedAt"] = t["at"].clone();
            Ok(())
        })
        .unwrap();
        run.finish(Ok(json!("Report 12")));
        assert!(app.lock().unwrap().failure.is_none());
        drop(run);
        drop(app);
        // The migrated home must never fall through to v2 or the fresh sandbox.
        assert!(Desktop::open(&stage, json!({})).is_err());
        assert!(Desktop::sandbox(&stage, json!({})).is_err());
        for _ in 0..2 {
            let mut d = Desktop::migrated(&stage, json!({}), &copy).unwrap();
            assert_eq!(
                d.snapshot(None)["projects"][0]["tasks"][0]["turns"],
                json!([])
            );
            let page = d
                .command("/api/history", &json!({"project":project,"task":task}))
                .unwrap();
            let earlier = d
                .command(
                    "/api/history",
                    &json!({"project":project,"task":task,"before":page["before"]}),
                )
                .unwrap();
            assert!(earlier["before"].is_null());
            let mut turns = earlier["turns"].as_array().unwrap().clone();
            turns.extend_from_slice(page["turns"].as_array().unwrap());
            assert_eq!(turns.len(), 12);
            for (i, t) in turns.iter().enumerate() {
                assert_eq!(t["text"], format!("Report {}", i + 1));
                assert_eq!(t["status"], "done");
            }
            let app = Arc::new(Mutex::new(d));
            let (existing, run) = app.lock().unwrap().send(&app, &req).unwrap();
            assert_eq!(existing, task);
            assert!(run.is_none());
        }
        assert_eq!(fs::read(&copy).unwrap(), frozen);
        assert!(!stage.join("v2").exists());
    }
    let reopened = Desktop::open(&lab.0, json!({})).unwrap();
    assert_eq!(reopened.projects, history);
    assert_eq!(&fs::read(original).unwrap()[60..64], &2u32.to_be_bytes());
}

#[cfg(debug_assertions)]
#[test]
fn sandbox_lost_reply_crash_and_retry_never_launch_twice() {
    use crate::state::Database;
    let lab = Lab(std::env::temp_dir().join(format!("ion-retry-{}", id())));
    let mut d = Desktop::sandbox(&lab.0, json!({})).unwrap();
    let cwd = lab.0.join("workspace");
    fs::create_dir(&cwd).unwrap();
    d.models = json!([{"id":"fixture","efforts":["low"]}]);
    let project = d.command("/api/project", &json!({"cwd":cwd})).unwrap();
    let epoch = d.snapshot(None)["projects"][0]["admissionEpoch"]
        .as_str()
        .unwrap()
        .to_string();
    let request = json!({"project":project,"clientOperationId":format!("{epoch}:one"),"prompt":"Check receipt","access":"approval"});
    let state = Arc::new(Mutex::new(d));
    let (task, run) = state.lock().unwrap().send(&state, &request).unwrap();
    let run = run.unwrap();
    let replay = state.lock().unwrap().send(&state, &request).unwrap();
    assert_eq!(task, replay.0);
    assert!(replay.1.is_none());
    let mut personalized = request.clone();
    personalized["personalization"] =
        json!({"name":"Luna","personality":"Friendly","instructions":"Keep it short."});
    assert!(state.lock().unwrap().send(&state, &personalized).is_err());
    let mut changed = request.clone();
    changed["prompt"] = json!("Changed intent");
    assert!(state.lock().unwrap().send(&state, &changed).is_err());
    run.change(true, |task| {
        let t = crate::state::last(task);
        t["startedAt"] = t["at"].clone();
        t["reviewRequired"] = json!(true);
        Ok(())
    })
    .unwrap();
    // Simulate process loss with a durable admission but no terminal reply.
    drop(run);
    drop(state);
    let mut d = Desktop::sandbox(&lab.0, json!({})).unwrap();
    let saved = d
        .command("/api/history", &json!({"project":project,"task":task}))
        .unwrap();
    assert_eq!(saved["turns"][0]["status"], "stopped");
    assert_eq!(saved["turns"][0]["reviewState"], "incomplete");
    d.models = json!([{"id":"fixture","efforts":["low"]}]);
    let state = Arc::new(Mutex::new(d));
    let mut d = state.lock().unwrap();
    let (saved, again) = d.send(&state, &request).unwrap();
    assert_eq!(saved, task);
    assert!(again.is_none() && d.runs.is_empty());
    let mut stale = request.clone();
    stale["clientOperationId"] = json!("outdated:one");
    assert!(d.send(&state, &stale).is_err());
    let Database::V3(profile) = &d.store else {
        panic!()
    };
    assert_eq!(
        profile
            .db
            .query_row("SELECT count(*) FROM submissions", [], |r| r
                .get::<_, usize>(0))
            .unwrap(),
        1
    );
    profile.db.execute_batch("CREATE TEMP TRIGGER fail_receipt BEFORE INSERT ON submissions BEGIN SELECT RAISE(ABORT,'denied'); END;").unwrap();
    changed["clientOperationId"] = json!(format!("{epoch}:two"));
    assert!(d.send(&state, &changed).is_err());
    assert!(d.runs.is_empty());
    assert_eq!(
        d.store.load().unwrap()[0]["tasks"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(!lab.0.join("v2").exists());
}

#[cfg(debug_assertions)]
fn check_prewrite_fixture(
    profile: &v3::desktop_profile::Profile,
    journal: &std::path::Path,
    cwd: &std::path::Path,
) {
    // These synthetic sources contain only finished, read-only work.
    profile.db.query_row(
        "SELECT 1 FROM profile WHERE revision=0 AND first_write_revision IS NULL
          AND NOT EXISTS (SELECT 1 FROM submissions)
          AND NOT EXISTS (SELECT 1 FROM sessions)
          AND NOT EXISTS (SELECT 1 FROM operations WHERE state!='legacy_receipt' OR json_extract(result,'$.success') IS NOT 1)
          AND (SELECT count(*) FROM turns WHERE outcome='done' AND turn_id!='halted')=2
          AND (SELECT count(*) FROM turns)=3
          AND EXISTS (SELECT 1 FROM turns WHERE turn_id='halted' AND task_id='retired' AND outcome='stopped')
          AND NOT EXISTS (SELECT 1 FROM jobs WHERE turn_id='halted')
          AND NOT EXISTS (SELECT 1 FROM jobs WHERE status!='done' OR access!='read_only' OR work_ref IS NOT NULL)",
        [], |_| Ok(())).unwrap();
    assert!(
        fs::read(journal.join("deletions.jsonl"))
            .unwrap()
            .is_empty()
    );
    assert!(fs::read_dir(cwd).unwrap().next().is_none());
}

#[test]
#[cfg(debug_assertions)]
#[ignore = "node tests/rollback-oracle.mjs supplies the archived Electron runtime"]
fn postwrite_oracle() {
    use crate::state::Database;
    use ion_storage::v3::rollback::export_electron;
    let root = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("ion-reverse-{}", id()));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let lab = Lab(root);
    let home = lab.0.join("profile");
    let cwd = lab.0.join("Northstar");
    let source = lab.0.join("projects.json");
    let candidate = lab.0.join("candidate");
    fs::create_dir(&home).unwrap();
    fs::create_dir(&cwd).unwrap();
    let halted = json!({"id":"halted","at":3,"prompt":"Stop this read","access":"approval",
        "status":"stopped","text":"Partial response","jobs":[]});
    let prior = json!({"id":"prior","at":2,"prompt":"@QA @Delivery Prior checklist",
        "mentions":[{"id":"qa","name":"QA"}],"departmentMentions":[{"id":"delivery","name":"Delivery"}],
        "resources":{"mode":"balanced","maxAgents":6,"parallel":3},
        "access":"approval","status":"done","text":"Checks complete","jobs":[]});
    let report = json!({"id":"job-qa","botId":"qa","name":"QA","role":"Check","kind":"qa","roleReason":"Requested by you.",
            "prompt":"Check the release list","criteria":[],"model":"fixture","effort":"low","modelPinned":false,"effortPinned":false,"modelReason":"Selected for checks","effortReason":"Short task","reviewOnly":true,"status":"done","text":"Three checks passed"});
    let original = json!([{"id":"p","name":"Northstar","cwd":cwd,"departments":[],"bots":[
        {"id":"qa","name":"QA","role":"Check","kind":"qa","reviewer":true}],
        "tasks":[{"id":"archive","title":"Original history","threads":{},"turns":[{"id":"baseline","at":1,
        "prompt":"Original history","mentions":[],"departmentMentions":[],"resources":{"mode":"auto","maxAgents":12,"parallel":6},
          "access":"approval","status":"done","text":"Archived answer","jobs":[report]}]},
        {"id":"retired","title":"Prior release","threads":{},"pinned":true,"turns":[prior,halted]}]}]);
    fs::write(&source, original.to_string()).unwrap();
    let open = || Desktop::migrated(&home, json!({}), &source).unwrap();
    let mut desktop = open();
    let journal = lab.0.join("journal");
    fs::DirBuilder::new().mode(0o700).create(&journal).unwrap();
    let Database::V3(profile) = &desktop.store else {
        panic!()
    };
    let head = v3::deletion::initialize(&profile.db, &journal).unwrap();
    let verify_reader = |candidate: &std::path::Path, saved: &[u8]| {
        for _ in 0..2 {
            let status = std::process::Command::new("node")
                .arg(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../tests/rollback-oracle.mjs"
                ))
                .arg("--verify")
                .env("ION_HOME", candidate)
                .env("HOME", &lab.0)
                .env("CODEX_HOME", lab.0.join("codex"))
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(fs::read(candidate.join("projects.json")).unwrap(), saved);
        }
    };
    check_prewrite_fixture(profile, &journal, &cwd);
    let fallback = lab.0.join("fallback");
    fs::create_dir(&fallback).unwrap();
    let frozen = original.to_string();
    assert_eq!(fs::read_to_string(&source).unwrap(), frozen);
    fs::copy(&source, fallback.join("projects.json")).unwrap();
    verify_reader(&fallback, frozen.as_bytes());
    check_prewrite_fixture(profile, &journal, &cwd);
    assert_eq!(fs::read_to_string(&source).unwrap(), frozen);
    desktop.command("/api/bot",&json!({"project":"p","id":"qa","name":"QA","role":"Verify releases","kind":"qa","reviewer":true})).unwrap();
    desktop
        .command(
            "/api/chat",
            &json!({"project":"p","task":"archive","title":"Release history","pinned":true}),
        )
        .unwrap();
    desktop
        .command(
            "/api/chat",
            &json!({"project":"p","task":"retired","archived":true}),
        )
        .unwrap();
    drop(desktop);
    let mut d = open();
    let Database::V3(profile) = &d.store else {
        panic!()
    };
    let log = journal.join("deletions.jsonl");
    let held = journal.join("held");
    fs::rename(&log, &held).unwrap();
    assert!(export_electron(profile, &source, &candidate, &head).is_err());
    fs::rename(&held, &log).unwrap();
    fs::write(&log, b"unverified").unwrap();
    assert!(export_electron(profile, &source, &candidate, &head).is_err());
    assert!(!candidate.exists());
    fs::write(&log, b"").unwrap();
    fs::write(&source, b"[]").unwrap();
    assert!(export_electron(profile, &source, &candidate, &head).is_err());
    assert!(!candidate.exists());
    fs::write(&source, original.to_string()).unwrap();
    export_electron(profile, &source, &candidate, &head).unwrap();
    assert!(export_electron(profile, &source, &candidate, &head).is_err());
    let saved = fs::read(candidate.join("projects.json")).unwrap();
    let mut expected = original.clone();
    expected[0]["bots"][0]["role"] = json!("Verify releases");
    expected[0]["tasks"][0]["title"] = json!("Release history");
    expected[0]["tasks"][0]["pinned"] = json!(true);
    expected[0]["tasks"][0]["threads"] = json!({});
    expected[0]["tasks"][1]["archived"] = json!(true);
    expected[0]["tasks"][1]["pinned"] = json!(false);
    expected[0]["tasks"][1]["threads"] = json!({});
    assert_eq!(serde_json::from_slice::<Value>(&saved).unwrap(), expected);
    verify_reader(&candidate, &saved);
    d.models = json!([{"id":"fixture","efforts":["low"]}]);
    let req = json!({"project":"p","task":"archive","prompt":"New v3 request","access":"approval",
        "clientOperationId":format!("{}:send",profile.epoch().unwrap())});
    d.command("/api/turn", &req).unwrap();
    drop(d);
    let d = open();
    let Database::V3(profile) = &d.store else {
        panic!()
    };
    let denied = lab.0.join("denied");
    assert!(export_electron(profile, &source, &denied, &head).is_err());
    assert!(!denied.exists());
    assert_eq!(fs::read_to_string(source).unwrap(), original.to_string());
    let saved = ion_storage::v3::desktop_read::chat(&profile.db, "p", "archive", None).unwrap();
    assert_eq!(saved["turns"][1]["status"], "stopped");
    assert_eq!(saved["turns"][1]["prompt"], "New v3 request");
}
#[test]
#[cfg(debug_assertions)]
fn sqlite_v2_downgrade_preserves_metadata_but_refuses_new_work() {
    use crate::state::Database;
    use ion_storage::{Store, v3::rollback::export_sqlite_v2};

    let root = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("ion-downgrade-{}", id()));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let output = Lab(root);
    let lab = Lab(output.0.join("lab"));
    let custody = Lab(std::env::temp_dir().canonicalize().unwrap().join(id()));
    for dir in [&lab.0, &custody.0] {
        fs::DirBuilder::new().mode(0o700).create(dir).unwrap();
    }
    let home = lab.0.join("profile");
    let journal = lab.0.join("journal");
    let cwd = lab.0.join("Northstar");
    for dir in [&home, &journal, &cwd] {
        fs::DirBuilder::new().mode(0o700).create(dir).unwrap();
    }
    let source = lab.0.join("closed.sqlite3");
    let halted = json!({"id":"halted","at":3,"prompt":"Stop this read","access":"approval",
        "status":"stopped","text":"Partial response","jobs":[]});
    let prior = json!({"id":"prior","at":2,"prompt":"@QA @Delivery Prior checklist",
        "mentions":[{"id":"qa","name":"QA"}],"departmentMentions":[{"id":"delivery","name":"Delivery"}],
        "resources":{"mode":"balanced","maxAgents":6,"parallel":3},
        "access":"approval","status":"done","text":"Checks complete","jobs":[]});
    let report = json!({"id":"job-qa","botId":"qa","name":"QA","role":"Check","kind":"qa","roleReason":"Requested by you.",
            "prompt":"Check the release list","reviewOnly":true,"readOnly":true,"review":false,"temporary":false,"dependsOn":[],"operationId":"checks","status":"done","text":"Three checks passed"});
    let original = json!([{"id":"p","name":"Northstar","cwd":cwd,"departments":[],
        "bots":[{"id":"qa","name":"QA","role":"Check","kind":"qa","reviewer":true}],
        "tasks":[{"id":"t","title":"Baseline","threads":{},"pinned":false,"archived":false,
          "turns":[{"id":"u","at":1,"prompt":"Baseline","mentions":[],"departmentMentions":[],"resources":{"mode":"auto","maxAgents":12,"parallel":6},
          "access":"approval","status":"done","text":"Original reply","jobs":[report]}]},
          {"id":"retired","title":"Prior release","threads":{},"pinned":true,"archived":false,"turns":[prior,halted]}]}]);
    let seed = lab.0.join("seed");
    let mut store = Store::open(&seed).unwrap();
    store.save(&original).unwrap();
    let key = r#"["p","u","chief","checks"]"#;
    assert!(store.claim(key, &"a".repeat(64)).unwrap());
    store.finish(key, &json!({"success":true})).unwrap();
    drop(store);
    fs::copy(seed.join("v2/ion.sqlite3"), &source).unwrap();
    let frozen = fs::read(&source).unwrap();
    let open = || Desktop::migrated(&home, json!({}), &source).unwrap();
    let mut d = open();
    let Database::V3(profile) = &d.store else {
        panic!()
    };
    let head = v3::deletion::initialize(&profile.db, &journal).unwrap();
    let verify_reader = |candidate: &std::path::Path| {
        if let Some(reader) = std::env::var_os("ION_V2_ORACLE") {
            assert!(
                std::process::Command::new(reader)
                    .arg(candidate)
                    .status()
                    .unwrap()
                    .success()
            );
        }
    };
    check_prewrite_fixture(profile, &journal, &cwd);
    assert_eq!(fs::read(&source).unwrap(), frozen);
    let fallback = lab.0.join("fallback");
    fs::create_dir_all(fallback.join("v2")).unwrap();
    fs::copy(&source, fallback.join("v2/ion.sqlite3")).unwrap();
    verify_reader(&fallback);
    assert_eq!(fs::read(fallback.join("v2/ion.sqlite3")).unwrap(), frozen);
    check_prewrite_fixture(profile, &journal, &cwd);
    assert_eq!(fs::read(&source).unwrap(), frozen);
    d.command(
        "/api/chat",
        &json!({"project":"p","task":"t","title":"Release","pinned":true}),
    )
    .unwrap();
    d.command(
        "/api/chat",
        &json!({"project":"p","task":"retired","archived":true}),
    )
    .unwrap();
    d.command("/api/bot",&json!({"project":"p","id":"qa","name":"QA","role":"Verify releases","kind":"qa","reviewer":true})).unwrap();
    drop(d);

    let mut d = open();
    let Database::V3(profile) = &d.store else {
        panic!()
    };
    let candidate = lab.0.join("candidate");
    export_sqlite_v2(profile, &source, &candidate, &head).unwrap();
    let database = candidate.join("v2/ion.sqlite3");
    let exported = fs::read(&database).unwrap();
    assert_eq!(&exported[60..64], &2u32.to_be_bytes());
    let mut expected = original;
    expected[0]["bots"][0]["role"] = json!("Verify releases");
    expected[0]["tasks"][0]["title"] = json!("Release");
    expected[0]["tasks"][0]["pinned"] = json!(true);
    expected[0]["tasks"][1]["archived"] = json!(true);
    expected[0]["tasks"][1]["pinned"] = json!(false);
    for _ in 0..2 {
        let reader = Desktop::open(&candidate, json!({})).unwrap();
        assert!(matches!(reader.store, Database::V2(_)));
        assert_eq!(reader.projects, expected);
    }
    verify_reader(&candidate);
    assert!(export_sqlite_v2(profile, &source, &candidate, &head).is_err());
    assert_eq!(fs::read(&database).unwrap(), exported);
    let request = json!({"project":"p","task":"t","access":"approval","prompt":"New work",
        "clientOperationId":format!("{}:send",profile.epoch().unwrap())});
    d.models = json!([{"id":"fixture","efforts":["low"]}]);
    d.command("/api/turn", &request).unwrap();
    drop(d);
    let reopened = open();
    let Database::V3(profile) = &reopened.store else {
        panic!()
    };
    let denied = lab.0.join("denied");
    assert!(export_sqlite_v2(profile, &source, &denied, &head).is_err());
    assert!(!denied.exists());
    assert_eq!(fs::read(&source).unwrap(), frozen);
    let chat = v3::desktop_read::chat(&profile.db, "p", "t", None).unwrap();
    assert_eq!(chat["turns"][1]["prompt"], "New work");
    assert_eq!(chat["turns"][1]["status"], "stopped");
    let receipt = |profile: &v3::desktop_profile::Profile| {
        profile.db.query_row(
            "SELECT json_array(project_id,client_operation_id,request_digest,task_id,turn_id,accepted_at)
             FROM submissions WHERE project_id='p' AND task_id='t' AND client_operation_id=?",
            [text(&request["clientOperationId"])],
            |r| r.get::<_, String>(0),
        ).unwrap()
    };
    let retained = receipt(profile);
    let mut history = v3::desktop_read::load(&profile.db).unwrap();
    // The older writer cannot preserve this receipt. Recover the exact v3
    // history even if both the primary and the closed v2 source are offline.
    let seal = v3::recovery::capture(
        profile,
        Source::Sqlite(&source),
        &head,
        std::time::SystemTime::now() + std::time::Duration::from_secs(300),
    )
    .unwrap();
    let primary = PathBuf::from(profile.db.path().unwrap());
    v3::recovery::custody::initialize(&custody.0, &lab.0, &head).unwrap();
    v3::recovery::custody::checkpoint(&custody.0, &lab.0, &head, &seal).unwrap();
    drop(reopened);
    fs::rename(&home, lab.0.join("offline-profile")).unwrap();
    fs::rename(&source, lab.0.join("offline-source")).unwrap();
    for _ in 0..2 {
        let view = v3::recovery::open(&lab.0, &seal, &head).unwrap();
        assert_eq!(view.chat("p", "t", None).unwrap(), chat);
    }
    fs::rename(lab.0.join("offline-profile"), &home).unwrap();
    fs::rename(primary, lab.0.join("held.sqlite3")).unwrap();
    drop(v3::recovery::restore_with_custody(&lab.0, &custody.0).unwrap());
    fs::rename(lab.0.join("recovery"), output.0.join("checkpoint")).unwrap();
    fs::rename(&cwd, output.0.join("offline-workspace")).unwrap();
    for _ in 0..2 {
        let state = Arc::new(Mutex::new(Desktop::offline(&home, &custody.0).unwrap()));
        let before = state.lock().unwrap().snapshot(None);
        assert_eq!(before["projects"][0]["recovery"], "read-only");
        assert!(before["projects"][0].get("admissionEpoch").is_none());
        assert_eq!(
            crate::connection::setup(&state, "status", None, || unreachable!()).unwrap(),
            json!({"models":[],"offline":true})
        );
        for action in ["choose", "auto"] {
            assert!(crate::connection::setup(&state, action, None, || unreachable!()).is_err());
        }
        let mut offline = state.lock().unwrap();
        assert_eq!(offline.connection, json!({"reviewed":true}));
        for (route, data) in [
            ("/api/turn", request.clone()),
            (
                "/api/chat",
                json!({"project":"p","task":"t","title":"Denied"}),
            ),
            (
                "/api/stop",
                json!({"project":"p","turn":chat["turns"][1]["id"]}),
            ),
        ] {
            assert_eq!(
                offline.command(route, &data).unwrap_err(),
                "Recovered history is read-only."
            );
        }
        assert_eq!(offline.snapshot(None)["projects"], before["projects"]);
        let recovered = offline
            .command("/api/history", &json!({"project":"p","task":"t"}))
            .unwrap();
        assert_eq!(recovered["turns"], chat["turns"]);
    }
    assert_eq!(fs::read(lab.0.join("offline-source")).unwrap(), frozen);

    // Restore the controlled inputs. Only the restored generation may accept
    // metadata edits. The held primary and original v2 source stay untouched.
    fs::rename(lab.0.join("offline-source"), &source).unwrap();
    fs::rename(output.0.join("offline-workspace"), &cwd).unwrap();
    fs::rename(output.0.join("checkpoint"), lab.0.join("recovery")).unwrap();
    let held = fs::read(lab.0.join("held.sqlite3")).unwrap();
    let mut writer = v3::recovery::reopen_with_custody(&lab.0, &custody.0).unwrap();
    assert_eq!(writer.history().unwrap(), history);
    let tasks = &mut history[0]["tasks"];
    assert_eq!(tasks[1]["id"], "retired");
    assert_eq!(tasks[1]["archived"], true);
    assert_eq!(tasks[0]["id"], "t");
    tasks[0]["title"] = json!("Recovered release");
    writer.edit_chat("p", &tasks[0]).unwrap();
    drop(writer);
    for _ in 0..2 {
        let view = v3::recovery::offline(&lab.0, &custody.0).unwrap();
        assert_eq!(v3::desktop_read::load(&view.db).unwrap(), history);
        assert_eq!(receipt(&view), retained);
        assert_eq!(fs::read(&source).unwrap(), frozen);
        assert_eq!(fs::read(lab.0.join("held.sqlite3")).unwrap(), held);
    }
}

#[test]
#[cfg(debug_assertions)]
fn reviewed_recovery_limits_fresh_admission_and_preserves_interrupted_receipts() {
    reviewed_chat(Reviewed::Interrupted)
}
#[test]
#[cfg(debug_assertions)]
fn reviewed_recovery_authenticates_the_new_chat_on_every_write() {
    reviewed_chat(Reviewed::Complete)
}
#[cfg(debug_assertions)]
#[test]
fn reviewed_recovery_stops_unexpected_acp_events() {
    for event in ["--reviewed-permission", "--reviewed-tool"] {
        reviewed_chat(Reviewed::Event(event));
    }
}
#[cfg(debug_assertions)]
#[test]
fn reviewed_recovery_holds_after_failed_admission_commit() {
    reviewed_chat(Reviewed::FailedCommit)
}
#[cfg(debug_assertions)]
#[test]
fn reviewed_recovery_stops_showing_work_after_failed_reply_commit() {
    reviewed_chat(Reviewed::FailedReply)
}
#[cfg(debug_assertions)]
enum Reviewed {
    Complete,
    Interrupted,
    Event(&'static str),
    FailedCommit,
    FailedReply,
}
#[cfg(debug_assertions)]
fn reviewed_chat(case: Reviewed) {
    const FAIL_COMMIT: &str = "CREATE TEMP TABLE parent(id INTEGER PRIMARY KEY);
          CREATE TEMP TABLE child(id INTEGER REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED);
          CREATE TEMP TRIGGER fail_commit AFTER UPDATE ON main.profile
          BEGIN INSERT INTO child VALUES (1); END;";
    let interrupt = !matches!(case, Reviewed::Complete);
    let event = if let Reviewed::Event(event) = case {
        Some(event)
    } else {
        None
    };
    use crate::state::Database;
    use crate::state::Recovery;
    use std::time::{Duration, SystemTime};
    use v3::recovery::{self, custody};
    let private = |parent: &std::path::Path, name: &str| {
        let p = parent.join(name);
        fs::DirBuilder::new().mode(0o700).create(&p).unwrap();
        p
    };
    let tmp = std::env::temp_dir().canonicalize().unwrap();
    let out = Lab(private(&tmp, &id()));
    let trust = Lab(private(&tmp, &id()));
    let lab = private(&out.0, "lab");
    let home = private(&lab, "profile");
    let cwd = private(&lab, "Harbor");
    let journal = private(&lab, "journal");
    let path = lab.join("projects.json");
    fs::write(
        &path,
        json!([{"id":"harbor","name":"Harbor","cwd":cwd,"tasks":[],"departments":[],"bots":[]}])
            .to_string(),
    )
    .unwrap();
    let frozen = fs::read(&path).unwrap();
    let mut d = Desktop::migrated(&home, json!({}), &path).unwrap();
    let Database::V3(profile) = &d.store else {
        panic!()
    };
    let head = v3::deletion::initialize(&profile.db, &journal).unwrap();
    custody::initialize(&trust.0, &lab, &head).unwrap();
    let original = profile.epoch().unwrap();
    let database = PathBuf::from(profile.db.path().unwrap());
    let request = |epoch: &str, prompt: &str| json!({"project":"harbor","clientOperationId":format!("{epoch}:one"),"prompt":prompt,"access":"approval","model":"gpt-6.3-astra","effort":"low"});
    d.models = json!([{"id":"gpt-6.3-astra","efforts":["low"]}]);
    assert!(d.snapshot(None)["projects"][0].get("recovery").is_none());
    let state = Arc::new(Mutex::new(d));
    let (_, run) = state
        .lock()
        .unwrap()
        .send(&state, &request(&original, "Before"))
        .unwrap();
    let run = run.unwrap();
    run.change(true, |task| {
        let t = crate::state::last(task);
        t["startedAt"] = t["at"].clone();
        Ok(())
    })
    .unwrap();
    run.finish(Ok(json!("Saved")));
    drop(run);
    if !interrupt {
        let mut more = request(&original, "Earlier question");
        more["clientOperationId"] = json!(format!("{original}:two"));
        let (_, run) = state.lock().unwrap().send(&state, &more).unwrap();
        let run = run.unwrap();
        run.change(true, |task| {
            let t = crate::state::last(task);
            t["startedAt"] = t["at"].clone();
            Ok(())
        })
        .unwrap();
        run.finish(Ok(json!("Earlier reply")));
    }
    let d = Arc::into_inner(state).unwrap().into_inner().unwrap();
    let Database::V3(profile) = &d.store else {
        panic!()
    };
    // Electron cannot preserve the native admission receipt. Keep the
    // original intact and recover via the compatible v3 archive instead.
    let denied = lab.join("denied");
    assert!(v3::rollback::export_electron(profile, &path, &denied, &head).is_err());
    assert!(!denied.try_exists().unwrap());
    assert_eq!(fs::read(&path).unwrap(), frozen);
    let proof = recovery::capture(
        profile,
        Source::Electron(&path),
        &head,
        SystemTime::now() + Duration::from_secs(60),
    )
    .unwrap();
    custody::checkpoint(&trust.0, &lab, &head, &proof).unwrap();
    drop(d);
    fs::rename(database, lab.join("held.sqlite3")).unwrap();
    drop(recovery::restore_with_custody(&lab, &trust.0).unwrap());
    let (restored_head, restored_proof) = custody::restored(&trust.0, &lab).unwrap();
    assert_eq!(restored_head.digest, head.digest);
    assert_eq!(restored_proof, proof);
    let offline = || {
        Desktop::reviewed(
            &home,
            json!({"executable":"/unused/adapter","codexPath":"/unused/cli"}),
            &path,
            &trust.0,
            Recovery::Offline,
        )
    };
    {
        let state = Arc::new(Mutex::new(offline().unwrap()));
        assert_eq!(
            crate::connection::setup(&state, "status", None, || unreachable!()).unwrap()["offline"],
            true
        );
        let mut desktop = state.lock().unwrap();
        assert_eq!(desktop.connection, json!({"reviewed":true}));
        let snapshot = desktop.snapshot(None);
        assert!(snapshot["projects"][0].get("admissionEpoch").is_none());
        assert_eq!(snapshot["projects"][0]["recovery"], "read-only");
        assert!(desktop.send(&state, &request(&original, "Before")).is_err());
        assert!(
            desktop
                .command("/api/chat", &json!({"project":"harbor"}))
                .is_err()
        );
        assert!(offline().is_err());
        assert!(
            fs::File::open(journal.join("deletions.jsonl"))
                .unwrap()
                .try_lock()
                .is_err()
        );
        let Database::V3(profile) = &desktop.store else {
            panic!()
        };
        assert!(!profile.db.is_autocommit());
        assert!(
            profile
                .db
                .execute("UPDATE tasks SET title='Denied'", [])
                .is_err()
        );
    }
    let agent = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/agent.mjs");
    let open = |activate: bool| {
        Desktop::reviewed(
            &home,
            json!({"executable":agent,"args":event.into_iter().collect::<Vec<_>>()}),
            &path,
            &trust.0,
            if activate {
                Recovery::Activate("After".into())
            } else {
                Recovery::Reopen
            },
        )
    };
    assert!(open(false).is_err());
    let extra = cwd.join("effect");
    fs::write(&extra, b"x").unwrap();
    assert!(open(true).is_err());
    fs::remove_file(&extra).unwrap();
    let renew = |previous: &str| {
        Desktop::reviewed(
            &home,
            json!({"executable":agent}),
            &path,
            &trust.0,
            Recovery::Renew {
                previous: previous.into(),
                prompt: "Another".into(),
            },
        )
    };
    let head_path = trust.0.join("head.json");
    let before_review = fs::read(&head_path).unwrap();
    let mut d = open(true).unwrap();
    let snapshot = d.snapshot(None);
    let shown = &snapshot["projects"][0];
    assert_eq!(shown["recovery"], "approved");
    assert_eq!(shown["approvedPrompt"], "After");
    assert_eq!(
        crate::state::list(&shown["tasks"]).len(),
        if interrupt { 1 } else { 2 }
    );
    let epoch = shown["admissionEpoch"].as_str().unwrap().to_owned();
    assert_ne!(original, epoch);
    d.models = json!([{"id":"gpt-6.3-astra","efforts":["low"]}]);
    // The local database and witness are insufficient if the separate
    // custody record has been replaced since approval.
    let approved = fs::read(&head_path).unwrap();
    assert_ne!(before_review, approved);
    let state = Arc::new(Mutex::new(d));
    let send = |data: &Value| state.lock().unwrap().send(&state, data);
    fs::write(&head_path, &before_review).unwrap();
    assert!(send(&request(&epoch, "After")).is_err());
    fs::write(&head_path, &approved).unwrap();
    assert!(send(&request(&original, "Before")).is_err());
    assert!(send(&request(&epoch, "Not approved")).is_err());
    let req = request(&epoch, "After");
    for (field, invalid) in [
        ("model", json!("")),
        ("effort", json!("")),
        ("access", json!("full")),
        ("mentions", json!([{"id":"qa","name":"QA"}])),
        ("task", json!("previous")),
    ] {
        let mut changed = req.clone();
        changed[field] = invalid;
        assert!(send(&changed).is_err());
    }
    fs::write(&extra, b"x").unwrap();
    assert!(send(&req).is_err());
    fs::remove_file(&extra).unwrap();
    let database = home.join("restored/ion.sqlite3");
    if matches!(case, Reviewed::FailedCommit | Reviewed::FailedReply) {
        let run = if matches!(case, Reviewed::FailedReply) {
            let run = send(&req).unwrap().1.unwrap();
            run.change(true, |task| {
                let t = crate::state::last(task);
                t["startedAt"] = t["at"].clone();
                Ok(())
            })
            .unwrap();
            run.change(false, |task| {
                crate::state::last(task)["text"] = json!("Partial");
                Ok(())
            })
            .unwrap();
            Some(run)
        } else {
            None
        };
        let before_commit = fs::read(&head_path).unwrap();
        let saved = fs::read(&database).unwrap();
        let witness = fs::read(home.join("revision.witness")).unwrap();
        {
            let d = state.lock().unwrap();
            let Database::V3(profile) = &d.store else {
                panic!()
            };
            profile.db.execute_batch(FAIL_COMMIT).unwrap();
        }
        if let Some(run) = run {
            run.finish(Ok(json!("Uncommitted reply")));
        } else {
            let error = send(&req).err().unwrap();
            assert!(error.contains("No request was sent"), "{error}");
        }
        assert!(send(&req).is_err());
        assert_eq!(
            crate::connection::setup(&state, "status", None, || unreachable!()).unwrap(),
            json!({"models":[],"offline":true})
        );
        let mut d = state.lock().unwrap();
        assert!(d.runs.is_empty());
        let snapshot = d.snapshot(None);
        assert_eq!(snapshot["projects"][0]["recovery"], "read-only");
        assert!(snapshot["projects"][0].get("approvedPrompt").is_none());
        let message = text(&snapshot["saveError"]);
        assert!(!message.contains("FOREIGN KEY"));
        if matches!(case, Reviewed::FailedReply) {
            let turn = &snapshot["projects"][0]["tasks"][0]["turns"][0];
            assert_eq!(turn["status"], "stopped");
            assert_eq!(turn["text"], "Partial");
            assert!(message.contains("reply") && message.contains("Do not resend"));
        } else {
            assert!(message.contains("No request was sent"));
        }
        drop(d);
        drop(state);
        let ahead = fs::read(&head_path).unwrap();
        assert_ne!(ahead, before_commit);
        for _ in 0..2 {
            assert!(open(false).is_err());
            assert!(renew(&epoch).is_err());
            assert_eq!(fs::read(&head_path).unwrap(), ahead);
            assert_eq!(fs::read(&database).unwrap(), saved);
            assert_eq!(fs::read(home.join("revision.witness")).unwrap(), witness);
        }
        return;
    }
    let (task, run) = send(&req).unwrap();
    let mut again = req.clone();
    again["clientOperationId"] = json!(format!("{epoch}:two"));
    assert!(send(&again).is_err());
    let snapshot = state.lock().unwrap().snapshot(None);
    assert_eq!(snapshot["projects"][0]["recovery"], "read-only");
    assert!(snapshot["projects"][0].get("approvedPrompt").is_none());
    let run = run.unwrap();
    if let Some(event) = event {
        let result = crate::turns::execute(&run);
        assert!(
            run.stopped(),
            "{event} failed to stop the reviewed turn: {result:?}"
        );
        let snapshot = state.lock().unwrap().snapshot(None);
        assert!(snapshot["projects"][0]["request"].is_null());
        run.finish(result);
        assert!(fs::read_dir(&cwd).unwrap().next().is_none());
    } else if !interrupt {
        run.change(true, |task| {
            let turn = crate::state::last(task);
            turn["startedAt"] = turn["at"].clone();
            Ok(())
        })
        .unwrap();
        {
            let desktop = state.lock().unwrap();
            let Database::V3(profile) = &desktop.store else {
                panic!()
            };
            recovery::verify_delivery(profile, &run.turn, "After").unwrap();
            assert!(recovery::verify_delivery(profile, &run.turn, "Other").is_err());
            fs::write(&extra, b"appeared during setup").unwrap();
            assert!(recovery::verify_delivery(profile, &run.turn, "After").is_err());
            fs::remove_file(&extra).unwrap();
        }
        run.finish(Ok(json!("Second reply")));
    }
    drop(run);
    drop(state);
    assert!(open(true).is_err());
    assert!(recovery::reopen_with_custody(&lab, &trust.0).is_err());
    let state = Arc::new(Mutex::new(open(false).unwrap()));
    let status = crate::connection::setup(&state, "status", None, || unreachable!()).unwrap();
    assert_eq!(status, json!({"models":[],"offline":true}));
    let mut d = state.lock().unwrap();
    let snapshot = d.snapshot(None);
    assert_eq!(snapshot["projects"][0]["recovery"], "read-only");
    assert!(snapshot["projects"][0].get("approvedPrompt").is_none());
    assert!(d.send(&state, &again).is_err());
    let saved = d
        .command("/api/history", &json!({"project":"harbor","task":task}))
        .unwrap();
    if interrupt {
        assert_eq!(saved["turns"][0]["status"], "stopped");
    } else {
        assert_eq!(saved["turns"][0]["status"], "done");
        assert_eq!(saved["turns"][0]["text"], "Second reply");
    }
    assert!(d.send(&state, &req).unwrap().1.is_none());
    assert!(d.runs.is_empty());
    let Database::V3(profile) = &d.store else {
        panic!()
    };
    assert!(!profile.db.is_autocommit());
    assert!(snapshot["projects"][0].get("admissionEpoch").is_none());
    assert!(
        profile
            .db
            .execute("UPDATE tasks SET title='Denied'", [])
            .is_err()
    );
    let digest: String = profile
        .db
        .query_row(
            "SELECT request_digest FROM submissions WHERE task_id=?",
            [task.as_str().unwrap()],
            |r| r.get(0),
        )
        .unwrap();
    if event.is_some() {
        assert!(!digest.is_empty());
        assert!(!saved.to_string().contains("Unexpected continuation"));
        assert_eq!(saved["turns"][0]["prompt"], "After");
        assert!(fs::read_dir(&cwd).unwrap().next().is_none());
        return;
    }
    drop(d);
    drop(state);
    let clean = fs::read(&database).unwrap();
    let witness = fs::read(home.join("revision.witness")).unwrap();
    for sql in [
        "UPDATE turns SET prompt='Substituted' WHERE task_id=?",
        "UPDATE tasks SET title='Replaced' WHERE task_id=?",
        "UPDATE turn_events SET payload=json_set(payload,'$.text','Fake reply') WHERE turn_id=(SELECT turn_id FROM turns WHERE task_id=?)",
    ] {
        if interrupt && sql.starts_with("UPDATE turn_events") {
            continue;
        }
        // Exercise the underlying writer directly. The desktop has already
        // pinned all cold reopens to read-only transactions.
        let mut profile = recovery::reviewed(&lab, &trust.0, false).unwrap();
        assert_eq!(
            profile.db.execute(sql, [task.as_str().unwrap()]).unwrap(),
            1
        );
        assert!(profile.submit(&req, None).is_err());
        // An ordinary write must not authenticate an already altered row.
        assert!(
            profile
                .edit_chat("harbor", &json!({"id":task,"title":"Replace"}))
                .is_err()
        );
        drop(profile);
        assert!(open(false).is_err());
        assert_eq!(fs::read(home.join("revision.witness")).unwrap(), witness);
        fs::write(&database, &clean).unwrap();
    }
    // Receipts reject SQL updates. Flip one byte in the closed fixture,
    // preserving the record length, schema, revision and external witness.
    let mut damaged = clean.clone();
    let at = clean
        .windows(digest.len())
        .position(|v| v == digest.as_bytes())
        .unwrap()
        + digest.len()
        - 1;
    damaged[at] = if clean[at] == b'1' { b'2' } else { b'1' };
    fs::write(&database, damaged).unwrap();
    assert!(open(false).is_err());
    assert_eq!(fs::read(home.join("revision.witness")).unwrap(), witness);
    fs::write(&database, &clean).unwrap();
    drop(open(false).unwrap());
    assert!(renew(&original).is_err());
    if interrupt {
        assert!(renew(&epoch).is_err());
    } else {
        let first_head = fs::read(&head_path).unwrap();
        let mut next = renew(&epoch).unwrap();
        let next_epoch = next.snapshot(None)["projects"][0]["admissionEpoch"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_ne!(epoch, next_epoch);
        next.models = json!([{"id":"gpt-6.3-astra","efforts":["low"]}]);
        let state = Arc::new(Mutex::new(next));
        let send = |data: &Value| state.lock().unwrap().send(&state, data);
        assert!(send(&req).is_err());
        assert!(send(&request(&next_epoch, "After")).is_err());
        let approved = request(&next_epoch, "Another");
        let (second, run) = send(&approved).unwrap();
        let run = run.unwrap();
        assert_ne!(second, task);
        assert!(send(&approved).unwrap().1.is_none());
        run.change(true, |task| {
            let t = crate::state::last(task);
            t["startedAt"] = t["at"].clone();
            Ok(())
        })
        .unwrap();
        run.finish(Ok(json!("Third reply")));
        drop(run);
        drop(state);
        assert!(renew(&epoch).is_err());
        let latest = fs::read(&database).unwrap();
        let latest_guard = fs::read(home.join("revision.witness")).unwrap();
        let latest_head = fs::read(&head_path).unwrap();
        assert_ne!(first_head, latest_head);
        assert!(!String::from_utf8_lossy(&latest_head).contains("Another"));
        // Simulate rolling back both SQLite files to an internally valid pair.
        fs::write(&database, &clean).unwrap();
        fs::write(home.join("revision.witness"), &witness).unwrap();
        assert!(open(false).is_err());
        assert!(renew(&epoch).is_err());
        assert_eq!(fs::read(&head_path).unwrap(), latest_head);
        fs::write(&database, latest).unwrap();
        fs::write(home.join("revision.witness"), latest_guard).unwrap();
        fs::write(&head_path, first_head).unwrap();
        assert!(open(false).is_err());
        fs::write(&head_path, latest_head).unwrap();
        for _ in 0..2 {
            let state = Arc::new(Mutex::new(open(false).unwrap()));
            let mut d = state.lock().unwrap();
            assert!(d.send(&state, &req).is_err());
            let (retry, run) = d.send(&state, &approved).unwrap();
            assert_eq!(retry, second);
            assert!(run.is_none() && d.runs.is_empty());
            for (id, answer) in [(&task, "Second reply"), (&second, "Third reply")] {
                let saved = d
                    .command("/api/history", &json!({"project":"harbor","task":id}))
                    .unwrap();
                assert_eq!(saved["turns"][0]["text"], answer);
            }
        }
        // A deferred constraint fails at COMMIT, after custody is durable.
        // Neither the old SQLite pair nor a retry can override the newer head.
        let mut profile = recovery::reviewed(&lab, &trust.0, false).unwrap();
        let before = fs::read(&head_path).unwrap();
        profile.db.execute_batch(FAIL_COMMIT).unwrap();
        let error = profile
            .edit_chat("harbor", &json!({"id":second,"title":"Uncommitted"}))
            .unwrap_err();
        assert!(error.contains("FOREIGN KEY"), "{error}");
        assert_ne!(fs::read(&head_path).unwrap(), before);
        drop(profile);
        assert!(open(false).is_err());
        assert!(renew(&next_epoch).is_err());
        // Restore only the test control file to exercise workspace replacement independently.
        fs::write(&head_path, before).unwrap();
        drop(open(false).unwrap());
    }
    fs::rename(&cwd, lab.join("prior")).unwrap();
    fs::create_dir(&cwd).unwrap();
    assert!(open(false).is_err());
}

#[test]
#[cfg(debug_assertions)]
fn interrupted_dispatch_preserves_unknown_effect() {
    if let Ok(phase) = std::env::var("ION_TEST_CUT") {
        assert!(std::env::var_os("ION_TEST_INTERRUPTED_DISPATCH").is_some());
        interrupt_at(&phase);
        panic!("Missed dispatch interruption");
    }
    for phase in ["claim", "effect", "result", "reply", "worker"] {
        interrupt_at(phase);
    }
}

#[cfg(debug_assertions)]
fn interrupt_at(phase: &str) {
    use crate::state::Database;
    use sha2::{Digest, Sha256};
    use std::{
        os::unix::fs::MetadataExt,
        time::{Duration, Instant, SystemTime},
    };
    const CHILD: &str = "ION_TEST_INTERRUPTED_DISPATCH";
    let tmp = std::env::temp_dir().canonicalize().unwrap();
    let child = std::env::var(CHILD).ok();
    let output = if child.is_none() && phase == "worker" {
        let out = tmp.join(id());
        fs::DirBuilder::new().mode(0o700).create(&out).unwrap();
        Some(Lab(out))
    } else {
        None
    };
    if child.is_none() {
        let here = std::env::current_dir().unwrap();
        assert!(!here.join("work/.ion-fixture").exists());
    }
    let nonce = child.clone().unwrap_or_else(id);
    assert_eq!(uuid::Uuid::parse_str(&nonce).unwrap().to_string(), nonce);
    let root = output
        .as_ref()
        .map_or(&tmp, |out| &out.0)
        .join(format!("ion-flow-{nonce}"));
    let cwd = root.join("work");
    let source = root.join("projects.json");
    let home = root.join("profile");
    let journal = root.join("journal");
    let release = cwd.join("release.txt");
    let request = |epoch: &str| {
        json!({"project":"p","clientOperationId":format!("{epoch}:write"),
        "prompt":"@Engineering Test dispatch write ready","access":"approval"})
    };
    if child.is_some() {
        // Only proceed inside a fixture created by the parent test.
        assert_eq!(std::env::current_dir().unwrap(), root);
        assert_eq!(fs::read_to_string(cwd.join(".ion-fixture")).unwrap(), nonce);
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let flag = match phase {
            "effect" => "--interrupt-write",
            "worker" => "--exit-after-write",
            _ => "",
        };
        let config = json!({"cwd":cwd,"executable":repo.join("tests/fixtures/agent.mjs"),
            "interruptDispatch":phase,"args":[nonce,flag],"helper":repo.join("target/debug/ion-lite")});
        let mut d = Desktop::migrated(&home, config, &source).unwrap();
        d.models = json!([{"id":"gpt-6.3-astra","efforts":["low"]}]);
        let req = request(
            d.snapshot(None)["projects"][0]["admissionEpoch"]
                .as_str()
                .unwrap(),
        );
        let state = Arc::new(Mutex::new(d));
        let (_, run) = state.lock().unwrap().send(&state, &req).unwrap();
        let run = run.unwrap();
        if phase == "worker" {
            let result = crate::turns::execute(&run);
            run.finish(result);
            let view = state.lock().unwrap().snapshot(None);
            assert_eq!(
                view["projects"][0]["tasks"][0]["turns"][0]["effectState"],
                "pending"
            );
            std::process::exit(77)
        }
        let worker = std::thread::spawn(move || crate::turns::execute(&run));
        let start = Instant::now();
        while !cwd.join(".written").exists() {
            if worker.is_finished() {
                panic!("Unexpected dispatch result: {:?}", worker.join().unwrap())
            }
            assert!(start.elapsed() < Duration::from_secs(15));
            std::thread::sleep(Duration::from_millis(10));
        }
        std::process::exit(73)
    }
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let _lab = Lab(root.clone());
    let isolated = Lab(tmp.join(id()));
    let tmp = root.parent().unwrap();
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&isolated.0)
        .unwrap();
    for path in [&cwd, &home] {
        fs::DirBuilder::new().mode(0o700).create(path).unwrap();
    }
    fs::write(cwd.join(".ion-fixture"), &nonce).unwrap();
    let mut projects = json!([]);
    ion_core::update(
        &mut projects,
        "/api/project",
        &json!({"cwd":cwd}),
        &json!([]),
    )
    .unwrap();
    projects[0]["id"] = json!("p");
    fs::write(&source, projects.to_string()).unwrap();
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let binary = repo.join("target/debug/ion-lite");
    let trust = isolated.0.join("custody");
    let offline = |program: &std::path::Path| {
        let mut cmd = std::process::Command::new(program);
        cmd.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", &isolated.0)
            .env("TMPDIR", tmp)
            .env("ION_HOME", &home)
            .env("ION_V3_SANDBOX", "1")
            .env("ION_V3_MIGRATE_FROM", &source)
            .env("ION_RECOVERY_CUSTODY", &trust);
        cmd
    };
    if phase == "worker" {
        fs::DirBuilder::new().mode(0o700).create(&trust).unwrap();
        let unrelated = trust.join("unrelated");
        fs::write(&unrelated, b"preserve").unwrap();
        assert_eq!(
            offline(&binary)
                .arg("--prepare-recovery")
                .output()
                .unwrap()
                .status
                .code(),
            Some(1)
        );
        assert!(!journal.exists() && !home.join("active-profile.json").exists());
        assert_eq!(fs::read(&unrelated).unwrap(), b"preserve");
        fs::remove_file(unrelated).unwrap();
        assert!(
            offline(&binary)
                .arg("--prepare-recovery")
                .status()
                .unwrap()
                .success()
        );
    } else {
        fs::DirBuilder::new().mode(0o700).create(&journal).unwrap();
    }
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "v3_rehearsal::interrupted_dispatch_preserves_unknown_effect",
        ])
        .current_dir(&root)
        .env_clear()
        .env(CHILD, &nonce)
        .env("ION_TEST_CUT", phase)
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("TMPDIR", tmp)
        .env("HOME", &isolated.0)
        .status()
        .unwrap();
    let expected = match phase {
        "effect" => 73,
        "claim" => 74,
        "result" => 75,
        "reply" => 76,
        "worker" => 77,
        _ => unreachable!(),
    };
    assert_eq!(status.code(), Some(expected), "{phase}");
    let start = Instant::now();
    while cwd.join(".written").exists() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "Worker missed EOF"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let identity = || {
        if phase == "claim" {
            assert!(!release.try_exists().unwrap());
            return None;
        }
        let m = release.symlink_metadata().unwrap();
        assert!(m.is_file());
        assert_eq!(fs::read(&release).unwrap(), b"ready");
        Some((m.dev(), m.ino(), m.modified().unwrap()))
    };
    let capture = |stage: &str| {
        if let Some(output) = std::env::var_os("ION_EFFECT_CAPTURE") {
            let dir = PathBuf::from(output).join(stage);
            fs::create_dir(&dir).unwrap();
            assert!(
                offline(&binary)
                    .env_remove("ION_RECOVERY_CUSTODY")
                    .env("ION_ACP_EXECUTABLE", repo.join("tests/fixtures/agent.mjs"))
                    .env("ION_SMOKE", "history")
                    .env("ION_CAPTURE_DIR", dir)
                    .env(
                        "ION_CAPTURE_SCRIPT",
                        repo.join("tools/visual-oracle/effects.js")
                    )
                    .status()
                    .unwrap()
                    .success()
            );
        }
    };
    let written = identity();
    let mut intent = json!(["ion_dispatch",1,{"operationId":"fixture-1",
        "assignments":[{"botId":"engineering","prompt":"Write release ready","readOnly":false}],
        "review":{"botId":"qa","prompt":"Verify release file"}}]);
    intent.sort_all_objects();
    let digest = format!("sha256:v1:{:x}", Sha256::digest(intent.to_string()));
    let mut prior = None;
    for attempt in 0..2 {
        let d = Desktop::migrated(&home, json!({}), &source).unwrap();
        let state = Arc::new(Mutex::new(d));
        let mut d = state.lock().unwrap();
        let req = request(
            d.snapshot(None)["projects"][0]["admissionEpoch"]
                .as_str()
                .unwrap(),
        );
        let (task, run) = d.send(&state, &req).unwrap();
        assert!(run.is_none() && d.runs.is_empty());
        let Database::V3(profile) = &mut d.store else {
            panic!()
        };
        if phase != "effect" {
            use v3::dispatch::{self, Admission};
            let record:Value=profile.db.query_row("SELECT json_array(o.operation_id,s.task_id,s.turn_id,s.client_operation_id,s.request_digest,
                o.state,o.result,t.outcome,revision,json((SELECT json_group_array(json_array(job_id,status,report) ORDER BY seq) FROM jobs)))
                FROM operations o JOIN submissions s USING (turn_id,task_id) JOIN turns t USING(turn_id,task_id) CROSS JOIN profile
                WHERE o.logical_id='fixture-1' AND o.args_digest=? AND t.phase='terminal'
                  AND (SELECT count(*) FROM operations)=1 AND (SELECT count(*) FROM submissions)=1",
                [&digest],|r|r.get(0)).unwrap();
            assert_eq!(record[1], task);
            assert_eq!(record[3], req["clientOperationId"]);
            if let Some(old) = prior.replace(record.clone()) {
                assert_eq!(old, record)
            }
            assert_eq!(
                record[7],
                if phase == "worker" {
                    "partial"
                } else {
                    "stopped"
                }
            );
            let jobs = record[9].as_array().unwrap();
            assert_eq!(jobs.len(), 2);
            let w = dispatch::Write {
                turn: text(&record[2]),
                revision: record[8].as_i64().unwrap(),
                now: crate::state::now() as i64,
            };
            let repeated = dispatch::admit(&mut profile.db, w, &intent[2], &[]).unwrap();
            let receipt = if phase == "claim" {
                assert_eq!(record[5], "cancelled");
                assert!(
                    jobs.iter()
                        .all(|job| job[1] == "stopped" && job[2].is_null())
                );
                let Admission::Replay(r) = repeated else {
                    panic!()
                };
                assert!(
                    dispatch::checkpoint(&mut profile.db, w, &r.operation_id, &r.job_ids[0])
                        .is_err()
                );
                r
            } else if phase == "reply" {
                assert_eq!(record[5], "succeeded");
                assert_eq!(jobs[0][2], "Wrote release.txt");
                assert_eq!(jobs[1][2], "Read release.txt: ready");
                assert!(jobs.iter().all(|job| job[1] == "done"));
                let Admission::Replay(r) = repeated else {
                    panic!()
                };
                r
            } else {
                assert_eq!(record[5], "unknown", "{phase}");
                assert!(record[6].is_null());
                assert!(jobs.iter().all(|job| job[2].is_null()));
                if phase == "worker" {
                    assert_eq!(jobs[0][1], "failed");
                    assert_eq!(jobs[1][1], "skipped");
                    if attempt == 1 {
                        let (head, _) = v3::recovery::custody::load(&trust, &root).unwrap();
                        assert_eq!(
                            v3::deletion::delete_task(
                                &mut profile.db,
                                &journal,
                                &head,
                                text(&task)
                            )
                            .err()
                            .unwrap(),
                            "Reconcile outstanding work before deletion or checkpoint"
                        );
                        assert!(
                            v3::recovery::capture(
                                profile,
                                Source::Electron(&source),
                                &head,
                                SystemTime::now() + Duration::from_secs(60)
                            )
                            .is_err()
                        );
                    }
                } else {
                    assert!(jobs.iter().all(|job| job[1] == "stopped"));
                }
                let Admission::Unknown(r) = repeated else {
                    panic!()
                };
                r
            };
            assert_eq!(receipt.operation_id, record[0]);
            assert_eq!(json!(receipt.job_ids), json!([jobs[0][0], jobs[1][0]]));
            let mut altered = intent[2].clone();
            altered["assignments"][0]["prompt"] = json!("Overwrite");
            assert!(dispatch::admit(&mut profile.db, w, &altered, &[]).is_err());
            assert_eq!(identity(), written);
            if phase == "reply" && attempt == 0 {
                // Capture between reopens so the next iteration checks the same receipt and reports.
                drop(d);
                drop(state);
                capture("reply");
                assert_eq!(identity(), written);
                continue;
            }
            if phase == "worker" && attempt == 1 {
                let effect = |p: &v3::desktop_profile::Profile| {
                    v3::desktop_read::chat(&p.db,"p",text(&task),None).unwrap()["turns"][0]["effectState"].clone()
                };
                assert_eq!(effect(profile), "pending");
                drop(d);
                drop(state);
                capture("pending");
                let inspector = if cfg!(target_os = "macos")
                    && std::env::var_os("ION_EFFECT_CAPTURE").is_some()
                {
                    std::env::var_os("ION_EFFECT_APP").map(|path| {
                        let app = PathBuf::from(path);
                        assert_eq!(app.extension().unwrap(), "app");
                        let host = app.join("Contents/MacOS/ion-lite");
                        assert_eq!(host.canonicalize().unwrap(), host);
                        host
                    })
                } else {
                    None
                };
                assert!(
                    offline(std::path::Path::new("python3"))
                        .arg("-B")
                        .arg(repo.join("tests/inspect-effects.py"))
                        .arg(inspector.as_ref().unwrap_or(&binary))
                        .status()
                        .unwrap()
                        .success()
                );
                capture("retained");
                let reopened = Desktop::migrated(&home, json!({}), &source).unwrap();
                let Database::V3(mut p) = reopened.store else {
                    panic!()
                };
                assert_eq!(effect(&p), "retained");
                assert_eq!(p.submit(&req, None).unwrap().as_deref(), Some(text(&task)));
                assert!(matches!(
                    dispatch::admit(&mut p.db, w, &intent[2], &[]).unwrap(),
                    Admission::Inspected(_)
                ));
                let (head, _) = v3::recovery::custody::load(&trust, &root).unwrap();
                v3::recovery::capture(
                    &p,
                    Source::Electron(&source),
                    &head,
                    SystemTime::now() + Duration::from_secs(60),
                )
                .unwrap();
                assert_eq!(identity(), written);
                continue;
            }
            if phase == "result" && attempt == 1 {
                use v3::recovery::inspection::{inspect, inspect_absence, retain_history};
                let head = v3::deletion::initialize(&profile.db, &journal).unwrap();
                let op = text(&record[0]);
                let absent =
                    |p: &v3::desktop_profile::Profile| inspect_absence(p, &head, op, "release.txt");
                assert!(absent(profile).is_err());
                let held = cwd.join("held");
                fs::rename(&release, &held).unwrap();
                assert!(inspect(profile, &head, op, "release.txt").is_err());
                let stale = absent(profile).unwrap();
                fs::rename(&held, &release).unwrap();
                assert!(retain_history(profile, &head, &stale).is_err());
                fs::rename(&release, &held).unwrap();
                std::os::unix::fs::symlink("missing", &release).unwrap();
                assert!(absent(profile).is_err());
                fs::remove_file(&release).unwrap();
                let observed = absent(profile).unwrap();
                assert!(observed.digest().is_none());
                retain_history(profile, &head, &observed).unwrap();
                assert!(profile.db.query_row("SELECT state='unknown' AND result IS NULL AND json_extract(reconciliation,'$.observation')='destination_absent' FROM operations WHERE operation_id=?",[op],|r|r.get::<_,bool>(0)).unwrap());
                assert!(matches!(
                    dispatch::admit(&mut profile.db, w, &intent[2], &[]).unwrap(),
                    Admission::Inspected(_)
                ));
                assert!(!release.try_exists().unwrap());
                assert_eq!(fs::read(&held).unwrap(), b"ready");
            }
            continue;
        }
        let receipt:Value=profile.db.query_row("SELECT json_array(o.operation_id,s.task_id,s.turn_id,s.client_operation_id,s.request_digest)
            FROM operations o JOIN submissions s USING (turn_id,task_id) JOIN turns t USING(turn_id,task_id)
            WHERE o.logical_id='fixture-1' AND o.principal_key='chief' AND o.tool_name='ion_dispatch'
            AND length(o.operation_id)=32 AND o.operation_id NOT GLOB '*[^0-9a-f]*'
            AND o.args_digest=? AND o.state='unknown' AND o.result IS NULL AND t.outcome='stopped'
            AND (SELECT count(*) FROM operations)=1 AND (SELECT count(*) FROM submissions)=1
            AND (SELECT count(*) FROM jobs WHERE dispatch_id=o.operation_id AND status='stopped')=2
            AND EXISTS(SELECT 1 FROM jobs WHERE kind='reviewer' AND review_state='incomplete')",
            [&digest],|r|r.get(0)).unwrap();
        assert_eq!(receipt[1], task);
        assert_eq!(receipt[3], req["clientOperationId"]);
        if let Some(old) = prior.replace(receipt.clone()) {
            assert_eq!(old, receipt);
        }
        assert_eq!(identity(), written);
        if attempt == 0 {
            continue;
        }
        let head = v3::deletion::initialize(&profile.db, &journal).unwrap();
        assert_eq!(
            v3::deletion::delete_task(&mut profile.db, &journal, &head, text(&task))
                .err()
                .unwrap(),
            "Reconcile outstanding work before deletion or checkpoint"
        );
        assert!(
            v3::recovery::capture(
                profile,
                Source::Electron(&source),
                &head,
                SystemTime::now() + Duration::from_secs(60)
            )
            .is_err()
        );
        assert!(!root.join("recovery").exists());
        use v3::{dispatch, recovery::inspection};
        let op = text(&receipt[0]);
        let observed = inspection::inspect(profile, &head, op, "release.txt").unwrap();
        assert_eq!(
            observed.digest().unwrap(),
            format!("sha256:{:x}", Sha256::digest(b"ready"))
        );
        // Same name and bytes are insufficient if the inspected inode changed.
        let original = cwd.join("original");
        fs::rename(&release, &original).unwrap();
        fs::write(&release, b"ready").unwrap();
        assert!(inspection::retain_history(profile, &head, &observed).is_err());
        fs::rename(original, &release).unwrap();
        let observed = inspection::inspect(profile, &head, op, "release.txt").unwrap();
        inspection::retain_history(profile, &head, &observed).unwrap();
        let revision = profile
            .db
            .query_row("SELECT revision FROM profile", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap();
        let w = dispatch::Write {
            turn: text(&receipt[2]),
            revision,
            now: crate::state::now() as i64,
        };
        assert!(
            matches!(dispatch::admit(&mut profile.db,w,&intent[2],&[]).unwrap(),
            dispatch::Admission::Inspected(r) if r.operation_id==op && r.job_ids.len()==2)
        );
        let stored:Value=profile.db.query_row("SELECT json(reconciliation) FROM operations WHERE state='unknown' AND result IS NULL",[],|r|r.get(0)).unwrap();
        assert_eq!(stored["disposition"], "retain_history");
        assert!(!stored.to_string().contains("release.txt"));
        let turn = json!({"id":receipt[2]});
        assert_eq!(
            profile
                .update(&turn, &turn, Some(&intent[2]), crate::state::now() as i64)
                .unwrap_err(),
            "History retained after inspection. The outcome is unknown. No retry was launched."
        );
        assert!(
            profile
                .db
                .query_row(
                    "SELECT revision=? AND (SELECT count(*) FROM jobs)=2 FROM profile",
                    [revision],
                    |r| r.get::<_, bool>(0)
                )
                .unwrap()
        );
        let trust = isolated.0.join("trust");
        fs::DirBuilder::new().mode(0o700).create(&trust).unwrap();
        v3::recovery::custody::initialize(&trust, &root, &head).unwrap();
        let database = PathBuf::from(profile.db.path().unwrap());
        let proof = v3::recovery::capture(
            profile,
            Source::Electron(&source),
            &head,
            SystemTime::now() + Duration::from_secs(60),
        )
        .unwrap();
        v3::recovery::custody::checkpoint(&trust, &root, &head, &proof).unwrap();
        let (again, retry) = d.send(&state, &req).unwrap();
        assert_eq!(again, task);
        assert!(retry.is_none() && d.runs.is_empty());
        drop(d);
        drop(state);
        for _ in 0..2 {
            let view = v3::recovery::open(&root, &proof, &head).unwrap();
            let saved = view.chat("p", text(&task), None).unwrap();
            assert_eq!(saved["turns"][0]["status"], "stopped");
            assert_eq!(identity(), written);
        }
        fs::rename(database, root.join("held.sqlite3")).unwrap();
        drop(v3::recovery::restore_with_custody(&root, &trust).unwrap());
        for _ in 0..2 {
            let view = v3::recovery::offline(&root, &trust).unwrap();
            let kept:Value = view.db.query_row(
                "SELECT json(reconciliation) FROM operations WHERE operation_id=? AND state='unknown'
                 AND result IS NULL AND (SELECT query_only FROM pragma_query_only)=1
                 AND (SELECT count(*) FROM jobs WHERE dispatch_id=operation_id AND status='stopped')=2",
                [op], |r|r.get(0)).unwrap();
            assert_eq!(kept, stored);
        }
        assert!(v3::recovery::reviewed(&root, &trust, true).is_err());
        assert_eq!(identity(), written);
    }
}

#[cfg(debug_assertions)]
#[test]
fn sandbox_terminal_commit_retry_saves_reply_without_relaunch() {
    use crate::state::Database;
    let lab = Lab(std::env::temp_dir().join(format!("ion-terminal-{}", id())));
    let mut d = Desktop::sandbox(&lab.0, json!({})).unwrap();
    let cwd = lab.0.join("workspace");
    fs::create_dir(&cwd).unwrap();
    d.models = json!([{"id":"fixture","efforts":["low"]}]);
    let project = d.command("/api/project", &json!({"cwd":cwd})).unwrap();
    // A concurrent run is cancelled by the first failure. Its stopped result also needs saving.
    let other = lab.0.join("project");
    fs::create_dir(&other).unwrap();
    let second = d.command("/api/project", &json!({"cwd":other})).unwrap();
    let snapshot = d.snapshot(None);
    let epoch = text(&snapshot["projects"][0]["admissionEpoch"]);
    let request = |id: &str| json!({"project":project,"clientOperationId":format!("{epoch}:{id}"),"prompt":"Read once","access":"approval"});
    let state = Arc::new(Mutex::new(d));
    let (task, run) = state.lock().unwrap().send(&state, &request("one")).unwrap();
    let run = run.unwrap();
    let mut other_request = request("other");
    other_request["project"] = second.clone();
    let (other_task, other_run) = state.lock().unwrap().send(&state, &other_request).unwrap();
    let other_run = other_run.unwrap();
    let other_target = json!({"project":second,"task":other_task,"turn":other_run.turn});
    run.change(true, |task| {
        let t = crate::state::last(task);
        t["startedAt"] = t["at"].clone();
        Ok(())
    })
    .unwrap();
    {
        let d = state.lock().unwrap();
        let Database::V3(profile) = &d.store else {
            panic!()
        };
        // Fail at COMMIT after the final message and terminal status have both been written.
        profile
            .db
            .execute_batch(
                "CREATE TEMP TABLE parent(id INTEGER PRIMARY KEY);
          CREATE TEMP TABLE child(id INTEGER REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED);
          CREATE TEMP TRIGGER fail_terminal AFTER UPDATE OF phase ON main.turns
          WHEN NEW.phase='terminal' BEGIN INSERT INTO child VALUES (1); END;",
            )
            .unwrap();
    }
    let reply = "Original reply, exactly once.";
    run.finish(Ok(json!(reply)));
    let target = json!({"project":project,"task":task,"turn":run.turn});
    drop(run);
    assert!(other_run.stopped());
    other_run.finish(Err("Stopped".into()));
    drop(other_run);
    let check_unsaved = |turn: &Value| {
        assert_eq!(turn["id"], target["turn"]);
        assert_eq!(turn["status"], "stopped");
        assert_eq!(turn["unsaved"], true);
        assert!(text(&turn["text"]).is_empty());
    };
    {
        let mut d = state.lock().unwrap();
        let view = d.snapshot(None);
        assert!(view["saveError"].is_string());
        assert!(d.runs.is_empty());
        let visible = view["projects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == project)
            .unwrap();
        assert_eq!(
            visible["pendingSave"],
            json!({"task":task,"turn":target["turn"]})
        );
        check_unsaved(&visible["tasks"][0]["turns"][0]);
        let page = d.command("/api/history", &target).unwrap();
        check_unsaved(&page["turns"][0]);
        let (receipt, replay) = d.send(&state, &request("one")).unwrap();
        assert_eq!(receipt, task);
        assert!(replay.is_none());
        assert!(d.command("/api/retry-save", &target).is_err());
        assert!(d.snapshot(None)["saveError"].is_string());
        let Database::V3(profile) = &d.store else {
            panic!()
        };
        profile
            .db
            .query_row(
                "SELECT 1 FROM turns WHERE phase='running'
            AND NOT EXISTS (SELECT 1 FROM turn_events WHERE kind='message')",
                [],
                |_| Ok(()),
            )
            .unwrap();
        profile
            .db
            .execute_batch("DROP TRIGGER fail_terminal")
            .unwrap();
        assert!(d.send(&state, &request("two")).is_err());
        assert!(d.runs.is_empty());
        let mut wrong = target.clone();
        wrong["turn"] = other_target["turn"].clone();
        assert!(d.command("/api/retry-save", &wrong).is_err());
        d.command("/api/retry-save", &target).unwrap();
        assert!(d.command("/api/retry-save", &target).is_err());
        let view = d.snapshot(None);
        assert!(view["saveError"].is_string());
        let remaining = view["projects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == second)
            .unwrap();
        assert_eq!(
            remaining["pendingSave"],
            json!({"task":other_task,"turn":other_target["turn"]})
        );
        d.command("/api/retry-save", &other_target).unwrap();
        assert!(d.snapshot(None)["saveError"].is_null());
        assert!(d.runs.is_empty());
    }
    drop(state);
    let mut cold = Desktop::sandbox(&lab.0, json!({})).unwrap();
    let history = cold.command("/api/history", &target).unwrap();
    assert_eq!(history["turns"][0]["status"], "done");
    assert_eq!(history["turns"][0]["text"], reply);
    let stopped = cold.command("/api/history", &other_target).unwrap();
    assert_eq!(stopped["turns"][0]["status"], "stopped");
    let Database::V3(profile) = &cold.store else {
        panic!()
    };
    profile.db.query_row("SELECT 1 WHERE (SELECT count(*) FROM submissions)=2
        AND (SELECT count(*) FROM turns)=2 AND (SELECT count(*) FROM turn_events WHERE kind='message')=1",
        [], |_| Ok(())).unwrap();
}

#[cfg(debug_assertions)]
fn permission_fixture(prompt: &str, timeout: u64) -> (Lab, PathBuf, Run) {
    let nonce = id();
    let lab = Lab(std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("ion-flow-{nonce}")));
    fs::DirBuilder::new().mode(0o700).create(&lab.0).unwrap();
    let cwd = lab.0.join("work");
    fs::create_dir(&cwd).unwrap();
    fs::write(cwd.join(".ion-fixture"), &nonce).unwrap();
    fs::write(cwd.join("badge.txt"), "fixture badge").unwrap();
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let config = json!({"cwd":cwd,"executable":repo.join("tests/fixtures/agent.mjs"),
        "args":[nonce],"helper":repo.join("target/debug/ion-lite"),"requestTimeoutSeconds":timeout});
    let mut d = Desktop::sandbox(&lab.0.join("profile"), config).unwrap();
    d.models = json!([{"id":"gpt-6.3-astra","efforts":["low"]}]);
    let project = d.command("/api/project", &json!({"cwd":cwd})).unwrap();
    let view = d.snapshot(None);
    let epoch = text(&view["projects"][0]["admissionEpoch"]);
    let send = json!({"project":project,"clientOperationId":format!("{epoch}:copy"),
        "prompt":prompt,"access":"approval"});
    let state = Arc::new(Mutex::new(d));
    let (_, run) = state.lock().unwrap().send(&state, &send).unwrap();
    let run = run.unwrap();
    (lab, cwd, run)
}

#[cfg(debug_assertions)]
#[test]
fn sandbox_permission_requires_a_durable_decision() {
    use crate::state::Database;
    use std::time::{Duration, Instant};

    for case in ["expire", "stop", "deny_save", "allow"] {
        let timeout = if case == "expire" { 2 } else { 15 };
        let (_lab, cwd, run) = permission_fixture("Test approval", timeout);
        let state = run.state.clone();
        let project = run.project.clone();
        let stop = json!({"project":project,"turn":run.turn});
        let worker = std::thread::spawn(move || {
            let result = crate::turns::execute(&run);
            (run, result)
        });
        let until = Instant::now() + Duration::from_secs(15);
        let decision = loop {
            let mut d = state.lock().unwrap();
            let request = &d.snapshot(None)["projects"][0]["request"];
            if !request.is_null() {
                assert_eq!(request["command"], "/bin/cp -n badge.txt approved.txt");
                if case == "deny_save" {
                    let Database::V3(profile) = &d.store else {
                        panic!()
                    };
                    profile
                        .db
                        .execute_batch(
                            "CREATE TEMP TRIGGER deny_approval BEFORE INSERT ON main.turn_events
                        WHEN NEW.kind='activity' AND NEW.payload->>'$.decision'='accept'
                        AND NEW.payload->>'$.status'='authorized'
                        BEGIN SELECT RAISE(ABORT,'approval persistence denied'); END;",
                        )
                        .unwrap();
                }
                let data = json!({"project":project,"id":request["id"],"decision":"accept"});
                if case == "stop" {
                    d.command("/api/stop", &stop).unwrap();
                } else if case != "expire" {
                    d.command("/api/decision", &data).unwrap();
                }
                break data;
            }
            assert!(
                !worker.is_finished() && Instant::now() < until,
                "Expected one-time approval"
            );
            drop(d);
            std::thread::sleep(Duration::from_millis(10));
        };
        if matches!(case, "expire" | "stop") {
            // The request must disappear before finish() clears outstanding requests.
            while !state.lock().unwrap().snapshot(None)["projects"][0]["request"].is_null() {
                if Instant::now() >= until {
                    let _ = state.lock().unwrap().command("/api/stop", &stop);
                    let _ = worker.join().unwrap();
                    panic!("{case}: stale approval request");
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(
                state
                    .lock()
                    .unwrap()
                    .command("/api/decision", &decision)
                    .unwrap_err(),
                "This request has expired."
            );
        }
        let (run, result) = worker.join().unwrap();
        if case == "expire" {
            assert_eq!(
                result.as_ref().unwrap_err(),
                "ACP timeout at session/prompt"
            );
        }
        assert_eq!(run.stopped(), matches!(case, "deny_save" | "stop"));
        assert_eq!(state.lock().unwrap().failure.is_some(), case == "deny_save");
        run.finish(result);
        let mut d = state.lock().unwrap();
        assert!(d.snapshot(None)["projects"][0]["request"].is_null());
        assert!(d.full.is_empty() && d.runs.is_empty());
        assert!(d.command("/api/decision", &decision).is_err());
        let Database::V3(profile) = &d.store else {
            panic!()
        };
        let approvals: i64 = profile
            .db
            .query_row(
                "SELECT count(*) FROM turn_events
            WHERE kind='activity' AND payload->>'$.decision'='accept'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(approvals, i64::from(case == "allow"));
        let outcome: String = profile
            .db
            .query_row(
                "SELECT outcome FROM turns WHERE turn_id=? AND phase='terminal'",
                [&run.turn],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            outcome,
            match case {
                "expire" => "failed",
                "allow" => "done",
                _ => "stopped",
            }
        );
        let effect = cwd.join("approved.txt");
        if case != "allow" {
            assert!(!effect.try_exists().unwrap());
        } else {
            assert_eq!(fs::read_to_string(effect).unwrap(), "fixture badge");
        }
    }
}

#[cfg(debug_assertions)]
fn chief_binding(run: &Run) -> ion_mcp::Binding {
    use std::sync::atomic::AtomicBool;
    run.change(true, |task| {
        let turn = crate::state::last(task);
        turn["startedAt"] = turn["at"].clone();
        Ok(())
    })
    .unwrap();
    crate::team::bind(
        run,
        &json!({"id":run.turn}),
        Arc::new(AtomicBool::new(true)),
    )
    .unwrap()
    .unwrap()
}

#[cfg(debug_assertions)]
fn mcp_frame(server: &Value, id: u64, tool: &str, args: &str) -> std::os::unix::net::UnixStream {
    use std::{io::Write, os::unix::net::UnixStream, time::Duration};
    let mut stream = UnixStream::connect(text(&server["env"][0]["value"])).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(15)))
        .unwrap();
    // Keep the argument bytes intact so the retry can change JSON key order on the wire.
    writeln!(stream, r#"{{"token":{},"request":{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":{},"arguments":{args}}}}}}}"#,
        server["env"][1]["value"],json!(tool)).unwrap();
    stream
}

#[cfg(debug_assertions)]
fn mcp_call(endpoint: &Value, id: u64, tool: &str, args: &str) -> Value {
    use std::io::{BufRead, BufReader};
    let mut line = String::new();
    BufReader::new(mcp_frame(endpoint, id, tool, args))
        .read_line(&mut line)
        .unwrap();
    if line.is_empty() {
        return Value::Null;
    }
    let reply: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(reply["id"], id);
    reply
}

#[cfg(debug_assertions)]
#[test]
fn chief_dispatch_replay_is_assignment_scoped() {
    use std::sync::atomic::AtomicBool;
    let (_lab, cwd, run) = permission_fixture("@Engineering Write release", 10);
    let chief = chief_binding(&run);
    let server = chief.server();
    let args = json!({"operationId":"release","assignments":[
        {"botId":"engineering","prompt":"Write release ready","readOnly":false}]});
    let original = args.to_string();
    let dispatch = "ion_dispatch";
    let first = mcp_call(&server, 1, dispatch, original.as_str());
    assert_eq!(first["result"]["isError"], false);
    let body: Value = serde_json::from_str(text(&first["result"]["content"][0]["text"])).unwrap();
    let job = &body["jobs"][0];
    assert_eq!(job["text"], "Wrote release.txt");
    let reordered = r#"{"assignments":[{"readOnly":false,"prompt":"Write release ready","botId":"engineering"}],"operationId":"release"}"#;
    assert_ne!(original, reordered);
    assert_eq!(
        mcp_call(&server, 2, dispatch, reordered)["result"],
        first["result"]
    );
    let mut altered = args.clone();
    altered["assignments"][0]["prompt"] = json!("Write release changed");
    let conflict = mcp_call(&server, 3, dispatch, &altered.to_string());
    assert_eq!(conflict["result"]["isError"], true);
    assert_eq!(
        conflict["result"]["content"][0]["text"],
        "Conflicting Chief operation"
    );
    let worker = crate::team::bind(&run, job, Arc::new(AtomicBool::new(true)))
        .unwrap()
        .unwrap();
    let denied = mcp_call(&worker.server(), 4, dispatch, &original);
    assert_eq!(denied["error"]["code"], -32602);
    assert!(denied.get("result").is_none());
    let mut invalid = server.clone();
    invalid["env"][1]["value"] = json!("invalid");
    assert!(mcp_call(&invalid, 5, dispatch, &original).is_null());
    let wrong = mcp_call(&server, 6, "ion_resolve_help", &original);
    assert_eq!(wrong["error"]["code"], -32602);
    assert!(wrong.get("result").is_none());
    assert_eq!(
        mcp_call(&server, 7, dispatch, &original)["result"],
        first["result"]
    );
    drop(worker);
    drop(chief);
    assert!(!run.stopped());
    let rebound = crate::team::bind(
        &run,
        &json!({"id":run.turn}),
        Arc::new(AtomicBool::new(true)),
    )
    .unwrap()
    .unwrap();
    let replay = mcp_call(&rebound.server(), 8, dispatch, &original);
    assert_eq!(
        (
            run.stopped(),
            run.state.lock().unwrap().failure.clone(),
            replay["result"]["isError"].clone()
        ),
        (false, None, json!(false)),
        "rebound Chief cancellation, save failure, tool error"
    );
    let receipt: Value =
        serde_json::from_str(text(&replay["result"]["content"][0]["text"])).unwrap();
    assert_eq!(
        receipt,
        json!({"version":1,"kind":"dispatch","jobIds":[job["id"]],"status":"succeeded"})
    );
    let conflict = mcp_call(&rebound.server(), 9, dispatch, &altered.to_string());
    assert_eq!(conflict["result"]["isError"], true);
    assert_eq!(
        conflict["result"]["content"][0]["text"],
        "Conflicting Chief operation"
    );
    assert!(!run.stopped());
    run.state.lock().unwrap().cancel(&run.project).unwrap();
    let stopped = mcp_call(&rebound.server(), 10, dispatch, &original);
    assert_eq!(stopped["result"]["isError"], true);
    assert_eq!(stopped["result"]["content"][0]["text"], "Stopped");
    assert_eq!(
        fs::read_to_string(cwd.join("release.txt")).unwrap(),
        "ready"
    );
    let d = run.state.lock().unwrap();
    assert!(d.failure.is_none());
    let crate::state::Database::V3(profile) = &d.store else {
        panic!()
    };
    profile.db.query_row("SELECT 1 FROM operations o JOIN jobs j ON j.dispatch_id=o.operation_id
        WHERE o.logical_id='release' AND o.principal_key='chief' AND o.state='succeeded'
          AND j.job_id=? AND j.status='done' AND j.actor_key='engineering' AND j.report='Wrote release.txt'
          AND (SELECT count(*) FROM operations)=1 AND (SELECT count(*) FROM jobs)=1",
        [text(&job["id"])], |_| Ok(())).unwrap();
}

#[cfg(debug_assertions)]
#[test]
fn unknown_worker_effect_refuses_both_cached_and_rebound_retries() {
    let (_lab, cwd, mut run) = permission_fixture("@Engineering Write release", 10);
    run.config["args"]
        .as_array_mut()
        .unwrap()
        .push(json!("--exit-after-write"));
    let chief = chief_binding(&run);
    let args = r#"{"operationId":"release","assignments":[{"botId":"engineering","prompt":"Write release ready","readOnly":false}]}"#;
    let call =
        |binding: &ion_mcp::Binding, id| mcp_call(&binding.server(), id, "ion_dispatch", args);
    let first = call(&chief, 1);
    let report: Value = serde_json::from_str(text(&first["result"]["content"][0]["text"])).unwrap();
    assert_eq!(report["jobs"][0]["status"], "failed");
    let retry = call(&chief, 2);
    drop(chief);
    let rebound = chief_binding(&run);
    let next = call(&rebound, 3);
    for response in [retry, next] {
        assert_eq!(response["result"]["isError"], true, "{response}");
        assert!(
            text(&response["result"]["content"][0]["text"]).contains("Inspect before retrying")
        );
    }
    assert_eq!(
        fs::read_to_string(cwd.join("release.txt")).unwrap(),
        "ready"
    );
    let d = run.state.lock().unwrap();
    assert!(!run.stopped() && d.failure.is_none());
    let crate::state::Database::V3(profile) = &d.store else {
        panic!()
    };
    profile
        .db
        .query_row(
            "SELECT 1 FROM operations WHERE state='unknown' AND result IS NULL
        AND (SELECT count(*) FROM operations)=1 AND (SELECT count(*) FROM jobs)=1",
            [],
            |_| Ok(()),
        )
        .unwrap();
}

#[cfg(debug_assertions)]
#[test]
fn revoking_chief_expires_inflight_worker_approval() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let (_lab, cwd, run) = permission_fixture("@Engineering Copy badge", 15);
    let state = &run.state;
    let project = &run.project;
    let binding = chief_binding(&run);
    let server = binding.server();
    let socket = PathBuf::from(text(&server["env"][0]["value"]));
    let args = json!({"operationId":"copy","assignments":[
        {"botId":"engineering","prompt":"Test approval","readOnly":false}]});
    let _stream = mcp_frame(&server, 1, "ion_dispatch", &args.to_string());
    let wait = |seconds, ready: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(seconds);
        while !ready() {
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
        true
    };
    let pending = || state.lock().unwrap().snapshot(None)["projects"][0]["request"].clone();
    let prompted = wait(10, &|| !pending().is_null());
    let permission = pending();
    let closing = thread::spawn(move || drop(binding));
    // Binding::drop sets revoked before unlinking the socket, then joins the handler.
    let unlinked = wait(2, &|| !socket.exists());
    let closed = wait(2, &|| closing.is_finished());
    let visible = !pending().is_null();
    let late = state.lock().unwrap().command(
        "/api/decision",
        &json!({"project":project,"id":permission["id"],"decision":"accept"}),
    );
    if !wait(2, &|| closing.is_finished()) {
        let _ = state
            .lock()
            .unwrap()
            .command("/api/stop", &json!({"project":project,"turn":run.turn}));
    }
    assert!(
        wait(5, &|| closing.is_finished()),
        "Binding still blocked after stop"
    );
    closing.join().unwrap();
    // Drop must stop the worker itself, before finish clears requests and marks the run cancelled.
    let stopped = run.stopped();
    run.finish(Err("Chief disconnected".into()));
    assert!(prompted && unlinked);
    assert_eq!(permission["command"], "/bin/cp -n badge.txt approved.txt");
    let copied = cwd.join("approved.txt").try_exists().unwrap();
    assert_eq!(
        (closed, visible, late.is_ok(), copied),
        (true, false, false, false),
        "binding closed, approval visible, late decision accepted, file copied"
    );
    assert!(stopped);
    assert_eq!(late.unwrap_err(), "This request has expired.");
    let mut d = state.lock().unwrap();
    assert!(d.runs.is_empty() && d.failure.is_none());
    assert!(d.snapshot(None)["projects"][0]["request"].is_null());
    let crate::state::Database::V3(profile) = &d.store else {
        panic!()
    };
    profile.db.query_row(
        "SELECT 1 FROM turns t JOIN jobs j USING(turn_id)
         JOIN operations o ON o.operation_id=j.dispatch_id
         WHERE t.turn_id=?1 AND t.phase='terminal' AND t.outcome='stopped'
           AND j.actor_key='engineering' AND j.status='stopped' AND j.started_at IS NOT NULL
           AND j.ended_at IS NOT NULL AND o.state='unknown' AND o.result IS NULL
           AND NOT EXISTS (SELECT 1 FROM turn_events WHERE turn_id=?1 AND payload->>'$.decision'='accept')",
        [&run.turn], |_| Ok(())
    ).unwrap();
}

#[cfg(debug_assertions)]
#[test]
fn v5_rehearsal_refuses_chat_before_provider_setup() {
    let lab = Lab(std::env::temp_dir().join(format!("ion-v5-{}", id())));
    let mut profile = v3::desktop_profile::Profile::open(&lab.0).unwrap();
    v3::hybrid::upgrade(&mut profile, true).unwrap();
    drop(profile);
    let error = Desktop::sandbox(&lab.0, json!({})).err().unwrap();
    assert!(error.contains("offline verification"));
}
