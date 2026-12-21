//! Debug desktop writer. One Profile is owned by the desktop mutex.
//! Only durable boundaries get a transaction. Stream deltas stay in memory.
use super::{admission, desktop_events, desktop_profile::Profile, desktop_roster, dispatch, turns};
use crate::{Result, err};
use rusqlite::{Transaction, TransactionBehavior, params};
use serde_json::{Value, json};

fn string(v: &Value) -> Result<&str> {
    v.as_str().ok_or_else(|| "Missing desktop field".into())
}
fn items(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn routing(t: &Value) -> Value {
    json!({"version":1,"model":t["model"],"effort":t["effort"],"modelPinned":t["modelPinned"],
       "effortPinned":t["effortPinned"],"modelReason":t["modelReason"],"effortReason":t["effortReason"]})
}

fn submission_pins(request: &Value) -> Result<Value> {
    // Preserve the original digest when no extra selections were made.
    let mut pins = json!({"model":request["model"],"effort":request["effort"]});
    if request["skipMemory"] == true {
        pins["skipMemory"] = json!(true);
    }
    if let Some(value) = request.get("personalization") {
        pins["personalization"] = value.clone();
    }
    for pick in items(&request["mentions"]) {
        if let Some(ids) = pick.get("memberIds") {
            let mut selection = ids
                .as_array()
                .ok_or("Invalid department members")?
                .iter()
                .map(string)
                .collect::<Result<Vec<_>>>()?;
            selection.sort_unstable();
            let key = string(&pick["id"])?;
            if !pins["includeEveryone"][key].is_null() {
                return Err("Duplicate department selection".into());
            }
            pins["includeEveryone"][key] = json!(selection);
        }
    }
    Ok(pins)
}

pub(super) fn with_submission(
    request: &Value,
    task: Option<&Value>,
    handle: impl FnOnce(
        &admission::Intent<'_>,
        Option<&admission::Assignment<'_>>,
    ) -> Result<Option<String>>,
) -> Result<Option<String>> {
    let key = string(&request["clientOperationId"])?;
    if key.len() > 160 {
        return Err("Invalid send identifier".into());
    }
    let picks = items(&request["mentions"])
        .iter()
        .map(|m| Ok((string(&m["name"])?, string(&m["id"])?)))
        .collect::<Result<Vec<_>>>()?;
    let pins = submission_pins(request)?;
    let i = admission::Intent {
        project: string(&request["project"])?,
        task: request["task"].as_str().filter(|s| !s.is_empty()),
        client_operation_id: key,
        prompt: string(&request["prompt"])?.trim(),
        recipients: &picks,
        pins: &pins,
        access: request["access"].as_str().unwrap_or("approval"),
    };
    let Some(task) = task else {
        return handle(&i, None);
    };
    let t = items(&task["turns"]).last().ok_or("Missing turn")?;
    let mut recipients = vec![];
    for (field, kind) in [("mentions", "member"), ("departmentMentions", "department")] {
        for m in items(&t[field]) {
            recipients.push(json!({"kind":kind,"id":m["id"],"name":m["name"]}));
        }
    }
    let mut limits = t["resources"].clone();
    limits["version"] = json!(1);
    let a = admission::Assignment {
        new_task_id: string(&task["id"])?,
        title: string(&task["title"])?,
        defaults: &json!({"version":1}),
        turn_id: string(&t["id"])?,
        now: t["at"].as_i64().ok_or("Missing send time")?,
        recipients: &json!({"version":1,"items":recipients}),
        limits: &limits,
        routing: &routing(t),
        verification_policy: &json!({"version":1}),
    };
    handle(&i, Some(&a))
}

impl Profile {
    pub fn edit_memory(
        &mut self,
        project: &str,
        body: &Value,
        now: i64,
        scope: &str,
    ) -> Result<()> {
        #[cfg(unix)]
        if self.review.is_some() {
            return Err("Memory is unavailable in recovery".into());
        }
        self.write(|tx| super::memory::edit(tx, project, body, now, scope))
    }

    fn transaction<T>(&mut self, change: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        #[cfg(unix)]
        let result = match &self.review {
            Some(review) => review.write(&tx, change)?,
            None => change(&tx)?,
        };
        #[cfg(not(unix))]
        let result = change(&tx)?;
        tx.commit().map_err(err)?;
        Ok(result)
    }
    fn write(&mut self, change: impl FnOnce(&Transaction<'_>) -> Result<()>) -> Result<()> {
        self.transaction(|tx| {
            if tx.execute("UPDATE profile SET revision=revision+1,first_write_revision=coalesce(first_write_revision,revision+1)
                WHERE singleton=1 AND activated_at IS NOT NULL AND (SELECT foreign_keys FROM pragma_foreign_keys)=1",[]).map_err(err)?!=1{
                return Err("Inactive desktop profile".into())
            }
            change(tx)
        })
    }

    pub fn recover(&mut self, now: i64) -> Result<()> {
        // A terminal turn can outlive an incomplete operation checkpoint. Only
        // advance the profile revision when at least one transition remains.
        if !self
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM turns WHERE phase!='terminal')
                    OR EXISTS(SELECT 1 FROM operations WHERE state IN ('admitted','running'))
                    OR EXISTS(SELECT 1 FROM jobs WHERE status IN ('queued','running','waiting')
                        OR (integration IN ('staged','checking') AND work_ref IS NOT NULL))",
                [],
                |r| r.get::<_, bool>(0),
            )
            .map_err(err)?
        {
            return Ok(());
        }
        self.write(|tx| {
            dispatch::cancel_unstarted(tx,now)?;
            tx.execute("UPDATE operations SET state='unknown',ended_at=? WHERE state IN ('running','admitted')",[now]).map_err(err)?;
            tx.execute(
                "UPDATE jobs SET status='stopped',ended_at=?,
                review_state=CASE WHEN kind='reviewer' THEN 'incomplete' ELSE review_state END
                WHERE status IN ('queued','running','waiting')",
                [now],
            )
            .map_err(err)?;
            tx.execute(
                "UPDATE jobs SET integration='recovery'
                WHERE integration IN ('staged','checking') AND work_ref IS NOT NULL",
                [],
            )
            .map_err(err)?;
            tx.execute("UPDATE turns SET phase='terminal',outcome='stopped',reason_code='interrupted',ended_at=?,
                review_state=CASE WHEN review_state='pending' THEN 'incomplete' ELSE review_state END WHERE phase!='terminal'",[now]).map_err(err)?;
            Ok(())
        })
    }
    pub fn epoch(&self) -> Result<String> {
        self.db
            .query_row("SELECT admission_epoch FROM profile", [], |r| r.get(0))
            .map_err(err)
    }
    pub fn roster(&mut self, projects: &Value) -> Result<()> {
        self.write(|tx| desktop_roster::sync(tx, projects))
    }
    pub fn edit_projects(&mut self, projects: &Value) -> Result<()> {
        self.write(|tx| desktop_roster::sync_projects(tx, projects))
    }
    pub fn edit_chat(&mut self, project: &str, task: &Value) -> Result<()> {
        self.write(|tx| {
            if tx
                .execute(
                    "UPDATE tasks SET title=?,pinned=?,archived=? WHERE project_id=? AND task_id=?",
                    params![
                        string(&task["title"])?,
                        task["pinned"] == true,
                        task["archived"] == true,
                        project,
                        string(&task["id"])?
                    ],
                )
                .map_err(err)?
                != 1
            {
                return Err("Chat unavailable".into());
            }
            Ok(())
        })
    }
    /// The retry digest uses original selections, never the current roster or resolved model.
    pub fn submit(&mut self, request: &Value, task: Option<&Value>) -> Result<Option<String>> {
        with_submission(request, task, |i, a| {
            if let Some(a) = a {
                return match self.transaction(|tx| admission::admit_in(tx, i, a))? {
                    admission::Admission::Created(_) => Ok(None),
                    admission::Admission::Replay(r) => Ok(Some(r.task_id)),
                };
            }
            #[cfg(unix)]
            if let Some(review) = &self.review {
                let _snapshot = super::desktop_read::snapshot(&self.db)?;
                review.verify(&self.db)?;
                return Ok(admission::lookup(&self.db, i)?.map(|r| r.task_id));
            }
            Ok(admission::lookup(&self.db, i)?.map(|r| r.task_id))
        })
    }

    fn context<'t>(&self, turn: &'t str, now: i64) -> Result<dispatch::Write<'t>> {
        let revision = self
            .db
            .query_row("SELECT revision FROM profile", [], |r| r.get(0))
            .map_err(err)?;
        Ok(dispatch::Write {
            turn,
            revision,
            now,
        })
    }
    pub fn update(&mut self, old: &Value, t: &Value, args: Option<&Value>, now: i64) -> Result<()> {
        let turn = string(&t["id"])?;
        let w = self.context(turn, now)?;
        let jobs = items(&t["jobs"]);
        let previous = items(&old["jobs"]);
        #[cfg(unix)]
        if self.review.is_some() && (args.is_some() || !jobs.is_empty()) {
            return Err("Dispatch is unavailable during reviewed recovery".into());
        }
        if let Some(args) = args {
            let batch = jobs.get(previous.len()..).ok_or("Missing batch")?;
            return match dispatch::admit(&mut self.db, w, args, batch)? {
                dispatch::Admission::Created(_) => Ok(()),
                #[cfg(unix)]
                dispatch::Admission::Inspected(_) => Err(
                    "History retained after inspection. The outcome is unknown. No retry was launched.".into(),
                ),
                _ => Err("Dispatch already recorded. Inspect before retrying.".into()),
            };
        }
        if jobs.len() != previous.len() {
            return Err("Dispatch required".into());
        }
        if jobs
            .iter()
            .zip(previous)
            .any(|(job, prior)| job["id"] != prior["id"])
        {
            return Err("Job identity changed".into());
        }
        let mut changed = jobs
            .iter()
            .zip(previous)
            .filter(|(job, prior)| job["status"] != prior["status"]);
        if let Some((job, _)) = changed.next() {
            if changed.next().is_some() {
                return Err("Expected one worker transition".into());
            }
            let id = string(&job["id"])?;
            let op: String = self
                .db
                .query_row(
                    "SELECT dispatch_id FROM jobs WHERE turn_id=? AND job_id=?",
                    params![turn, id],
                    |r| r.get(0),
                )
                .map_err(err)?;
            match string(&job["status"])? {
                "working" => dispatch::checkpoint(&mut self.db, w, &op, id)?,
                "done" | "failed" => {
                    let result = if job["status"] == "failed" {
                        dispatch::Outcome::Failed
                    } else if job["review"] == true {
                        dispatch::Outcome::Review {
                            pass: job["reviewState"] == "pass",
                            summary: string(&job["reviewSummary"])?,
                        }
                    } else {
                        dispatch::Outcome::Report(string(&job["text"])?)
                    };
                    dispatch::complete(&mut self.db, w, &op, id, result)?;
                }
                "skipped" => {
                    self.db
                        .query_row(
                            "SELECT 1 FROM jobs WHERE job_id=? AND status='skipped'",
                            [id],
                            |_| Ok(()),
                        )
                        .map_err(err)?;
                }
                _ => return Err("Unsupported worker transition".into()),
            }
            return Ok(());
        }
        self.write(|tx| {
            if old["startedAt"].is_null() && !t["startedAt"].is_null() {
                let route = if t["direct"] == true {
                    "solo"
                } else {
                    "coordinator"
                };
                let review = t["reviewRequired"] == true;
                if tx.execute("UPDATE turns SET phase='running',route=?,started_at=?,routing=?,
                    review_requirement=CASE WHEN ? THEN 'required' ELSE 'none' END,
                    review_state=CASE WHEN ? THEN 'pending' ELSE 'none' END
                    WHERE turn_id=? AND phase='admitted' AND EXISTS(SELECT 1 FROM submissions WHERE turn_id=?)",
                    params![route,now,routing(t),review,review,turn,turn]).map_err(err)?!=1{return Err("Invalid turn start".into())}
            }
            desktop_events::sync(tx, t, now)
        })
    }
    pub(super) fn interrupt_open(&mut self, id: &str, now: i64) -> Result<()> {
        let open:Option<String>=self.db.query_row("SELECT max(operation_id) FROM operations WHERE turn_id=? AND state IN ('admitted','running')",[id],|r|r.get(0)).map_err(err)?;
        if let Some(op) = open {
            let w = self.context(id, now)?;
            dispatch::interrupt(&mut self.db, w, &op)?;
        }
        Ok(())
    }

    /// Return whether the newly stopped turn needs inspection before another attempt.
    pub fn terminal(&mut self, t: &Value, now: i64) -> Result<bool> {
        let id = string(&t["id"])?;
        let outcome = terminal_outcome(t)?;
        self.interrupt_open(id, now)?;
        let w = self.context(id, now)?;
        self.transaction(|tx| {
            turns::finish_in(tx, w, outcome, final_text(t))?;
            if outcome == turns::Outcome::Done {
                super::memory::learn(tx, t, now)?;
                return Ok(false);
            }
            pending_effects(tx, id)
        })
    }

    /// The caller retains the original terminal turn. A lost commit acknowledgement
    /// must never append a second answer or finish a different admission.
    pub fn retry_terminal(&mut self, project: &str, task: &str, turn: &Value) -> Result<bool> {
        if let Some(pending) = self.retry_check(project, task, turn)? {
            return Ok(pending);
        }
        self.terminal(
            turn,
            turn["endedAt"].as_i64().ok_or("Missing terminal time")?,
        )
    }
    pub(super) fn retry_check(
        &self,
        project: &str,
        task: &str,
        turn: &Value,
    ) -> Result<Option<bool>> {
        #[cfg(unix)]
        if self.review.is_some() {
            return Err("Reviewed recovery requires verification".into());
        }
        let id = string(&turn["id"])?;
        let ended = turn["endedAt"].as_i64().ok_or("Missing terminal time")?;
        let status = string(&turn["status"])?;
        let reason = (terminal_outcome(turn)? == turns::Outcome::AccountUnverified)
            .then_some("account_unverified");
        let committed: bool = self
            .db
            .query_row(
                "SELECT phase='terminal' FROM turns JOIN submissions USING(task_id,turn_id)
             JOIN tasks USING(project_id,task_id)
             WHERE project_id=? AND task_id=? AND turn_id=? AND origin='native'
             AND (phase!='terminal' OR (outcome=? AND ended_at=? AND reason_code IS ?))",
                params![project, task, id, status, ended, reason],
                |row| row.get(0),
            )
            .map_err(err)?;
        if !committed {
            return Ok(None);
        }
        let expected = final_text(turn).map(|text| {
            json!({"version":1,"messageId":format!("final/{id}"),
            "channel":"final","part":1,"finalPart":true,"text":text})
        });
        self.db
            .query_row(
                "SELECT 1 FROM (SELECT count(*) AS n, payload, kind, actor_key, recorded_at
             FROM turn_events WHERE turn_id=?1 AND job_id IS NULL AND payload->>'$.channel'='final')
             WHERE (n=0 AND ?2 IS NULL) OR (n=1 AND kind='message' AND actor_key='chief'
             AND recorded_at=?3 AND payload=?2)",
                params![id, expected, ended],
                |_| Ok(()),
            )
            .map_err(err)?;
        pending_effects(&self.db, id).map(Some)
    }
}

