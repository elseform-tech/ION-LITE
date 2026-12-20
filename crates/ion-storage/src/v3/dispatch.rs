//! Native Chief dispatch only. The caller authenticates the live principal on every
//! call and validates the tool arguments and scheduler plan against the same revision.
use crate::{Result, err};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub struct Write<'a> {
    pub turn: &'a str,
    pub revision: i64,
    pub now: i64,
}

#[derive(Debug, PartialEq)]
pub struct Receipt {
    pub operation_id: String,
    pub job_ids: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub enum Admission {
    Created(Receipt),
    Pending(Receipt),
    Replay(Receipt),
    Unknown(Receipt),
    /// The destination was inspected for history retention. No reply or retry.
    #[cfg(all(unix, any(debug_assertions, feature = "recovery-package")))]
    Inspected(Receipt),
}

/// Already validated, user-visible report or review summary. No protocol frames.
pub enum Outcome<'a> {
    Report(&'a str),
    Review { pass: bool, summary: &'a str },
    Failed,
}

fn begin<'a>(db: &'a mut Connection, w: Write<'_>) -> Result<Transaction<'a>> {
    if w.turn.trim().is_empty() || w.now < 0 || w.revision < 0 {
        return Err("Invalid dispatch context".into());
    }
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let active: bool = tx
        .query_row(
            "SELECT activated_at IS NOT NULL AND (SELECT foreign_keys FROM pragma_foreign_keys)=1
         FROM profile WHERE singleton=1",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !active {
        return Err("Inactive profile or disabled foreign keys".into());
    }
    Ok(tx)
}

fn advance(tx: &Transaction<'_>, w: Write<'_>) -> Result<()> {
    let count = tx
        .execute(
            "UPDATE profile SET revision=revision+1,
        first_write_revision=coalesce(first_write_revision,revision+1)
        WHERE singleton=1 AND revision=?1 AND activated_at IS NOT NULL AND EXISTS (
            SELECT 1 FROM turns JOIN tasks USING(task_id)
            WHERE turn_id=?2 AND origin='native' AND archived=0 AND route='coordinator'
            AND phase IN ('running','waiting','reviewing'))",
            params![w.revision, w.turn],
        )
        .map_err(err)?;
    if count != 1 {
        return Err("Stale revision or inactive coordinator turn".into());
    }
    Ok(())
}

fn required<'a>(v: &'a Value, key: &str, max: usize) -> Result<&'a str> {
    v[key]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.encode_utf16().count() <= max)
        .ok_or_else(|| format!("Invalid dispatch field {key}"))
}

fn job_ids(db: &Connection, op: &str) -> Result<Vec<String>> {
    db.prepare("SELECT job_id FROM jobs WHERE dispatch_id=?1 ORDER BY seq")
        .map_err(err)?
        .query_map([op], |r| r.get(0))
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)
}

fn identity(args: &Value) -> Result<(&str, String)> {
    let logical = required(args, "operationId", 128)?;
    if logical.trim() != logical || logical.chars().any(char::is_control) {
        return Err("Invalid logical ID".into());
    }
    let mut intent = json!(["ion_dispatch", 1, args]);
    intent.sort_all_objects();
    let digest = format!("sha256:v1:{:x}", Sha256::digest(intent.to_string()));
    Ok((logical, digest))
}

fn previous(
    db: &Connection,
    turn: &str,
    logical: &str,
    digest: &str,
) -> Result<Option<(Receipt, String)>> {
    let old = db
        .query_row(
            "SELECT operation_id,tool_name,args_digest,state,result,reconciliation IS NOT NULL
         FROM operations WHERE turn_id=?1 AND principal_key='chief' AND logical_id=?2",
            params![turn, logical],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<Value>>(4)?,
                    r.get::<_, bool>(5)?,
                ))
            },
        )
        .optional()
        .map_err(err)?;
    let Some((op, tool, prior, state, result, reconciled)) = old else {
        return Ok(None);
    };
    if tool != "ion_dispatch" || prior != digest {
        return Err("Conflicting Chief operation".into());
    }
    let ids = job_ids(db, &op)?;
    if terminal(&state)
        && (reconciled || ids.is_empty() || result != Some(result_refs(&ids, &state)))
    {
        return Err("Committed dispatch references do not match".into());
    }
    Ok(Some((
        Receipt {
            job_ids: ids,
            operation_id: op,
        },
        state,
    )))
}

