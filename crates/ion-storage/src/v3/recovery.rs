//! Offline recovery for frozen imports. The caller retains the proof digest
//! and the latest journal head independently. Neither is trusted from the backup.
use super::{
    deletion::Head,
    desktop_profile::{Profile, inventory},
    *,
};
use rusqlite::{
    OpenFlags,
    backup::{Backup, StepResult},
};
use std::os::unix::fs::MetadataExt;

pub mod custody;
pub mod inspection;
#[cfg(test)]
mod local_tests;

const SNAPSHOT: &str = "history.sqlite3";
const PROOF: &str = "checkpoint.json";
const PAIR: &str = "restore.id";
const HOLD: &str =
    "Recovery evidence is incomplete. Keep the original and recovery files together.";
const TABLES: &[&str] = &[
    "profile",
    "projects",
    "departments",
    "members",
    "tasks",
    "sessions",
    "turns",
    "submissions",
    "operations",
    "jobs",
    "job_dependencies",
    "evidence",
    "turn_events",
];

fn private_dir(dir: &Path) -> Result<()> {
    let m = dir.symlink_metadata().map_err(err)?;
    if !m.is_dir() || m.mode() & 0o7777 != 0o700 || dir.canonicalize().map_err(err)? != dir {
        return Err(HOLD.into());
    }
    Ok(())
}

fn copy(from: &Connection, to: &mut Connection) -> Result<()> {
    match Backup::new(from, to).map_err(err)?.step(-1).map_err(err)? {
        StepResult::Done => Ok(()),
        _ => Err("Busy or incomplete SQLite snapshot".into()),
    }
}

fn identity(db: &Connection) -> Result<Value> {
    let expected = Connection::open_in_memory().map_err(err)?;
    expected
        .execute_batch(include_str!("../../migrations/003.sql"))
        .map_err(err)?;
    if source::schema(db)? != source::schema(&expected)? {
        return Err(HOLD.into());
    }
    deletion::check_operations(db, None)?;
    db.query_row(
        "SELECT json_array(profile_id,generation_id,revision,source_digest,activated_at)
        FROM profile WHERE singleton=1 AND revision>0 AND first_write_revision=1
        AND activated_at IS NOT NULL AND source_kind IN ('electron','sqlite1','sqlite2')
        AND (SELECT user_version FROM pragma_user_version)=3
        AND (SELECT integrity_check FROM pragma_integrity_check)='ok'
        AND NOT EXISTS(SELECT 1 FROM pragma_foreign_key_check)
        AND NOT EXISTS(SELECT 1 FROM turns WHERE phase!='terminal')
        AND NOT EXISTS(SELECT 1 FROM jobs WHERE status IN ('queued','running','waiting')
            OR integration IN ('staged','checking','recovery'))",
        [],
        |r| r.get(0),
    )
    .map_err(|_| {
        "Reconcile outstanding work and check the migrated database before recovery.".into()
    })
}

fn seconds(t: SystemTime) -> Result<u64> {
    Ok(t.duration_since(UNIX_EPOCH).map_err(err)?.as_secs())
}

/// One checkpoint per disposable lab. Never replace a prior snapshot or its proof.
/// Both profile locks are held by the caller. The shared journal lock spans capture.
pub fn capture(
    profile: &Profile,
    original: Source<'_>,
    head: &Head,
    expires: SystemTime,
) -> Result<String> {
    let db = &profile.db;
    let path = Path::new(db.path().ok_or(HOLD)?);
    let dir = path.parent().ok_or(HOLD)?;
    let root = dir.ancestors().nth(2).ok_or(HOLD)?;
    let lab = root.parent().ok_or(HOLD)?;
    private_dir(lab)?;
    let journal = lab.join("journal");
    private_dir(&journal)?;
    let expiry = seconds(expires)?;
    if expiry <= seconds(SystemTime::now())? || !db.is_autocommit() {
        return Err(HOLD.into());
    }
    let tx = db.unchecked_transaction().map_err(err)?;
    let (_guard, entries) = deletion::verified(&tx, &journal, head, true)?;
    let id = identity(&tx)?;
    let (_, manifest) = rollback::activation(&tx)?;
    let (Source::Electron(input) | Source::Sqlite(input)) = original else {
        return Err(HOLD.into());
    };
    if input.canonicalize().map_err(err)? != input
        || manifest["source_path_digest"]
            != format!(
                "sha256:{:x}",
                Sha256::digest(input.as_os_str().as_encoded_bytes())
            )
        || manifest["file_seals"]["source"] != source::file_digest(input)?
    {
        return Err(HOLD.into());
    }
    for item in entries.iter().skip(1).step_by(2) {
        if tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM tasks WHERE task_id=?)",
                [&item.4],
                |r| r.get::<_, bool>(0),
            )
            .map_err(err)?
        {
            return Err(HOLD.into());
        }
    }
    let mut digest = String::new();
    rollback::publish(&tx, &lab.join("recovery"), |archive| {
        let snapshot = archive.join(SNAPSHOT);
        let file = private_file(&snapshot, true)?;
        let mut frozen = Connection::open_with_flags(
            &snapshot,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(err)?;
        copy(&tx, &mut frozen)?;
        frozen.close().map_err(|(_, e)| err(e))?;
        file.sync_all().map_err(err)?;
        let check = source::readonly(&snapshot)?;
        if identity(&check)? != id {
            return Err(HOLD.into());
        }
        rollback::same_rows(&tx, &check, TABLES)?;
        if manifest["file_seals"]["source"] != source::file_digest(input)? {
            return Err(HOLD.into());
        }
        activation::verify_witness(&tx, root, &manifest)?;
        let proof = json!({"version":1,"identity":id,"digest":source::file_digest(&snapshot)?,
        "watermark":head.sequence,"prefix":head.digest,"expires":expiry});
        let mut record = private_file(&archive.join(PROOF), true)?;
        record
            .write_all(proof.to_string().as_bytes())
            .map_err(err)?;
        record.sync_all().map_err(err)?;
        digest = hash(&proof);
        Ok(())
    })?;
    Ok(digest)
}

/// No provider, commands, executable bindings or writer handle are exposed.
pub struct Preview {
    db: Connection,
    journal: PathBuf,
    head: Head,
    expires: u64,
}
impl Preview {
    // An idle window must never prevent deletion. Recheck coverage under lock
    // for each read, and discard the result if the proof expired mid-query.
    fn read(&self, query: impl FnOnce(&Connection) -> Result<Value>) -> Result<Value> {
        if self.expires <= seconds(SystemTime::now())? {
            return Err(HOLD.into());
        }
        let (_guard, _) = deletion::verified(&self.db, &self.journal, &self.head, false)?;
        let value = query(&self.db)?;
        if self.expires <= seconds(SystemTime::now())? {
            return Err(HOLD.into());
        }
        Ok(value)
    }
    pub fn history(&self) -> Result<Value> {
        self.read(desktop_read::load)
    }
    pub fn overview(&self) -> Result<Value> {
        self.read(desktop_read::overview)
    }
    pub fn chat(&self, project: &str, task: &str, before: Option<i64>) -> Result<Value> {
        self.read(|db| desktop_read::chat(db, project, task, before))
    }
}

/// Materialize only a verified copy. No current profile or original runtime is
/// needed, so this also works when the active database has been lost.
pub fn open(lab: &Path, trusted: &str, head: &Head) -> Result<Preview> {
    materialize(lab, trusted, head).map(|(preview, _, _)| preview)
}

