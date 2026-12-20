use rusqlite::{Connection, params};
use serde_json::{Value, json};

fn visible(items: &Value) -> impl Iterator<Item = &Value> {
    items
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["private"] != true)
}

/// Caller owns the transaction and has already persisted the turn and jobs.
/// Native arrays retain insertion order, including across desktop projection.
pub fn sync(db: &Connection, turn: &Value, now: i64) -> Result<(), String> {
    let id = turn["id"].as_str().ok_or("Missing event turn")?;
    let mut statement=db.prepare_cached(
        "INSERT INTO turn_events(turn_id,event_seq,event_id,job_id,kind,actor_key,recorded_at,payload,relates_to_id)
         VALUES (?1,(SELECT coalesce(max(event_seq),0)+1 FROM turn_events WHERE turn_id=?1),?2,?3,?4,?5,?6,?7,?8)
         ON CONFLICT(event_id) DO UPDATE SET payload=excluded.payload
         WHERE turn_events.kind='activity' AND turn_events.payload<>excluded.payload").map_err(crate::err)?;
    let mut emit = |job: Option<&str>,
                    kind: &str,
                    key: Value,
                    at: &Value,
                    mut payload: Value,
                    related: Option<&str>|
     -> Result<String, String> {
        let event = super::hash(&json!(["desktop", id, job, kind, key]));
        if kind == "message" {
            payload["messageId"] = json!(event);
        }
        let actor = job.map_or_else(|| "chief".into(), |j| format!("job/{j}"));
        statement
            .execute(params![
                id,
                event,
                job,
                kind,
                actor,
                at.as_i64().filter(|t| *t >= 0).unwrap_or(now),
                payload,
                related
            ])
            .map_err(crate::err)?;
        Ok(event)
    };
    for (index, item) in std::iter::once(turn)
        .chain(visible(&turn["jobs"]))
        .enumerate()
    {
        let job = if index == 0 {
            None
        } else {
            Some(item["id"].as_str().ok_or("Missing event job")?)
        };
        let messages = visible(&item["messages"]).filter(|m| {
            m["phase"] != "final_answer"
                && m["channel"] != "final"
                && m["text"] != item["text"]
                && m["text"].is_string()
        });
        for (i, m) in messages.enumerate() {
            emit(
                job,
                "message",
                json!(i),
                &m["at"],
                json!({"version":1,"channel":"progress","text":m["text"],"part":1,"finalPart":true}),
                None,
            )?;
        }
        for (i, a) in visible(&item["activity"]).enumerate() {
            // Titles and raw inputs can contain complete commands or credentials.
            let kind = a["kind"]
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
                .filter(|s| {
                    matches!(
                        *s,
                        "completed"
                            | "failed"
                            | "declined"
                            | "authorized"
                            | "cancelled"
                            | "stopped"
                            | "pending"
                            | "in_progress"
                            | "inProgress"
                    )
                })
                .unwrap_or("unknown");
            let mut payload = json!({"version":1,"summary":kind,"kind":kind,"status":status});
            if matches!(a["decision"].as_str(), Some("accept" | "decline")) {
                payload["decision"] = a["decision"].clone();
            }
            emit(job, "activity", json!(i), &a["startedAt"], payload, None)?;
        }
    }
    for e in visible(&turn["exchanges"]) {
        let Some(kind @ ("help" | "finding")) = e["kind"].as_str() else {
            continue;
        };
        let Some(key) = e["id"].as_str() else {
            continue;
        };
        let Some(question) = e["question"].as_str() else {
            continue;
        };
        let mut payload = json!({"version":1,"id":key,"kind":kind,"summary":question,"from":e["from"].as_str(),"to":"Chief","status":"pending"});
        if kind == "finding" {
            payload["finding"] = json!(e["answer"].as_str());
            payload["status"] = json!("completed");
        }
        let source = emit(e["job"].as_str(), kind, json!(key), &e["at"], payload, None)?;
        if kind == "help" && e["status"] == "resolved" {
            emit(
                None,
                "resolution",
                json!(key),
                &Value::Null,
                json!({"version":1,"id":key,"kind":"help","status":"resolved"}),
                Some(&source),
            )?;
        }
    }
    Ok(())
}

#[test]
fn sync_preserves_only_display_fields_and_links_resolution_once() {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch("PRAGMA foreign_keys=OFF").unwrap();
    db.execute_batch(include_str!("../../migrations/003.sql"))
        .unwrap();
    let tx = db.transaction().unwrap();
    let mut turn = json!({"id":"t","text":"hidden-final","messages":[{"text":"progress"},{"text":"hidden-private","private":true},{"text":"hidden-final"}],
        "jobs":[{"id":"j","activity":[{"title":"hidden-command","kind":"execute","status":"pending","rawInput":"hidden-input"}]}],
        "exchanges":[{"id":"h","job":"j","kind":"help","question":"Which file?","status":"pending"},
        {"id":"f","job":"j","kind":"finding","question":"source","answer":"finding"}]});
    sync(&tx, &turn, 1).unwrap();
    turn["jobs"][0]["activity"][0]["status"] = json!("completed");
    turn["exchanges"][0]["status"] = json!("resolved");
    turn["exchanges"][0]["answer"] = json!("hidden-answer");
    sync(&tx, &turn, 2).unwrap();
    sync(&tx, &turn, 3).unwrap();
    let (n,leaks,linked,done):(i64,i64,i64,i64)=tx.query_row("SELECT count(*),sum(payload LIKE '%hidden%'),
        sum(kind='resolution' AND relates_to_id=(SELECT event_id FROM turn_events WHERE kind='help')),
        sum(kind='activity' AND json_extract(payload,'$.status')='completed') FROM turn_events",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
    assert_eq!((n, leaks, linked, done), (5, 0, 1, 1));
}
