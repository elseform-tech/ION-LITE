//! Offline Lab writer. The caller supplies verified host scope and the original
//! user submission. Never deserialize candidates or verifier inputs from an agent.
use super::{
    admission::{Admission, Assignment, Intent},
    dispatch::Write,
    turns::Outcome,
    *,
};
use rusqlite::{Transaction, TransactionBehavior::Immediate};
use std::collections::{HashMap, HashSet};

mod account;
#[cfg(test)]
mod account_tests;
mod actions;
#[cfg(test)]
mod actions_tests;
mod conflict;
mod dashboard;
mod delivery;
#[cfg(test)]
mod delivery_tests;
mod feedback;
#[cfg(test)]
mod guards;
mod live;
mod observations;
mod policy;
mod promotion;
mod retrieval;
mod store;
#[cfg(test)]
mod tests;
mod undo;

pub use actions::{Note, Rule, SharePreview};
pub use delivery::Delivery;
pub use observations::markers;

struct Candidate {
    department: Option<String>,
    key: String,
    category: &'static str,
    origin: &'static str,
    content: String,
    job: Option<String>,
    evidence: Option<String>,
    correction: bool,
    observed: Option<i64>,
    proof: Option<String>,
}

pub struct Session {
    profile: Profile,
    session: String,
    blocked: HashSet<String>,
    armed: HashSet<String>,
    account: Option<String>,
    pending_exclusions: HashSet<String>,
    undo: HashMap<String, undo::Undo>,
}

fn write<'a>(db: &Connection, turn: &'a str, now: i64) -> Result<Write<'a>> {
    let revision = db
        .query_row("SELECT revision FROM profile", [], |row| row.get(0))
        .map_err(err)?;
    Ok(Write {
        turn,
        revision,
        now,
    })
}

