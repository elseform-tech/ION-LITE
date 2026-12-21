//! Offline, native-host inspection before a checkpoint. Call only after the
//! operator has stopped the workers. An observation never proves who wrote a
//! file, supplies a missing reply, or authorizes another dispatch.
use super::*;
use rustix::fs::{Mode as FileMode, OFlags, open, openat};

/// Verify the journal before revealing local review candidates. The profile
/// owner stays locked throughout the session. Recheck on the final write.
pub fn recover_pending(profile: &mut Profile, head: &Head, now: i64) -> Result<Vec<Value>> {
    let db = &profile.db;
    let (dir, _) = rollback::activation(db)?;
    let lab = dir.ancestors().nth(3).ok_or(HOLD)?;
    let _guard = deletion::verified(db, &lab.join("journal"), head, true)?;
    if lab.join("recovery").try_exists().map_err(err)? {
        return Err(HOLD.into());
    }
    profile.recover(now)?;
    let mut stmt=profile.db.prepare(
        "SELECT json_object('id',o.operation_id,'title',substr(c.title,1,80),'workspace',p.workspace_path,
         'ended',o.ended_at,'jobs',(SELECT count(*) FROM jobs WHERE turn_id=o.turn_id AND dispatch_id=o.operation_id))
         FROM operations o JOIN turns t USING(task_id,turn_id) JOIN tasks c USING(task_id)
         JOIN projects p USING(project_id)
         WHERE o.state='unknown' AND o.result IS NULL AND o.reconciliation IS NULL
           AND o.principal_key='chief' AND o.tool_name='ion_dispatch' AND t.origin='native'
           AND t.phase='terminal' AND o.ended_at IS NOT NULL
         ORDER BY o.ended_at,o.operation_id LIMIT 21").map_err(err)?;
    stmt.query_map([], |r| r.get(0))
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)
}

/// The host must present the selected destination and digest for local review.
/// The model, renderer and MCP server cannot supply a serialized observation.
#[derive(PartialEq)]
pub struct Observation {
    operation: String,
    file: String,
    context: Value,
    manifest: Value,
    stamp: Value,
}

impl Observation {
    /// None means this observation explicitly checked for an absent destination.
    pub fn digest(&self) -> Option<&str> {
        self.manifest["content"].as_str()
    }
}

fn context(db: &Connection, operation: &str) -> Result<Value> {
    db.query_row("SELECT json_object('turn',o.turn_id,'task',o.task_id,'args',o.args_digest,
        'project',p.project_id,'workspace',p.workspace_path,'epoch',admission_epoch,
        'generation',generation_id,'revision',revision,'lineage',profile_id,
        'logical',logical_id,'operation',operation_id,'ended',o.ended_at,
        'jobs',json((SELECT json_group_array(json_array(job_id,seq,actor_key,status,kind,access,integration) ORDER BY seq)
           FROM jobs WHERE turn_id=o.turn_id AND dispatch_id=o.operation_id)))
      FROM operations o JOIN turns t USING(task_id,turn_id) JOIN tasks USING(task_id)
      JOIN projects p USING(project_id) CROSS JOIN profile
      WHERE operation_id=? AND o.state='unknown' AND result IS NULL
        AND principal_key='chief' AND tool_name='ion_dispatch' AND t.origin='native'
        AND t.phase='terminal' AND o.ended_at IS NOT NULL
        AND EXISTS(SELECT 1 FROM jobs WHERE turn_id=o.turn_id AND dispatch_id=o.operation_id)
        AND NOT EXISTS(SELECT 1 FROM jobs WHERE turn_id=o.turn_id AND dispatch_id=o.operation_id AND
          (status IN ('queued','running','waiting') OR integration IN ('staged','checking','recovery')))",
      [operation],|r|r.get(0)).map_err(|_|HOLD.into())
}

