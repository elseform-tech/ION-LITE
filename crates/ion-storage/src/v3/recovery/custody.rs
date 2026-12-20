//! Independent debug rehearsal evidence. The operator supplies the custody
//! directory on every call. Nothing in a backup can select or provision it.
use super::{Head, hash, private_dir};
use crate::{Result, err, private_file};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Write,
    os::unix::fs::MetadataExt,
    path::Path,
};

const HEAD: &str = "head.json";
const CHECKPOINT: &str = "proof.json";
const HOLD: &str =
    "Missing, unsafe or inconsistent recovery custody. Preserve the exercise for inspection.";

fn lock(dir: &Path, lab: &Path, empty: bool) -> Result<File> {
    private_dir(dir)?;
    private_dir(lab)?;
    if !dir.is_absolute() || !lab.is_absolute() || dir.starts_with(lab) || lab.starts_with(dir) {
        return Err(HOLD.into());
    }
    let guard = File::open(dir).map_err(err)?;
    guard.try_lock().map_err(err)?;
    let owner = guard.metadata().map_err(err)?.uid();
    if owner != lab.metadata().map_err(err)?.uid() {
        return Err(HOLD.into());
    }
    for entry in fs::read_dir(dir).map_err(err)? {
        let entry = entry.map_err(err)?;
        let m = entry.path().symlink_metadata().map_err(err)?;
        if empty
            || !matches!(entry.file_name().to_str(), Some(HEAD | CHECKPOINT))
            || !m.is_file()
            || m.uid() != owner
            || m.nlink() != 1
            || m.mode() & 0o7777 != 0o600
            || m.len() > 2048
        {
            return Err(HOLD.into());
        }
    }
    Ok(guard)
}

pub(super) fn digest(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|v| v.is_ascii_hexdigit() && !v.is_ascii_uppercase())
    })
}

fn record(lab: &Path, head: &Head, proof: Option<&str>, reviewed: Option<&str>) -> Result<Value> {
    if head.lineage.len() != 32
        || !head.lineage.bytes().all(|v| v.is_ascii_hexdigit())
        || !head.sequence.is_multiple_of(2)
        || !digest(&head.digest)
        || (head.sequence == 0 && head.digest != hash(&json!([])))
        || proof.is_some_and(|s| !digest(s))
    {
        return Err(HOLD.into());
    }
    let mut value = json!({"version":1,"lab":format!("sha256:{:x}",Sha256::digest(lab.as_os_str().as_encoded_bytes())),
        "lineage":head.lineage,"sequence":head.sequence,"digest":head.digest,"proof":proof});
    if let Some(seal) = reviewed {
        if proof.is_none() || !digest(seal) {
            return Err(HOLD.into());
        }
        value["reviewed"] = json!(seal);
    }
    value["checksum"] = json!(hash(&value));
    Ok(value)
}

fn read(dir: &Path, lab: &Path) -> Result<(Head, Option<String>)> {
    let (head, proof, reviewed) = read_state(dir, lab)?;
    if reviewed.is_some() {
        return Err(HOLD.into());
    }
    Ok((head, proof))
}

fn read_state(dir: &Path, lab: &Path) -> Result<(Head, Option<String>, Option<String>)> {
    let bytes = fs::read(dir.join(HEAD)).map_err(err)?;
    let value: Value = serde_json::from_slice(&bytes).map_err(err)?;
    let head = Head {
        lineage: value["lineage"].as_str().ok_or(HOLD)?.into(),
        sequence: value["sequence"].as_u64().ok_or(HOLD)?,
        digest: value["digest"].as_str().ok_or(HOLD)?.into(),
    };
    let proof = value["proof"].as_str();
    let reviewed = value["reviewed"].as_str();
    if record(lab, &head, proof, reviewed)?.to_string().as_bytes() != bytes {
        return Err(HOLD.into());
    }
    let checkpoint = dir.join(CHECKPOINT);
    if let Some(proof) = proof {
        if fs::read(checkpoint).map_err(err)? != json!({"proof":proof}).to_string().as_bytes() {
            return Err(HOLD.into());
        }
    } else if checkpoint.try_exists().map_err(err)? {
        return Err(HOLD.into());
    }
    Ok((head, proof.map(str::to_owned), reviewed.map(str::to_owned)))
}