impl Session {
    /// Consume an explicitly migrated Lab under both profile locks.
    pub fn open(mut profile: Profile) -> Result<Self> {
        let db = &profile.db;
        if version(db)? != 5 {
            return Err("Learning requires a verified SQLite v5 Lab".into());
        }
        check_open(db)?;
        snapshot::attach(db)?;
        let session = db
            .query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))
            .map_err(err)?;
        let (armed, account) = policy::arm(&mut profile.db)?;
        Ok(Self {
            profile,
            session,
            blocked: HashSet::new(),
            pending_exclusions: HashSet::new(),
            armed,
            account,
            undo: HashMap::new(),
        })
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    pub fn profile_mut(&mut self) -> &mut Profile {
        &mut self.profile
    }

    pub fn submit(
        &mut self,
        request: &Value,
        task: Option<&Value>,
        scope: &str,
    ) -> Result<Option<String>> {
        if task.is_some() && request["skipMemory"] != true {
            self.inherit(request["project"].as_str().unwrap_or_default(), scope)?;
        }
        desktop::with_submission(request, task, |i, a| {
            let Some(a) = a else {
                return Ok(admission::lookup(&self.profile.db, i)?.map(|r| r.task_id));
            };
            match self.admit(i, a, scope)? {
                Admission::Created(_) => Ok(None),
                Admission::Replay(r) => Ok(Some(r.task_id)),
            }
        })
    }

    pub fn terminal(&mut self, t: &Value, now: i64, scope: &str) -> Result<bool> {
        let id = t["id"].as_str().ok_or("Missing turn")?;
        let outcome = desktop::terminal_outcome(t)?;
        self.profile.interrupt_open(id, now)?;
        self.finish(id, now, outcome, desktop::final_text(t), scope)?;
        desktop::pending_effects(&self.profile.db, id)
    }

    pub fn retry_terminal(
        &mut self,
        project: &str,
        task: &str,
        t: &Value,
        scope: &str,
    ) -> Result<bool> {
        if let Some(pending) = self.profile.retry_check(project, task, t)? {
            return Ok(pending);
        }
        self.terminal(
            t,
            t["endedAt"].as_i64().ok_or("Missing terminal time")?,
            scope,
        )
    }

    pub fn admit(&mut self, i: &Intent<'_>, a: &Assignment<'_>, scope: &str) -> Result<Admission> {
        let tx = self
            .profile
            .db
            .transaction_with_behavior(Immediate)
            .map_err(err)?;
        let admission = admission::admit_in(&tx, i, a)?;
        if let Admission::Created(receipt) = &admission {
            let enabled = self.armed.contains(i.project) && !self.blocked.contains(i.project);
            let decision = policy::freeze(&tx, i, a, scope, &self.session, enabled)?;
            tx.execute("UPDATE turns SET verification_policy=json_set(verification_policy,'$.memory',json(?))
                WHERE turn_id=?",params![decision,receipt.turn_id]).map_err(err)?;
            tx.commit().map_err(err)?;
        }
        Ok(admission)
    }

    /// Recover interrupted turns without learning from partial results.
    pub fn recover(&mut self, now: i64) -> Result<()> {
        self.profile.recover(now)
    }

    pub fn start(&mut self, turn: &str, now: i64, review_required: bool) -> Result<()> {
        let w = write(&self.profile.db, turn, now)?;
        turns::start_coordinator(&mut self.profile.db, w, review_required)
    }

    /// The same authenticated dispatch and checkpoint path as the Lab desktop.
    pub fn update(
        &mut self,
        old: &Value,
        current: &Value,
        args: Option<&Value>,
        now: i64,
    ) -> Result<()> {
        self.profile.update(old, current, args, now)
    }

    /// For a trusted host verifier only. A report is never a verifier result.
    pub fn observe(
        &mut self,
        turn: &str,
        now: i64,
        check: evidence::Check<'_>,
        result: evidence::Observed,
    ) -> Result<String> {
        let w = write(&self.profile.db, turn, now)?;
        evidence::observe(&mut self.profile.db, w, check, result, "Host verification")
    }

    pub fn finish(
        &mut self,
        turn: &str,
        now: i64,
        outcome: Outcome,
        answer: Option<&str>,
        scope: &str,
    ) -> Result<()> {
        let db = &mut self.profile.db;
        if replay(db, turn, now, outcome, answer)? {
            return Ok(());
        }
        let w = write(db, turn, now)?;
        let batch = if outcome == Outcome::Done {
            policy::collect(db, turn, scope, &self.session, &self.blocked, now)?
        } else {
            None
        };
        let tx = db.transaction_with_behavior(Immediate).map_err(err)?;
        turns::finish_in(&tx, w, outcome, answer)?;
        let change = if let Some(batch) = batch {
            store::apply(&tx, w, &batch, scope)?.map(|inverse| (batch.project, inverse))
        } else {
            None
        };
        tx.commit().map_err(err)?;
        self.undo.retain(|_, u| !u.expired());
        if let Some((project, inverse)) = change {
            self.undo.remove(&project);
            if inverse.available() {
                self.undo.insert(project, inverse);
            }
        }
        Ok(())
    }
}

fn replay(
    db: &Connection,
    turn: &str,
    now: i64,
    outcome: Outcome,
    answer: Option<&str>,
) -> Result<bool> {
    let status = match outcome {
        Outcome::Done => "done",
        Outcome::Partial => "partial",
        Outcome::Stopped => "stopped",
        Outcome::Failed | Outcome::AccountUnverified => "failed",
    };
    let reason = (outcome == Outcome::AccountUnverified).then_some("account_unverified");
    let matched=db.query_row("SELECT outcome=?2 AND ended_at=?3 AND reason_code IS ?4
        AND (SELECT payload->>'$.text' FROM turn_events WHERE turn_id=?1 AND job_id IS NULL
          AND kind='message' AND actor_key='chief' AND payload->>'$.channel'='final') IS ?5
        FROM turns JOIN submissions USING(turn_id,task_id) WHERE turn_id=?1 AND origin='native' AND phase='terminal'",
        params![turn,status,now,reason,answer],|r|r.get::<_,bool>(0)).optional().map_err(err)?;
    match matched {
        Some(false) => Err("Conflicting terminal receipt".into()),
        _ => Ok(matched.is_some()),
    }
}
