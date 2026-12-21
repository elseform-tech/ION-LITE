//! One explicit desktop policy for the verified destination. Existing per-project
//! rows remain the authority for delivery, learning, revision and note ownership.
use super::*;

fn apply(tx: &Transaction<'_>, project: Option<&str>) -> Result<()> {
    tx.execute("INSERT INTO memory_settings(project_id,scope_key,mode,learn_files,learn_feedback,share_project,policy_revision,use_open)
        SELECT p.project_id,a.scope_key,a.mode,a.learn_files,a.learn_feedback,a.share_project,
               (SELECT revision FROM profile),1
        FROM projects p CROSS JOIN learning.account_policy a
        WHERE (?1 IS NULL OR p.project_id=?1) AND a.mode<>'off' AND a.use_open=1
        AND NOT EXISTS(SELECT 1 FROM learning.project_exclusions e WHERE e.project_id=p.project_id)
        ON CONFLICT(project_id) DO UPDATE SET scope_key=excluded.scope_key,mode=excluded.mode,
        learn_files=excluded.learn_files,learn_feedback=excluded.learn_feedback,share_project=excluded.share_project,
        policy_revision=excluded.policy_revision,use_open=1",[project]).map_err(err)?;
    Ok(())
}

fn pause(tx: &Transaction<'_>, project: Option<&str>) -> Result<()> {
    tx.execute("UPDATE memory_settings SET mode='off',learn_files=0,learn_feedback=0,share_project=0,
        use_open=0,policy_revision=(SELECT revision FROM profile) WHERE ?1 IS NULL OR project_id=?1",
        [project]).map_err(err)?;
    Ok(())
}

// A failed opt-out stays blocked in this writer. Retry it before any bulk change.
fn flush_exclusions(tx: &Transaction<'_>, pending: &HashSet<String>) -> Result<()> {
    for project in pending {
        tx.execute("INSERT OR IGNORE INTO learning.project_exclusions SELECT project_id FROM projects WHERE project_id=?",[project]).map_err(err)?;
        pause(tx, Some(project))?;
    }
    Ok(())
}

fn participating(db: &Connection) -> Result<HashSet<String>> {
    db.prepare("SELECT project_id FROM memory_settings WHERE mode<>'off' AND use_open=1")
        .map_err(err)?
        .query_map([], |r| r.get(0))
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)
}