fn publish(dir: &Path, guard: &File, name: &str, value: Value, replace_head: bool) -> Result<()> {
    let temp = dir.join(".pending");
    let mut f = private_file(&temp, true)?;
    f.write_all(value.to_string().as_bytes()).map_err(err)?;
    f.sync_all().map_err(err)?;
    if replace_head {
        // Only update a head already verified under the exclusive directory lock.
        fs::rename(&temp, dir.join(HEAD)).map_err(err)?;
    } else {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            use rustix::fs::{CWD, RenameFlags, renameat_with};
            renameat_with(CWD, &temp, CWD, dir.join(name), RenameFlags::NOREPLACE).map_err(err)?;
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        return Err(HOLD.into());
    }
    guard.sync_all().map_err(err)
}

pub fn initialize(dir: &Path, lab: &Path, head: &Head) -> Result<()> {
    let guard = lock(dir, lab, true)?;
    publish_initial(dir, lab, &guard, head)
}

/// Validate and reserve custody before creating any local recovery state.
pub fn prepare(dir: &Path, lab: &Path, create: impl FnOnce() -> Result<Head>) -> Result<()> {
    let guard = lock(dir, lab, true)?;
    publish_initial(dir, lab, &guard, &create()?)
}

fn publish_initial(dir: &Path, lab: &Path, guard: &File, head: &Head) -> Result<()> {
    if head.sequence != 0 {
        return Err(HOLD.into());
    }
    publish(dir, guard, HEAD, record(lab, head, None, None)?, false)
}

pub fn load(dir: &Path, lab: &Path) -> Result<(Head, Option<String>)> {
    let _guard = lock(dir, lab, false)?;
    read(dir, lab)
}

/// Keep the independent head locked through a local inspection decision.
pub fn before_checkpoint(dir: &Path, lab: &Path) -> Result<(File, Head)> {
    let guard = lock(dir, lab, false)?;
    let (head, proof) = read(dir, lab)?;
    if proof.is_some() {
        return Err(HOLD.into());
    }
    Ok((guard, head))
}

/// Read checkpoint identity only. A matching external seal is still required
/// before exposing the restored generation.
pub fn restored(dir: &Path, lab: &Path) -> Result<(Head, String)> {
    let _guard = lock(dir, lab, false)?;
    let (head, proof, _) = read_state(dir, lab)?;
    Ok((head, proof.ok_or(HOLD)?))
}

