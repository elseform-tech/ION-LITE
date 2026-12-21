use super::{policy::Batch, *};
pub(super) const TTL: i64 = 30 * 86_400_000;

pub(super) fn apply(
    tx: &Transaction<'_>,
    w: Write<'_>,
    batch: &Batch,
    scope: &str,
) -> Result<Option<undo::Undo>> {
    if !policy::current(tx, &batch.project, scope, &batch.policy)? {
        return Ok(None);
    }
    let mut inverse = undo::Undo::new(batch, w);
    let mut changed = false;
    let mut seen = HashSet::new();
    for c in &batch.candidates {
        let subject = (&c.department, &c.key);
        if !seen.insert(subject) || conflicting(batch, c) || !eligible(tx, w, batch, c)? {
            continue;
        }
        let before = undo::capture(tx, &batch.project, c, w.now)?;
        if save(tx, w, batch, c)? {
            changed = true;
            inverse.record(tx, &batch.project, c, before)?;
        }
    }
    if changed {
        inverse.policy["content"] = advance(tx, &batch.project)?.into();
        snapshot::checkpoint(tx)?;
    }
    Ok(changed.then_some(inverse))
}

pub(super) fn advance(tx: &Transaction<'_>, project: &str) -> Result<i64> {
    tx.query_row(
        "UPDATE memory_settings SET content_revision=content_revision+1
        WHERE project_id=? RETURNING content_revision",
        [project],
        |r| r.get(0),
    )
    .map_err(err)
}

// Contradictory claims in one submission have no unambiguous winner.
fn conflicting(batch: &Batch, c: &Candidate) -> bool {
    batch.candidates.iter().any(|other| {
        other.department == c.department && other.key == c.key && other.content != c.content
    })
}

fn eligible(db: &Connection, w: Write<'_>, b: &Batch, c: &Candidate) -> Result<bool> {
    if c.department.is_none() && b.policy["share"] != 1 {
        return Ok(false);
    }
    let allowed = match c.origin {
        "user" => return Ok(b.policy["feedback"] == 1),
        "file" if c.job.is_none() => return promotion::valid(db, w.turn, c, w.now),
        "file" => b.policy["files"] == 1,
        "check" => b.policy["feedback"] == 1,
        _ => false,
    };
    if !allowed || !observations::valid(db, w.turn, c)? {
        return Ok(false);
    }
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM jobs JOIN turns USING(turn_id)
        WHERE turn_id=?1 AND job_id=?2 AND jobs.ended_at BETWEEN turns.created_at AND ?3
        AND ?4 BETWEEN turns.created_at AND ?3)",
        params![w.turn, c.job, w.now, c.observed.unwrap_or(w.now)],
        |r| r.get(0),
    )
    .map_err(err)
}

fn suppressed(db: &Connection, b: &Batch, c: &Candidate, digest: &str) -> Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM forgotten_facts WHERE project_id=?1 AND fact_key=?3 AND digest=?4
        AND (department_id IS ?2 OR (?2 IS NULL AND department_id=(
           SELECT actor_snapshot->>'$.department.id' FROM jobs WHERE job_id=?5))))",
        params![b.project, c.department, c.key, digest,c.job],
        |r| r.get(0),
    )
    .map_err(err)
}

fn save(tx: &Transaction<'_>, w: Write<'_>, b: &Batch, c: &Candidate) -> Result<bool> {
    let digest = hash(&json!([c.key, c.content]));
    let digest = &digest[7..];
    if suppressed(tx, b, c, digest)? {
        return Ok(false);
    }
    if c.origin == "user" && !c.correction && dispute(tx, w, b, c, digest)? {
        return Ok(true);
    }
    let observed = c.observed.unwrap_or(w.now);
    let expiry = matches!(c.category, "fact" | "preference" | "lesson")
        .then(|| observed.saturating_add(TTL));
    if expiry.is_some_and(|end| end <= w.now) {
        return Ok(false);
    }
    let id = upsert(tx, w, b, c, digest, expiry)?;
    let Some(id) = id else { return Ok(false) };
    link(tx, w, b, c, &id, observed)?;
    Ok(true)
}