impl Session {
    /// Set defaults once. Rebinding previously owned notes needs separate confirmation.
    pub fn set_account(
        &mut self,
        scope: &str,
        files: bool,
        feedback: bool,
        share: bool,
        confirmed: bool,
    ) -> Result<()> {
        if self.destination_changed(scope)? && !confirmed {
            return Err("Confirm the changed destination for all projects".into());
        }
        let mode = if files || feedback { "auto" } else { "saved" };
        let ready = policy::change(&mut self.profile.db, |tx| {
            flush_exclusions(tx, &self.pending_exclusions)?;
            // A Lab binds to one destination. Retire the old binding, keeping
            // all note rows and exclusions intact, including excluded scopes.
            tx.execute("DELETE FROM learning.account_policy", [])
                .map_err(err)?;
            tx.execute("INSERT INTO learning.account_policy(scope_key,mode,learn_files,learn_feedback,share_project,policy_revision,use_open)
                VALUES(?,?,?,?,?,(SELECT revision FROM profile),1)",params![scope,mode,files,feedback,share]).map_err(err)?;
            tx.execute(
                "UPDATE memory_settings SET scope_key=? WHERE scope_key<>? AND mode='off'",
                [scope, scope],
            )
            .map_err(err)?;
            apply(tx, None)?;
            participating(tx)
        })?;
        self.pending_exclusions.clear();
        self.armed = ready;
        self.account = Some(scope.to_owned());
        self.blocked.clear();
        self.undo.clear();
        Ok(())
    }

    pub fn account_off(&mut self) -> Result<()> {
        self.blocked.extend(self.armed.drain());
        self.account = None;
        self.undo.clear();
        policy::change(&mut self.profile.db, |tx| {
            flush_exclusions(tx, &self.pending_exclusions)?;
            pause(tx, None)?;
            tx.execute(
                "UPDATE learning.account_policy SET mode='off',learn_files=0,learn_feedback=0,
                share_project=0,policy_revision=(SELECT revision FROM profile),use_open=0",
                [],
            )
            .map_err(err)?;
            Ok(())
        })?;
        self.pending_exclusions.clear();
        Ok(())
    }

    /// Create an effective row only for a new project with verified consent.
    pub fn inherit(&mut self, project: &str, scope: &str) -> Result<()> {
        if self.account.as_deref() != Some(scope)
            || self.armed.contains(project)
            || self.blocked.contains(project)
        {
            return Ok(());
        }
        let eligible: bool = self
            .profile
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM projects p WHERE p.project_id=?1
            AND NOT EXISTS(SELECT 1 FROM memory_settings WHERE project_id=?1)
            AND NOT EXISTS(SELECT 1 FROM learning.project_exclusions WHERE project_id=?1))",
                [project],
                |r| r.get(0),
            )
            .map_err(err)?;
        if eligible {
            policy::change(&mut self.profile.db, |tx| apply(tx, Some(project)))?;
            self.armed.insert(project.into());
        }
        Ok(())
    }

    pub fn exclude(&mut self, project: &str, scope: &str, exclude: bool) -> Result<()> {
        let resume = self.account.as_deref() == Some(scope);
        if !exclude && !resume && self.account_enabled()? {
            return Err("Verify your account and select a mode first".into());
        }
        if exclude {
            self.pending_exclusions.insert(project.into());
        }
        self.blocked.insert(project.into());
        self.undo.remove(project);
        policy::change(&mut self.profile.db, |tx| {
            if exclude {
                flush_exclusions(tx, &self.pending_exclusions)?;
            } else {
                tx.execute(
                    "DELETE FROM learning.project_exclusions WHERE project_id=?",
                    [project],
                )
                .map_err(err)?;
                if resume {
                    apply(tx, Some(project))?;
                }
            }
            tx.execute(
                "UPDATE learning.account_policy SET policy_revision=(SELECT revision FROM profile)",
                [],
            )
            .map_err(err)?;
            Ok(())
        })?;
        self.pending_exclusions.remove(project);
        self.blocked.remove(project);
        if !exclude && resume {
            self.armed.insert(project.into());
        } else {
            self.armed.remove(project);
        }
        Ok(())
    }

    fn destination_changed(&self, scope: &str) -> Result<bool> {
        self.profile
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM memory_settings WHERE scope_key<>?1
            UNION ALL SELECT 1 FROM learning.account_policy WHERE scope_key<>?1)",
                [scope],
                |r| r.get(0),
            )
            .map_err(err)
    }
    fn account_enabled(&self) -> Result<bool> {
        self.profile
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM learning.account_policy WHERE mode<>'off')",
                [],
                |r| r.get(0),
            )
            .map_err(err)
    }

    pub fn preferences(&self, project: &str, scope: &str) -> Result<Value> {
        let mut view = self.settings(project, scope, None)?;
        self.account_view(project, scope, &mut view)?;
        view.as_object_mut().unwrap().remove("undoRevision");
        Ok(view)
    }

    pub fn account_view(&self, project: &str, scope: &str, view: &mut Value) -> Result<()> {
        let db = &self.profile.db;
        let excluded: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM learning.project_exclusions WHERE project_id=?)",
                [project],
                |r| r.get(0),
            )
            .map_err(err)?;
        view["excluded"] = json!(excluded);
        view["accountChanged"] = json!(!scope.is_empty() && self.destination_changed(scope)?);
        let policy: Option<(String,bool,bool,bool,i64)> = db.query_row(
            "SELECT mode,learn_files,learn_feedback,share_project,policy_revision FROM learning.account_policy",[],
            |r|r.try_into()).optional().map_err(err)? ;
        if let Some((mode, files, feedback, share, revision)) = policy {
            let paused = mode != "off"
                && (self.account.as_deref() != Some(scope)
                    || (!excluded && view["paused"] == true));
            view["mode"] = json!(mode);
            view["files"] = json!(files);
            view["feedback"] = json!(feedback);
            view["share"] = json!(share);
            view["policyRevision"] = json!(revision);
            view["paused"] = json!(paused);
        }
        Ok(())
    }
}