fn materialize(
    lab: &Path,
    trusted: &str,
    head: &Head,
) -> Result<(Preview, crate::ProfileLock, i64)> {
    let journal = lab.join("journal");
    let archive = lab.join("recovery");
    for dir in [lab, &journal, &archive] {
        private_dir(dir)?;
    }
    inventory(&archive, &[SNAPSHOT, PROOF], &[])?;
    let record = archive.join(PROOF);
    let snapshot = archive.join(SNAPSHOT);
    for path in [&record, &snapshot] {
        let m = path.symlink_metadata().map_err(err)?;
        if !m.is_file() || m.nlink() != 1 || m.mode() & 0o077 != 0 {
            return Err(HOLD.into());
        }
    }
    if record.metadata().map_err(err)?.len() > 4096 {
        return Err(HOLD.into());
    }
    let bytes = fs::read(record).map_err(err)?;
    if format!("sha256:{:x}", Sha256::digest(&bytes)) != trusted {
        return Err(HOLD.into());
    }
    let proof: Value = serde_json::from_slice(&bytes).map_err(err)?;
    if proof["version"] != 1
        || proof["expires"].as_u64().ok_or(HOLD)? <= seconds(SystemTime::now())?
        || proof["digest"] != source::file_digest(&snapshot)?
    {
        return Err(HOLD.into());
    }
    let disk = source::readonly(&snapshot)?;
    let mut db = Connection::open_in_memory().map_err(err)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA temp_store=MEMORY")
        .map_err(err)?;
    copy(&disk, &mut db)?;
    let id = identity(&db)?;
    if id != proof["identity"] || proof["digest"] != source::file_digest(&snapshot)? {
        return Err(HOLD.into());
    }
    let captured = Head {
        lineage: id[0].as_str().ok_or(HOLD)?.to_owned(),
        sequence: proof["watermark"].as_u64().ok_or(HOLD)?,
        digest: proof["prefix"].as_str().ok_or(HOLD)?.to_owned(),
    };
    db.execute("UPDATE profile SET activated_at=NULL", [])
        .map_err(err)?;
    let guard = deletion::replay_proven(&mut db, &journal, head, &captured)?;
    db.execute_batch("PRAGMA query_only=ON").map_err(err)?;
    db.query_row(
        "SELECT 1 FROM profile WHERE activated_at IS NULL
      AND NOT EXISTS(SELECT 1 FROM sessions WHERE state='current')
      AND NOT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
        [],
        |_| Ok(()),
    )
    .map_err(err)?;
    // Each proven deletion is one transaction. Other writes after capture cannot
    // be reconstructed, so a writer must compare this with the surviving witness.
    let covered = id[2]
        .as_i64()
        .ok_or(HOLD)?
        .checked_add(((head.sequence - captured.sequence) / 2) as i64)
        .ok_or(HOLD)?;
    Ok((
        Preview {
            db,
            journal,
            head: head.clone(),
            expires: proof["expires"].as_u64().ok_or(HOLD)?,
        },
        guard,
        covered,
    ))
}

/// Offline metadata edits only. No raw database, runtime or submission handle.
pub struct RecoveryWriter {
    profile: Profile,
}

impl RecoveryWriter {
    pub fn history(&self) -> Result<Value> {
        let tx = self.profile.db.unchecked_transaction().map_err(err)?;
        self.profile.review.as_ref().ok_or(HOLD)?.verify(&tx)?;
        desktop_read::load(&tx)
    }
    pub fn edit_chat(&mut self, project: &str, task: &Value) -> Result<()> {
        self.profile.edit_chat(project, task)
    }
}

/// A pinned desktop view of the committed metadata generation. The journal
/// and both profile locks remain held through the last page read.
pub fn offline(lab: &Path, custody: &Path) -> Result<Profile> {
    pin(reopen_with_custody(lab, custody)?.profile)
}

/// Pin only after startup has settled any interrupted reviewed submission.
pub fn pin(profile: Profile) -> Result<Profile> {
    profile
        .db
        .execute_batch("PRAGMA query_only=ON; BEGIN")
        .map_err(err)?;
    profile.review.as_ref().ok_or(HOLD)?.verify(&profile.db)?;
    Ok(profile)
}

/// Session setup may take seconds. Recheck the approved request just before
/// ACP delivery without holding a SQLite transaction across the provider call.
pub fn verify_delivery(profile: &Profile, turn: &str, prompt: &str) -> Result<()> {
    let review = profile
        .review
        .as_ref()
        .filter(|r| r.workspace.is_some())
        .ok_or(HOLD)?;
    let tx = profile.db.unchecked_transaction().map_err(err)?;
    review.verify(&tx)?;
    tx.query_row(
        "SELECT 1 FROM turns JOIN submissions USING(turn_id,task_id) CROSS JOIN profile
        WHERE turn_id=? AND prompt=? AND phase='running' AND route='coordinator'
        AND instr(client_operation_id,admission_epoch||':')=1",
        [turn, prompt],
        |_| Ok(()),
    )
    .map_err(|_| HOLD.into())
}

/// Restore only a lost main file. The owner lock, generation lock, sealed
/// selector and independent revision witness must all have survived. Explicit
/// retry may finish an exact, inactive publication with no outstanding journals.
#[cfg(test)]
pub(super) fn restore(lab: &Path, trusted: &str, head: &Head) -> Result<RecoveryWriter> {
    writer(lab, trusted, head, Mode::Restore, None)
}
#[cfg(test)]
fn reopen(lab: &Path, trusted: &str, head: &Head) -> Result<RecoveryWriter> {
    writer(lab, trusted, head, Mode::Metadata, None)
}

/// Bind the recovered generation before its first commit. A failed commit
/// may leave custody ahead, which requires inspection rather than a retry.
pub fn restore_with_custody(lab: &Path, custody: &Path) -> Result<RecoveryWriter> {
    let (head, proof) = custody::load(custody, lab)?;
    writer(
        lab,
        proof.as_deref().ok_or(HOLD)?,
        &head,
        Mode::Restore,
        Some(custody),
    )
}

pub fn reopen_with_custody(lab: &Path, custody: &Path) -> Result<RecoveryWriter> {
    let (head, proof) = custody::restored(custody, lab)?;
    writer(lab, &proof, &head, Mode::Metadata, Some(custody))
}

enum Mode {
    Restore,
    Metadata,
    Reviewed,
}

/// Every restored writer checks the full witness. Only reviewed sends
/// additionally require a reconciled workspace with the original identity.
pub(super) struct Review {
    trusted: String,
    head: Head,
    _journal: crate::ProfileLock,
    custody: Option<PathBuf>,
    root: PathBuf,
    workspace: Option<(PathBuf, (u64, u64))>,
}
fn empty_workspace(path: &Path) -> Result<(u64, u64)> {
    let m = path.symlink_metadata().map_err(err)?;
    if !m.is_dir()
        || path.canonicalize().map_err(err)? != path
        || fs::read_dir(path).map_err(err)?.next().is_some()
    {
        return Err(HOLD.into());
    }
    Ok((m.dev(), m.ino()))
}
fn review_workspace(db: &Connection, lab: &Path) -> Result<PathBuf> {
    let path = PathBuf::from(
        db.query_row(
            "SELECT workspace_path FROM projects WHERE (SELECT count(*) FROM projects)=1",
            [],
            |row| row.get::<_, String>(0),
        )
        .map_err(|_| HOLD)?,
    );
    if path.parent() != Some(lab)
        || path
            .file_name()
            .and_then(|v| v.to_str())
            .is_none_or(|name| {
                ["profile", "journal", "recovery"]
                    .iter()
                    .any(|key| name.eq_ignore_ascii_case(key))
            })
    {
        return Err(HOLD.into());
    }
    Ok(path)
}
impl Review {
    pub(super) fn verify(&self, db: &Connection) -> Result<Value> {
        self.check()?;
        let seal = self.seal(db)?;
        activation::verify_witness(db, &self.root, &seal)?;
        if let Some(dir) = &self.custody {
            custody::check_review(
                dir,
                self.root.parent().ok_or(HOLD)?,
                &self.head,
                &self.trusted,
                Some(&hash(&seal)),
                None,
            )?;
        }
        Ok(seal)
    }

