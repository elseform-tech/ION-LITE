//! Offline rehearsal under the caller's exclusive profile lock. Drain workers,
//! revoke grants and use a private directory outside all restorable copies.
//! Persist the returned Head independently before acknowledging deletion.
//! On any mismatch or interrupted append hold activation for manual review.
use super::*;
use crate::ProfileLock;
use rusqlite::TransactionBehavior;
use std::io::Read;

#[derive(Clone, Debug)]
pub struct Head {
    pub lineage: String,
    pub sequence: u64,
    pub digest: String,
}

fn path(dir: &Path) -> Result<PathBuf> {
    let meta = dir.symlink_metadata().map_err(err)?;
    if !meta.is_dir() {
        return Err("Expected journal directory".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err("Restrict journal directory to owner".into());
        }
    }
    Ok(dir.join("deletions.jsonl"))
}

fn lineage(db: &Connection, active: bool) -> Result<String> {
    db.query_row(
        "SELECT profile_id FROM profile WHERE singleton=1 AND (activated_at IS NOT NULL)=?
        AND (SELECT foreign_keys FROM pragma_foreign_keys)=1",
        [active],
        |r| r.get(0),
    )
    .map_err(err)
}

/// Only for first provisioning. A missing journal during recovery is an error.
pub fn initialize(db: &Connection, dir: &Path) -> Result<Head> {
    let lineage = lineage(db, true)?;
    private_file(&path(dir)?, true)?.sync_all().map_err(err)?;
    File::open(dir).and_then(|d| d.sync_all()).map_err(err)?;
    Ok(Head {
        lineage,
        sequence: 0,
        digest: hash(&json!([])),
    })
}

// Fixed wire order: lineage, sequence, deletion ID, target kind, target ID,
// action, prior complete watermark. No transcript or runtime payload.
pub(super) type Entry = (String, u64, String, String, String, String, u64);

pub(super) fn verified(
    db: &Connection,
    dir: &Path,
    head: &Head,
    active: bool,
) -> Result<(ProfileLock, Vec<Entry>)> {
    if lineage(db, active)? != head.lineage {
        return Err("Deletion lineage mismatch".into());
    }
    verified_head(dir, head)
}

