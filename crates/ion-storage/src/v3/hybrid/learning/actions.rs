//! Local user operations. Opaque selections bind the reviewed row to this
//! session, project and policy. Never accept these as model tool arguments.
use super::*;

#[derive(Clone, PartialEq)]
pub struct Note {
    session: String,
    project: String,
    id: String,
    department: Option<String>,
    key: String,
    content: String,
    digest: String,
    revision: i64,
    policy: i64,
    inventory: i64,
    active: bool,
    expires: Option<i64>,
}

impl Note {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn content(&self) -> &str {
        &self.content
    }
    pub fn revision(&self) -> i64 {
        self.revision
    }
    pub fn department(&self) -> Option<&str> {
        self.department.as_deref()
    }

    fn check(&self, db: &Connection, session: &str) -> Result<()> {
        if *self != read(db, session, &self.project, &self.id)? {
            return Err("Memory changed. Review it again".into());
        }
        Ok(())
    }

    fn shareable(&self, db: &Connection, session: &str, now: i64) -> Result<()> {
        self.check(db, session)?;
        if self.department.is_none()
            || !self.active
            || self.expires.is_some_and(|t| t <= now)
            || !conflict::validate_key(&self.key, "default")
        {
            return Err("Select an active department note".into());
        }
        Ok(())
    }
}

fn read(db: &Connection, session: &str, project: &str, id: &str) -> Result<Note> {
    db.query_row(
        "SELECT department_id,fact_key,content,digest,revision,policy_revision,content_revision,state='active',expires_at
         FROM memory_entries JOIN memory_settings USING(project_id) WHERE project_id=? AND entry_id=?",
        params![project, id],
        |r| {
            Ok(Note {
                session: session.into(),
                project: project.into(),
                id: id.into(),
                department: r.get(0)?,
                key: r.get(1)?,
                content: r.get(2)?,
                digest: r.get(3)?,
                revision: r.get(4)?,
                policy: r.get(5)?,
                inventory: r.get(6)?,
                active: r.get(7)?,
                expires: r.get(8)?,
            })
        },
    ).map_err(err)
}

pub struct SharePreview(Note);
impl SharePreview {
    pub fn content(&self) -> &str {
        self.0.content()
    }
    pub fn project(&self) -> &str {
        &self.0.project
    }
}

/// Explicit user authority. A registered exception is scoped by its exact key.
pub struct Rule<'a> {
    pub department: Option<&'a str>,
    pub key: &'a str,
    pub authority: &'a str,
    pub content: &'a str,
}

fn allowed(db: &Connection, project: &str, scope: &str, armed: bool) -> Result<bool> {
    db.query_row(
        "SELECT share_project FROM memory_settings WHERE project_id=? AND scope_key=?
        AND mode<>'off' AND use_open=1 AND ?",
        params![project, scope, armed],
        |r| r.get(0),
    )
    .optional()
    .map_err(err)?
    .ok_or_else(|| "Memory is paused for this account".into())
}

fn validate(text: &str) -> Result<()> {
    if text.trim() != text
        || text.is_empty()
        || text.len() > 512
        || text.chars().any(char::is_control)
    {
        return Err("Invalid memory text".into());
    }
    Ok(())
}

fn restore(
    tx: &Transaction<'_>,
    project: &str,
    dept: Option<&str>,
    key: &str,
    digest: &str,
) -> Result<()> {
    tx.execute("DELETE FROM forgotten_facts WHERE project_id=? AND department_id IS ? AND fact_key=? AND digest=?",
        params![project,dept,key,digest]).map_err(err)?;
    Ok(())
}

fn insert(
    tx: &Transaction<'_>,
    project: &str,
    rule: Rule<'_>,
    now: i64,
    pinned: bool,
) -> Result<String> {
    validate(rule.content)?;
    if !conflict::validate_key(rule.key, rule.authority) {
        return Err("Unknown or inapplicable memory rule".into());
    }
    let digest = feedback::digest(rule.key, rule.content, rule.department.is_some());
    store::prune(tx, project, rule.department, now)?;
    let id = tx
        .query_row(
            "INSERT INTO memory_entries(project_id,department_id,fact_key,category,authority,
        origin,content,digest,pinned,state,revision,updated_at)
        SELECT ?1,?2,?3,'decision',?4,'manual',?5,?6,?8,'active',revision,?7 FROM profile
        WHERE (SELECT count(*) FROM memory_entries WHERE project_id=?1 AND department_id IS ?2)<200
        RETURNING entry_id",
            params![
                project,
                rule.department,
                rule.key,
                rule.authority,
                rule.content,
                digest,
                now,
                pinned
            ],
            |r| r.get(0),
        )
        .map_err(err)?;
    restore(tx, project, rule.department, rule.key, &digest)?;
    Ok(id)
}

impl Session {
    /// Local inspection remains available even when memory use is disabled.
    pub fn note(&self, project: &str, id: &str) -> Result<Note> {
        read(&self.profile.db, &self.session, project, id)
    }

    fn access(&self, project: &str, scope: &str) -> Result<bool> {
        if self.blocked.contains(project) {
            return Err("Memory is paused".into());
        }
        allowed(
            &self.profile.db,
            project,
            scope,
            self.armed.contains(project),
        )
    }

