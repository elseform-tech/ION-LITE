//! Exercise the final schema independently of the v4 conversion writer.
use rusqlite::{Connection, Error, ErrorCode};

const DDL: &str = include_str!("../migrations/005.sql");
fn database() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
        .unwrap();
    db.execute_batch(include_str!("../migrations/003.sql"))
        .unwrap();
    db.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at)
        VALUES(1,'local','g1',1,'epoch','fresh',0)").unwrap();
    db.execute_batch(include_str!("fixtures/v3/graph.sql"))
        .unwrap();
    db
}

fn scalar(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |r| r.get(0)).unwrap()
}

fn reject(db: &Connection, sql: &str) {
    match db.execute(sql, []) {
        Err(Error::SqliteFailure(code, _)) if code.code == ErrorCode::ConstraintViolation => (),
        other => panic!("Expected SQLite constraint for {sql}, got {other:?}"),
    }
}

fn populated() -> Connection {
    let db = database();
    db.execute_batch(DDL).unwrap();
    db.execute_batch("INSERT INTO memory_settings(project_id,mode,scope_key,learn_files,policy_revision)
        VALUES('p','auto',hex(zeroblob(32)),1,1),('q','saved',hex(zeroblob(32)),0,1);
        INSERT INTO memory_entries VALUES
        ('local','p','dept','build','fact','default','check','Cargo',hex(zeroblob(32)),0,'active',1,1,100),
        ('shared','p',NULL,'build','decision','requirement','user','Cargo',hex(zeroblob(32)),0,'active',1,1,NULL),
        ('other','q',NULL,'build','convention','default','manual','Python',hex(zeroblob(32)),1,'disputed',1,1,NULL);
        INSERT INTO memory_sources VALUES
        ('local',hex(zeroblob(32)),'p','t','u','one','f',1),
        ('shared',hex(zeroblob(32)),'p','t','u',NULL,NULL,1);
        INSERT INTO forgotten_facts VALUES
        ('p',NULL,'test',hex(zeroblob(32)),1),('p','dept','test',hex(zeroblob(32)),1),
        ('p',NULL,'test',hex(randomblob(32)),2)").unwrap();
    db
}

#[test]
fn v5_transaction_and_checks() {
    let mut db = database();
    let tx = db.transaction().unwrap();
    tx.execute_batch(DDL).unwrap();
    assert_eq!(scalar(&tx, "PRAGMA user_version"), 5);
    assert_eq!(
        scalar(
            &tx,
            "SELECT count(*) FROM pragma_table_list WHERE schema='main' AND strict=1"
        ),
        17
    );
    tx.rollback().unwrap();
    assert_eq!(scalar(&db, "PRAGMA user_version"), 3);
    assert_eq!(
        scalar(
            &db,
            "SELECT count(*) FROM sqlite_schema WHERE name='memory_settings'"
        ),
        0
    );
    let db = populated();
    for change in [
        "learn_files=0",
        "mode='saved'",
        "scope_key='bad'",
        "content_revision=-1",
        "policy_revision=0",
        "share_project=2",
        "use_open=2",
    ] {
        reject(
            &db,
            &format!("UPDATE memory_settings SET {change} WHERE project_id='p'"),
        );
    }
    for change in [
        "content=char(9,32)",
        "content=replace(hex(zeroblob(129)),'0','é')",
        "fact_key=''",
        "revision=0",
        "authority='exception'",
        "category='raw'",
        "origin='agent'",
        "state='unknown'",
        "pinned=1",
        "expires_at=NULL",
        "digest=hex(zeroblob(32))||char(0)",
    ] {
        reject(
            &db,
            &format!("UPDATE memory_entries SET {change} WHERE entry_id='local'"),
        );
    }
}

#[test]
fn v5_audience_uniqueness_and_cascades() {
    let db = populated();
    for scope in ["NULL", "'dept'"] {
        reject(
            &db,
            &format!(
                "INSERT INTO memory_entries VALUES('dup','p',{scope},'build','fact','default','manual','New',hex(zeroblob(32)),0,'active',1,1,NULL)"
            ),
        );
        reject(
            &db,
            &format!("INSERT INTO forgotten_facts VALUES('p',{scope},'test',hex(zeroblob(32)),3)"),
        );
    }
    reject(
        &db,
        "UPDATE memory_entries SET department_id='dept' WHERE project_id='q'",
    );
    reject(
        &db,
        "UPDATE forgotten_facts SET project_id='q' WHERE department_id='dept'",
    );
    reject(
        &db,
        "INSERT INTO forgotten_facts VALUES('missing',NULL,'test',hex(zeroblob(32)),1)",
    );
    db.execute_batch("UPDATE members SET department_id=NULL; DELETE FROM departments")
        .unwrap();
    assert_eq!(
        scalar(
            &db,
            "SELECT count(*) FROM memory_entries WHERE department_id IS NULL"
        ),
        2
    );
    assert_eq!(scalar(&db, "SELECT count(*) FROM memory_sources"), 1);
    assert_eq!(scalar(&db, "SELECT count(*) FROM forgotten_facts"), 2);
    db.execute_batch("DELETE FROM memory_settings WHERE project_id='p'")
        .unwrap();
    assert_eq!(scalar(&db, "SELECT count(*) FROM memory_entries"), 1);
    assert_eq!(scalar(&db, "SELECT count(*) FROM memory_sources"), 0);
    assert_eq!(scalar(&db, "SELECT count(*) FROM forgotten_facts"), 0);
}

#[test]
fn v5_source_chain_is_scoped_even_when_job_is_optional() {
    let db = populated();
    for change in [
        "project_id='q', task_id='other',turn_id='v'",
        "task_id='other',turn_id='v'",
        "turn_id='v'",
        "job_id='missing'",
        "evidence_id='missing'",
        "observed_at=-1",
        "source_key='bad'",
    ] {
        reject(
            &db,
            &format!("UPDATE memory_sources SET {change} WHERE entry_id='shared'"),
        );
    }
    reject(
        &db,
        "INSERT INTO memory_sources SELECT * FROM memory_sources",
    );
    db.execute_batch("DELETE FROM evidence WHERE evidence_id='f'")
        .unwrap();
    assert_eq!(scalar(&db, "SELECT count(*) FROM memory_sources"), 1);
    db.execute_batch("DELETE FROM tasks WHERE task_id='t'")
        .unwrap();
    assert_eq!(scalar(&db, "SELECT count(*) FROM memory_sources"), 0);
    assert_eq!(
        scalar(&db, "SELECT count(*) FROM pragma_foreign_key_check"),
        0
    );
}

#[test]
fn v5_indexed_audience_reads_and_invalidation() {
    let db = populated();
    db.execute_batch("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<199)
        INSERT INTO memory_entries SELECT 'note'||i,'p','dept','note'||i,'preference','default','manual',
        'Note',hex(zeroblob(32)),i%2,'active',1,i,NULL FROM n").unwrap();
    for (index, table, filter) in [
        (
            "memory_order",
            "memory_entries",
            "project_id='p' AND department_id IS NULL AND state='active' ORDER BY pinned DESC, updated_at DESC, entry_id",
        ),
        (
            "memory_order",
            "memory_entries",
            "project_id='p' AND department_id='dept' AND state='active' ORDER BY pinned DESC, updated_at DESC, entry_id",
        ),
        (
            "memory_project_key",
            "memory_entries",
            "project_id='p' AND department_id IS NULL AND fact_key='build'",
        ),
        (
            "memory_department_key",
            "memory_entries",
            "project_id='p' AND department_id='dept' AND fact_key='build'",
        ),
        (
            "memory_expiry",
            "memory_entries",
            "project_id='p' AND expires_at<=100",
        ),
        (
            "memory_source_task",
            "memory_sources",
            "project_id='p' AND task_id='t' AND turn_id='u'",
        ),
        (
            "memory_source_job",
            "memory_sources",
            "turn_id='u' AND job_id='one'",
        ),
        (
            "memory_source_evidence",
            "memory_sources",
            "turn_id='u' AND evidence_id='f'",
        ),
        (
            "forgotten_project_value",
            "forgotten_facts",
            "project_id='p' AND department_id IS NULL AND fact_key='test' AND digest=hex(zeroblob(32))",
        ),
        (
            "forgotten_department_value",
            "forgotten_facts",
            "project_id='p' AND department_id='dept' AND fact_key='test' AND digest=hex(zeroblob(32))",
        ),
    ] {
        let sql = format!("EXPLAIN QUERY PLAN SELECT * FROM {table} WHERE {filter}");
        let mut stmt = db.prepare(&sql).unwrap();
        let plan = stmt
            .query_map([], |r| r.get::<_, String>(3))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
            .join(" ");
        assert!(
            plan.contains("SEARCH") && plan.contains(index) && !plan.contains("TEMP B-TREE"),
            "{sql}: {plan}"
        );
    }
}