pub(super) fn verified_head(dir: &Path, head: &Head) -> Result<(ProfileLock, Vec<Entry>)> {
    let path = path(dir)?;
    let meta = path.symlink_metadata().map_err(err)?;
    if !meta.is_file() {
        return Err("Invalid deletion journal".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 || meta.mode() & 0o077 != 0 {
            return Err("Unsafe deletion journal".into());
        }
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .append(true)
        .open(path)
        .map_err(err)?;
    file.try_lock().map_err(err)?;
    let mut guard = ProfileLock(file);
    let mut raw = String::new();
    guard.0.read_to_string(&mut raw).map_err(err)?;
    let entries = raw
        .lines()
        .map(serde_json::from_str)
        .collect::<serde_json::Result<Vec<Entry>>>()
        .map_err(err)?;
    if (!raw.is_empty() && !raw.ends_with('\n'))
        || entries.len() as u64 != head.sequence
        || !head.sequence.is_multiple_of(2)
        || hash(&json!(entries)) != head.digest
    {
        return Err("Incomplete deletion coverage".into());
    }
    for (i, pair) in entries.as_chunks::<2>().0.iter().enumerate() {
        let n = 2 * i as u64;
        let (line, seq, id, kind, task, action, prior) = &pair[0];
        let mut expected = pair[0].clone();
        expected.1 = n + 2;
        expected.5 = "committed".into();
        if line != &head.lineage
            || *seq != n + 1
            || id.is_empty()
            || kind != "task"
            || task.is_empty()
            || action != "intent"
            || *prior != n
            || pair[1] != expected
        {
            return Err("Ambiguous deletion record".into());
        }
    }
    Ok((guard, entries))
}

pub(super) fn check_operations(db: &Connection, task: Option<&str>) -> Result<()> {
    let sql =
        "SELECT operation_id,state FROM operations WHERE state IN ('admitted','running','unknown')";
    let mut stmt = match task {
        Some(_) => db.prepare(&format!("{sql} AND task_id=?")),
        None => db.prepare(sql),
    }
    .map_err(err)?;
    let mut rows = stmt.query(rusqlite::params_from_iter(task)).map_err(err)?;
    while let Some(row) = rows.next().map_err(err)? {
        let retained = match row.get::<_, String>(1).map_err(err)?.as_str() {
            #[cfg(all(unix, any(debug_assertions, feature = "recovery-package")))]
            "unknown" => {
                super::recovery::inspection::retained(db, &row.get::<_, String>(0).map_err(err)?)?
            }
            _ => false,
        };
        if !retained {
            return Err("Reconcile outstanding work before deletion or checkpoint".into());
        }
    }
    Ok(())
}

fn check_drained(db: &Connection, task: &str) -> Result<()> {
    check_operations(db, Some(task))?;
    let blocked:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM turns WHERE task_id=?1 AND phase!='terminal')
        OR EXISTS(SELECT 1 FROM jobs JOIN turns USING(turn_id) WHERE task_id=?1 AND
        (status IN ('queued','running','waiting') OR integration IN ('staged','checking','recovery')))",[task],|r|r.get(0)).map_err(err)?;
    if blocked {
        return Err("Reconcile outstanding work before deletion".into());
    }
    Ok(())
}

fn remove(db: &Connection, task: &str) -> Result<usize> {
    // Only clear origins explicitly linked to this chat. Unknown promotion
    // formats require review instead of clearing unrelated roster keys.
    let mut stmt = db
        .prepare(
            "SELECT project_id,payload FROM turn_events JOIN turns USING(turn_id)
        JOIN tasks USING(task_id) WHERE task_id=? AND kind='promotion'",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map([task], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Value>(1)?))
        })
        .map_err(err)?;
    for row in rows {
        let (project, payload) = row.map_err(err)?;
        for mapping in payload["mappings"]
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or("Unknown promotion mapping")?
        {
            let sql = match mapping["kind"].as_str() {
                Some("member") => {
                    "UPDATE members SET promotion_key=NULL WHERE project_id=? AND member_id=?"
                }
                Some("department") => {
                    "UPDATE departments SET promotion_key=NULL WHERE project_id=? AND department_id=?"
                }
                _ => return Err("Unknown promotion target".into()),
            };
            db.execute(
                sql,
                params![
                    project,
                    mapping["permanentId"]
                        .as_str()
                        .ok_or("Missing promotion target")?
                ],
            )
            .map_err(err)?;
        }
    }
    db.execute("DELETE FROM tasks WHERE task_id=?", [task])
        .map_err(err)
}

fn append(file: &mut File, entry: &Entry) -> Result<()> {
    writeln!(file, "{}", json!(entry))
        .and_then(|_| file.sync_all())
        .map_err(err)
}

pub fn delete_task(db: &mut Connection, dir: &Path, head: &Head, task: &str) -> Result<Head> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let (mut guard, mut entries) = verified(&tx, dir, head, true)?;
    let id = tx
        .query_row(
            "SELECT lower(hex(randomblob(16))) FROM tasks WHERE task_id=?",
            [task],
            |r| r.get(0),
        )
        .map_err(err)?;
    check_drained(&tx, task)?;
    let mut entry: Entry = (
        head.lineage.clone(),
        head.sequence + 1,
        id,
        "task".into(),
        task.into(),
        "intent".into(),
        head.sequence,
    );
    append(&mut guard.0, &entry)?;
    entries.push(entry.clone());
    if remove(&tx, task)? != 1 {
        return Err("Missing deletion target".into());
    }
    tx.execute_batch(
        "UPDATE profile SET admission_epoch=lower(hex(randomblob(16))),
        first_write_revision=coalesce(first_write_revision,revision+1),revision=revision+1",
    )
    .map_err(err)?;
    tx.commit().map_err(err)?;
    entry.1 += 1;
    entry.5 = "committed".into();
    append(&mut guard.0, &entry)?;
    entries.push(entry);
    Ok(Head {
        lineage: head.lineage.clone(),
        sequence: head.sequence + 2,
        digest: hash(&json!(entries)),
    })
}