// Advance custody before SQLite can commit. A crash in between must hold
// recovery for inspection, never authorize the older pair a second time.
pub(super) fn check_review(
    dir: &Path,
    lab: &Path,
    head: &Head,
    proof: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> Result<()> {
    let guard = lock(dir, lab, false)?;
    let (now, saved, seal) = read_state(dir, lab)?;
    if !same(&now, head) || saved.as_deref() != Some(proof) || seal.as_deref() != before {
        return Err(HOLD.into());
    }
    if let Some(next) = after {
        publish(
            dir,
            &guard,
            HEAD,
            record(lab, head, Some(proof), Some(next))?,
            true,
        )?;
    }
    Ok(())
}

fn same(a: &Head, b: &Head) -> bool {
    a.sequence == b.sequence && a.lineage == b.lineage && a.digest == b.digest
}

pub fn checkpoint(dir: &Path, lab: &Path, head: &Head, proof: &str) -> Result<()> {
    let guard = lock(dir, lab, false)?;
    let (current, prior) = read(dir, lab)?;
    if !same(&current, head) || prior.is_some() {
        return Err(HOLD.into());
    }
    let next = record(lab, head, Some(proof), None)?;
    // A crash between publications leaves an unexpected proof and blocks load.
    publish(dir, &guard, CHECKPOINT, json!({"proof":proof}), false)?;
    publish(dir, &guard, HEAD, next, true)
}

pub fn advance(dir: &Path, lab: &Path, previous: &Head, next: &Head) -> Result<()> {
    let guard = lock(dir, lab, false)?;
    let (current, proof) = read(dir, lab)?;
    if !same(&current, previous)
        || current.lineage != next.lineage
        || current.sequence.checked_add(2) != Some(next.sequence)
    {
        return Err(HOLD.into());
    }
    let updated = record(lab, next, proof.as_deref(), None)?;
    let journal = lab.join("journal");
    private_dir(&journal)?;
    let (_journal, entries) = crate::v3::deletion::verified_head(&journal, next)?;
    if hash(&json!(&entries[..entries.len() - 2])) != current.digest {
        return Err(HOLD.into());
    }
    publish(dir, &guard, HEAD, updated, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
        path::PathBuf,
    };
    struct Lab(PathBuf);
    impl Lab {
        fn new() -> Result<Self> {
            let token: String = rusqlite::Connection::open_in_memory()
                .map_err(err)?
                .query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))
                .map_err(err)?;
            let dir = std::env::temp_dir()
                .canonicalize()
                .map_err(err)?
                .join(format!("ion-custody-{token}"));
            fs::DirBuilder::new()
                .mode(0o700)
                .create(&dir)
                .map_err(err)?;
            let lab = Lab(dir);
            for name in ["lab", "lab/journal", "trusted", "other"] {
                fs::DirBuilder::new()
                    .mode(0o700)
                    .create(lab.0.join(name))
                    .map_err(err)?;
            }
            Ok(lab)
        }
    }
    impl Drop for Lab {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn initial() -> Head {
        Head {
            lineage: "a".repeat(32),
            sequence: 0,
            digest: hash(&json!([])),
        }
    }

    #[test]
    fn activated_lineage_and_real_checkpoint_round_trip() -> Result<()> {
        use crate::v3::{Source, activation, deletion, recovery};
        use std::time::{Duration, SystemTime};
        let fixture = Lab::new()?;
        let lab = &fixture.0.join("lab");
        let dir = &fixture.0.join("trusted");
        let home = lab.join("profile");
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&home)
            .map_err(err)?;
        let input = lab.join("projects.json");
        fs::write(
            &input,
            include_bytes!("../../../tests/fixtures/v3/electron.json"),
        )
        .map_err(err)?;
        let source = Source::Electron(&input);
        let mut profile = activation::open(&home, source)?;
        let journal = lab.join("journal");
        let head = deletion::initialize(&profile.db, &journal)?;
        initialize(dir, lab, &head)?;
        profile.edit_chat("p1", &json!({"id":"t1","title":"Synthetic"}))?;
        let proof = recovery::capture(
            &profile,
            source,
            &head,
            SystemTime::now() + Duration::from_secs(300),
        )?;
        checkpoint(dir, lab, &head, &proof)?;
        let next = deletion::delete_task(&mut profile.db, &journal, &head, "t1")?;
        advance(dir, lab, &head, &next)?;
        let (stored, saved) = load(dir, lab)?;
        assert!(same(&stored, &next));
        assert_eq!(saved, Some(proof));
        Ok(())
    }

    #[test]
    fn exclusive_checkpoint_and_verified_pair() -> Result<()> {
        let fixture = Lab::new()?;
        let lab = &fixture.0.join("lab");
        let dir = &fixture.0.join("trusted");
        let head = initial();
        let proof = hash(&json!("synthetic"));
        assert!(load(dir, lab).is_err());
        initialize(dir, lab, &head)?;
        assert!(initialize(dir, lab, &head).is_err());
        assert!(load(dir, &fixture.0.join("other")).is_err());
        assert!(load(dir, lab)?.1.is_none());
        let mut foreign = head.clone();
        foreign.lineage = "b".repeat(32);
        assert!(checkpoint(dir, lab, &foreign, &proof).is_err());
        assert!(checkpoint(dir, lab, &head, "secret").is_err());
        checkpoint(dir, lab, &head, &proof)?;
        assert!(checkpoint(dir, lab, &head, &proof).is_err());
        let pair = json!([
            [head.lineage, 1, "d", "task", "t", "intent", 0],
            [head.lineage, 2, "d", "task", "t", "committed", 0]
        ]);
        let mut journal = private_file(&lab.join("journal/deletions.jsonl"), true)?;
        writeln!(journal, "{}", pair[0]).map_err(err)?;
        let next = Head {
            lineage: head.lineage.clone(),
            sequence: 2,
            digest: hash(&pair),
        };
        assert!(advance(dir, lab, &head, &next).is_err());
        writeln!(journal, "{}", pair[1]).map_err(err)?;
        drop(journal);
        advance(dir, lab, &head, &next)?;
        assert!(advance(dir, lab, &head, &next).is_err());
        assert!(advance(dir, lab, &next, &head).is_err());
        let (saved, kept) = load(dir, lab)?;
        assert!(same(&saved, &next));
        assert_eq!(kept, Some(proof));
        fs::remove_file(dir.join(CHECKPOINT)).map_err(err)?;
        assert!(load(dir, lab).is_err());
        Ok(())
    }

    #[test]
    fn reviewed_head_requires_the_exact_prior_proof_and_seal() -> Result<()> {
        let fixture = Lab::new()?;
        let lab = &fixture.0.join("lab");
        let dir = &fixture.0.join("trusted");
        let head = initial();
        let proof = hash(&json!("checkpoint"));
        let first = hash(&json!("first"));
        let next = hash(&json!("next"));
        initialize(dir, lab, &head)?;
        checkpoint(dir, lab, &head, &proof)?;
        check_review(dir, lab, &head, &proof, None, Some(&first))?;
        let saved = fs::read(dir.join(HEAD)).map_err(err)?;
        assert!(load(dir, lab).is_err());
        assert_eq!(restored(dir, lab)?.1, proof);
        let mut stale = head.clone();
        stale.sequence += 2;
        for (h, p, old) in [
            (&stale, &proof, Some(first.as_str())),
            (&head, &next, Some(first.as_str())),
            (&head, &proof, None),
        ] {
            assert!(check_review(dir, lab, h, p, old, Some(&next)).is_err());
            assert_eq!(fs::read(dir.join(HEAD)).map_err(err)?, saved);
        }
        check_review(dir, lab, &head, &proof, Some(&first), Some(&next))?;
        assert!(check_review(dir, lab, &head, &proof, Some(&first), None).is_err());
        check_review(dir, lab, &head, &proof, Some(&next), None)
    }

    #[test]
    fn custody_fails_closed_on_unsafe_or_partial_files() -> Result<()> {
        let fixture = Lab::new()?;
        let lab = &fixture.0.join("lab");
        let dir = &fixture.0.join("trusted");
        assert!(initialize(&lab.join("journal"), lab, &initial()).is_err());
        initialize(dir, lab, &initial())?;
        let guard = lock(dir, lab, false)?;
        assert!(load(dir, lab).is_err());
        drop(guard);
        let path = dir.join(HEAD);
        let copy = fixture.0.join("copy");
        fs::hard_link(&path, &copy).map_err(err)?;
        assert!(load(dir, lab).is_err());
        fs::remove_file(&copy).map_err(err)?;
        fs::rename(&path, &copy).map_err(err)?;
        symlink(&copy, &path).map_err(err)?;
        assert!(load(dir, lab).is_err());
        fs::remove_file(&path).map_err(err)?;
        fs::rename(&copy, &path).map_err(err)?;
        private_file(&dir.join(".pending"), true)?;
        assert!(load(dir, lab).is_err());
        fs::remove_file(dir.join(".pending")).map_err(err)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).map_err(err)?;
        assert!(load(dir, lab).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(err)?;
        fs::write(&path, "{").map_err(err)?;
        assert!(load(dir, lab).is_err());
        Ok(())
    }
}
