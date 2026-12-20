//! Native turn boundaries. The host resolves the route and assesses obligations.
//! A writer never waits for a model, approval or workspace change inside a transaction.
use super::dispatch::Write;
use crate::{Result, err};
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use serde_json::json;

fn advance(tx: &Transaction<'_>, w: Write<'_>) -> Result<()> {
    if tx.execute("UPDATE profile SET revision=revision+1,first_write_revision=coalesce(first_write_revision,revision+1)
        WHERE singleton=1 AND revision=? AND activated_at IS NOT NULL AND (SELECT foreign_keys FROM pragma_foreign_keys)=1",
        [w.revision]).map_err(err)?!=1{return Err("Inactive writer or stale revision".into())}
    Ok(())
}

pub fn start_coordinator(db: &mut Connection, w: Write<'_>, review_required: bool) -> Result<()> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    advance(&tx, w)?;
    if tx
        .execute(
            "UPDATE turns SET phase='running',route='coordinator',started_at=?2,
        review_requirement=CASE WHEN ?3 THEN 'required' ELSE 'none' END,
        review_state=CASE WHEN ?3 THEN 'pending' ELSE 'none' END
        WHERE turn_id=?1 AND origin='native' AND phase='admitted'
        AND EXISTS(SELECT 1 FROM submissions WHERE turn_id=?1)",
            params![w.turn, w.now, review_required],
        )
        .map_err(err)?
        != 1
    {
        return Err("Turn is not admitted".into());
    }
    tx.commit().map_err(err)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Outcome {
    Done,
    Partial,
    Failed,
    AccountUnverified,
    Stopped,
}

/// The host has already checked recipient coverage, protected inputs and denials.
/// Enforce the durable prerequisites again at the commit boundary.
pub fn finish(
    db: &mut Connection,
    w: Write<'_>,
    outcome: Outcome,
    answer: Option<&str>,
) -> Result<()> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    finish_in(&tx, w, outcome, answer)?;
    tx.commit().map_err(err)
}

pub(super) fn finish_in(
    tx: &Transaction<'_>,
    w: Write<'_>,
    outcome: Outcome,
    answer: Option<&str>,
) -> Result<()> {
    advance(tx, w)?;
    let status = match outcome {
        Outcome::Done => "done",
        Outcome::Partial => "partial",
        Outcome::Failed | Outcome::AccountUnverified => "failed",
        Outcome::Stopped => "stopped",
    };
    if outcome == Outcome::Done && answer.is_none_or(|a| a.trim().is_empty()) {
        return Err("Missing final answer".into());
    }
    let reason = (outcome == Outcome::AccountUnverified).then_some("account_unverified");
    let task:String=tx.query_row("UPDATE turns SET phase='terminal',outcome=?2,ended_at=?3,reason_code=?4,
        review_state=CASE WHEN ?2='done' AND review_requirement='required' THEN 'pass' ELSE review_state END
        WHERE turn_id=?1 AND origin='native' AND phase<>'terminal'
        AND NOT EXISTS(SELECT 1 FROM jobs WHERE turn_id=?1 AND status IN ('queued','running','waiting'))
        AND NOT EXISTS(SELECT 1 FROM operations WHERE turn_id=?1 AND state IN ('admitted','running'))
        AND (?2<>'done' OR (
          review_requirement<>'undetermined' AND (review_requirement='none' OR EXISTS(
             SELECT 1 FROM jobs j JOIN evidence e ON e.job_id=j.job_id AND e.turn_id=j.turn_id
             WHERE j.turn_id=?1 AND j.kind='reviewer' AND e.stage='independent' AND e.observed='pass' AND e.input_digest IS NOT NULL))
          AND NOT EXISTS(SELECT 1 FROM evidence e WHERE e.turn_id=?1 AND e.observed<>'pass' AND NOT EXISTS(
             SELECT 1 FROM evidence n WHERE n.turn_id=e.turn_id AND n.job_id IS e.job_id
             AND n.stage=e.stage AND n.check_key=e.check_key AND n.scope_key=e.scope_key AND n.ordinal>e.ordinal))
          AND NOT EXISTS(SELECT 1 FROM operations WHERE turn_id=?1 AND state<>'succeeded')
          AND NOT EXISTS(SELECT 1 FROM jobs WHERE turn_id=?1 AND (status<>'done' OR (kind='reviewer' AND review_state<>'pass')))
          AND NOT EXISTS(SELECT 1 FROM turn_events h WHERE h.turn_id=?1 AND h.kind='help'
             AND NOT EXISTS(SELECT 1 FROM turn_events r WHERE r.turn_id=?1 AND r.kind='resolution' AND r.relates_to_id=h.event_id))))
        RETURNING task_id",params![w.turn,status,w.now,reason],|r|r.get(0)).map_err(err)?;
    if let Some(text) = answer {
        let payload = json!({"version":1,"messageId":format!("final/{}",w.turn),"channel":"final","part":1,"finalPart":true,"text":text});
        tx.execute("INSERT INTO turn_events(turn_id,event_seq,event_id,kind,actor_key,recorded_at,payload)
            SELECT ?1,coalesce(max(event_seq),0)+1,lower(hex(randomblob(16))),'message','chief',?2,?3 FROM turn_events WHERE turn_id=?1",
            params![w.turn,w.now,payload]).map_err(err)?;
    }
    tx.execute(
        "UPDATE tasks SET last_activity_at=? WHERE task_id=?",
        params![w.now, task],
    )
    .map_err(err)?;
    Ok(())
}