pub(super) fn terminal_outcome(t: &Value) -> Result<turns::Outcome> {
    Ok(match string(&t["status"])? {
        "done" => turns::Outcome::Done,
        "partial" => turns::Outcome::Partial,
        "stopped" => turns::Outcome::Stopped,
        "failed" if t["error"] == "account_unverified" => turns::Outcome::AccountUnverified,
        "failed" => turns::Outcome::Failed,
        _ => return Err("Invalid outcome".into()),
    })
}

pub(super) fn final_text(t: &Value) -> Option<&str> {
    t["text"].as_str().filter(|s| !s.trim().is_empty())
}

pub(super) fn pending_effects(db: &rusqlite::Connection, id: &str) -> Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM operations WHERE turn_id=? AND state='unknown'
         AND tool_name='ion_dispatch' AND principal_key='chief')",
        [id],
        |r| r.get(0),
    )
    .map_err(err)
}

#[test]
fn retry_terminal_matches_the_committed_reply_without_another_write() -> Result<()> {
    let home = std::env::temp_dir().join(format!(
        "ion-retry-terminal-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut profile = Profile::open(&home)?;
    profile
        .db
        .execute_batch(include_str!("../../tests/fixtures/v3/graph.sql"))
        .map_err(err)?;
    profile
        .db
        .execute_batch("UPDATE operations SET state='running',started_at=2")
        .map_err(err)?;
    let turn = json!({"id":"u","endedAt":3,"status":"failed","error":"account_unverified","text":"Partial reply"});
    assert!(profile.retry_terminal("q", "t", &turn).is_err());
    assert!(profile.retry_terminal("p", "other", &turn).is_err());
    assert!(profile.retry_terminal("p", "t", &turn)?);
    let writes = profile.db.total_changes();
    assert!(profile.retry_terminal("p", "t", &turn)?);
    for (field, value) in [
        ("id", json!("v")),
        ("endedAt", json!(4)),
        ("status", json!("stopped")),
        ("error", Value::Null),
        ("text", json!("Different")),
        ("text", Value::Null),
    ] {
        let mut changed = turn.clone();
        changed[field] = value;
        assert!(
            profile.retry_terminal("p", "t", &changed).is_err(),
            "{field}"
        );
    }
    assert_eq!(profile.db.total_changes(), writes);
    drop(profile);
    std::fs::remove_dir_all(home).map_err(err)
}

#[test]
fn recover_stranded_work_once_after_turn_termination() -> Result<()> {
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };
    let home = std::env::temp_dir().join(format!(
        "ion-recovery-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(err)?
            .as_nanos()
    ));
    let mut profile = Profile::open(&home)?;
    profile
        .db
        .execute_batch(include_str!("../../tests/fixtures/v3/graph.sql"))
        .map_err(err)?;
    profile.db.execute_batch("UPDATE turns SET phase='terminal',outcome='failed',ended_at=3;
        UPDATE operations SET state='running',started_at=2;
        INSERT INTO operations(operation_id,task_id,turn_id,principal_key,logical_id,tool_name,args_digest,state,created_at,ended_at,result)
        SELECT 'prior',task_id,turn_id,principal_key,'prior',tool_name,args_digest,'unknown',1,2,NULL FROM operations WHERE operation_id='op'
        UNION ALL SELECT 'failure',task_id,turn_id,principal_key,'failure',tool_name,args_digest,'failed',1,2,'{}' FROM operations WHERE operation_id='op';
        UPDATE jobs SET status='failed',ended_at=3,work_ref='retained',integration='checking' WHERE job_id='one';
        UPDATE jobs SET kind='reviewer',review_state='pending' WHERE job_id='two';").map_err(err)?;
    profile.recover(4)?;
    drop(profile);
    let mut reopened = Profile::open(&home)?;
    reopened.recover(5)?;
    let recovered=reopened.db.query_row("SELECT revision=1 AND first_write_revision=1
        AND (SELECT count(*) FROM turns WHERE outcome='failed' AND ended_at=3)=2
        AND (SELECT state='unknown' AND ended_at=4 AND result IS NULL FROM operations WHERE operation_id='op')
        AND (SELECT state='unknown' AND ended_at=2 FROM operations WHERE operation_id='prior')
        AND (SELECT state='failed' AND ended_at=2 AND result='{}' FROM operations WHERE operation_id='failure')
        AND (SELECT status='failed' AND ended_at=3 AND work_ref='retained' AND integration='recovery' FROM jobs WHERE job_id='one')
        AND (SELECT status='stopped' AND ended_at=4 AND review_state='incomplete' FROM jobs WHERE job_id='two')
        FROM profile",[],|r|r.get::<_,bool>(0)).map_err(err)?;
    drop(reopened);
    fs::remove_dir_all(home).map_err(err)?;
    assert!(recovered);
    Ok(())
}

#[test]
fn include_everyone_receipt_and_recipients_survive_restart() -> Result<()> {
    let home = std::env::temp_dir().join(format!(
        "ion-all-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(err)?
            .as_nanos()
    ));
    let mut profile = Profile::open(&home)?;
    let mut projects = json!([]);
    let models = json!([]);
    let project = ion_core::update(
        &mut projects,
        "/api/project",
        &json!({"cwd":env!("CARGO_MANIFEST_DIR")}),
        &models,
    )?;
    let dept = ion_core::update(
        &mut projects,
        "/api/department",
        &json!({"project":project,"name":"Delivery","memberIds":["engineering","qa"]}),
        &models,
    )?;
    profile.roster(&projects)?;
    let mut request = json!({"project":project,"clientOperationId":format!("{}:test",profile.epoch()?),
        "prompt":"@Delivery investigate","mentions":[{"id":dept,"name":"Delivery","memberIds":["qa","engineering"]}]});
    ion_core::update(&mut projects, "/api/turn", &request, &models)?;
    let task = &projects[0]["tasks"][0];
    let id = string(&task["id"])?;
    assert_eq!(profile.submit(&request, Some(task))?, None);
    drop(profile);
    let mut profile = Profile::open(&home)?;
    request["mentions"][0]["memberIds"] = json!(["engineering", "qa"]);
    assert_eq!(profile.submit(&request, None)?.as_deref(), Some(id));
    request["mentions"][0]["memberIds"] = json!(["design", "qa"]);
    assert!(profile.submit(&request, None).is_err());
    request["mentions"][0]
        .as_object_mut()
        .unwrap()
        .remove("memberIds");
    assert!(profile.submit(&request, None).is_err());
    let history = super::desktop_read::chat(&profile.db, string(&project)?, id, None)?;
    assert_eq!(items(&history["turns"]).len(), 1);
    for key in ["mentions", "departmentMentions"] {
        assert_eq!(history["turns"][0][key], task["turns"][0][key]);
    }
    drop(profile);
    std::fs::remove_dir_all(home).map_err(err)
}
