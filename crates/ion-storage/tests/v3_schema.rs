// Exercise the DDL independently of the migration writer and its projection code.
use rusqlite::{Connection, Error, ErrorCode};
use serde_json::Value;

const DDL: &str = include_str!("../migrations/003.sql");
const PROFILE: &str = "INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at)
VALUES(1,'local','g1',0,'epoch','fresh',0)";

fn scalar(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn reject(db: &Connection, sql: &str) {
    match db.execute(sql, []) {
        Err(Error::SqliteFailure(code, _)) if code.code == ErrorCode::ConstraintViolation => (),
        other => panic!("Expected SQLite constraint for {sql}, got {other:?}"),
    }
}

fn database() -> Connection {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    let tx = db.transaction().unwrap();
    tx.execute_batch(DDL).unwrap();
    tx.execute(PROFILE, []).unwrap();
    tx.commit().unwrap();
    assert_eq!(scalar(&db, "PRAGMA foreign_keys"), 1);
    db
}

#[test]
fn schema_and_profile_commit_together() {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    let tx = db.transaction().unwrap();
    tx.execute_batch(DDL).unwrap();
    tx.execute(PROFILE, []).unwrap();
    reject(&tx, PROFILE);
    tx.rollback().unwrap();
    assert_eq!(
        scalar(
            &db,
            "SELECT count(*) FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'"
        ),
        0
    );
    assert_eq!(scalar(&db, "PRAGMA user_version"), 0);
}

#[test]
fn strict_table_and_index_inventory() {
    let db = database();
    let tables = [
        "departments",
        "evidence",
        "job_dependencies",
        "jobs",
        "members",
        "operations",
        "profile",
        "projects",
        "sessions",
        "submissions",
        "tasks",
        "turn_events",
        "turns",
    ];
    let mut stmt = db.prepare("SELECT name,strict FROM pragma_table_list WHERE schema='main' AND name NOT LIKE 'sqlite_%' ORDER BY name").unwrap();
    let found = stmt
        .query_map([], |row| {
            assert_eq!(row.get::<_, i64>(1)?, 1);
            row.get::<_, String>(0)
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(found, tables);
    assert_eq!(
        scalar(
            &db,
            "SELECT sum(ncol) FROM pragma_table_list WHERE schema='main' AND name NOT LIKE 'sqlite_%'"
        ),
        169
    );
    let primary_keys = [
        "project_id,department_id",
        "evidence_id",
        "turn_id,job_id,prerequisite_id",
        "job_id",
        "project_id,member_id",
        "operation_id",
        "singleton",
        "project_id",
        "session_id",
        "project_id,client_operation_id",
        "task_id",
        "turn_id,event_seq",
        "turn_id",
    ];
    for (table, expected) in tables.into_iter().zip(primary_keys) {
        let key: String = db
            .query_row(
                "SELECT group_concat(name, ',' ORDER BY pk) FROM pragma_table_info(?1) WHERE pk>0",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(key, expected, "{table}");
    }
    let unique = [
        "department_promotion",
        "member_promotion",
        "configured_reviewer",
        "current_binding",
        "exclusive_runtime_thread",
        "active_task_turn",
        "recovery_successor",
        "chief_evidence",
    ];
    let lookup = [
        "member_group_order",
        "task_sidebar",
        "member_sessions",
        "session_origin",
        "operation_caller",
        "operation_recovery",
        "operation_open",
        "job_operation",
        "job_status",
        "dependency_reverse",
        "evidence_scope",
        "evidence_previous",
        "event_job",
        "event_operation",
        "event_relation",
    ];
    for name in unique.iter().chain(&lookup) {
        let flags: (bool,bool) = db.query_row("SELECT i.[unique],i.partial FROM sqlite_schema s JOIN pragma_index_list(s.tbl_name) i ON i.name=s.name WHERE s.name=?1",[name],|r| Ok((r.get(0)?,r.get(1)?))).unwrap_or_else(|e|panic!("{name}: {e}"));
        assert_eq!(flags.0, unique.contains(name), "{name}");
        assert_eq!(
            flags.1,
            flags.0 || matches!(*name, "operation_open" | "evidence_previous"),
            "{name}"
        );
    }
    assert_eq!(
        scalar(&db, "SELECT count(*) FROM pragma_foreign_key_check"),
        0
    );
}

#[test]
fn frozen_inputs_have_the_declared_source_versions_and_order() {
    let electron: Value = serde_json::from_str(include_str!("fixtures/v3/electron.json")).unwrap();
    let expected: Value = serde_json::from_str(include_str!("fixtures/v3/expected.json")).unwrap();
    for (version, fixture) in [
        (1, include_str!("fixtures/v3/v1.sql")),
        (2, include_str!("fixtures/v3/v2.sql")),
    ] {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        db.execute_batch(fixture).unwrap();
        assert_eq!(scalar(&db, "PRAGMA user_version"), version);
        assert_eq!(
            scalar(&db, "SELECT count(*) FROM pragma_foreign_key_check"),
            0
        );
        let mut stmt = db
            .prepare("SELECT body FROM turns ORDER BY position")
            .unwrap();
        let turns = stmt
            .query_map([], |r| r.get::<_, Value>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(turns.len(), 2);
        for (index, turn) in turns.iter().enumerate() {
            assert_eq!(turn["id"], expected["turns"][index]["turn_id"]);
            assert_eq!(
                turn["prompt"],
                electron[0]["tasks"][0]["turns"][index]["prompt"]
            );
        }
    }
}

fn graph() -> Connection {
    let db = database();
    assert_eq!(scalar(&db, "PRAGMA user_version"), 3);
    db.execute_batch(include_str!("fixtures/v3/graph.sql"))
        .unwrap();
    assert_eq!(
        scalar(&db, "SELECT count(*) FROM pragma_foreign_key_check"),
        0
    );
    db
}

#[test]
fn ownership_is_local_and_receipts_cannot_cross_chats() {
    let db = graph();
    assert_eq!(
        scalar(
            &db,
            "SELECT count(*) FROM members WHERE member_id='research'"
        ),
        2
    );
    for sql in [
        "UPDATE members SET department_id='dept' WHERE project_id='q'",
        "UPDATE members SET is_reviewer=1 WHERE project_id='p' AND member_id='research'",
        "UPDATE submissions SET project_id='q'",
        "UPDATE submissions SET turn_id='v'",
        "UPDATE tasks SET archived=1,pinned=1",
        "UPDATE jobs SET turn_id='missing' WHERE job_id='two'",
        "UPDATE jobs SET dispatch_id=NULL WHERE job_id='one'",
        "UPDATE job_dependencies SET prerequisite_id='two'",
        "UPDATE job_dependencies SET turn_id='v'",
        "UPDATE evidence SET turn_id='v' WHERE job_id='one'",
        "UPDATE evidence SET job_id=NULL WHERE job_id='one'",
        "UPDATE evidence SET observed='pass'",
        "UPDATE evidence SET artifact_ref='proof'",
        "UPDATE evidence SET supersedes_id=evidence_id",
        "UPDATE turn_events SET relates_to_id='other-event' WHERE turn_id='u'",
        "UPDATE turn_events SET job_id='one' WHERE turn_id='v'",
        "UPDATE turn_events SET operation_id='op' WHERE turn_id='v'",
    ] {
        reject(&db, sql);
    }
}

#[test]
fn nullable_binding_components_cannot_bypass_current_session_uniqueness() {
    let db = graph();
    for field in [
        "role_digest",
        "provider",
        "account_ref",
        "endpoint_ref",
        "adapter_ref",
        "workspace_key",
        "access_class",
        "verified_at",
    ] {
        reject(&db, &format!("UPDATE sessions SET {field}=NULL"));
    }
    reject(&db, "UPDATE sessions SET id_kind='codex_native'");
    reject(&db, "UPDATE sessions SET member_id='research'");
    db.execute_batch(
        "CREATE TEMP TABLE candidate AS SELECT * FROM sessions;
        UPDATE candidate SET session_id='another',provider_session_id='another-runtime';",
    )
    .unwrap();
    reject(&db, "INSERT INTO sessions SELECT * FROM candidate");
    db.execute_batch("UPDATE candidate SET project_id='q', task_id='other', workspace_key='/q', provider_session_id='runtime'").unwrap();
    reject(&db, "INSERT INTO sessions SELECT * FROM candidate");
    db.execute_batch(
        "UPDATE candidate SET state='inactive'; INSERT INTO sessions SELECT * FROM candidate;",
    )
    .unwrap();
}

#[test]
fn strict_values_and_unique_admissions() {
    let db = graph();
    for sql in [
        "UPDATE profile SET singleton=2",
        "UPDATE profile SET source_kind='sqlite2'",
        "UPDATE projects SET max_agents='six'",
        "UPDATE projects SET preferences='[]'",
        "UPDATE projects SET parallel_limit=7",
        "UPDATE turns SET phase='terminal'",
        "UPDATE turns SET outcome='done'",
        "UPDATE turns SET phase='terminal',outcome='done'",
        "UPDATE operations SET state='succeeded'",
        "UPDATE operations SET principal_key='job/one'",
        "UPDATE operations SET recovery_of=operation_id",
    ] {
        reject(&db, sql);
    }
    db.execute_batch(
        "CREATE TEMP TABLE duplicate AS SELECT * FROM operations;
        UPDATE duplicate SET operation_id='second';",
    )
    .unwrap();
    reject(&db, "INSERT INTO operations SELECT * FROM duplicate");
    db.execute_batch(
        "CREATE TEMP TABLE concurrent AS SELECT * FROM turns WHERE turn_id='u';
        UPDATE concurrent SET seq=2,turn_id='another'",
    )
    .unwrap();
    reject(&db, "INSERT INTO turns SELECT * FROM concurrent");
}

#[test]
fn failed_graph_transaction_does_not_publish_a_partial_receipt() {
    let mut db = graph();
    let tx = db.transaction().unwrap();
    tx.execute_batch("UPDATE operations SET state='succeeded',result='{}',ended_at=3")
        .unwrap();
    reject(&tx, "UPDATE job_dependencies SET prerequisite_id='missing'");
    tx.rollback().unwrap();
    assert_eq!(
        scalar(
            &db,
            "SELECT count(*) FROM operations WHERE state='admitted' AND result IS NULL"
        ),
        1
    );
}
