use super::*;

pub(super) fn change<T>(
    db: &mut Connection,
    f: impl FnOnce(&Transaction<'_>) -> Result<T>,
) -> Result<T> {
    let tx = db.transaction_with_behavior(Immediate).map_err(err)?;
    tx.execute("UPDATE profile SET revision=revision+1", [])
        .map_err(err)?;
    let result = f(&tx)?;
    snapshot::checkpoint(&tx)?;
    tx.commit().map_err(err)?;
    Ok(result)
}

// Arm before accepting any policy operation, including Off before a first turn.
// A pre-existing open flag belongs to a prior unclean session. Leave it paused.
pub(super) fn arm(db: &mut Connection) -> Result<(HashSet<String>, Option<String>)> {
    let account: Option<String> = db
        .query_row(
            "SELECT scope_key FROM learning.account_policy WHERE mode<>'off' AND use_open=0",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    let ready = db
        .prepare("SELECT project_id FROM memory_settings WHERE mode<>'off' AND use_open=0")
        .map_err(err)?
        .query_map([], |r| r.get(0))
        .map_err(err)?
        .collect::<rusqlite::Result<HashSet<String>>>()
        .map_err(err)?;
    if !ready.is_empty() || account.is_some() {
        change(db, |tx| {
            tx.execute(
                "UPDATE learning.account_policy SET use_open=1 WHERE mode<>'off' AND use_open=0",
                [],
            )
            .map_err(err)?;
            tx.execute(
                "UPDATE memory_settings SET use_open=1 WHERE mode<>'off' AND use_open=0",
                [],
            )
            .map_err(err)?;
            Ok(())
        })?;
    }
    Ok((ready, account))
}

impl Session {
    /// An explicit policy decision for this verified destination. No implicit rebind.
    pub fn configure(
        &mut self,
        project: &str,
        scope: &str,
        files: bool,
        feedback: bool,
        share: bool,
    ) -> Result<()> {
        self.set_policy(project, scope, None, files, feedback, share)
    }

    /// The host must confirm the new verified destination shown to the user.
    pub fn confirm_account(
        &mut self,
        project: &str,
        scope: &str,
        policy_revision: i64,
        files: bool,
        feedback: bool,
        share: bool,
    ) -> Result<()> {
        self.set_policy(
            project,
            scope,
            Some(policy_revision),
            files,
            feedback,
            share,
        )
    }

    fn set_policy(
        &mut self,
        project: &str,
        scope: &str,
        confirmed: Option<i64>,
        files: bool,
        feedback: bool,
        share: bool,
    ) -> Result<()> {
        self.undo.remove(project);
        self.blocked.insert(project.into());
        let mode = if files || feedback { "auto" } else { "saved" };
        change(&mut self.profile.db, |tx| {
            if let Some(revision) = confirmed {
                let rebound=tx.execute("UPDATE memory_settings SET scope_key=?1 WHERE project_id=?2 AND policy_revision=?3 AND scope_key<>?1",
                    params![scope,project,revision]).map_err(err)?;
                if rebound != 1 {
                    return Err("Review the current account and memory settings again".into());
                }
            }
            let changed=tx.execute("INSERT INTO memory_settings(project_id,scope_key,mode,learn_files,learn_feedback,share_project,policy_revision,use_open)
                VALUES(?1,?2,?3,?4,?5,?6,(SELECT revision FROM profile),1)
                ON CONFLICT(project_id) DO UPDATE SET mode=?3,learn_files=?4,learn_feedback=?5,share_project=?6,
                policy_revision=excluded.policy_revision,use_open=excluded.use_open WHERE scope_key=?2",
                params![project,scope,mode,files,feedback,share]).map_err(err)?;
            if changed != 1 {
                return Err("Memory belongs to a different verified destination".into());
            }
            Ok(())
        })?;
        self.armed.insert(project.into());
        self.blocked.remove(project);
        Ok(())
    }

    pub fn off(&mut self, project: &str) -> Result<()> {
        self.undo.remove(project);
        self.blocked.insert(project.into());
        change(&mut self.profile.db, |tx| {
            tx.execute("UPDATE memory_settings SET mode='off',learn_files=0,learn_feedback=0,share_project=0,
                use_open=0,policy_revision=(SELECT revision FROM profile) WHERE project_id=?",[project]).map_err(err)?;
            Ok(())
        })?;
        self.armed.remove(project);
        Ok(())
    }

    /// Dropping without a clean close deliberately leaves used projects paused.
    pub fn close(mut self) -> Result<()> {
        self.mark_clean()
    }

    /// Only call during shutdown, after stopping new desktop requests.
    pub fn mark_clean(&mut self) -> Result<()> {
        self.armed.retain(|p| !self.blocked.contains(p));
        if self.armed.is_empty() && self.account.is_none() {
            return Ok(());
        }
        change(&mut self.profile.db, |tx| {
            if let Some(scope) = &self.account {
                tx.execute(
                    "UPDATE learning.account_policy SET use_open=0 WHERE scope_key=?",
                    [scope],
                )
                .map_err(err)?;
            }
            for project in &self.armed {
                tx.execute(
                    "UPDATE memory_settings SET use_open=0 WHERE project_id=?",
                    [project],
                )
                .map_err(err)?;
            }
            Ok(())
        })?;
        self.armed.clear();
        self.account = None;
        Ok(())
    }
}

type Targets = Vec<(String, String)>;
pub(super) fn bindings(db: &Connection, project: &str, recipients: &Value) -> Result<Targets> {
    let mut result = vec![];
    let Some(items) = recipients["items"].as_array().filter(|v| v.len() <= 48) else {
        return Ok(result);
    };
    for item in items {
        let sql = match item["kind"].as_str() {
            Some("department") => {
                "SELECT name,department_id FROM departments WHERE project_id=? AND department_id=? AND name=?"
            }
            Some("member") => {
                "SELECT name,department_id FROM members WHERE project_id=? AND member_id=? AND name=? AND department_id IS NOT NULL AND is_reviewer=0"
            }
            _ => continue,
        };
        if let Some(target) = db
            .query_row(
                sql,
                params![project, item["id"].as_str(), item["name"].as_str()],
                |r| r.try_into(),
            )
            .optional()
            .map_err(err)?
        {
            result.push(target);
        }
    }
    Ok(result)
}

fn matching(i: &Intent<'_>, a: &Assignment<'_>) -> bool {
    // The retry digest uses the original picker selections. The native resolver
    // adds typed mentions and expanded members, then groups recipients by kind.
    a.recipients["items"].as_array().is_some_and(|items| {
        items.len() <= 48
            && i.recipients.iter().all(|(name, id)| {
                items
                    .iter()
                    .any(|item| item["name"] == *name && item["id"] == *id)
            })
    })
}

pub(super) fn freeze(
    tx: &Transaction<'_>,
    i: &Intent<'_>,
    a: &Assignment<'_>,
    scope: &str,
    session: &str,
    enabled: bool,
) -> Result<Value> {
    let skip = i.pins.get("skipMemory").is_some_and(|v| v != false);
    let no = json!({"version":1,"skip":skip,"eligible":false});
    if skip || !enabled || !matching(i, a) {
        return Ok(no);
    }
    let policy=tx.query_row("SELECT json_object('version',1,'policy',policy_revision,'content',content_revision,
        'revision',revision,'files',learn_files,'feedback',learn_feedback,'share',share_project)
        FROM memory_settings,profile WHERE project_id=? AND mode<>'off' AND scope_key=? AND use_open=1",
        params![i.project,scope],|r|r.get::<_,Value>(0)).optional().map_err(err)?;
    let Some(mut policy) = policy else {
        return Ok(no);
    };
    let targets = bindings(tx, i.project, a.recipients)?;
    policy["input"] = hash(&json!([
        i.project,
        a.turn_id,
        i.prompt,
        a.recipients,
        targets,
        session
    ]))
    .into();
    policy["skip"] = false.into();
    policy["eligible"] = true.into();
    Ok(policy)
}

pub(super) struct Batch {
    pub project: String,
    pub task: String,
    pub policy: Value,
    pub candidates: Vec<Candidate>,
}

pub(super) fn current(db: &Connection, project: &str, scope: &str, p: &Value) -> Result<bool> {
    db.query_row("SELECT EXISTS(SELECT 1 FROM memory_settings WHERE project_id=? AND scope_key=?
        AND mode<>'off' AND use_open=1 AND policy_revision=? AND content_revision=? AND learn_files=?
        AND learn_feedback=? AND share_project=?)",
        params![project,scope,p["policy"],p["content"],p["files"],p["feedback"],p["share"]],|r|r.get(0)).map_err(err)
}

pub(super) struct Active {
    pub project: String,
    task: String,
    pub policy: Value,
    prompt: String,
    targets: Targets,
}

pub(super) fn active(
    db: &Connection,
    turn: &str,
    scope: &str,
    session: &str,
    blocked: &HashSet<String>,
) -> Result<Option<Active>> {
    type Row = (String, String, String, Value, Value);
    let row:Option<Row>=db.query_row("SELECT project_id,task_id,prompt,recipients,verification_policy->'$.memory'
        FROM turns JOIN submissions USING(turn_id,task_id) JOIN tasks USING(task_id,project_id)
        WHERE turn_id=? AND origin='native' AND phase IN ('running','waiting','reviewing')
        AND verification_policy->>'$.memory.eligible'=1 AND verification_policy->>'$.memory.skip'=0",
        [turn],|r|r.try_into()).optional().map_err(err)?;
    let Some((project, task, prompt, recipients, policy)) = row else {
        return Ok(None);
    };
    if blocked.contains(&project) || !current(db, &project, scope, &policy)? {
        return Ok(None);
    }
    let targets = bindings(db, &project, &recipients)?;
    if policy["input"]
        != hash(&json!([
            project, turn, prompt, recipients, targets, session
        ]))
    {
        return Ok(None);
    }
    Ok(Some(Active {
        project,
        task,
        policy,
        prompt,
        targets,
    }))
}

pub(super) fn collect(
    db: &Connection,
    turn: &str,
    scope: &str,
    session: &str,
    blocked: &HashSet<String>,
    now: i64,
) -> Result<Option<Batch>> {
    let Some(Active {
        project,
        task,
        policy,
        prompt,
        targets,
    }) = active(db, turn, scope, session, blocked)?
    else {
        return Ok(None);
    };
    // Saved notes only freezes the same audience and Skip decision, without authorizing learning.
    if policy["files"] != 1 && policy["feedback"] != 1 {
        return Ok(None);
    }
    let feedback = policy["feedback"] == 1;
    let mut candidates = if feedback {
        feedback::extract(&prompt, &targets, 48)
    } else {
        vec![]
    };
    candidates.extend(observations::collect(
        db,
        turn,
        policy["files"] == 1,
        feedback,
        policy["share"] == 1,
        48 - candidates.len(),
    )?);
    if feedback && policy["files"] == 1 && policy["share"] == 1 && candidates.len() < 48 {
        candidates.extend(promotion::propose(db, turn, &candidates, now)?);
    }
    Ok(Some(Batch {
        project,
        task,
        policy,
        candidates,
    }))
}