fn terminal(state: &str) -> bool {
    matches!(state, "succeeded" | "failed" | "cancelled")
}

/// The caller must authenticate the current Chief assignment before lookup.
pub fn committed_reply(db: &Connection, turn: &str, args: &Value) -> Result<Option<Value>> {
    let (logical, digest) = identity(args)?;
    let tx = db.unchecked_transaction().map_err(err)?;
    let active: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM turns JOIN tasks USING(task_id)
         WHERE turn_id=?1 AND origin='native' AND archived=0 AND route='coordinator'
         AND phase IN ('running','waiting','reviewing')
         AND EXISTS(SELECT 1 FROM profile WHERE singleton=1 AND activated_at IS NOT NULL)
         AND (SELECT foreign_keys FROM pragma_foreign_keys)=1)",
            [turn],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !active {
        return Err("Inactive coordinator turn".into());
    }
    match previous(&tx, turn, logical, &digest)? {
        None => Ok(None),
        Some((receipt, state)) if terminal(&state) => {
            Ok(Some(result_refs(&receipt.job_ids, &state)))
        }
        Some(_) => Err("Dispatch already recorded. Inspect before retrying.".into()),
    }
}

/// Pass the original validated ion_dispatch arguments and scheduler::plan output.
/// A duplicate resolves before checking the planning revision or generated IDs.
pub fn admit(db: &mut Connection, w: Write<'_>, args: &Value, jobs: &[Value]) -> Result<Admission> {
    let (logical, digest) = identity(args)?;
    let tx = begin(db, w)?;
    if let Some((receipt, state)) = previous(&tx, w.turn, logical, &digest)? {
        return Ok(match state.as_str() {
            "admitted" | "running" => Admission::Pending(receipt),
            s if terminal(s) => Admission::Replay(receipt),
            #[cfg(all(unix, any(debug_assertions, feature = "recovery-package")))]
            "unknown" if super::recovery::inspection::retained(&tx, &receipt.operation_id)? => {
                Admission::Inspected(receipt)
            }
            _ => Admission::Unknown(receipt),
        });
    }
    advance(&tx, w)?;
    let assignments = args["assignments"]
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or("Missing assignments")?;
    let review = args.get("review");
    if jobs.len() != assignments.len() + usize::from(review.is_some()) || jobs.len() > 12 {
        return Err("Invalid dispatch size".into());
    }
    let (access, seq): (String, i64) = tx
        .query_row(
        "SELECT access,coalesce((SELECT max(seq) FROM jobs WHERE turn_id=?1),0)
         FROM turns WHERE turn_id=?1 AND
         (SELECT count(*) FROM jobs WHERE turn_id=?1)+?2<=12 AND
         (SELECT count(*) FROM operations WHERE turn_id=?1 AND tool_name='ion_dispatch')<6
         AND NOT EXISTS (SELECT 1 FROM operations WHERE turn_id=?1 AND state IN ('admitted','running','unknown'))",
        params![w.turn, jobs.len()], |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(err)?
        .ok_or("Dispatch capacity exhausted or previous work unresolved")?;
    let op: String = tx.query_row(
        "INSERT INTO operations(operation_id,task_id,turn_id,principal_key,logical_id,tool_name,args_digest,state,created_at)
        SELECT lower(hex(randomblob(16))),task_id,turn_id,'chief',?2,'ion_dispatch',?3,'admitted',?4 FROM turns WHERE turn_id=?1 RETURNING operation_id",
        params![w.turn, logical, digest, w.now], |r| r.get(0),
    ).map_err(err)?;
    let mut actors = HashMap::new();
    for (index, (job, request)) in jobs
        .iter()
        .zip(assignments.iter().chain(review))
        .enumerate()
    {
        let id = required(job, "id", 128)?;
        let actor = required(job, "botId", 128)?;
        let prompt = required(job, "prompt", 32000)?;
        let reviewer = index == assignments.len();
        let read_only = job["readOnly"].as_bool().ok_or("Missing access")?;
        let temp = job["temporary"].as_bool().ok_or("Missing actor type")?;
        if id.trim() != id
            || id.chars().any(char::is_control)
            || actor.trim() != actor
            || actor.chars().any(char::is_control)
            || job["operationId"] != logical
            || job["status"] != "queued"
            || request["botId"] != actor
            || required(request, "prompt", 32000)?.trim() != prompt
            || job["review"] != reviewer
            || ["readOnly", "reviewOnly"].iter().any(|k| {
                request
                    .get(*k)
                    .is_some_and(|v| v.as_bool() != Some(read_only))
            })
            || actors.contains_key(actor)
            || read_only
                != (reviewer || request["readOnly"] == true || request["reviewOnly"] == true)
        {
            return Err("Plan does not match approved dispatch".into());
        }
        let deps = job["dependsOn"].as_array().ok_or("Missing dependencies")?;
        if (reviewer && deps.len() != index)
            || (!reviewer && request.get("dependsOn").unwrap_or(&json!([])) != &job["dependsOn"])
        {
            return Err("Invalid dispatch dependencies".into());
        }
        let mut snapshot = json!({"version":1,"name":required(job,"name",32)?,"role":required(job,"role",2000)?,
            "kind":required(job,"kind",64)?,"roleReason":required(job,"roleReason",320)?});
        if let Some(group) = job.get("department") {
            snapshot["department"] = json!({"version":1,"id":required(group,"id",128)?,"name":required(group,"name",32)?,
                "temporary":group["temporary"]==true,"description":group["description"].as_str().unwrap_or_default()});
        }
        let routing = json!({"version":1,"model":required(job,"model",256)?,
            "effort":job["effort"].as_str().filter(|s|s.len()<=256).ok_or("Invalid effort")?,
            "modelPinned":job["modelPinned"].as_bool().ok_or("Invalid model pin")?,
            "effortPinned":job["effortPinned"].as_bool().ok_or("Invalid effort pin")?,
            "modelReason":required(job,"modelReason",320)?,"effortReason":required(job,"effortReason",320)?});
        let kind = if reviewer { "reviewer" } else { "worker" };
        let job_access = if read_only { "read_only" } else { &access };
        tx.execute(
            "INSERT INTO jobs(job_id,turn_id,seq,dispatch_id,actor_key,temporary,kind,actor_snapshot,
                routing,assignment,access,execution_scope,status,review_state,integration,origin,queued_at)
            VALUES(?,?,?,?,?,?,?,?,?,?,?,'{\"version\":1}','queued','none','none','native',?)",
            params![id, w.turn, seq+index as i64+1, op, actor, temp, kind, snapshot,
                routing, prompt, job_access, w.now],
        ).map_err(err)?;
        for dep in deps {
            let prior = actors
                .get(dep.as_str().ok_or("Invalid dependency")?)
                .ok_or("Missing or forward dependency")?;
            tx.execute(
                "INSERT INTO job_dependencies(turn_id,job_id,prerequisite_id) VALUES(?,?,?)",
                params![w.turn, id, prior],
            )
            .map_err(err)?;
        }
        actors.insert(actor, id);
    }
    let receipt = Receipt {
        job_ids: job_ids(&tx, &op)?,
        operation_id: op,
    };
    tx.commit().map_err(err)?;
    Ok(Admission::Created(receipt))
}