    fn seal(&self, db: &Connection) -> Result<Value> {
        restored_seal(
            db,
            &self.trusted,
            &self.head,
            self.workspace.as_ref().map(|(p, _)| p.as_path()),
        )
    }

    // Verify and update the witness inside the same IMMEDIATE transaction.
    pub(super) fn write<T>(
        &self,
        tx: &rusqlite::Transaction<'_>,
        change: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<T>,
    ) -> Result<T> {
        let before = self.verify(tx)?;
        let result = change(tx)?;
        let after = self.seal(tx)?;
        if tx.execute("UPDATE guard.revision_guard SET seal=? WHERE seal=? AND revision=(SELECT revision FROM main.profile)",
              params![hash(&after),hash(&before)]).map_err(err)?!=1 {
            return Err(HOLD.into());
        }
        self.check()?;
        if let Some(dir) = &self.custody {
            custody::check_review(
                dir,
                self.root.parent().ok_or(HOLD)?,
                &self.head,
                &self.trusted,
                Some(&hash(&before)),
                Some(&hash(&after)),
            )?;
        }
        Ok(result)
    }
    fn check(&self) -> Result<()> {
        if let Some((path, identity)) = &self.workspace
            && empty_workspace(path)? != *identity
        {
            return Err(HOLD.into());
        }
        Ok(())
    }
}

/// Separate debug-only transition for one fresh chat. Never promote a
/// metadata writer implicitly or reuse authority from the lost generation.
pub fn reviewed(lab: &Path, custody: &Path, activate: bool) -> Result<Profile> {
    let (head, proof) = custody::restored(custody, lab)?;
    let trusted = proof.as_str();
    let mut w = writer(
        lab,
        trusted,
        &head,
        if activate {
            Mode::Metadata
        } else {
            Mode::Reviewed
        },
        Some(custody),
    )?;
    let review = w.profile.review.as_mut().ok_or(HOLD)?;
    let root = &review.root;
    let db = &mut w.profile.db;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    if activate {
        let old = restored_seal(&tx, trusted, &head, None)?;
        activation::verify_witness(&tx, root, &old)?;
        let workspace = review_workspace(&tx, lab)?;
        review.workspace = Some((workspace.clone(), empty_workspace(&workspace)?));
        if tx
            .execute(
                "UPDATE profile SET revision=revision+1, admission_epoch=lower(hex(randomblob(16)))
            WHERE EXISTS(SELECT 1 FROM submissions)
              AND NOT EXISTS(SELECT 1 FROM turns WHERE phase<>'terminal' OR outcome IS NOT 'done')",
                [],
            )
            .map_err(err)?
            != 1
        {
            return Err(HOLD.into());
        }
        let seal = review.seal(&tx)?;
        if tx
            .execute(
                "UPDATE guard.revision_guard SET seal=? WHERE seal=?",
                params![hash(&seal), hash(&old)],
            )
            .map_err(err)?
            != 1
        {
            return Err(HOLD.into());
        }
        activation::verify_witness(&tx, root, &seal)?;
        review.check()?;
        custody::check_review(
            custody,
            lab,
            &head,
            trusted,
            Some(&hash(&old)),
            Some(&hash(&seal)),
        )?;
    } else {
        review.verify(&tx)?;
    }
    tx.commit().map_err(err)?;
    Ok(w.profile)
}

/// A new explicit approval supersedes only a completed reviewed epoch.
/// A failed, interrupted or unused authorization never grants another send.
pub fn renew(lab: &Path, custody: &Path, previous: &str) -> Result<Profile> {
    let mut profile = reviewed(lab, custody, false)?;
    let tx = profile
        .db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    profile.review.as_ref().ok_or(HOLD)?.write(&tx, |tx| {
        if tx
            .execute(
                "UPDATE profile SET revision=revision+1, admission_epoch=lower(hex(randomblob(16)))
          WHERE admission_epoch=? AND EXISTS(
            SELECT 1 FROM submissions JOIN turns USING(task_id,turn_id)
            WHERE instr(client_operation_id,profile.admission_epoch||':')=1
              AND phase='terminal' AND outcome='done')",
                [previous],
            )
            .map_err(err)?
            != 1
        {
            return Err(HOLD.into());
        }
        Ok(())
    })?;
    tx.commit().map_err(err)?;
    Ok(profile)
}

// Include every column. Even an acknowledged metadata edit can lose its
// task page while the profile revision and witness both survive.
fn restored_seal(
    db: &Connection,
    trusted: &str,
    head: &Head,
    workspace: Option<&Path>,
) -> Result<Value> {
    let mut digest = Sha256::new();
    if let Some(path) = workspace {
        // The reviewed path covers every row, including the fresh receipt,
        // task ordering, answer and any interrupted work.
        let identity = empty_workspace(path)?;
        db.query_row("SELECT 1 FROM projects WHERE workspace_path=?
          AND (SELECT count(*) FROM projects)=1
          AND (SELECT count(*) FROM turns)=(SELECT count(*) FROM submissions)
          AND EXISTS(SELECT 1 FROM submissions,profile WHERE instr(client_operation_id,admission_epoch||':')<>1)
          AND (SELECT count(*) FROM submissions,profile WHERE instr(client_operation_id,admission_epoch||':')=1)<=1
          AND NOT EXISTS(SELECT 1 FROM submissions s CROSS JOIN profile
            WHERE instr(s.client_operation_id,admission_epoch||':')=1 AND EXISTS(
              SELECT 1 FROM turns t WHERE t.task_id=s.task_id AND t.turn_id<>s.turn_id))
          AND NOT EXISTS(SELECT 1 FROM sessions)
          AND NOT EXISTS(SELECT 1 FROM jobs)
          AND NOT EXISTS(SELECT 1 FROM operations)
          AND NOT EXISTS(SELECT 1 FROM evidence)
          AND NOT EXISTS(SELECT 1 FROM turns JOIN submissions USING(turn_id,task_id) CROSS JOIN profile
            WHERE (instr(client_operation_id,admission_epoch||':')<>1 AND (phase<>'terminal' OR outcome<>'done'))
            OR access<>'approval' OR origin<>'native' OR json_array_length(recipients,'$.items') IS NOT 0)
          AND NOT EXISTS(SELECT 1 FROM turn_events WHERE kind<>'message'
            AND NOT (kind='activity' AND coalesce(payload->>'$.kind','')='think'))",
          [path.to_str().ok_or(HOLD)?],|_|Ok(())).map_err(|_|HOLD)?;
        digest.update(format!("reviewed:{}:{}", identity.0, identity.1));
    }
    for &table in TABLES {
        let stmt = db.prepare(&format!("SELECT * FROM {table}")).map_err(err)?;
        let columns = stmt.column_names().collect::<Vec<_>>().join(",");
        let mut query = db
            .prepare(&format!(
                "SELECT json_array({columns}) FROM (SELECT * FROM {table} ORDER BY 1,2,3)"
            ))
            .map_err(err)?;
        let mut rows = query.query([]).map_err(err)?;
        digest.update(table);
        while let Some(row) = rows.next().map_err(err)? {
            digest.update(row.get_ref(0).map_err(err)?.as_bytes().map_err(err)?);
        }
    }
    Ok(
        json!({"revision_witness":1,"checkpoint":trusted,"head":head.digest,"rows":format!("{:x}",digest.finalize())}),
    )
}