/// Caller supplies a verified snapshot watermark and a separate, inactive copy.
/// Never activate here. The caller must still check effects and verify the copy.
pub fn replay(db: &mut Connection, dir: &Path, head: &Head, watermark: u64) -> Result<()> {
    replay_locked(db, dir, head, watermark, None).map(drop)
}

/// Keep the returned journal lock through validation. Recheck before each subsequent read.
#[cfg(any(test, all(unix, any(debug_assertions, feature = "recovery-package"))))]
pub(super) fn replay_proven(
    db: &mut Connection,
    dir: &Path,
    head: &Head,
    captured: &Head,
) -> Result<ProfileLock> {
    replay_locked(db, dir, head, captured.sequence, Some(captured))
}

fn replay_locked(
    db: &mut Connection,
    dir: &Path,
    head: &Head,
    watermark: u64,
    captured: Option<&Head>,
) -> Result<ProfileLock> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let (guard, entries) = verified(&tx, dir, head, false)?;
    if watermark > head.sequence || !watermark.is_multiple_of(2) {
        return Err("Invalid snapshot watermark".into());
    }
    let (prefix, later) = entries.split_at(watermark as usize);
    if let Some(captured) = captured
        && (captured.lineage != head.lineage || captured.digest != hash(&json!(prefix)))
    {
        return Err("Snapshot deletion history diverged".into());
    }
    for entry in later.iter().skip(1).step_by(2) {
        check_drained(&tx, &entry.4)?;
        remove(&tx, &entry.4)?;
    }
    tx.execute_batch(
        "UPDATE profile SET admission_epoch=lower(hex(randomblob(16))),revision=revision+1;
        UPDATE sessions SET state='inactive' WHERE state='current'",
    )
    .map_err(err)?;
    {
        let mut exists = tx
            .prepare("SELECT 1 FROM tasks WHERE task_id=?")
            .map_err(err)?;
        for entry in entries.iter().skip(1).step_by(2) {
            if exists.exists([&entry.4]).map_err(err)? {
                return Err("Snapshot contradicts deletion watermark".into());
            }
        }
    }
    tx.commit().map_err(err)?;
    Ok(guard)
}

#[cfg(unix)]
#[test]
fn journal_guard_releases_despite_inherited_descriptor() -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ion-journal-lock-{nonce}"));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(err)?;
    let journal = path(&dir)?;
    private_file(&journal, true)?;
    let head = Head {
        lineage: "local".into(),
        sequence: 0,
        digest: hash(&json!([])),
    };
    let (guard, _) = verified_head(&dir, &head)?;
    // Like a fork before exec, this shares the owner's open file description.
    let inherited = guard.0.try_clone().map_err(err)?;
    assert!(verified_head(&dir, &head).is_err());
    drop(guard);
    let (next, _) = verified_head(&dir, &head)?;
    drop(inherited);
    assert!(verified_head(&dir, &head).is_err());
    drop(next);
    fs::remove_file(journal).map_err(err)?;
    fs::remove_dir(dir).map_err(err)
}

