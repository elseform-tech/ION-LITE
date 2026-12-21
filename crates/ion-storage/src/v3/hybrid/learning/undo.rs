//! Only the latest visible automatic change per project, never a disk history.
use super::*;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(300);

pub(super) struct Undo {
    revision: i64,
    pub(super) policy: Value,
    started: Instant,
    at: i64,
    changes: Vec<(String, Option<Previous>)>,
}

pub(super) struct Previous {
    content: String,
    digest: String,
    expires: Option<i64>,
    sources: Vec<Value>,
}

// The automatic writer can only modify an active, unpinned default of the
// same origin. All other fields survive in place, including the entry ID.
pub(super) fn capture(
    db: &Connection,
    project: &str,
    c: &Candidate,
    now: i64,
) -> Result<Option<Previous>> {
    db.query_row("SELECT content,digest,expires_at,
        (SELECT json_group_array(json_array(source_key,task_id,turn_id,job_id,evidence_id,observed_at) ORDER BY rowid)
         FROM memory_sources WHERE entry_id=e.entry_id)
        FROM memory_entries e WHERE project_id=? AND department_id IS ? AND fact_key=?
        AND pinned=0 AND state='active' AND origin=? AND authority='default'
        AND (expires_at IS NULL OR expires_at>?)",
        params![project,c.department,c.key,c.origin,now],
        |r| {
            Ok(Previous {
                content: r.get(0)?,
                digest: r.get(1)?,
                expires: r.get(2)?,
                sources: r.get::<_,Value>(3)?.as_array().cloned().unwrap_or_default()
            })
        })
        .optional().map_err(err)
}

impl Undo {
    pub(super) fn new(batch: &policy::Batch, w: Write<'_>) -> Self {
        Self {
            revision: w.revision + 1,
            policy: batch.policy.clone(),
            started: Instant::now(),
            at: w.now,
            changes: vec![],
        }
    }
    pub(super) fn expired(&self) -> bool {
        self.started.elapsed() >= WINDOW
    }
    pub(super) fn available(&self) -> bool {
        !self.changes.is_empty()
    }

    pub(super) fn record(
        &mut self,
        db: &Connection,
        project: &str,
        c: &Candidate,
        before: Option<Previous>,
    ) -> Result<()> {
        let (id, digest, active): (String, String, bool) = db
            .query_row(
                "SELECT entry_id,digest,state='active' FROM memory_entries
            WHERE project_id=? AND department_id IS ? AND fact_key=? AND revision=?",
                params![project, c.department, c.key, self.revision],
                |r| r.try_into(),
            )
            .map_err(err)?;
        if active && before.as_ref().is_some_and(|p| p.digest == digest) {
            return Ok(()); // A proof refresh has no visible change to undo.
        }
        self.changes.push((id, before));
        Ok(())
    }

    fn restore(&self, tx: &Transaction<'_>, project: &str, scope: &str, now: i64) -> Result<()> {
        if self.expired()
            || now < self.at
            || now - self.at >= WINDOW.as_millis() as i64
            || !policy::current(tx, project, scope, &self.policy)?
        {
            return Err("Undo is no longer available".into());
        }
        for (id, previous) in &self.changes {
            let current:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM memory_entries
                WHERE entry_id=? AND project_id=? AND revision=? AND pinned=0 AND origin<>'manual')",
                params![id,project,self.revision],|r|r.get(0)).map_err(err)?;
            if !current {
                return Err("Memory changed since learning".into());
            }
            if let Some(old) = previous {
                old.restore(tx, id, project, now)?;
            } else {
                tx.execute("DELETE FROM memory_entries WHERE entry_id=?", [id])
                    .map_err(err)?;
            }
        }
        store::advance(tx, project)?;
        Ok(())
    }
}

impl Previous {
    fn restore(&self, tx: &Transaction<'_>, id: &str, project: &str, now: i64) -> Result<()> {
        if self.sources.is_empty() || self.expires.is_some_and(|t| t <= now) {
            return Err("Previous evidence expired or missing".into());
        }
        let changed = tx
            .execute(
                "UPDATE memory_entries AS e SET content=?2,digest=?3,state='active',
          expires_at=?4,revision=(SELECT revision FROM profile),updated_at=?5 WHERE entry_id=?1
          AND NOT EXISTS (SELECT 1 FROM forgotten_facts f WHERE f.project_id=e.project_id
          AND f.department_id IS e.department_id AND f.fact_key=e.fact_key AND f.digest=?3)",
                params![id, self.content, self.digest, self.expires, now],
            )
            .map_err(err)?;
        if changed != 1 {
            return Err("Cannot restore forgotten memory".into());
        }
        tx.execute("DELETE FROM memory_sources WHERE entry_id=?", [id])
            .map_err(err)?;
        for source in &self.sources {
            tx.execute(
                "INSERT INTO memory_sources VALUES(?,?,?,?,?,?,?,?)",
                params![
                    id,
                    source[0].as_str(),
                    project,
                    source[1].as_str(),
                    source[2].as_str(),
                    source[3].as_str(),
                    source[4].as_str(),
                    source[5].as_i64()
                ],
            )
            .map_err(err)?;
        }
        Ok(())
    }
}

impl Session {
    pub fn undo_revision(&self, project: &str) -> Option<i64> {
        self.undo
            .get(project)
            .filter(|u| !u.expired())
            .map(|u| u.revision)
    }

    pub fn undo(&mut self, project: &str, scope: &str, revision: i64, now: i64) -> Result<()> {
        let inverse = self
            .undo
            .get(project)
            .filter(|u| u.revision == revision)
            .ok_or("Undo is no longer available")?;
        policy::change(&mut self.profile.db, |tx| {
            inverse.restore(tx, project, scope, now)
        })?;
        self.undo.remove(project);
        Ok(())
    }
}
