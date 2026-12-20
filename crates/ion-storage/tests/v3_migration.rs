use ion_storage::v3::{Source, pages, stage};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

const ELECTRON: &str = include_str!("fixtures/v3/electron.json");
const V1: &str = include_str!("fixtures/v3/v1.sql");
const V2: &str = include_str!("fixtures/v3/v2.sql");
struct Lab(PathBuf);
impl Lab {
    fn new() -> Self {
        let id: String = Connection::open_in_memory()
            .unwrap()
            .query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))
            .unwrap();
        let lab = Self(std::env::temp_dir().join(format!("ion-rehearsal-{id}")));
        fs::create_dir(&lab.0).unwrap();
        fs::create_dir(lab.root()).unwrap();
        lab
    }
    fn root(&self) -> PathBuf {
        self.0.join("stage")
    }
    fn source(&self) -> PathBuf {
        self.0.join("copy")
    }
    fn write(&self, data: &str) {
        fs::write(self.source(), data).unwrap()
    }
    fn sql(&self, data: &str) {
        Connection::open(self.source())
            .unwrap()
            .execute_batch(data)
            .unwrap()
    }
}
impl Drop for Lab {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
fn open(path: &Path) -> Connection {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap()
}

const DOMAIN: [(&str, &str); 12] = [
    ("projects", "position"),
    ("departments", "project_id,position"),
    ("members", "project_id,position"),
    ("tasks", "project_id,position"),
    ("turns", "task_id,seq"),
    ("jobs", "turn_id,seq"),
    ("sessions", "session_id"),
    ("submissions", "project_id,client_operation_id"),
    ("operations", "operation_id"),
    ("job_dependencies", "turn_id,job_id,prerequisite_id"),
    ("evidence", "turn_id,job_id,ordinal"),
    ("turn_events", "turn_id,event_seq"),
];

fn expect_rows(db: &Connection, kind: &str, tables: &[(&str, &str)]) {
    use rusqlite::types::ValueRef;
    let mut expected: Value =
        serde_json::from_str(include_str!("fixtures/v3/expected.json")).unwrap();
    assert_eq!(expected.as_object().unwrap().len(), DOMAIN.len());
    for &(table, order) in tables {
        let mut stmt = db
            .prepare(&format!("SELECT * FROM {table} ORDER BY {order}"))
            .unwrap();
        let mut rows = stmt.query([]).unwrap();
        let fixture = expected[table].as_array_mut().unwrap();
        if kind == "fresh" {
            fixture.clear();
        }
        for target in fixture {
            if matches!(table, "turns" | "jobs") {
                assert_eq!(target["origin"], "electron");
                target["origin"] = json!(kind);
            }
            let row = rows
                .next()
                .unwrap()
                .unwrap_or_else(|| panic!("missing {table} row"));
            let mut actual = json!({});
            for (i, col) in row.as_ref().column_names().into_iter().enumerate() {
                actual[col] = match row.get_ref(i).unwrap() {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => json!(n),
                    ValueRef::Text(s) if target[col].is_object() || target[col].is_array() => {
                        serde_json::from_slice(s).unwrap()
                    }
                    ValueRef::Text(s) => json!(std::str::from_utf8(s).unwrap()),
                    _ => panic!("unexpected type in {table}.{col}"),
                };
            }
            assert_eq!(&actual, target, "{kind} {table}");
        }
        assert!(rows.next().unwrap().is_none(), "extra {table} row");
    }
}

fn expect_generation(out: &Path, kind: &str) {
    use sha2::{Digest, Sha256};
    let schema = |db: &Connection| -> String {
        db.query_row(
            "SELECT json_group_array(sql ORDER BY name) FROM sqlite_schema WHERE sql IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    let reference = Connection::open_in_memory().unwrap();
    reference
        .execute_batch(include_str!("../migrations/003.sql"))
        .unwrap();
    let generation = out.parent().unwrap().file_name().unwrap().to_str().unwrap();
    assert!(generation.len() == 32 && generation.bytes().all(|b| b.is_ascii_hexdigit()));
    let imported = kind != "fresh";
    let digest = imported.then(|| {
        let bytes = if kind == "electron" {
            ELECTRON.as_bytes().to_vec()
        } else {
            let prior = json!({"used":1,"changed":0,"backup":null,"legacy":null});
            let projects: Value = serde_json::from_str(ELECTRON).unwrap();
            serde_json::to_vec(&json!([kind, prior, projects, []])).unwrap()
        };
        format!("sha256:{:x}", Sha256::digest(bytes))
    });
    for _ in 0..2 {
        let db = ion_storage::v3::inspect(out).unwrap();
        assert_eq!(schema(&db), schema(&reference));
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            3
        );
        db.query_row("SELECT 1 FROM profile WHERE singleton=1 AND revision=0 AND generation_id=?1
            AND source_kind=?2 AND source_digest IS ?3 AND legacy_digest IS ?4
            AND migration_id IS ?5 AND backup_ref IS ?6 AND imported_at IS CASE WHEN ?7 THEN created_at END
            AND created_at>0 AND activated_at IS NULL AND first_write_revision IS NULL
            AND length(profile_id)=32 AND profile_id NOT GLOB '*[^0-9a-f]*'
            AND length(admission_epoch)=32 AND admission_epoch NOT GLOB '*[^0-9a-f]*'",
            rusqlite::params![generation,kind,digest,if kind=="electron" { digest.as_ref() } else { None },
                imported.then_some(generation),imported.then_some("source.json"),imported], |_| Ok(())).unwrap();
        expect_rows(&db, kind, &DOMAIN);
        if imported {
            expect_pages(&db);
        }
    }
}

fn expect_pages(db: &Connection) {
    assert_eq!(pages::chat(db, "p1", "t1", None).unwrap().len(), 2);
    assert_eq!(pages::sidebar(db, "p1", true, None).unwrap().len(), 1);
    db.query_row("SELECT 1 FROM turn_events WHERE turn_id='u1' AND kind='message' AND json_extract(payload,'$.text')='Median 18 ms'",[],|_|Ok(())).unwrap();
}

#[test]
fn equivalent_sources_reopen_and_resume_without_reimport() {
    for (kind, input) in [("electron", ELECTRON), ("sqlite1", V1), ("sqlite2", V2)] {
        let lab = Lab::new();
        let path = lab.source();
        let source = if kind == "electron" {
            lab.write(input);
            Source::Electron(&path)
        } else {
            lab.sql(input);
            Source::Sqlite(&path)
        };
        let before = fs::read(&path).unwrap();
        let out = stage(&lab.root(), source).unwrap();
        assert!(out.parent().unwrap().join("source").exists());
        expect_generation(&out, kind);
        let bytes = fs::read(&out).unwrap();
        assert_eq!(stage(&lab.root(), source).unwrap(), out);
        assert_eq!(fs::read(&out).unwrap(), bytes);
        assert_eq!(fs::read(&path).unwrap(), before);
        // No visible cutover, even after verification succeeds.
        assert!(!lab.root().join("active-profile.json").exists());
        assert!(!lab.root().join("v2").exists());
    }
}

#[test]
fn fresh_stage_refuses_drift_damage_and_foreign_databases() {
    let lab = Lab::new();
    let out = stage(&lab.root(), Source::Empty).unwrap();
    expect_generation(&out, "fresh");
    Connection::open(&out)
        .unwrap()
        .execute_batch("DROP INDEX task_sidebar")
        .unwrap();
    assert!(stage(&lab.root(), Source::Empty).is_err());
    let lab = Lab::new();
    lab.sql("PRAGMA user_version=9; CREATE TABLE future(id);");
    let before = fs::read(lab.source()).unwrap();
    assert!(stage(&lab.root(), Source::Sqlite(&lab.source())).is_err());
    assert_eq!(before, fs::read(lab.source()).unwrap());
    assert!(!lab.root().join("v3").exists());
    let lab = Lab::new();
    lab.write(ELECTRON);
    let out = stage(&lab.root(), Source::Electron(&lab.source())).unwrap();
    lab.write("[]");
    assert!(stage(&lab.root(), Source::Electron(&lab.source())).is_err());
    lab.write(ELECTRON);
    let dir = out.parent().unwrap();
    fs::write(dir.join("source"), "[]").unwrap();
    // A replacement backup and matching physical checksum are still the wrong source.
    use sha2::{Digest, Sha256};
    let manifest = dir.join("source.json");
    let mut info: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    info["backup_digest"] = format!("sha256:{:x}", Sha256::digest("[]")).into();
    fs::write(manifest, info.to_string()).unwrap();
    assert!(stage(&lab.root(), Source::Electron(&lab.source())).is_err());
}

#[test]
fn history_is_inert_and_does_not_restore_authority() {
    let lab = Lab::new();
    let mut p: Value = serde_json::from_str(ELECTRON).unwrap();
    let t = &mut p[0]["tasks"][0];
    t["threads"] = json!({"chief":"old-thread","temp:worker":"forbidden"});
    let u = &mut t["turns"][0];
    u["activity"] =
        json!([{"kind":"execute","command":"forbidden","decision":"decline","status":"declined"}]);
    u["quality"] = json!({"checks":[{"status":"pass","extra":"forbidden"}]});
    u["messages"] = json!([{"private":true,"text":"forbidden"},{"text":"Median 18 ms"}]);
    u["jobs"][0]["department"]["secretField"] = json!("forbidden");
    lab.write(&p.to_string());
    let out = stage(&lab.root(), Source::Electron(&lab.source())).unwrap();
    let db = open(&out);
    // This variant adds session, evidence and event rows to the base history.
    expect_rows(&db, "electron", &DOMAIN[..6]);
    expect_pages(&db);
    db.query_row(
        "SELECT 1 FROM sessions WHERE state='inactive' AND id_kind='codex_native'",
        [],
        |_| Ok(()),
    )
    .unwrap();
    db.query_row(
        "SELECT 1 FROM evidence WHERE observed='unverified'",
        [],
        |_| Ok(()),
    )
    .unwrap();
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM turn_events WHERE kind='message'",
            [],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
    assert!(!String::from_utf8_lossy(&fs::read(&out).unwrap()).contains("forbidden"));
}

#[test]
fn dispatch_receipts_dependencies_and_unverified_acp_references() {
    let lab = Lab::new();
    lab.sql(V2);
    lab.sql(r#"
      UPDATE tasks SET body=json_set(body,'$.threads',json_object(lower(hex(zeroblob(32))),json_object('sessionId','session1','accountScope','private')));
      INSERT INTO operations VALUES('["p1","u1","chief","batch"]','digest','{"success":true}');
      INSERT INTO operations VALUES('["p1","u1","chief","pending"]','digest',NULL);
      UPDATE jobs SET body=json_set(body,'$.operationId','batch');
      INSERT INTO jobs VALUES('review','u1',1,'{"id":"review","operationId":"batch","botId":"qa","review":true,"dependsOn":["research"],"status":"done","text":"checked"}');
    "#);
    let out = stage(&lab.root(), Source::Sqlite(&lab.source())).unwrap();
    let db = open(&out);
    for condition in [
        "sessions WHERE state='unverified' AND account_ref IS NULL",
        "operations WHERE logical_id='pending' AND state='unknown' AND result IS NULL",
        "operations WHERE logical_id='batch' AND state='legacy_receipt'",
        "jobs WHERE job_id='review' AND dispatch_id IS NOT NULL",
        "job_dependencies WHERE job_id='review' AND prerequisite_id='j1'",
    ] {
        db.query_row(&format!("SELECT 1 FROM {condition}"), [], |_| Ok(()))
            .unwrap();
    }
}

#[test]
fn unsafe_inputs_never_publish_a_generation() {
    for patch in [
        r#"UPDATE projects SET body=json_set(body,'$.id','other')"#,
        r#"UPDATE projects SET body=json_remove(body,'$.tasks')"#,
        r#"UPDATE projects SET body=json_set(body,'$.departments[0].name',' Research ')"#,
        r#"UPDATE tasks SET body=json_set(body,'$.pinned',json('true'))"#,
        r#"INSERT INTO operations VALUES('["other","u1","chief","req"]','d',NULL)"#,
        r#"UPDATE jobs SET body=json_set(body,'$.operationId','a','$.dependsOn',json('["missing"]'))"#,
        r#"DELETE FROM turns WHERE id='u1'"#,
    ] {
        let lab = Lab::new();
        lab.sql(V2);
        lab.sql(&format!("PRAGMA foreign_keys=OFF;{patch}"));
        let bytes = fs::read(lab.source()).unwrap();
        assert!(
            stage(&lab.root(), Source::Sqlite(&lab.source())).is_err(),
            "{patch}"
        );
        assert_eq!(bytes, fs::read(lab.source()).unwrap());
        if let Ok(marker) = fs::read(lab.root().join("pending-migration.json")) {
            let m: Value = serde_json::from_slice(&marker).unwrap();
            assert_eq!(m["ready"], false);
            let out = lab
                .root()
                .join("v3")
                .join(m["generation_id"].as_str().unwrap())
                .join("ion.sqlite3");
            assert_eq!(
                open(&out)
                    .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                0
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn rejects_staging_links_before_any_write() {
    use std::os::unix::fs::symlink;
    let lab = Lab::new();
    let link = lab.0.join("alias");
    symlink(lab.root(), &link).unwrap();
    let error = stage(&link, Source::Empty).unwrap_err();
    assert!(error.contains("symbolic link"), "{error}");
    assert_eq!(fs::read_dir(lab.root()).unwrap().count(), 0);
    let dangling = lab.root().join("profile.lock");
    symlink(lab.source(), &dangling).unwrap();
    let error = stage(&lab.root(), Source::Empty).unwrap_err();
    assert!(error.contains("symbolic link"), "{error}");
    assert!(!lab.source().exists());
}

#[test]
fn a_staged_home_never_initializes_v2_and_tampering_blocks_reads() {
    let lab = Lab::new();
    lab.write(ELECTRON);
    let out = stage(&lab.root(), Source::Electron(&lab.source())).unwrap();
    assert!(ion_storage::Store::open(&lab.root()).is_err());
    assert!(!lab.root().join("v2").exists());
    let generation = out.parent().unwrap();
    assert!(ion_storage::Store::open(generation).is_err());
    assert!(!generation.join("v2").exists());
    let reader = ion_storage::v3::inspect(&out).unwrap();
    assert!(reader.execute("DELETE FROM projects", []).is_err());
    drop(reader);
    Connection::open(&out)
        .unwrap()
        .execute("UPDATE jobs SET report='changed'", [])
        .unwrap();
    assert!(ion_storage::v3::inspect(&out).is_err());
    assert!(stage(&lab.root(), Source::Electron(&lab.source())).is_err());
}

#[test]
fn scheduled_team_crosses_native_receipts_evidence_and_restart() {
    use ion_storage::v3::{
        admission,
        dispatch::{self, Write},
        evidence::{self, Check, Observed, Stage},
        turns::{self, Outcome},
    };
    let lab = Lab::new();
    let mut projects: Value = serde_json::from_str(ELECTRON).unwrap();
    projects[0]["bots"].as_array_mut().unwrap().push(
        json!({"id":"qa","name":"QA","role":"Check independently","kind":"qa","reviewer":true}),
    );
    lab.write(&projects.to_string());
    let staged = stage(&lab.root(), Source::Electron(&lab.source())).unwrap();
    let path = lab.0.join("disposable-writer.sqlite3");
    fs::copy(&staged, &path).unwrap();
    let mut db = Connection::open(&path).unwrap();
    // Simulate the host on a detached fixture. No profile manifest changes.
    db.execute_batch("PRAGMA foreign_keys=ON; UPDATE profile SET activated_at=1")
        .unwrap();
    let epoch: String = db
        .query_row("SELECT admission_epoch FROM profile", [], |r| r.get(0))
        .unwrap();
    let meta = json!({"version":1});
    let send = admission::Intent {
        project: "p1",
        task: None,
        client_operation_id: &format!("{epoch}:send"),
        prompt: "Measure and verify",
        pins: &meta,
        access: "approval",
        recipients: &[],
    };
    let assign = admission::Assignment {
        new_task_id: "next",
        title: "Metrics",
        defaults: &meta,
        turn_id: "run",
        now: 2,
        recipients: &meta,
        limits: &meta,
        routing: &meta,
        verification_policy: &meta,
    };
    assert!(matches!(
        admission::admit(&mut db, &send, &assign).unwrap(),
        admission::Admission::Created(_)
    ));
    let w = |revision| Write {
        turn: "run",
        revision,
        now: revision + 2,
    };
    turns::start_coordinator(&mut db, w(1), true).unwrap();
    let args = json!({"operationId":"batch","assignments":[{"botId":"research","prompt":"Read latency","readOnly":true}],"review":{"botId":"qa","prompt":"Verify measurements"}});
    let jobs = ion_core::scheduler::plan(
        &projects[0],
        &json!({"jobs":[]}),
        &args,
        &json!([{"id":"test","efforts":["low"]}]),
    )
    .unwrap();
    let dispatch::Admission::Created(receipt) =
        dispatch::admit(&mut db, w(2), &args, &jobs).unwrap()
    else {
        panic!()
    };
    let op = &receipt.operation_id;
    let [author, reviewer] = receipt.job_ids.as_slice() else {
        panic!()
    };
    assert!(dispatch::checkpoint(&mut db, w(3), op, reviewer).is_err());
    dispatch::checkpoint(&mut db, w(3), op, author).unwrap();
    dispatch::complete(
        &mut db,
        w(4),
        op,
        author,
        dispatch::Outcome::Report("18 ms"),
    )
    .unwrap();
    dispatch::checkpoint(&mut db, w(5), op, reviewer).unwrap();
    dispatch::complete(
        &mut db,
        w(6),
        op,
        reviewer,
        dispatch::Outcome::Review {
            pass: true,
            summary: "Matches",
        },
    )
    .unwrap();
    // A reviewer message alone is insufficient proof.
    assert!(turns::finish(&mut db, w(7), Outcome::Done, Some("Verified")).is_err());
    let check = Check {
        job: Some(reviewer),
        stage: Stage::Independent,
        key: "latency",
        scope: "metrics",
        verifier_version: "1",
        configuration: b"median",
        inputs: &[("metrics.csv", b"18")],
    };
    evidence::observe(
        &mut db,
        w(7),
        check,
        Observed::Pass,
        "Verified from measurements",
    )
    .unwrap();
    turns::finish(&mut db, w(8), Outcome::Done, Some("Verified")).unwrap();
    drop(db);
    let mut db = Connection::open(path).unwrap();
    db.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    assert!(matches!(
        admission::admit(&mut db, &send, &assign).unwrap(),
        admission::Admission::Replay(_)
    ));
    assert_eq!(
        dispatch::admit(&mut db, w(9), &args, &jobs).unwrap(),
        dispatch::Admission::Replay(receipt)
    );
    assert!(turns::finish(&mut db, w(9), Outcome::Done, Some("Duplicate")).is_err());
    let events = pages::events(&db, "p1", "next", "run", 0).unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].display_text.as_deref(), Some("Verified"));
    db.query_row(
        "SELECT 1 FROM profile WHERE first_write_revision=1 AND revision=9",
        [],
        |_| Ok(()),
    )
    .unwrap();
    assert!(ion_storage::v3::inspect(&staged).is_ok());
}

#[test]
fn interrupted_jobs_without_a_report_reopen_without_inventing_one() {
    for input in [ELECTRON, V1, V2] {
        let lab = Lab::new();
        let path = lab.source();
        let source = if input == ELECTRON {
            let mut p: Value = serde_json::from_str(input).unwrap();
            let job = &mut p[0]["tasks"][0]["turns"][0]["jobs"][0];
            job["status"] = json!("queued");
            job["text"] = json!("");
            lab.write(&p.to_string());
            Source::Electron(&path)
        } else {
            lab.sql(input);
            lab.sql("UPDATE jobs SET body=json_set(body,'$.status','queued','$.text','')");
            Source::Sqlite(&path)
        };
        let out = stage(&lab.root(), source).unwrap();
        for _ in 0..2 {
            open(&out)
                .query_row(
                    "SELECT 1 FROM jobs WHERE job_id='j1' AND status='stopped' AND report IS NULL",
                    [],
                    |_| Ok(()),
                )
                .unwrap();
        }
    }
}

#[test]
fn private_history_is_held_before_staging() {
    for (field, path) in [
        ("/0", "projects[]"),
        ("/0/tasks/0", "projects[].tasks[]"),
        ("/0/tasks/0/turns/0", "projects[].tasks[].turns[]"),
        (
            "/0/tasks/0/turns/0/jobs/0",
            "projects[].tasks[].turns[].jobs[]",
        ),
    ] {
        let lab = Lab::new();
        let mut p: Value = serde_json::from_str(ELECTRON).unwrap();
        p.pointer_mut(field).unwrap()["private"] = json!(true);
        lab.write(&p.to_string());
        assert_eq!(
            stage(&lab.root(), Source::Electron(&lab.source())).unwrap_err(),
            format!("Private history requires review at {path}.private")
        );
        assert!(!lab.root().join("pending-migration.json").exists());
    }
    for table in ["jobs", "turns"] {
        let lab = Lab::new();
        lab.sql(V2);
        lab.sql(&format!(
            "UPDATE {table} SET body=json_set(body,'$.private',json('true'))"
        ));
        let original = fs::read(lab.source()).unwrap();
        let err = stage(&lab.root(), Source::Sqlite(&lab.source())).unwrap_err();
        assert!(err.ends_with(&format!("{table}[].private")));
        assert!(!lab.root().join("pending-migration.json").exists());
        assert_eq!(fs::read(lab.source()).unwrap(), original);
    }
}

#[test]
fn nested_private_evidence_does_not_override_the_scalar_allowlist() {
    let lab = Lab::new();
    let mut projects: Value = serde_json::from_str(ELECTRON).unwrap();
    let task = &mut projects[0]["tasks"][0];
    task["threads"] = json!({"chief":"old-thread", "temp:research":"secret-session"});
    let turn = &mut task["turns"][0];
    turn["model"] = json!("historical-model");
    turn["effort"] = Value::Null;
    turn["modelReason"] = json!({"token":"secret-routing"});
    turn["permission"] = json!({"grant":"secret-permission"});
    turn["messages"] = json!([
        {"private":false,"text":"public progress"},
        {"private":null,"text":"secret-progress"}
    ]);
    turn["exchanges"] = json!([
        {"kind":"finding","private":false,"question":"public question","answer":"public finding"},
        {"kind":"finding","private":"false","question":"secret-question","answer":"secret-finding"}
    ]);
    turn["fileChecks"] = json!([{"private":null,"summary":"secret-file"}]);
    turn["evidence"] = json!([{"private":1,"summary":"secret-direct"}]);
    turn["regression"] =
        json!({"private":true,"stages":[{"private":false,"summary":"secret-stage"}]});
    let job = &mut turn["jobs"][0];
    job["quality"] = json!({"private":{},"checks":[{"summary":"secret-inherited"}]});
    job["text"] = Value::Null;
    job["messages"] = json!([
        {"phase":"final_answer","text":"public report"},
        {"phase":"final_answer","private":[],"text":"secret-report"},
        {"phase":"final_answer","private":true,"text":"secret-late-report"}
    ]);
    turn["quality"] = json!({"checks":[
        {"summary":"public observation","extra":{"token":"secret-extra"}},
        {"private":true,"summary":"secret-observation"}
    ]});
    lab.write(&projects.to_string());
    let path = stage(&lab.root(), Source::Electron(&lab.source())).unwrap();
    assert_eq!(
        fs::read(lab.source()).unwrap(),
        fs::read(path.parent().unwrap().join("source")).unwrap()
    );
    let db = open(&path);
    let routing: Value = db
        .query_row("SELECT routing FROM turns WHERE turn_id='u1'", [], |r| {
            r.get(0)
        })
        .unwrap();
    let count = |sql| db.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(count("SELECT count(*) FROM sessions"), 1);
    assert_eq!(
        count(
            "SELECT count(*) FROM sessions WHERE state='inactive' AND provider_session_id='old-thread'"
        ),
        1
    );
    assert_eq!(
        count("SELECT count(*) FROM evidence WHERE observed='unverified'"),
        6
    );
    assert_eq!(
        count("SELECT count(*) FROM evidence WHERE summary=check_key"),
        5
    );
    assert_eq!(
        count("SELECT count(*) FROM evidence WHERE summary='public observation'"),
        1
    );
    assert_eq!(
        count("SELECT count(*) FROM jobs WHERE report='public report'"),
        1
    );
    assert_eq!(
        count("SELECT count(*) FROM turn_events WHERE payload->>'$.text'='public progress'"),
        1
    );
    assert_eq!(
        count("SELECT count(*) FROM turn_events WHERE payload->>'$.finding'='public finding'"),
        1
    );
    drop(db);
    let bytes = fs::read(path).unwrap();
    assert_eq!(
        routing,
        json!({"version":1,"model":"historical-model","effort":null})
    );
    assert!(!String::from_utf8_lossy(&bytes).contains("secret-"));
}