/// Only a successful checkpoint permits the caller to start this specific job.
pub fn checkpoint(db: &mut Connection, w: Write<'_>, op: &str, job: &str) -> Result<()> {
    let tx = begin(db, w)?;
    advance(&tx, w)?;
    if tx
        .execute(
            "UPDATE operations SET state='running',started_at=coalesce(started_at,?3)
        WHERE turn_id=?1 AND operation_id=?2 AND principal_key='chief' AND tool_name='ion_dispatch'
        AND state IN ('admitted','running')",
            params![w.turn, op, w.now],
        )
        .map_err(err)?
        != 1
        || tx
            .execute(
                "UPDATE jobs SET status='running',started_at=?4 WHERE turn_id=?1 AND dispatch_id=?2
        AND job_id=?3 AND status='queued' AND NOT EXISTS (
            SELECT 1 FROM job_dependencies d JOIN jobs p ON d.prerequisite_id=p.job_id
            WHERE d.turn_id=?1 AND d.job_id=?3 AND p.status<>'done')",
                params![w.turn, op, job, w.now],
            )
            .map_err(err)?
            != 1
    {
        return Err("Job is not ready".into());
    }
    tx.commit().map_err(err)
}

fn result_refs(ids: &[String], state: &str) -> Value {
    json!({"version":1,"kind":"dispatch","jobIds":ids,"status":state})
}