// Never replace one explicit choice with a different value inferred to be a correction.
fn dispute(
    tx: &Transaction<'_>,
    w: Write<'_>,
    b: &Batch,
    c: &Candidate,
    digest: &str,
) -> Result<bool> {
    tx.execute(
        "UPDATE memory_entries SET state='disputed',revision=? WHERE project_id=?
        AND department_id IS ? AND fact_key=? AND digest<>? AND origin='user'
        AND revision<=? AND pinned=0 AND state='active' AND authority='default'
        AND (expires_at IS NULL OR expires_at>?)",
        params![
            w.revision + 1,
            b.project,
            c.department,
            c.key,
            digest,
            b.policy["revision"],
            w.now
        ],
    )
    .map(|n| n == 1)
    .map_err(err)
}

fn upsert(
    tx: &Transaction<'_>,
    w: Write<'_>,
    b: &Batch,
    c: &Candidate,
    digest: &str,
    expiry: Option<i64>,
) -> Result<Option<String>> {
    let old: Option<(String, String, bool)> = tx
        .query_row(
            "SELECT entry_id,digest,
        pinned=0 AND state='active' AND origin=?4 AND authority='default' AND revision<=?5
        FROM memory_entries WHERE project_id=?1 AND department_id IS ?2 AND fact_key=?3
        AND (expires_at IS NULL OR expires_at>?6)",
            params![
                b.project,
                c.department,
                c.key,
                c.origin,
                b.policy["revision"],
                w.now
            ],
            |r| r.try_into(),
        )
        .optional()
        .map_err(err)?;
    if let Some((id, old_digest, editable)) = old {
        if !editable || (old_digest != digest && !c.correction) {
            return Ok(None);
        }
        if old_digest != digest {
            tx.execute("DELETE FROM memory_sources WHERE entry_id=?", [&id])
                .map_err(err)?;
        }
        tx.execute(
            "UPDATE memory_entries SET content=?,digest=?,revision=?,updated_at=?,expires_at=?
            WHERE entry_id=?",
            params![c.content, digest, w.revision + 1, w.now, expiry, id],
        )
        .map_err(err)?;
        return Ok(Some(id));
    }
    prune(tx, &b.project, c.department.as_deref(), w.now)?;
    tx.query_row(
        "INSERT INTO memory_entries(project_id,department_id,fact_key,category,authority,
        origin,content,digest,pinned,state,revision,updated_at,expires_at)
        SELECT ?1,?2,?3,?4,'default',?5,?6,?7,0,'active',?8,?9,?10
        WHERE (SELECT count(*) FROM memory_entries WHERE project_id=?1 AND department_id IS ?2)<200
        RETURNING entry_id",
        params![
            b.project,
            c.department,
            c.key,
            c.category,
            c.origin,
            c.content,
            digest,
            w.revision + 1,
            w.now,
            expiry
        ],
        |r| r.get(0),
    )
    .optional()
    .map_err(err)
}

fn link(
    tx: &Transaction<'_>,
    w: Write<'_>,
    b: &Batch,
    c: &Candidate,
    id: &str,
    observed: i64,
) -> Result<()> {
    let source = hash(&json!([b.task, w.turn, c.job, c.evidence, c.key]));
    tx.execute(
        "INSERT INTO memory_sources VALUES(?,?,?,?,?,?,?,?)",
        params![
            id,
            &source[7..],
            b.project,
            b.task,
            w.turn,
            c.job,
            c.evidence,
            observed
        ],
    )
    .map_err(err)?;
    tx.execute(
        "DELETE FROM memory_sources WHERE entry_id=?1 AND rowid NOT IN
        (SELECT rowid FROM memory_sources WHERE entry_id=?1 ORDER BY rowid DESC LIMIT 4)",
        [id],
    )
    .map_err(err)?;
    Ok(())
}

pub(super) fn prune(
    tx: &Transaction<'_>,
    project: &str,
    dept: Option<&str>,
    now: i64,
) -> Result<()> {
    tx.execute(
        "DELETE FROM memory_entries WHERE project_id=? AND department_id IS ? AND expires_at<=?",
        params![project, dept, now],
    )
    .map_err(err)?;
    Ok(())
}
