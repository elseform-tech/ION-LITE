use rusqlite::{Connection, params};
use serde_json::{Value, json};

fn rows<'a>(item: &'a Value, key: &str) -> Result<&'a [Value], String> {
    match item.get(key) {
        None => Ok(&[]),
        Some(Value::Array(a)) if a.iter().all(Value::is_object) => Ok(a),
        _ => Err(format!("Invalid legacy {key}")),
    }
}

// Missing is the legacy public default. Null and malformed flags cannot opt in.
pub(super) fn public(row: &Value) -> bool {
    matches!(row.get("private"), None | Some(Value::Bool(false)))
}

// Consume only one final-message occurrence. Progress can repeat the answer.
pub(super) fn report(item: &Value) -> (Option<&str>, Option<usize>) {
    if !public(item) {
        return (None, None);
    }
    let messages = item["messages"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let standalone = item["text"].as_str().filter(|s| !s.is_empty());
    let matches = |m: &Value| {
        public(m)
            && m["text"]
                .as_str()
                .is_some_and(|s| !s.is_empty() && standalone.is_none_or(|answer| answer == s))
    };
    let index = messages
        .iter()
        .rposition(|m| m["phase"] == "final_answer" && matches(m))
        .or_else(|| {
            standalone.and_then(|_| {
                messages
                    .iter()
                    .rposition(|m| m["phase"].is_null() && matches(m))
            })
        });
    (
        standalone.or_else(|| messages[index?]["text"].as_str()),
        index,
    )
}

pub(super) fn import(db: &Connection, turn: &Value) -> Result<(), String> {
    let id = turn["id"].as_str().ok_or("Missing turn ID")?;
    let jobs = rows(turn, "jobs")?;
    let mut seq = 0;
    let mut insert=db.prepare_cached("INSERT INTO turn_events(turn_id,event_seq,event_id,job_id,kind,actor_key,recorded_at,payload) VALUES(?,?,?,?,?,?,?,?)").map_err(crate::err)?;
    // Legacy arrays have no shared sequence. Preserve source order within each array.
    for (index, item) in std::iter::once(turn).chain(jobs).enumerate() {
        let job = if index == 0 {
            None
        } else {
            Some(item["id"].as_str().ok_or("Missing job ID")?)
        };
        let actor = job.map_or_else(|| "chief".to_owned(), |j| format!("job/{j}"));
        let mut emit = |kind: &str, at: &Value, mut payload: Value| -> Result<(), String> {
            seq += 1;
            let event = format!("legacy:event:{id}:{seq}");
            if kind == "message" {
                payload["messageId"] = json!(event);
            }
            let time = at.as_i64().filter(|n| *n >= 0);
            insert
                .execute(params![id, seq, event, job, kind, actor, time, payload])
                .map_err(crate::err)?;
            Ok(())
        };
        let messages = rows(item, "messages")?;
        let (report, final_index) = report(item);
        let mut final_at = &item["endedAt"];
        for (i, m) in messages.iter().enumerate() {
            if !public(item) || !public(m) {
                continue;
            }
            let text = m["text"].as_str().ok_or("Invalid historical message")?;
            if Some(i) == final_index {
                final_at = &m["at"];
                continue;
            }
            emit(
                "message",
                &m["at"],
                json!({"version":1,"channel":"progress","text":text,"part":1,"finalPart":true}),
            )?;
        }
        for a in rows(item, "activity")? {
            // Tool titles can contain exact commands. Import only known categories and outcomes.
            let summary = a["kind"]
                .as_str()
                .filter(|v| {
                    matches!(
                        *v,
                        "read"
                            | "edit"
                            | "execute"
                            | "search"
                            | "fetch"
                            | "move"
                            | "delete"
                            | "think"
                    )
                })
                .unwrap_or("tool");
            let status = a["status"]
                .as_str()
                .filter(|v| {
                    matches!(
                        *v,
                        "completed"
                            | "failed"
                            | "declined"
                            | "cancelled"
                            | "stopped"
                            | "authorized"
                    )
                })
                .unwrap_or("unknown");
            emit(
                "activity",
                &a["startedAt"],
                json!({"version":1,"summary":summary,"status":status}),
            )?;
            let decision = match (a["decision"].as_str(), a["grant"].as_str()) {
                (Some("accept"), _) | (None, Some("Allowed")) => "accept",
                (Some("decline"), _) | (None, Some("Declined")) => "decline",
                _ => continue,
            };
            emit(
                "decision",
                &a["startedAt"],
                json!({"version":1,"decision":decision,"scope":summary,"status":status}),
            )?;
        }
        for e in rows(item, "exchanges")? {
            let kind = match e["kind"].as_str() {
                Some("finding") => "finding",
                Some("help") => "help",
                Some("peer") => "peer",
                _ => "unknown",
            };
            let status = e["status"]
                .as_str()
                .filter(|v| {
                    matches!(
                        *v,
                        "resolved" | "failed" | "completed" | "stopped" | "pending"
                    )
                })
                .unwrap_or("unknown");
            let mut payload = json!({"version":1,"kind":kind,"status":status});
            if kind != "unknown" && public(item) && public(e) {
                if let Some(q) = e["question"].as_str() {
                    payload["summary"] = json!(q);
                }
                if kind == "finding"
                    && let Some(f) = e["answer"].as_str()
                {
                    payload["finding"] = json!(f);
                }
            }
            emit(
                if kind == "peer" || kind == "unknown" {
                    "legacy"
                } else {
                    kind
                },
                &e["at"],
                payload,
            )?;
        }
        if job.is_none()
            && let Some(text) = report
        {
            emit(
                "message",
                final_at,
                json!({"version":1,"channel":"final","text":text,"part":1,"finalPart":true}),
            )?;
        }
        let mut ordinal = 0;
        for (owner, key) in [
            (item, "fileChecks"),
            (item, "evidence"),
            (&item["quality"], "checks"),
            (&item["regression"], "stages"),
        ] {
            for row in rows(owner, key)? {
                ordinal += 1;
                let summary = if public(item) && public(owner) && public(row) {
                    row["summary"].as_str().unwrap_or(key)
                } else {
                    key
                };
                db.execute("INSERT INTO evidence(evidence_id,turn_id,job_id,ordinal,stage,check_key,scope_key,input_manifest,observed,summary)
                VALUES(?,?,?,?,'legacy',?,?,?, 'unverified',?)",params![format!("legacy:evidence:{id}:{index}:{ordinal}"),id,job,ordinal,key,actor,json!({"version":1}),summary]).map_err(crate::err)?;
            }
        }
    }
    Ok(())
}

#[test]
fn legacy_report_ignores_ambiguous_visibility() {
    let item = json!({"messages":[
        {"phase":"final_answer","text":"visible"},
        {"phase":"final_answer","private":null,"text":"hidden"},
        {"phase":"final_answer","private":"false","text":"hidden"}
    ]});
    assert_eq!(report(&item), (Some("visible"), Some(0)));
}

#[test]
fn legacy_events_are_minimal_and_unverified() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("PRAGMA foreign_keys=OFF").unwrap();
    db.execute_batch(include_str!("../../migrations/003.sql"))
        .unwrap();
    import(&db,&json!({"id":"t","text":"done","messages":[{"text":"progress","id":"SENSITIVE"},{"text":"done"}],
        "activity":[{"title":"SENSITIVE","command":"SENSITIVE","decision":"decline"}],
        "exchanges":[{"kind":"help","answer":"SENSITIVE"}],
        "jobs":[{"id":"j","text":"worker","fileChecks":[{"summary":"result","token":"SENSITIVE","observed":"pass"}]}]})).unwrap();
    let history: String = db
        .query_row(
            "SELECT group_concat(event_id || payload) FROM turn_events",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!history.contains("SENSITIVE") && !history.contains("worker"));
    assert_eq!(history.matches("done").count(), 1);
    assert!(history.contains("progress") && history.contains("decline"));
    assert_eq!(
        db.query_row(
            "SELECT observed FROM evidence WHERE job_id='j'",
            [],
            |row| row.get::<_, String>(0)
        )
        .unwrap(),
        "unverified"
    );
}