#[test]
fn deletion_after_backup() -> Result<()> {
    let mut live = Connection::open_in_memory().map_err(err)?;
    live.execute_batch("PRAGMA foreign_keys=ON").map_err(err)?;
    live.execute_batch(include_str!("../../migrations/003.sql"))
        .map_err(err)?;
    live.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at,activated_at)
      VALUES(1,'local','g1',0,'epoch','fresh',0,1);
      INSERT INTO projects VALUES('p',1,0,'/work','key','Sample','auto',3,2,'{}',NULL,NULL);
      INSERT INTO tasks(task_id,project_id,position,title,archived,pinned,defaults)
      VALUES('a','p',0,'private',0,0,'{}'),('b','p',1,'keep',0,0,'{}');
      INSERT INTO turns(turn_id,task_id,seq,prompt,recipients,limits,access,route,routing,phase,outcome,review_requirement,review_state,verification_policy,origin)
      VALUES('r','a',1,'private','{}','{}','approval','legacy','{}','terminal','done','none','none','{}','sqlite2');
      INSERT INTO departments VALUES('p','d',0,'team','team','purpose',NULL,NULL,'origin');
      INSERT INTO turn_events(turn_id,event_seq,event_id,kind,actor_key,payload)
      VALUES('r',1,'e','promotion','chief','{\"version\":1,\"mappings\":[{\"kind\":\"department\",\"permanentId\":\"d\"}]}')").map_err(err)?;
    let dir = std::env::temp_dir().join(format!(
        "ion-delete-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&dir).map_err(err)?;
    let before = initialize(&live, &dir)?;
    let mut restored = Connection::open_in_memory().map_err(err)?;
    rusqlite::backup::Backup::new(&live, &mut restored)
        .map_err(err)?
        .step(-1)
        .map_err(err)?;
    restored
        .execute_batch(
            "PRAGMA foreign_keys=ON; UPDATE profile SET activated_at=NULL,generation_id='g2'",
        )
        .map_err(err)?;
    let head = delete_task(&mut live, &dir, &before, "a")?;
    let journal = path(&dir)?;
    let bytes = fs::read_to_string(&journal).map_err(err)?;
    assert!(!bytes.contains("private"));
    fs::remove_file(&journal).map_err(err)?;
    assert!(replay(&mut restored, &dir, &head, 0).is_err());
    let mut f = private_file(&journal, true)?;
    writeln!(f, "{}", bytes.lines().next().unwrap()).map_err(err)?;
    assert!(replay(&mut restored, &dir, &head, 0).is_err());
    fs::write(&journal, &bytes).map_err(err)?;
    assert!(replay(&mut restored, &dir, &head, 2).is_err());
    assert!(replay_proven(&mut restored, &dir, &head, &head).is_err());
    let preview = replay_proven(&mut restored, &dir, &head, &before)?;
    assert!(verified(&live, &dir, &head, true).is_err());
    drop(preview);
    for db in [&live, &restored] {
        assert!(db.query_row("SELECT admission_epoch!='epoch' AND (SELECT group_concat(task_id) FROM tasks)='b'
        AND NOT EXISTS(SELECT 1 FROM turn_events) AND (SELECT promotion_key IS NULL FROM departments) FROM profile",[],|r|r.get::<_,bool>(0)).map_err(err)?);
    }
    let latest = delete_task(&mut live, &dir, &head, "b")?;
    let mut fork = verified(&live, &dir, &latest, true)?.1;
    fork[0].2 = "alternate".into();
    fork[1].2 = "alternate".into();
    let forked = Head {
        digest: hash(&json!(&fork[..2])),
        ..head.clone()
    };
    assert!(replay_proven(&mut restored, &dir, &latest, &forked).is_err());
    let foreign = Head {
        lineage: "other".into(),
        ..head.clone()
    };
    assert!(replay_proven(&mut restored, &dir, &latest, &foreign).is_err());
    assert!(replay_proven(&mut restored, &dir, &head, &head).is_err());
    assert_eq!(
        restored
            .query_row("SELECT count(*) FROM tasks", [], |r| r.get::<_, usize>(0))
            .map_err(err)?,
        1
    );
    let preview = replay_proven(&mut restored, &dir, &latest, &head)?;
    assert_eq!(
        restored
            .query_row("SELECT count(*) FROM tasks", [], |r| r.get::<_, usize>(0))
            .map_err(err)?,
        0
    );
    drop(preview);
    fs::remove_dir_all(dir).map_err(err)
}