// A journal replay may rotate the epoch and change the revision. The original
// principals, operation, turn, workspace and ordered children must still match.
fn binding(context: &Value) -> String {
    hash(&json!([
        context["lineage"],
        context["project"],
        context["workspace"],
        context["task"],
        context["turn"],
        context["operation"],
        context["logical"],
        context["args"],
        context["ended"],
        context["jobs"]
    ]))
}

fn stamp(workspace: &fs::Metadata, file: &fs::Metadata) -> Value {
    json!([
        workspace.dev(),
        workspace.ino(),
        file.dev(),
        file.ino(),
        file.len(),
        file.nlink(),
        file.ctime(),
        file.ctime_nsec()
    ])
}

fn absent_stamp(dir: &fs::Metadata) -> Value {
    json!([
        dir.dev(),
        dir.ino(),
        "absent",
        dir.ctime(),
        dir.ctime_nsec()
    ])
}

fn check_path(path: &Path, file: &str, expected: &Value) -> Result<()> {
    let dir = path.symlink_metadata().map_err(err)?;
    let actual = match path.join(file).symlink_metadata() {
        Ok(target) if target.is_file() => stamp(&dir, &target),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => absent_stamp(&dir),
        _ => return Err(HOLD.into()),
    };
    if !dir.is_dir() || actual != *expected {
        return Err(HOLD.into());
    }
    Ok(())
}

#[test]
fn recovery_rechecks_the_file_after_hashing() -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let dir = std::env::temp_dir().join(format!("ion-inspection-{}", std::process::id()));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(err)?;
    let file = dir.join("output");
    fs::write(&file, "saved").map_err(err)?;
    let expected = stamp(
        &dir.metadata().map_err(err)?,
        &file.metadata().map_err(err)?,
    );
    check_path(&dir, "output", &expected)?;
    fs::rename(&file, dir.join("held")).map_err(err)?;
    fs::write(&file, "saved").map_err(err)?;
    let replaced = check_path(&dir, "output", &expected);
    fs::remove_dir_all(&dir).map_err(err)?;
    assert!(replaced.is_err());
    Ok(())
}

/// Inspect one explicitly selected regular file in a private rehearsal workspace.
pub fn inspect(profile: &Profile, head: &Head, operation: &str, file: &str) -> Result<Observation> {
    observe(profile, head, operation, file, false)
}

/// Absence must be requested explicitly. A missing file never satisfies inspect().
pub fn inspect_absence(
    profile: &Profile,
    head: &Head,
    operation: &str,
    file: &str,
) -> Result<Observation> {
    observe(profile, head, operation, file, true)
}