fn writer(
    lab: &Path,
    trusted: &str,
    head: &Head,
    mode: Mode,
    custody: Option<&Path>,
) -> Result<RecoveryWriter> {
    let create = matches!(mode, Mode::Restore);
    let root = lab.join("profile");
    let journal = lab.join("journal");
    for dir in [lab, &root, &journal] {
        private_dir(dir)?;
    }
    let owner = |dir: &Path| {
        let file = File::options()
            .read(true)
            .write(true)
            .open(dir.join("profile.lock"))
            .map_err(err)?;
        file.try_lock().map_err(err)?;
        Ok::<_, String>(crate::ProfileLock(file))
    };
    let inspect = || {
        inventory(
            &root,
            &[
                "profile.lock",
                "pending-migration.json",
                "active-profile.json",
                "revision.witness",
                "revision.witness-journal",
            ],
            &["v3", "restored"],
        )
    };
    inspect()?;
    let lock = owner(&root)?;
    let names = inspect()?;
    let has = |name: &str| names.iter().any(|v| v == name);
    if (!create && !has("restored"))
        || !has("revision.witness")
        || (create && has("revision.witness-journal"))
    {
        return Err(HOLD.into());
    }
    let marker = root.join("active-profile.json");
    let manifest = activation::read(&marker)?;
    let id = manifest["generation_id"]
        .as_str()
        .filter(|s| s.len() == 32 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or(HOLD)?;
    let tree = root.join("v3");
    inventory(&tree, &[], &[id])?;
    let old = tree.join(id);
    // Reject a live primary, any leftover journal or ambiguous staging files.
    inventory(&old, &["profile.lock", "source", "source.json"], &[])?;
    let generation = owner(&old)?;
    if manifest["revision_witness"] != 1
        || manifest["profile_id"] != head.lineage
        || fs::read(root.join("profile.lock")).map_err(err)?
            != format!("{}!", source::file_digest(&marker)?).as_bytes()
        || manifest["pending_digest"] != source::file_digest(&root.join("pending-migration.json"))?
    {
        return Err(HOLD.into());
    }
    let destination = root.join("restored");
    // Only an early mismatch check. The external proof and witness still
    // authorize recovery. Never derive either from this local identifier.
    let pair = hash(&json!([trusted, head.lineage, head.sequence, head.digest]));
    // Inventory both participants before either connection can consume a
    // rollback journal. An incomplete pair or a super-journal needs inspection.
    if has("restored") {
        private_dir(&destination)?;
        let entries = inventory(
            &destination,
            &["ion.sqlite3", "ion.sqlite3-journal", PAIR],
            &[],
        )?;
        let marker = destination.join(PAIR);
        if marker.metadata().map_err(err)?.len() != pair.len() as u64
            || fs::read(&marker).map_err(err)? != pair.as_bytes()
            || !entries.iter().any(|e| e == "ion.sqlite3")
            || entries.iter().any(|e| e == "ion.sqlite3-journal") != has("revision.witness-journal")
        {
            return Err(HOLD.into());
        }
    }
    let open_db = |dir: &Path| -> Result<Connection> {
        let candidate = Connection::open_with_flags(
            dir.join("ion.sqlite3"),
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(err)?;
        candidate
            .execute_batch(
                "PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;",
            )
            .map_err(err)?;
        let reference = Connection::open_in_memory().map_err(err)?;
        reference
            .execute_batch(include_str!("../../migrations/003.sql"))
            .map_err(err)?;
        if source::schema(&candidate)? != source::schema(&reference)? {
            return Err(HOLD.into());
        }
        candidate.query_row("SELECT 1 FROM profile WHERE singleton=1 AND profile_id=? AND source_kind='restored' AND backup_ref=?
            AND generation_id<>? AND (activated_at IS NULL)=? AND revision>0 AND first_write_revision=1
            AND (SELECT foreign_keys FROM pragma_foreign_keys)=1 AND (SELECT user_version FROM pragma_user_version)=3 AND (SELECT journal_mode FROM pragma_journal_mode)='delete'
            AND (SELECT integrity_check FROM pragma_integrity_check)='ok' AND NOT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
            params![head.lineage,trusted,id,create],|_|Ok(())).map_err(err)?;
        Ok(candidate)
    };
    let mut candidate;
    let journal_lock;
    let mut workspace = None;
    if create {
        let (preview, guard, covered) = materialize(lab, trusted, head)?;
        journal_lock = guard;
        let db = preview.db;
        db.execute_batch("PRAGMA query_only=OFF").map_err(err)?;
        if db
            .execute(
                "UPDATE profile SET revision=? WHERE generation_id=? AND source_digest=?",
                params![covered, id, manifest["source_digest"].as_str()],
            )
            .map_err(err)?
            != 1
        {
            return Err(HOLD.into());
        }
        db.execute(
            "ATTACH DATABASE ? AS guard",
            [root.join("revision.witness").to_str().ok_or(HOLD)?],
        )
        .map_err(err)?;
        activation::verify_witness(&db, &root, &manifest)?;
        db.execute_batch("DETACH DATABASE guard").map_err(err)?;
        // A crash between rename and handoff leaves a deterministic, inactive
        // image. Reconstruct it from trusted inputs rather than adopting any
        // values (including chat metadata) from the published directory.
        db.execute(
            "UPDATE profile SET generation_id='pending',admission_epoch='pending',
             source_kind='restored',backup_ref=?,activated_at=NULL",
            [trusted],
        )
        .map_err(err)?;
        if !has("restored") {
            rollback::publish(&db, &destination, |stage| {
                let mut marker = private_file(&stage.join(PAIR), true)?;
                marker.write_all(pair.as_bytes()).map_err(err)?;
                marker.sync_all().map_err(err)?;
                let path = stage.join("ion.sqlite3");
                let file = private_file(&path, true)?;
                // Exclude free pages from chats erased after capture.
                db.execute("VACUUM INTO ?", [path.to_str().ok_or(HOLD)?])
                    .map_err(err)?;
                file.sync_all().map_err(err)?;
                rollback::same_rows(&db, &open_db(stage)?, TABLES)
            })?;
        }
        private_dir(&destination)?;
        inventory(&destination, &["ion.sqlite3", PAIR], &[])?;
        candidate = open_db(&destination)?;
        activation::attach_witness(&candidate, &root, &manifest, false)?;
        let tx = candidate
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        rollback::same_rows(&db, &tx, TABLES)?;
        // A surviving rename may have preceded a failed parent sync. Flush the
        // entire published path before handing off the old revision witness.
        for path in [
            destination.join("ion.sqlite3"),
            destination.join(PAIR),
            destination,
            root.clone(),
        ] {
            File::open(path).and_then(|f| f.sync_all()).map_err(err)?;
        }
        if tx
            .execute(
                "UPDATE profile SET revision=revision+1, activated_at=unixepoch()*1000,
             generation_id=lower(hex(randomblob(16))), admission_epoch=lower(hex(randomblob(16)))
             WHERE activated_at IS NULL AND revision=?",
                [covered],
            )
            .map_err(err)?
            != 1
        {
            return Err(HOLD.into());
        }
        let seal = restored_seal(&tx, trusted, head, None)?;
        if tx
            .execute(
                "UPDATE guard.revision_guard SET seal=? WHERE seal=?",
                params![hash(&seal), hash(&manifest)],
            )
            .map_err(err)?
            != 1
            || preview.expires <= seconds(SystemTime::now())?
        {
            return Err(HOLD.into());
        }
        if let Some(dir) = custody {
            custody::check_review(dir, lab, head, trusted, None, Some(&hash(&seal)))?;
        }
        tx.commit().map_err(err)?;
        activation::verify_witness(&candidate, &root, &seal)?;
    } else {
        journal_lock = deletion::verified_head(&journal, head)?.0;
        candidate = open_db(&destination)?;
        if matches!(mode, Mode::Reviewed) {
            let path = review_workspace(&candidate, lab)?;
            let identity = empty_workspace(&path)?;
            workspace = Some((path, identity));
        }
        let seal = restored_seal(
            &candidate,
            trusted,
            head,
            workspace.as_ref().map(|(p, _)| p.as_path()),
        )?;
        activation::attach_witness(&candidate, &root, &seal, false)?;
        if let Some(dir) = custody {
            custody::check_review(dir, lab, head, trusted, Some(&hash(&seal)), None)?;
        }
    }
    Ok(RecoveryWriter {
        profile: Profile {
            db: candidate,
            review: Some(Box::new(Review {
                trusted: trusted.into(),
                head: head.clone(),
                root,
                workspace,
                _journal: journal_lock,
                custody: custody.map(Path::to_owned),
            })),
            _generation: Some(generation),
            _owner: lock,
        },
    })
}
#[test]
fn post_write_recovery_survives_loss_and_respects_deletions() -> Result<()> {
    use std::{os::unix::fs::DirBuilderExt, time::Duration};
    let lab = std::env::temp_dir()
        .canonicalize()
        .map_err(err)?
        .join(format!(
            "ion-checkpoint-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let root = lab.join("profile");
    let journal = lab.join("journal");
    for dir in [&lab, &root, &journal] {
        fs::DirBuilder::new().mode(0o700).create(dir).map_err(err)?;
    }
    let source = lab.join("projects.json");
    fs::write(&source, "[]").map_err(err)?;
    let input = Source::Electron(&source);
    let mut profile = activation::open(&root, input)?;
    let head = deletion::initialize(&profile.db, &journal)?;
    let expiry = SystemTime::now() + Duration::from_secs(300);
    let save = |p: &Profile| capture(p, input, &head, expiry);
    assert!(save(&profile).is_err());
    profile
        .db
        .execute_batch(include_str!("../../tests/fixtures/v3/graph.sql"))
        .map_err(err)?;
    profile
        .db
        .execute_batch("UPDATE profile SET revision=1,first_write_revision=1;")
        .map_err(err)?;
    assert!(save(&profile).is_err());
    profile
        .db
        .execute_batch(
            "UPDATE turns SET phase='terminal',outcome='done',ended_at=3;
        UPDATE jobs SET status='done',ended_at=3;
        UPDATE operations SET state='unknown',ended_at=3;",
        )
        .map_err(err)?;
    assert!(save(&profile).is_err());
    let workspace = lab.join("work");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&workspace)
        .map_err(err)?;
    fs::write(workspace.join("output.txt"), "saved").map_err(err)?;
    profile
        .db
        .execute(
            "UPDATE projects SET workspace_path=?1,workspace_key=?1 WHERE project_id='p'",
            [workspace.to_str().unwrap()],
        )
        .map_err(err)?;
    let destination = workspace.join("output.txt");
    let inspect = |profile: &Profile| inspection::inspect(profile, &head, "op", "output.txt");
    for name in ["../projects.json", ".hidden", "sub/file", "/etc/passwd", ""] {
        assert!(inspection::inspect(&profile, &head, "op", name).is_err());
    }
    let link = workspace.join("alias");
    std::os::unix::fs::symlink(&destination, &link).map_err(err)?;
    assert!(inspection::inspect(&profile, &head, "op", "alias").is_err());
    fs::remove_file(&link).map_err(err)?;
    fs::hard_link(&destination, &link).map_err(err)?;
    assert!(inspect(&profile).is_err());
    fs::remove_file(&link).map_err(err)?;
    let changed = inspect(&profile)?;
    fs::write(&destination, "other").map_err(err)?;
    assert!(inspection::retain_history(&mut profile, &head, &changed).is_err());
    let stale = inspect(&profile)?;
    profile.edit_chat("p", &json!({"id":"t","title":"Revised"}))?;
    assert!(inspection::retain_history(&mut profile, &head, &stale).is_err());
    let observed = inspect(&profile)?;
    assert!(deletion::delete_task(&mut profile.db, &journal, &head, "t").is_err());
    inspection::retain_history(&mut profile, &head, &observed)?;
    assert!(inspection::retain_history(&mut profile, &head, &observed).is_err());
    for sql in [
        "UPDATE operations SET reconciliation='{}'",
        "UPDATE operations SET result='{}'",
        "DELETE FROM turn_events WHERE kind='recovery'",
        "UPDATE turn_events SET actor_key='model' WHERE kind='recovery'",
        "UPDATE turn_events SET payload='{}' WHERE kind='recovery'",
        "DELETE FROM evidence WHERE check_key='recovery.destination'",
        "DELETE FROM job_dependencies; DELETE FROM jobs WHERE job_id='two'",
        "UPDATE projects SET workspace_path='/other' WHERE project_id='p'",
        "UPDATE operations SET reconciliation=json_set(reconciliation,'$.disposition','retry');
         UPDATE turn_events SET payload=(SELECT reconciliation FROM operations) WHERE kind='recovery'",
    ] {
        let tx=profile.db.transaction().map_err(err)?;
        tx.execute_batch(sql).map_err(err)?;
        assert!(deletion::check_operations(&tx,Some("t")).is_err(),"{sql}");
        assert!(identity(&tx).is_err(),"{sql}");
    }
    assert!(capture(&profile, input, &head, UNIX_EPOCH).is_err());
    fs::write(&source, "[ ]").map_err(err)?;
    assert!(save(&profile).is_err());
    fs::write(&source, "[]").map_err(err)?;
    // A nonzero checkpoint watermark must not count earlier deletes twice.
    profile
        .db
        .execute(
            "INSERT INTO tasks(task_id,project_id,position,title,archived,pinned,defaults)
        VALUES ('prior','p',1,'Gone before capture',0,0,'{}')",
            [],
        )
        .map_err(err)?;
    let head = deletion::delete_task(&mut profile.db, &journal, &head, "prior")?;
    let save = |p: &Profile| capture(p, input, &head, expiry);
    let epoch = profile.epoch()?;
    // A prior destination is never replaced. Failed staging leaves no raw database.
    let conflict = lab.join("recovery");
    fs::write(&conflict, b"busy").map_err(err)?;
    assert!(save(&profile).is_err());
    assert_eq!(fs::read(&conflict).map_err(err)?, b"busy");

    assert!(!fs::read_dir(&lab).map_err(err)?.any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".rehearsal-")
    }));
    fs::remove_file(&conflict).map_err(err)?;
    fs::create_dir(&conflict).map_err(err)?;
    assert!(save(&profile).is_err());
    fs::remove_dir(conflict).map_err(err)?;
    let seal = save(&profile)?;
    assert!(save(&profile).is_err());
    let snapshot = lab.join("recovery").join(SNAPSHOT);
    let before = source::file_digest(&snapshot)?;
    assert!(open(&lab, "wrong", &head).is_err());
    for _ in 0..2 {
        let view = open(&lab, &seal, &head)?;
        assert_eq!(view.history()?, desktop_read::load(&profile.db)?);
        assert!(view.db.execute("DELETE FROM tasks", []).is_err());
        assert!(
            view.db
                .query_row(
                    "SELECT activated_at IS NULL AND admission_epoch<>?
            AND (SELECT count(*) FROM jobs)=2 AND (SELECT count(*) FROM evidence)=3
            AND (SELECT count(*) FROM submissions)=1 AND (SELECT state FROM sessions)='inactive'
            AND (SELECT state='unknown' AND result IS NULL AND reconciliation IS NOT NULL FROM operations) FROM profile",
                    [&epoch],
                    |r| r.get::<_, bool>(0)
                )
                .map_err(err)?
        );
        let mut expired = view;
        expired.expires = 0;
        assert!(expired.history().is_err());
    }
    let stale = open(&lab, &seal, &head)?;
    let latest = deletion::delete_task(&mut profile.db, &journal, &head, "t")?;
    assert!(stale.chat("p", "t", None).is_err());
    drop(stale);
    let primary = PathBuf::from(profile.db.path().unwrap());
    drop(profile);
    // Simulate a lost active directory and unavailable original, preserving both for inspection.
    fs::rename(&root, lab.join("held")).map_err(err)?;
    fs::rename(&source, lab.join("held-source")).map_err(err)?;
    assert!(open(&lab, &seal, &head).is_err());
    let view = open(&lab, &seal, &latest)?;
    assert!(view.chat("p", "t", None).is_err());
    assert_eq!(view.chat("q", "other", None)?["turns"][0]["prompt"], "Read");
    assert_eq!(view.overview()?[0]["tasks"], json!([]));
    assert_eq!(source::file_digest(&snapshot)?, before);
    drop(view);
    let log = journal.join("deletions.jsonl");
    let entries = fs::read(&log).map_err(err)?;
    fs::write(&log, b"").map_err(err)?;
    assert!(open(&lab, &seal, &latest).is_err());
    fs::remove_file(&log).map_err(err)?;
    assert!(open(&lab, &seal, &latest).is_err());
    private_file(&log, true)?.write_all(&entries).map_err(err)?;
    drop(open(&lab, &seal, &latest)?);
    let proof = lab.join("recovery").join(PROOF);
    let original = fs::read(&proof).map_err(err)?;
    let mut expired: Value = serde_json::from_slice(&original).map_err(err)?;
    expired["expires"] = json!(0);
    fs::write(&proof, expired.to_string()).map_err(err)?;
    assert!(open(&lab, &hash(&expired), &latest).is_err());
    fs::write(&proof, original).map_err(err)?;
    assert!(restore(&lab, &seal, &latest).is_err());
    fs::rename(lab.join("held"), &root).map_err(err)?;
    assert!(restore(&lab, &seal, &latest).is_err());
    let held = lab.join("held-db");
    fs::rename(&primary, &held).map_err(err)?;
    assert!(restore(&lab, &seal, &head).is_err());
    let witness = root.join("revision.witness");
    let prior = fs::read(&witness).map_err(err)?;
    let mut writer = restore(&lab, &seal, &latest)?;
    assert!(reopen(&lab, &seal, &latest).is_err());
    assert_ne!(writer.profile.epoch()?, epoch);
    assert_eq!(writer.history()?[0]["tasks"], json!([]));
    // Simulate loss of just the tasks leaf after SQLite acknowledged an edit.
    // Keep the new database header, profile revision and witness intact.
    let restored_file = root.join("restored/ion.sqlite3");
    let (page, size) = writer
        .profile
        .db
        .query_row(
            "SELECT rootpage, page_size FROM sqlite_schema, pragma_page_size WHERE name='tasks'",
            [],
            |r| Ok((r.get::<_, usize>(0)?, r.get::<_, usize>(1)?)),
        )
        .map_err(err)?;
    let leaf = (page - 1) * size..page * size;
    writer.edit_chat("q", &json!({"id":"other","title":"Previous","pinned":true}))?;
    let previous = fs::read(&restored_file).map_err(err)?;
    let revision = |db: &Connection| {
        db.query_row("SELECT revision FROM profile", [], |r| r.get::<_, i64>(0))
            .map_err(err)
    };
    let before_edit = revision(&writer.profile.db)?;
    assert_eq!(previous[leaf.start], 13); // SQLite table leaf
    let edit = json!({"id":"other","title":"Restored","pinned":true});
    writer.edit_chat("q", &edit)?;
    let expected = writer.history()?;
    assert_eq!(expected[1]["tasks"][0]["title"], "Restored");
    assert_eq!(expected[1]["tasks"][0]["pinned"], true);
    drop(writer);
    let acknowledged = fs::read(&restored_file).map_err(err)?;
    let mut stale = acknowledged.clone();
    stale[leaf.clone()].copy_from_slice(&previous[leaf]);
    assert_ne!(stale, acknowledged);
    fs::write(&restored_file, &stale).map_err(err)?;
    {
        let db = Connection::open_with_flags(&restored_file, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(err)?;
        assert_eq!(revision(&db)?, before_edit + 1);
        assert_eq!(
            db.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
                .map_err(err)?,
            "ok"
        );
        assert_eq!(
            db.query_row("SELECT title FROM tasks WHERE task_id='other'", [], |r| {
                r.get::<_, String>(0)
            })
            .map_err(err)?,
            "Previous"
        );
    }
    for _ in 0..2 {
        assert!(
            reopen(&lab, &seal, &latest).is_err(),
            "Accepted a stale task page"
        );
        assert_eq!(fs::read(&restored_file).map_err(err)?, stale);
    }
    fs::write(&restored_file, &acknowledged).map_err(err)?;
    // A published candidate alone cannot authorize itself after a split commit.
    let committed = fs::read(&witness).map_err(err)?;
    fs::write(&witness, prior).map_err(err)?;
    assert!(reopen(&lab, &seal, &latest).is_err());
    fs::write(&witness, committed).map_err(err)?;
    fs::rename(root.join("restored"), lab.join("second-loss")).map_err(err)?;
    assert!(restore(&lab, &seal, &latest).is_err());
    assert!(reopen(&lab, &seal, &latest).is_err());
    // Even if the orphaned primary returns alone, its authority has expired.
    fs::rename(&held, &primary).map_err(err)?;
    fs::rename(lab.join("held-source"), &source).map_err(err)?;
    assert!(activation::open(&root, input).is_err());
    fs::rename(&source, lab.join("held-source")).map_err(err)?;
    fs::rename(&primary, &held).map_err(err)?;
    fs::rename(lab.join("second-loss"), root.join("restored")).map_err(err)?;
    fs::rename(lab.join("recovery"), lab.join("offline")).map_err(err)?;
    assert_eq!(reopen(&lab, &seal, &latest)?.history()?, expected);
    assert!(reopen(&lab, "wrong", &latest).is_err());
    assert!(reopen(&lab, &seal, &head).is_err());
    fs::rename(lab.join("offline"), lab.join("recovery")).map_err(err)?;
    assert!(restore(&lab, &seal, &latest).is_err());
    for _ in 0..2 {
        assert_eq!(reopen(&lab, &seal, &latest)?.history()?, expected);
    }
    assert_eq!(source::file_digest(&snapshot)?, before);
    fs::rename(lab.join("held-source"), &source).map_err(err)?;
    fs::rename(&held, &primary).map_err(err)?;
    assert!(activation::open(&root, input).is_err());
    assert!(reopen(&lab, &seal, &latest).is_err());
    fs::rename(&primary, &held).map_err(err)?;
    // Loss of just the restored database must be diagnosed at preflight.
    // Keep the remaining identity and witness intact without opening SQLite.
    let missing = lab.join("second-loss.sqlite3");
    let pair = root.join("restored").join(PAIR);
    let known = (source::file_digest(&pair)?, source::file_digest(&witness)?);
    fs::rename(&restored_file, &missing).map_err(err)?;
    for attempt in [reopen(&lab, &seal, &latest), restore(&lab, &seal, &latest)] {
        assert_eq!(attempt.err().as_deref(), Some(HOLD));
        assert!(!restored_file.try_exists().map_err(err)?);
        assert_eq!(
            (source::file_digest(&pair)?, source::file_digest(&witness)?),
            known
        );
    }
    fs::rename(&missing, &restored_file).map_err(err)?;
    let candidate = root.join("restored/ion.sqlite3");
    Connection::open(&candidate)
        .map_err(err)?
        .execute("UPDATE turns SET prompt='changed'", [])
        .map_err(err)?;
    assert!(reopen(&lab, &seal, &latest).is_err());
    Connection::open(&snapshot)
        .map_err(err)?
        .execute("UPDATE tasks SET title='tampered'", [])
        .map_err(err)?;
    assert!(open(&lab, &seal, &latest).is_err());
    fs::remove_dir_all(lab).map_err(err)
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
fn handoff_fixture(
    base: &Path,
    lab: &Path,
    control: &Path,
    point: &str,
) -> Result<(Value, String)> {
    use std::{os::unix::fs::DirBuilderExt, time::Duration};
    let root = lab.join("profile");
    let journal = lab.join("journal");
    for dir in [base, lab, control, &root, &journal] {
        fs::DirBuilder::new().mode(0o700).create(dir).map_err(err)?;
    }
    let input = handoff_source(lab, point);
    let source = if point.contains("v2-") {
        let seed = base.join("seed");
        let mut store = crate::Store::open(&seed)?;
        store.save(
            &json!([{"id":"p1","name":"Northstar","cwd":"/synthetic/northstar",
            "departments":[],"bots":[],"tasks":[{"id":"t1","title":"Latency","threads":{},
            "turns":[{"id":"u1","prompt":"Read latency","access":"approval",
            "status":"done","text":"Median 18 ms","jobs":[]}]}]}]),
        )?;
        drop(store);
        fs::copy(seed.join("v2/ion.sqlite3"), &input).map_err(err)?;
        Source::Sqlite(&input)
    } else {
        fs::write(
            &input,
            include_bytes!("../../tests/fixtures/v3/electron.json"),
        )
        .map_err(err)?;
        Source::Electron(&input)
    };
    let mut profile = activation::open(&root, source)?;
    let head = deletion::initialize(&profile.db, &journal)?;
    custody::initialize(control, lab, &head)?;
    profile.edit_chat("p1", &json!({"id":"t1","title":"Keep this","pinned":true}))?;
    let proof = capture(
        &profile,
        source,
        &head,
        SystemTime::now() + Duration::from_secs(300),
    )?;
    custody::checkpoint(control, lab, &head, &proof)?;
    let main = PathBuf::from(profile.db.path().ok_or(HOLD)?);
    let mut expected = desktop_read::load(&profile.db)?;
    let epoch = profile.epoch()?;
    drop(profile);
    fs::rename(main, lab.join("detached")).map_err(err)?;
    if point.starts_with("edit-") {
        let writer = restore_with_custody(lab, control)?;
        assert_eq!(writer.history()?, expected);
        let restored_epoch = writer.profile.epoch()?;
        assert_ne!(restored_epoch, epoch);
        // Compute the expected edit independently before interrupting the writer.
        let task = &mut expected[0]["tasks"][0];
        task["title"] = json!("Edited after restore");
        task["pinned"] = json!(false);
        task["archived"] = json!(true);
        return Ok((expected, restored_epoch));
    }
    Ok((expected, epoch))
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
fn handoff_source(lab: &Path, point: &str) -> PathBuf {
    lab.join(if point.contains("v2-") {
        "closed.sqlite3"
    } else {
        "projects.json"
    })
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
fn interrupt_writer(lab: &Path, control: &Path, point: &str, stop: fn(i32) -> !) -> Result<()> {
    interrupt_commit(lab.join("profile/restored"), stop);
    if point.starts_with("edit-") {
        let mut writer = reopen_with_custody(lab, control)?;
        assert!(reopen_with_custody(lab, control).is_err());
        writer.edit_chat(
            "p1",
            &json!({"id":"t1","title":"Edited after restore","archived":true}),
        )?;
    } else {
        restore_with_custody(lab, control)?;
    }
    Err("Missed interruption".into())
}

// In a dedicated test subprocess only, stop SQLite either side of the
// super-journal unlink, before cleanup of the two participant journals.
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
fn interrupt_commit(directory: PathBuf, interrupt: fn(i32) -> !) {
    static STOP: std::sync::OnceLock<fn(i32) -> !> = std::sync::OnceLock::new();
    STOP.set(interrupt).unwrap();
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.set(directory).unwrap();
    use rusqlite::ffi;
    use std::ffi::{CStr, c_char, c_int};
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" fn delete(
        _: *mut ffi::sqlite3_vfs,
        name: *const c_char,
        sync: c_int,
    ) -> c_int {
        // SAFETY: SQLite passes xDelete a NUL-terminated filename. The bundled
        // Unix VFS remains registered for the lifetime of this child.
        unsafe {
            let original = ffi::sqlite3_vfs_find(c"unix".as_ptr());
            let path = Path::new(std::ffi::OsStr::from_bytes(CStr::from_ptr(name).to_bytes()));
            let boundary = sync == 1
                && path.parent() == DIR.get().map(PathBuf::as_path)
                && path
                    .file_name()
                    .and_then(|v| v.to_str())
                    .is_some_and(|s| s.starts_with("ion.sqlite3-mj"));
            if boundary
                && matches!(
                    std::env::var("ION_TEST_PUBLISH_POINT").as_deref(),
                    Ok("precommit" | "edit-precommit" | "v2-precommit" | "edit-v2-precommit")
                )
            {
                STOP.get().unwrap()(74);
            }
            let rc = ((*original).xDelete.unwrap())(original, name, sync);
            if boundary && rc == ffi::SQLITE_OK {
                STOP.get().unwrap()(75);
            }
            rc
        }
    }
    // SAFETY: register a separate, process-lifetime copy. Do not mutate the
    // built-in VFS or share the override with the parent test process.
    unsafe {
        let unix = ffi::sqlite3_vfs_find(c"unix".as_ptr());
        assert!(!unix.is_null());
        let proxy = Box::leak(Box::new(*unix));
        proxy.zName = c"ion-test-unlink".as_ptr();
        proxy.xDelete = Some(delete);
        proxy.pNext = std::ptr::null_mut();
        assert_eq!(ffi::sqlite3_vfs_register(proxy, 1), ffi::SQLITE_OK);
    }
}

#[test]
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn interrupted_restore_revalidates_all_rows_and_external_head() -> Result<()> {
    use std::{env, process::Command};
    const CHILD: &str = "ION_TEST_PENDING_RESTORE";
    let paths = |nonce: &str| -> Result<_> {
        if nonce.len() != 32 || !nonce.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(HOLD.into());
        }
        let base = env::temp_dir()
            .canonicalize()
            .map_err(err)?
            .join(format!("ion-handoff-{nonce}"));
        Ok((base.join("lab"), base.join("custody"), base))
    };
    if let Ok(nonce) = env::var(CHILD) {
        let (lab, control, _) = paths(&nonce)?;
        let point = env::var("ION_TEST_PUBLISH_POINT").map_err(err)?;
        if point.ends_with("commit") {
            return interrupt_writer(&lab, &control, &point, std::process::exit);
        }
        let failure = restore_with_custody(&lab, &control)
            .err()
            .ok_or("Fault not injected")?;
        assert!(failure.contains("durability uncertain"));
        return Ok(());
    }

    for (point, code) in [
        ("after", 72),
        ("sync", 0),
        ("precommit", 74),
        ("postcommit", 75),
        ("edit-precommit", 74),
        ("edit-postcommit", 75),
        ("v2-precommit", 74),
        ("v2-postcommit", 75),
        ("edit-v2-precommit", 74),
        ("edit-v2-postcommit", 75),
    ] {
        let nonce = format!(
            "{:032x}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(err)?
                .as_nanos()
        );
        let (lab, control, base) = paths(&nonce)?;
        let root = lab.join("profile");
        let (expected, previous) = handoff_fixture(&base, &lab, &control, point)?;
        let authority = source::file_digest(&control.join("head.json"))?;
        let witness = root.join("revision.witness");
        let before = source::file_digest(&witness)?;
        let status = Command::new(env::current_exe().map_err(err)?)
            .args([
                "--exact",
                "v3::recovery::interrupted_restore_revalidates_all_rows_and_external_head",
            ])
            .env(CHILD, &nonce)
            .env("ION_TEST_PUBLISH_POINT", point)
            .status()
            .map_err(err)?;
        assert_eq!(status.code(), Some(code));
        let path = root.join("restored/ion.sqlite3");
        if point.ends_with("commit") {
            assert_ne!(source::file_digest(&control.join("head.json"))?, authority);
            verify_interrupted(&lab, &control, point, &hash(&expected), &previous, true)?;
            fs::remove_dir_all(base).map_err(err)?;
            continue;
        }
        let staged = fs::read(&path).map_err(err)?;
        assert!(reopen_with_custody(&lab, &control).is_err());
        Connection::open(&path)
            .map_err(err)?
            .execute("UPDATE tasks SET title='Changed without authority'", [])
            .map_err(err)?;
        let altered = source::file_digest(&path)?;
        assert!(restore_with_custody(&lab, &control).is_err());
        assert_eq!(source::file_digest(&path)?, altered);
        assert_eq!(source::file_digest(&witness)?, before);
        fs::write(&path, staged).map_err(err)?;
        let restored = restore_with_custody(&lab, &control)?;
        assert_eq!(restored.history()?, expected);
        assert_ne!(restored.profile.epoch()?, "pending");
        drop(restored);
        assert!(restore_with_custody(&lab, &control).is_err());
        assert_eq!(reopen_with_custody(&lab, &control)?.history()?, expected);
        fs::remove_dir_all(base).map_err(err)?;
    }
    Ok(())
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
fn verify_interrupted(
    lab: &Path,
    control: &Path,
    point: &str,
    expected: &str,
    previous: &str,
    simulate_loss: bool,
) -> Result<()> {
    let (head, proof) = custody::restored(control, lab)?;
    assert!(custody::load(control, lab).is_err());
    let authority = source::file_digest(&control.join("head.json"))?;
    let root = lab.join("profile");
    let directory = root.join("restored");
    let mut files = vec![
        directory.join("ion.sqlite3"),
        directory.join("ion.sqlite3-journal"),
        root.join("revision.witness"),
        root.join("revision.witness-journal"),
        lab.join("detached"),
        lab.join("recovery/history.sqlite3"),
        handoff_source(lab, point),
        directory.join(PAIR),
    ];
    for entry in fs::read_dir(&directory).map_err(err)? {
        let file = entry.map_err(err)?;
        if file
            .file_name()
            .as_encoded_bytes()
            .starts_with(b"ion.sqlite3-mj")
        {
            files.push(file.path());
        }
    }
    let contents = || {
        files
            .iter()
            .map(|p| source::file_digest(p))
            .collect::<Result<Vec<_>>>()
    };
    let initial = contents()?;
    let before_commit = point.ends_with("precommit");
    assert_eq!(files.len(), if before_commit { 9 } else { 8 });
    assert!(restore_with_custody(lab, control).is_err());
    assert_eq!(contents()?, initial);
    assert!(reopen(lab, &hash(&json!("foreign")), &head).is_err());
    assert_eq!(contents()?, initial);
    let mut stale = head;
    stale.sequence += 1;
    assert!(reopen(lab, &proof, &stale).is_err());
    assert_eq!(contents()?, initial);
    // Both participant files can independently go missing. Do not
    // let SQLite touch the surviving one when the set is incomplete.
    if simulate_loss {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        for i in [1, 3] {
            let missing = lab.join("removed-journal");
            renameat_with(CWD, &files[i], CWD, &missing, RenameFlags::NOREPLACE).map_err(err)?;
            for _ in 0..2 {
                assert!(restore_with_custody(lab, control).is_err());
                assert!(reopen_with_custody(lab, control).is_err());
                assert!(!files[i].try_exists().map_err(err)?);
                for (j, p) in files.iter().enumerate() {
                    assert_eq!(
                        source::file_digest(if i == j { &missing } else { p })?,
                        initial[j]
                    );
                }
            }
            renameat_with(CWD, &missing, CWD, &files[i], RenameFlags::NOREPLACE).map_err(err)?;
        }
    }
    if before_commit {
        for _ in 0..2 {
            assert!(reopen_with_custody(lab, control).is_err());
            assert_eq!(contents()?, initial);
        }
    } else {
        let mut epoch = None;
        for _ in 0..2 {
            let recovered = reopen_with_custody(lab, control)?;
            assert_eq!(hash(&recovered.history()?), expected);
            let fresh = recovered.profile.epoch()?;
            assert_ne!(fresh, "pending");
            // This fixture writes once before capture, once at handoff and
            // optionally once more through the restored metadata writer.
            let revision: i64 = recovered
                .profile
                .db
                .query_row("SELECT revision FROM profile", [], |r| r.get(0))
                .map_err(err)?;
            if point.starts_with("edit-") {
                assert_eq!(fresh, previous);
                assert_eq!(revision, 3);
            } else {
                assert_ne!(fresh, previous);
                assert_eq!(revision, 2);
            }
            assert_eq!(epoch.get_or_insert(fresh.clone()), &fresh);
        }
        assert!(restore_with_custody(lab, control).is_err());
        for i in [0, 2, 4, 5, 6, 7] {
            assert_eq!(source::file_digest(&files[i])?, initial[i]);
        }
    }
    assert_eq!(source::file_digest(&control.join("head.json"))?, authority);
    Ok(())
}

// Run alone on a disposable disk. The host retains ION_READY, kills the
// guest at ION_CUT and boots a copy of the same disk with ION_TEST_EXPECT.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires an external VM controller and dedicated ext4 disk"]
fn virtual_power_loss() -> Result<()> {
    use std::env;
    fn cut(code: i32) -> ! {
        let point = env::var("ION_TEST_PUBLISH_POINT").unwrap();
        assert_eq!(code, if point.ends_with("precommit") { 74 } else { 75 });
        println!("ION_CUT {point}");
        loop {
            std::thread::park()
        }
    }
    let point = env::var("ION_TEST_PUBLISH_POINT").map_err(err)?;
    assert!(matches!(
        point.as_str(),
        "precommit"
            | "postcommit"
            | "edit-precommit"
            | "edit-postcommit"
            | "v2-precommit"
            | "v2-postcommit"
            | "edit-v2-precommit"
            | "edit-v2-postcommit"
    ));
    assert_eq!(env::temp_dir(), Path::new("/data"));
    let base = Path::new("/data/ion-handoff");
    let lab = base.join("lab");
    let control = base.join("custody");
    let expected = env::var("ION_TEST_EXPECT").ok();
    let fixture = if expected.is_none() {
        Some(handoff_fixture(base, &lab, &control, &point)?)
    } else {
        None
    };
    let (head, proof) = custody::restored(&control, &lab)?;
    let seal = hash(&json!([
        point,
        proof,
        head.lineage,
        head.sequence,
        head.digest,
        source::file_digest(&lab.join("detached"))?,
        source::file_digest(&lab.join("recovery/history.sqlite3"))?,
        source::file_digest(&handoff_source(&lab, &point))?
    ]));
    if let Some((history, epoch)) = fixture {
        rustix::fs::syncfs(fs::File::open(base).map_err(err)?).map_err(err)?;
        println!(
            "SQLite {} ION_READY {seal},{},{epoch}",
            rusqlite::version(),
            hash(&history)
        );
        return interrupt_writer(&lab, &control, &point, cut);
    }
    let expected = expected.ok_or(HOLD)?;
    let mut parts = expected.split(',');
    assert_eq!(parts.next(), Some(seal.as_str()));
    let history = parts.next().ok_or(HOLD)?;
    let previous = parts.next().ok_or(HOLD)?;
    assert_eq!(parts.next(), None);
    verify_interrupted(
        &lab,
        &control,
        &point,
        history,
        previous,
        env::var("ION_TEST_REMOVE_JOURNALS").as_deref() == Ok("1"),
    )
}