fn seal(tx: &Transaction<'_>, turn: &str, op: &str, now: i64, state: &str) -> Result<()> {
    let result = if state == "unknown" {
        None
    } else {
        Some(result_refs(&job_ids(tx, op)?, state))
    };
    if tx
        .execute(
            "UPDATE operations SET state=?3,result=?4,ended_at=?5
        WHERE turn_id=?1 AND operation_id=?2 AND principal_key='chief' AND tool_name='ion_dispatch'
        AND state IN ('admitted','running')",
            params![turn, op, state, result, now],
        )
        .map_err(err)?
        != 1
    {
        return Err("Dispatch is no longer active".into());
    }
    Ok(())
}

/// A claim and its queued jobs commit together. Only the next transaction
/// permits a launch. Leave incomplete or contradictory records for inspection.
#[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
pub(super) fn cancel_unstarted(tx: &Transaction<'_>, now: i64) -> Result<()> {
    let claims = tx.prepare(
        "SELECT o.turn_id,o.operation_id FROM operations o JOIN turns t USING(turn_id,task_id)
        WHERE o.state='admitted' AND o.started_at IS NULL AND o.result IS NULL AND o.ended_at IS NULL
          AND o.principal_key='chief' AND o.tool_name='ion_dispatch' AND t.origin='native'
          AND EXISTS(SELECT 1 FROM jobs WHERE turn_id=o.turn_id AND dispatch_id=o.operation_id)
          AND NOT EXISTS(SELECT 1 FROM jobs WHERE turn_id=o.turn_id AND dispatch_id=o.operation_id
            AND (status!='queued' OR started_at IS NOT NULL OR ended_at IS NOT NULL
              OR report IS NOT NULL OR work_ref IS NOT NULL OR integration!='none'))")
        .map_err(err)?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;
    for (turn, op) in claims {
        seal(tx, &turn, &op, now, "cancelled")?;
    }
    Ok(())
}

/// Commit a known report and, with the last job, its immutable result references.
pub fn complete(
    db: &mut Connection,
    w: Write<'_>,
    op: &str,
    job: &str,
    outcome: Outcome<'_>,
) -> Result<()> {
    let (report, review, failed) = match outcome {
        Outcome::Report(s) => (Some(s), "none", false),
        Outcome::Review { pass, summary } => {
            (Some(summary), if pass { "pass" } else { "changes" }, false)
        }
        Outcome::Failed => (None, "none", true),
    };
    if report.is_some_and(|s| s.trim().is_empty()) {
        return Err("Empty dispatch report".into());
    }
    let tx = begin(db, w)?;
    advance(&tx, w)?;
    let status = if failed { "failed" } else { "done" };
    let changed=tx.execute(
        "UPDATE jobs SET status=?4,report=?5,review_state=?6,
        review_summary=CASE WHEN kind='reviewer' THEN ?5 END,ended_at=?7
        WHERE turn_id=?1 AND dispatch_id=?2 AND job_id=?3 AND status='running'
        AND (?4='failed' OR (kind='reviewer')=(?6<>'none'))
        AND EXISTS(SELECT 1 FROM operations WHERE operation_id=?2 AND state='running' AND tool_name='ion_dispatch' AND principal_key='chief')",
        params![w.turn, op, job, status, report, review, w.now],
    ).map_err(err)?;
    if changed != 1 {
        return Err("Unexpected job state or report type".into());
    }
    if failed {
        tx.execute("UPDATE jobs SET status='skipped',ended_at=?3 WHERE turn_id=?1 AND dispatch_id=?2 AND status='queued'",params![w.turn,op,w.now]).map_err(err)?;
    }
    // A worker can lose its transport after writing. Its failed job is known,
    // but no report established what happened to the writable destination.
    let (pending, failures, uncertain): (bool, bool, bool) = tx
        .query_row(
            "SELECT max(status IN ('queued','running','waiting')),max(status='failed'),
             max(status='failed' AND access!='read_only')
         FROM jobs WHERE dispatch_id=?1",
            [op],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(err)?;
    if !pending {
        let state = if uncertain {
            "unknown"
        } else if failures {
            "failed"
        } else {
            "succeeded"
        };
        seal(&tx, w.turn, op, w.now, state)?
    }
    tx.commit().map_err(err)
}

/// After draining workers, stop outstanding jobs. A running effect cannot be presumed absent.
pub fn interrupt(db: &mut Connection, w: Write<'_>, op: &str) -> Result<()> {
    let tx = begin(db, w)?;
    advance(&tx, w)?;
    let running = tx
        .execute(
            "UPDATE operations SET state='unknown',ended_at=?3 WHERE operation_id=?2
        AND turn_id=?1 AND principal_key='chief' AND tool_name='ion_dispatch' AND state='running'",
            params![w.turn, op, w.now],
        )
        .map_err(err)?;
    if running == 0 {
        seal(&tx, w.turn, op, w.now, "cancelled")?
    }
    tx.execute("UPDATE jobs SET status='stopped',ended_at=?3 WHERE turn_id=?1 AND dispatch_id=?2 AND status IN ('queued','running','waiting')",
        params![w.turn,op,w.now]).map_err(err)?;
    tx.commit().map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn db() -> Result<Connection> {
        let db = Connection::open_in_memory().map_err(err)?;
        db.execute_batch("PRAGMA foreign_keys=ON").map_err(err)?;
        db.execute_batch(include_str!("../../migrations/003.sql"))
            .map_err(err)?;
        db.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at,activated_at)
            VALUES(1,'local','g1',0,'epoch','fresh',0,1)").map_err(err)?;
        db.execute_batch(include_str!("../../tests/fixtures/v3/graph.sql"))
            .map_err(err)?;
        db.execute("INSERT INTO members(project_id,member_id,position,name,name_key,kind,role,avatar_key,is_reviewer)
            VALUES ('q','qa',1,'QA','qa','qa','Verify','qa',1)",[]).map_err(err)?;
        Ok(db)
    }
    fn w(revision: i64) -> Write<'static> {
        Write {
            turn: "v",
            revision,
            now: revision + 2,
        }
    }
    fn batch() -> (Value, Vec<Value>) {
        let args = json!({"operationId":"check","assignments":[{"botId":"research","prompt":"Read","readOnly":true}],
            "review":{"botId":"qa","prompt":"Verify"}});
        let worker = json!({"id":"read","operationId":"check","botId":"research","status":"queued",
            "temporary":false,"review":false,"readOnly":true,"dependsOn":[],"prompt":"Read",
            "name":"Research","role":"Read","kind":"research","roleReason":"Research",
            "model":"test","effort":"low","modelReason":"Automatic","effortReason":"Automatic",
            "modelPinned":false,"effortPinned":false});
        let mut reviewer = worker.clone();
        for (k, v) in [
            ("id", "verify"),
            ("botId", "qa"),
            ("name", "QA"),
            ("role", "Verify"),
            ("kind", "qa"),
            ("prompt", "Verify"),
        ] {
            reviewer[k] = json!(v)
        }
        reviewer["review"] = json!(true);
        reviewer["dependsOn"] = json!(["research"]);
        (args, vec![worker, reviewer])
    }
    fn revision(db: &Connection) -> i64 {
        db.query_row("SELECT revision FROM profile", [], |row| row.get(0))
            .unwrap()
    }
    #[test]
    fn late_errors_rollback_all_rows_and_revision() -> Result<()> {
        let mut db = db()?;
        let (args, mut jobs) = batch();
        assert!(admit(&mut db, w(1), &args, &jobs).is_err());
        db.execute("UPDATE profile SET activated_at=NULL", [])
            .map_err(err)?;
        assert!(admit(&mut db, w(0), &args, &jobs).is_err());
        db.execute("UPDATE profile SET activated_at=1", [])
            .map_err(err)?;
        jobs[1]["dependsOn"] = json!(["qa"]);
        assert!(
            admit(&mut db, w(0), &args, &jobs)
                .unwrap_err()
                .contains("forward")
        );
        jobs[1]["dependsOn"] = json!(["research"]);
        db.execute_batch("CREATE TRIGGER reject_edge BEFORE INSERT ON job_dependencies BEGIN SELECT RAISE(ABORT,'forced rollback'); END;").map_err(err)?;
        assert!(
            admit(&mut db, w(0), &args, &jobs)
                .unwrap_err()
                .contains("forced rollback")
        );
        assert_eq!(revision(&db), 0);
        for table in ["operations", "jobs", "job_dependencies"] {
            let count: i64 = db
                .query_row(
                    &format!("SELECT count(*) FROM {table} WHERE turn_id='v'"),
                    [],
                    |r| r.get(0),
                )
                .map_err(err)?;
            assert_eq!(count, 0)
        }
        Ok(())
    }
    #[test]
    fn retries_do_not_launch_or_overwrite_a_committed_result() -> Result<()> {
        let mut db = db()?;
        let (mut args, mut jobs) = batch();
        assert_eq!(committed_reply(&db, "v", &args)?, None);
        let Admission::Created(receipt) = admit(&mut db, w(0), &args, &jobs)? else {
            panic!()
        };
        let op = &receipt.operation_id;
        assert_eq!(receipt.job_ids, ["read", "verify"]);
        assert!(committed_reply(&db, "v", &args).is_err());
        jobs[0]["id"] = json!("new-id");
        assert!(
            matches!(admit(&mut db,w(0),&args,&jobs)?,Admission::Pending(ref r) if r==&receipt)
        );
        assert!(checkpoint(&mut db, w(1), op, "verify").is_err());
        checkpoint(&mut db, w(1), op, "read")?;
        assert!(checkpoint(&mut db, w(2), op, "read").is_err());
        complete(&mut db, w(2), op, "read", Outcome::Report("Checked rows"))?;
        checkpoint(&mut db, w(3), op, "verify")?;
        assert!(
            complete(
                &mut db,
                w(4),
                op,
                "verify",
                Outcome::Report("Not a verdict")
            )
            .is_err()
        );
        complete(
            &mut db,
            w(4),
            op,
            "verify",
            Outcome::Review {
                pass: true,
                summary: "Matches",
            },
        )?;
        assert!(interrupt(&mut db, w(5), op).is_err());
        let result: Value = db
            .query_row(
                "SELECT result FROM operations WHERE operation_id=?1",
                [op],
                |r| r.get(0),
            )
            .map_err(err)?;
        assert_eq!(
            result,
            json!({"version":1,"kind":"dispatch","jobIds":["read","verify"],"status":"succeeded"})
        );
        assert_eq!(
            admit(&mut db, w(0), &args, &jobs)?,
            Admission::Replay(receipt)
        );
        let writes = db.total_changes();
        assert_eq!(committed_reply(&db, "v", &args)?, Some(result));
        assert_eq!(db.total_changes(), writes);
        args["assignments"][0]["prompt"] = json!("Different");
        assert!(committed_reply(&db, "v", &args).is_err());
        assert!(
            admit(&mut db, w(5), &args, &jobs)
                .unwrap_err()
                .contains("Conflicting")
        );
        let (original, _) = batch();
        db.execute("UPDATE tasks SET archived=1,pinned=0 WHERE task_id=(SELECT task_id FROM turns WHERE turn_id='v')", []).map_err(err)?;
        assert!(committed_reply(&db, "v", &original).is_err());
        assert!(committed_reply(&db, "v", &json!({"operationId":"missing"})).is_err());
        db.execute("UPDATE tasks SET archived=0 WHERE task_id=(SELECT task_id FROM turns WHERE turn_id='v')", []).map_err(err)?;
        assert!(committed_reply(&db, "v", &original)?.is_some());
        for change in [
            "UPDATE operations SET reconciliation='{}' WHERE turn_id='v'",
            "UPDATE operations SET reconciliation=NULL,result='{}' WHERE turn_id='v'",
        ] {
            db.execute_batch(change).map_err(err)?;
            assert!(committed_reply(&db, "v", &original).is_err(), "{change}");
        }
        assert_eq!(revision(&db), 5);
        Ok(())
    }
    #[test]
    fn failed_receipt_rolls_back_job_and_skips_only_after_commit() -> Result<()> {
        let mut db = db()?;
        let (args, jobs) = batch();
        let Admission::Created(receipt) = admit(&mut db, w(0), &args, &jobs)? else {
            panic!()
        };
        let op = &receipt.operation_id;
        checkpoint(&mut db, w(1), op, "read")?;
        db.execute_batch("CREATE TRIGGER reject_result BEFORE UPDATE OF result ON operations BEGIN SELECT RAISE(ABORT,'no space'); END;").map_err(err)?;
        assert!(complete(&mut db, w(2), op, "read", Outcome::Failed).is_err());
        assert_eq!(revision(&db), 2);
        db.execute_batch("DROP TRIGGER reject_result")
            .map_err(err)?;
        complete(&mut db, w(2), op, "read", Outcome::Failed)?;
        assert!(
            db.query_row(
                "SELECT status='skipped' FROM jobs WHERE job_id='verify'",
                [],
                |r| r.get::<_, bool>(0)
            )
            .map_err(err)?
        );
        assert_eq!(
            admit(&mut db, w(0), &args, &jobs)?,
            Admission::Replay(receipt)
        );
        Ok(())
    }

    #[test]
    #[cfg(debug_assertions)]
    fn recovery_cancels_only_unstarted_dispatches() -> Result<()> {
        let mut db = db()?;
        let (args, jobs) = batch();
        let Admission::Created(receipt) = admit(&mut db, w(0), &args, &jobs)? else {
            panic!()
        };
        for change in [
            "UPDATE jobs SET started_at=2 WHERE job_id='read'",
            "UPDATE jobs SET status='running' WHERE job_id='read'",
            "UPDATE jobs SET work_ref='retained' WHERE job_id='read'",
            "DELETE FROM job_dependencies WHERE turn_id='v'; DELETE FROM jobs WHERE turn_id='v'",
        ] {
            let tx = db.transaction().map_err(err)?;
            tx.execute_batch(change).map_err(err)?;
            cancel_unstarted(&tx, 3)?;
            assert!(
                tx.query_row(
                    "SELECT state='admitted' AND result IS NULL
                       AND (SELECT state='cancelled' FROM operations WHERE operation_id='op')
                     FROM operations WHERE operation_id=?",
                    [&receipt.operation_id],
                    |r| r.get::<_, bool>(0)
                )
                .map_err(err)?,
                "{change}"
            );
        }
        interrupt(&mut db, w(1), &receipt.operation_id)?;
        assert!(checkpoint(&mut db, w(2), &receipt.operation_id, "read").is_err());
        assert_eq!(
            admit(&mut db, w(0), &args, &jobs)?,
            Admission::Replay(receipt)
        );
        assert!(
            db.query_row(
                "SELECT state='cancelled' AND json_extract(result,'$.status')='cancelled'
            AND (SELECT count(*) FROM jobs WHERE status='stopped' AND turn_id='v')=2
            FROM operations WHERE turn_id='v'",
                [],
                |r| r.get::<_, bool>(0)
            )
            .map_err(err)?
        );
        Ok(())
    }

    #[test]
    fn interruption_fences_effects_and_never_issues_a_second_launch() -> Result<()> {
        let mut db = db()?;
        let (mut args, jobs) = batch();
        let Admission::Created(receipt) = admit(&mut db, w(0), &args, &jobs)? else {
            panic!()
        };
        let op = &receipt.operation_id;
        checkpoint(&mut db, w(1), op, "read")?;
        interrupt(&mut db, w(2), op)?;
        assert!(
            matches!(admit(&mut db,w(3),&args,&jobs)?,Admission::Unknown(ref r) if r==&receipt)
        );
        assert!(complete(&mut db, w(3), op, "read", Outcome::Report("Late")).is_err());
        assert!(checkpoint(&mut db, w(3), op, "verify").is_err());
        assert!(committed_reply(&db, "v", &args).is_err());
        args["operationId"] = json!("replacement");
        assert!(
            admit(&mut db, w(3), &args, &jobs)
                .unwrap_err()
                .contains("unresolved")
        );
        assert_eq!(revision(&db), 3);
        Ok(())
    }
}