fn observe(
    profile: &Profile,
    head: &Head,
    operation: &str,
    file: &str,
    absent: bool,
) -> Result<Observation> {
    let db = &profile.db;
    let (dir, _) = rollback::activation(db)?;
    let lab = dir.ancestors().nth(3).ok_or(HOLD)?;
    private_dir(lab)?;
    let context = context(db, operation)?;
    db.query_row(
        "SELECT 1 FROM operations WHERE operation_id=? AND reconciliation IS NULL",
        [operation],
        |_| Ok(()),
    )
    .map_err(|_| HOLD)?;
    let path = Path::new(context["workspace"].as_str().ok_or(HOLD)?);
    let uid = rustix::process::geteuid().as_raw();
    if path.parent() != Some(lab)
        || path.canonicalize().map_err(err)? != path
        || ["profile", "journal", "recovery"].iter().any(|name| {
            path.file_name()
                .is_some_and(|x| x.eq_ignore_ascii_case(name))
        })
        || lab.metadata().map_err(err)?.uid() != uid
        || context["lineage"] != head.lineage
        || file.is_empty()
        || file.starts_with('.')
        || file.contains(['/', '\\'])
        || file.chars().any(char::is_control)
    {
        return Err(HOLD.into());
    }
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let parent = File::from(open(path, flags | OFlags::DIRECTORY, FileMode::empty()).map_err(err)?);
    let workspace = parent.metadata().map_err(err)?;
    if workspace.uid() != uid {
        return Err(HOLD.into());
    }
    let (stamp, destination, content) = if absent {
        use rustix::fs::{AtFlags, statat};
        if !matches!(
            statat(&parent, file, AtFlags::SYMLINK_NOFOLLOW),
            Err(rustix::io::Errno::NOENT)
        ) {
            return Err(HOLD.into());
        }
        (
            absent_stamp(&workspace),
            hash(&json!([workspace.dev(), workspace.ino(), file, "absent"])),
            Value::Null,
        )
    } else {
        if !path.join(file).symlink_metadata().map_err(err)?.is_file() {
            return Err(HOLD.into());
        }
        let mut input = File::from(openat(&parent, file, flags, FileMode::empty()).map_err(err)?);
        let meta = input.metadata().map_err(err)?;
        if !meta.is_file()
            || meta.nlink() != 1
            || meta.uid() != uid
            || meta.len() > 32 * 1024 * 1024
        {
            return Err(HOLD.into());
        }
        let mut hasher = Sha256::new();
        if std::io::copy(
            &mut std::io::Read::take(&mut input, meta.len() + 1),
            &mut hasher,
        )
        .map_err(err)?
            != meta.len()
        {
            return Err(HOLD.into());
        }
        (
            stamp(&workspace, &meta),
            hash(&json!([
                workspace.dev(),
                workspace.ino(),
                file,
                meta.dev(),
                meta.ino()
            ])),
            json!(format!("sha256:{:x}", hasher.finalize())),
        )
    };
    check_path(path, file, &stamp)?;
    let manifest = json!({"version":1,"destination":destination,
        "content":content,"context":binding(&context),"source":hash(&json!([context["generation"],context["epoch"],context["revision"],head.sequence,head.digest]))});
    Ok(Observation {
        operation: operation.into(),
        file: file.into(),
        context,
        stamp,
        manifest,
    })
}

/// Explicit local disposition. Persist an unverified observation, never a pass.
pub fn retain_history(profile: &mut Profile, head: &Head, observed: &Observation) -> Result<()> {
    let op = &observed.operation;
    if observe(
        profile,
        head,
        op,
        &observed.file,
        observed.digest().is_none(),
    )? != *observed
    {
        return Err(HOLD.into());
    }
    let tx = profile
        .db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let (dir, _) = rollback::activation(&tx)?;
    let lab = dir.ancestors().nth(3).ok_or(HOLD)?;
    let _guard = deletion::verified(&tx, &lab.join("journal"), head, true)?;
    if context(&tx, op)? != observed.context || lab.join("recovery").try_exists().map_err(err)? {
        return Err(HOLD.into());
    }
    // Compare the opened inode and change time under both locks without
    // holding the SQLite writer across the file read.
    check_path(
        Path::new(observed.context["workspace"].as_str().ok_or(HOLD)?),
        &observed.file,
        &observed.stamp,
    )?;
    let at = i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(err)?
            .as_millis(),
    )
    .map_err(err)?;
    let turn = observed.context["turn"].as_str().ok_or(HOLD)?;
    let actor = format!("local:{}", rustix::process::geteuid().as_raw());
    let digest = hash(&observed.manifest);
    let evidence:String=tx.query_row("INSERT INTO evidence(evidence_id,turn_id,ordinal,stage,check_key,scope_key,input_manifest,input_digest,observed,summary,observed_at)
        SELECT lower(hex(randomblob(16))),?1,coalesce(max(ordinal),0)+1,'checkpoint','recovery.destination',?2,?3,?4,'unverified','Destination observed. Original result unknown.',?5
        FROM evidence WHERE turn_id=?1 AND job_id IS NULL RETURNING evidence_id",
        params![turn,op,observed.manifest,digest,at],|r|r.get(0)).map_err(err)?;
    let receipt = record(
        op,
        &observed.context["args"],
        &actor,
        at,
        &evidence,
        &digest,
        observed.digest().is_some(),
    );
    tx.execute("INSERT INTO turn_events(turn_id,event_seq,event_id,operation_id,kind,actor_key,recorded_at,payload)
        SELECT ?1,coalesce(max(event_seq),0)+1,lower(hex(randomblob(16))),?2,'recovery',?3,?4,?5 FROM turn_events WHERE turn_id=?1",
        params![turn,op,actor,at,receipt]).map_err(err)?;
    if tx.execute("UPDATE operations SET reconciliation=? WHERE operation_id=? AND state='unknown' AND reconciliation IS NULL",
        params![receipt,op]).map_err(err)?!=1
        || tx.execute("UPDATE profile SET revision=revision+1 WHERE singleton=1 AND revision=? AND activated_at IS NOT NULL",
        [observed.context["revision"].as_i64().ok_or(HOLD)?]).map_err(err)?!=1
        || !retained(&tx,op)? {return Err(HOLD.into())}
    tx.commit().map_err(err)
}