    /// Offline precedence check, never a delivery or permission decision.
    pub fn effective_rule(
        &self,
        project: &str,
        scope: &str,
        department: Option<&str>,
        key: &str,
        component: Option<&str>,
        now: i64,
    ) -> Result<Option<String>> {
        let share = self.access(project, scope)?;
        conflict::resolve(
            &self.profile.db,
            project,
            department,
            key,
            component,
            share,
            now,
        )
    }

    fn modify<T>(
        &mut self,
        project: &str,
        scope: Option<&str>,
        shared: bool,
        f: impl FnOnce(&Transaction<'_>, &str) -> Result<T>,
    ) -> Result<T> {
        let armed = self.armed.contains(project);
        let blocked = self.blocked.contains(project);
        let result = policy::change(&mut self.profile.db, |tx| {
            if let Some(scope) = scope
                && (blocked || (!allowed(tx, project, scope, armed)? && shared))
            {
                return Err("Memory is disabled for this audience".into());
            }
            let result = f(tx, &self.session)?;
            store::advance(tx, project)?;
            Ok(result)
        })?;
        self.undo.remove(project);
        Ok(result)
    }

    pub fn preview_share(&self, note: &Note, scope: &str, now: i64) -> Result<SharePreview> {
        if !self.access(&note.project, scope)? {
            return Err("Project sharing is disabled".into());
        }
        note.shareable(&self.profile.db, &self.session, now)?;
        Ok(SharePreview(note.clone()))
    }

    pub fn confirm_share(
        &mut self,
        preview: SharePreview,
        scope: &str,
        now: i64,
    ) -> Result<String> {
        let note = preview.0;
        self.modify(&note.project, Some(scope), true, |tx, session| {
            note.shareable(tx, session, now)?;
            insert(
                tx,
                &note.project,
                Rule {
                    department: None,
                    key: &note.key,
                    authority: "default",
                    content: note.content(),
                },
                now,
                false,
            )
        })
    }

    pub fn add_note(
        &mut self,
        project: &str,
        scope: &str,
        department: Option<&str>,
        text: &str,
        pinned: bool,
        now: i64,
    ) -> Result<String> {
        self.modify(project, Some(scope), department.is_none(), |tx, _| {
            let key: String = tx
                .query_row("SELECT 'manual.'||lower(hex(randomblob(16)))", [], |row| {
                    row.get(0)
                })
                .map_err(err)?;
            insert(
                tx,
                project,
                Rule {
                    department,
                    key: &key,
                    authority: "default",
                    content: text,
                },
                now,
                pinned,
            )
        })
    }

    /// Create only. Revising an existing key requires a reviewed selection.
    pub fn save_rule(
        &mut self,
        project: &str,
        scope: &str,
        rule: Rule<'_>,
        now: i64,
    ) -> Result<String> {
        self.modify(project, Some(scope), rule.department.is_none(), |tx, _| {
            insert(tx, project, rule, now, false)
        })
    }

    pub fn edit(&mut self, note: &Note, scope: &str, text: &str, now: i64) -> Result<()> {
        validate(text)?;
        self.modify(&note.project,Some(scope),note.department.is_none(),|tx,session|{
            note.check(tx,session)?;
            let digest=feedback::digest(&note.key,text,note.department.is_some());
            tx.execute("DELETE FROM memory_sources WHERE entry_id=?",[note.id()]).map_err(err)?;
            tx.execute("UPDATE memory_entries SET content=?,digest=?,origin='manual',state='active',
                expires_at=NULL,revision=(SELECT revision FROM profile),updated_at=? WHERE entry_id=?",
                params![text,digest,now,note.id]).map_err(err)?;
            restore(tx,&note.project,note.department(),&note.key,&digest)
        })
    }

    pub fn pin(&mut self, note: &Note, scope: &str, pinned: bool, now: i64) -> Result<()> {
        self.modify(&note.project,Some(scope),note.department.is_none(),|tx,session|{
            note.check(tx,session)?;
            let changed=tx.execute("UPDATE memory_entries SET pinned=?1,updated_at=?2,revision=(SELECT revision FROM profile),
                expires_at=CASE WHEN ?1=0 AND origin<>'manual' AND category IN ('fact','preference','lesson')
                THEN (SELECT max(observed_at) FROM memory_sources WHERE entry_id=?3)+?4 END
                WHERE entry_id=?3 AND state='active' AND pinned<>?1 AND (expires_at IS NULL OR expires_at>?2)",
                params![pinned,now,note.id,store::TTL]).map_err(err)?;
            if changed!=1 {return Err("Cannot change pin for this note".into());}
            Ok(())
        })
    }

    pub fn forget(&mut self, note: &Note) -> Result<()> {
        self.modify(&note.project,None,false,|tx,session|{
            note.check(tx,session)?;
            tx.execute("INSERT INTO forgotten_facts SELECT project_id,department_id,fact_key,digest,
                (SELECT revision FROM profile) FROM memory_entries WHERE entry_id=? ON CONFLICT DO NOTHING",
                [note.id()]).map_err(err)?;
            tx.execute("DELETE FROM memory_entries WHERE entry_id=?",[note.id()]).map_err(err)?;
            Ok(())
        })
    }
}
