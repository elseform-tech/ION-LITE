//! Prepare a native request without caching memory. Only the final synchronous
//! handoff may inspect note text. The host owns the verified account and component.
use super::*;
use std::time::{Duration, Instant};

#[derive(PartialEq)]
struct Request {
    project: String,
    cwd: String,
    prompt: String,
    actor: Option<String>,
}

#[derive(PartialEq)]
struct Audience {
    department: Option<String>,
    share: bool,
    policy: Value,
}

pub struct Delivery {
    turn: String,
    job: Option<String>,
    component: Option<String>,
    request: Request,
    audience: Option<Audience>,
    prepared: i64,
    session: String,
    destination: String,
    files: Option<(Instant, live::Files)>,
}

impl Delivery {
    pub fn matches_scope(&self, scope: &str) -> bool {
        self.destination == scope
    }
    pub fn prompt(&self) -> &str {
        &self.request.prompt
    }
    pub fn cwd(&self) -> &str {
        &self.request.cwd
    }
}

// Even a recipient denied memory may continue its ordinary assignment.
// Never turn an unknown, queued or cross-turn job into a Chief request.
fn request(db: &Connection, turn: &str, job: Option<&str>) -> Result<Request> {
    db.query_row(
        "SELECT s.project_id,p.workspace_path,
        CASE WHEN ?2 IS NULL THEN t.prompt ELSE j.assignment END,j.actor_key
        FROM submissions s JOIN turns t USING(turn_id,task_id) JOIN projects p USING(project_id)
        LEFT JOIN jobs j ON j.turn_id=t.turn_id AND j.job_id=?2
        LEFT JOIN operations o ON o.turn_id=t.turn_id AND o.operation_id=j.dispatch_id
        WHERE t.turn_id=?1 AND t.origin='native' AND t.phase IN ('running','waiting','reviewing')
        AND (?2 IS NULL OR (j.origin='native' AND j.status='running' AND o.state='running'
        AND o.tool_name='ion_dispatch' AND o.principal_key='chief'))",
        params![turn, job],
        |r| {
            Ok(Request {
                project: r.get(0)?,
                cwd: r.get(1)?,
                prompt: r.get(2)?,
                actor: r.get(3)?,
            })
        },
    )
    .optional()
    .map_err(err)?
    .ok_or_else(|| "Inactive native assignment".into())
}

fn worker(db: &Connection, project: &str, turn: &str, job: &str) -> Result<Option<Option<String>>> {
    db.query_row(
        "SELECT m.department_id FROM jobs j JOIN members m
        ON m.project_id=?1 AND m.member_id=j.actor_key
        WHERE j.turn_id=?2 AND j.job_id=?3 AND j.kind='worker' AND j.temporary=0 AND m.is_reviewer=0
        AND j.actor_snapshot->>'$.version'=1
        AND j.actor_snapshot->>'$.name'=m.name AND j.actor_snapshot->>'$.role'=m.role
        AND j.actor_snapshot->>'$.kind'=m.kind
        AND ((m.department_id IS NOT NULL AND j.actor_snapshot->>'$.department.id'=m.department_id
            AND json_type(j.actor_snapshot,'$.department.id')='text'
            AND json_type(j.actor_snapshot,'$.department.temporary')='false')
        OR (m.department_id IS NULL AND json_type(j.actor_snapshot,'$.department') IS NULL
            AND json_type(j.actor_snapshot,'$.departmentId') IS NULL))",
        params![project, turn, job],
        |r| r.get(0),
    )
    .optional()
    .map_err(err)
}

impl Session {
    fn audience(&self, turn: &str, job: Option<&str>, scope: &str) -> Result<Option<Audience>> {
        let db = &self.profile.db;
        let Some(active) = policy::active(db, turn, scope, &self.session, &self.blocked)? else {
            return Ok(None);
        };
        if !self.armed.contains(&active.project) {
            return Ok(None);
        }
        let department = if let Some(id) = job {
            let Some(dept) = worker(db, &active.project, turn, id)? else {
                return Ok(None);
            };
            dept
        } else {
            None
        };
        let share = active.policy["share"] == 1;
        Ok((share || department.is_some()).then_some(Audience {
            department,
            share,
            policy: active.policy,
        }))
    }

    pub fn prepare_delivery(
        &self,
        turn: &str,
        job: Option<&str>,
        scope: &str,
        component: Option<&str>,
        now: i64,
    ) -> Result<Delivery> {
        let request = request(&self.profile.db, turn, job)?;
        Ok(Delivery {
            turn: turn.into(),
            job: job.map(str::to_owned),
            component: component.map(str::to_owned),
            request,
            audience: self.audience(turn, job, scope)?,
            prepared: now,
            session: self.session.clone(),
            destination: scope.into(),
            files: None,
        })
    }

    fn authorized(&self, plan: &Delivery, scope: &str, now: i64) -> Result<bool> {
        let job = plan.job.as_deref();
        if self.session != plan.session
            || request(&self.profile.db, &plan.turn, job)? != plan.request
        {
            return Err("Assignment changed before handoff".into());
        }
        Ok(now >= plan.prepared
            && plan.audience.is_some()
            && self.audience(&plan.turn, job, scope)? == plan.audience)
    }

    /// Return an owned file probe so the host can release its writer mutex
    /// before touching the workspace. Skip and revoked requests perform no IO.
    pub fn probe(&self, mut plan: Delivery, now: i64) -> Result<impl FnOnce() -> Delivery + use<>> {
        let mut markers = false;
        let mut package = false;
        if let Some(a) = &plan.audience
            && self.authorized(&plan, &plan.destination, now)?
        {
            let scopes = a
                .share
                .then_some(None)
                .into_iter()
                .chain(a.department.as_deref().map(Some));
            for dept in scopes {
                let (m,p):(bool,bool)=self.profile.db.query_row(
                    "SELECT coalesce(max(fact_key NOT IN ('project.package-json','package.json.valid')),0),
                     coalesce(max(fact_key IN ('project.package-json','package.json.valid')),0)
                     FROM memory_entries WHERE project_id=? AND department_id IS ? AND state='active'
                     AND origin IN ('file','check') AND (expires_at IS NULL OR expires_at>?)",
                    params![plan.request.project,dept,now],|r|r.try_into()).map_err(err)?;
                markers |= m;
                package |= p;
            }
        }
        Ok(move || {
            let files = live::read_files(Path::new(plan.cwd()), markers, package);
            plan.files = Some((Instant::now(), files));
            plan
        })
    }

    /// Keep the writer serialized through submission only, never model wait.
    /// No prompt-bearing runtime session may be resumed across this boundary.
    pub fn handoff<T>(
        &self,
        plan: Delivery,
        scope: &str,
        now: i64,
        send: impl FnOnce(&[String]) -> Result<T>,
    ) -> Result<T> {
        if !plan.matches_scope(scope) {
            self.authorized(&plan, scope, now)?;
            return send(&[]);
        }
        let plan = if plan.files.is_none() {
            self.probe(plan, now)?()
        } else {
            plan
        };
        if !self.authorized(&plan, scope, now)? {
            return send(&[]);
        }
        let Some(audience) = plan.audience else {
            return send(&[]);
        };
        let files = plan
            .files
            .filter(|(at, _)| at.elapsed() < Duration::from_secs(1))
            .map(|(_, files)| files)
            .unwrap_or_default();
        let notes = retrieval::select(
            &self.profile.db,
            &plan.request.project,
            (audience.department.as_deref(), audience.share),
            &plan.request.prompt,
            plan.component.as_deref(),
            now,
            &files,
        )?;
        send(&notes)
    }
}