fn record(
    op: &str,
    args: &Value,
    actor: &str,
    at: i64,
    evidence: &str,
    digest: &str,
    present: bool,
) -> Value {
    json!({"version":1,"operation":op,"args":args,"inspector":actor,"at":at,
      "observation":if present {"destination_present"} else {"destination_absent"},"disposition":"retain_history","evidence":evidence,"digest":digest})
}

// Capture, checkpoint replay, explicit deletion and duplicate admission all
// require the same linked evidence. Do not inspect live files during replay.
pub(in crate::v3) fn retained(db: &Connection, op: &str) -> Result<bool> {
    let row=db.query_row("SELECT o.args_digest,r.actor_key,r.recorded_at,e.evidence_id,e.input_manifest,e.input_digest,o.reconciliation
        FROM operations o JOIN turns t USING(task_id,turn_id)
        JOIN turn_events r ON r.turn_id=o.turn_id AND r.operation_id=o.operation_id AND r.kind='recovery'
        JOIN evidence e ON e.turn_id=o.turn_id AND e.scope_key=o.operation_id AND e.check_key='recovery.destination'
        WHERE o.operation_id=? AND o.state='unknown' AND o.result IS NULL AND t.origin='native' AND t.phase='terminal'
          AND o.principal_key='chief' AND o.tool_name='ion_dispatch' AND r.job_id IS NULL
          AND r.payload=o.reconciliation AND r.recorded_at>=o.ended_at AND e.observed_at=r.recorded_at
          AND e.stage='checkpoint' AND e.observed='unverified' AND e.job_id IS NULL
          AND NOT EXISTS(SELECT 1 FROM evidence WHERE turn_id=e.turn_id AND supersedes_id=e.evidence_id)
          AND (SELECT count(*) FROM turn_events WHERE turn_id=o.turn_id AND operation_id=o.operation_id AND kind='recovery')=1
          AND (SELECT count(*) FROM evidence WHERE turn_id=o.turn_id AND scope_key=o.operation_id AND check_key='recovery.destination')=1",
        [op], |r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?,r.get::<_,String>(3)?,
            r.get::<_,Value>(4)?,r.get::<_,String>(5)?,r.get::<_,Value>(6)?))).optional().map_err(err)?;
    let Some((args, actor, at, evidence, manifest, digest, saved)) = row else {
        return Ok(false);
    };
    Ok(actor
        .strip_prefix("local:")
        .is_some_and(|v| v.parse::<u32>().is_ok())
        && manifest["version"] == 1
        && manifest.as_object().is_some_and(|v| v.len() == 5)
        && manifest
            .get("content")
            .is_some_and(|v| v.is_null() || v.as_str().is_some_and(custody::digest))
        && ["destination", "source"]
            .iter()
            .all(|&k| manifest[k].as_str().is_some_and(custody::digest))
        && manifest["context"] == binding(&context(db, op)?)
        && hash(&manifest) == digest
        && saved
            == record(
                op,
                &json!(args),
                &actor,
                at,
                &evidence,
                &digest,
                !manifest["content"].is_null(),
            ))
}
