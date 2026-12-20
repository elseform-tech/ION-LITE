#![no_main]

// Exercise the private importer directly without staging files or exposing a production fuzz API.
#[path = "../../crates/ion-storage/src/v3/sessions.rs"]
mod sessions;

use rusqlite::Connection;
use serde_json::{Value, json};

thread_local! {
    static DB: Connection = {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA temp_store=MEMORY").unwrap();
        db.execute_batch(include_str!("../../crates/ion-storage/migrations/003.sql")).unwrap();
        db.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at)
                          VALUES(1,'local','g1',0,'epoch','fresh',0)").unwrap();
        db.execute_batch(include_str!("../../crates/ion-storage/tests/fixtures/v3/graph.sql")).unwrap();
        db.execute_batch("DELETE FROM sessions").unwrap();
        db
    };
}

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    if bytes.len() > 4096 {
        return;
    }
    let Ok(Value::Object(mut task)) = serde_json::from_slice(bytes) else {
        return;
    };
    task.insert("id".into(), json!("t"));
    let task = Value::Object(task);
    DB.with(|db| {
        for origin in ["electron", "sqlite2"] {
            let tx = db.unchecked_transaction().unwrap();
            sessions::import(&tx, "p", &task, origin).unwrap();
            let writes = tx.total_changes();
            sessions::import(&tx, "p", &task, origin).unwrap();
            assert_eq!(tx.total_changes(), writes);
            let unsafe_row: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sessions WHERE account_ref IS NOT NULL
                 OR mapped_from_id IS NOT NULL OR verified_at IS NOT NULL
                 OR state <> CASE id_kind WHEN 'codex_native' THEN 'inactive' ELSE 'unverified' END
                 OR (?1='electron' AND id_kind <> 'codex_native'))",
                    [origin],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(!unsafe_row);
            tx.rollback().unwrap();
        }
    });
});
