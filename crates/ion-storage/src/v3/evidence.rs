//! The trusted verifier supplies the exact inputs it inspected. Never accept a
//! model verdict as a check result or read workspace files inside a transaction.
use super::dispatch::Write;
use crate::{Result, err};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub enum Stage {
    Checkpoint,
    Team,
    Independent,
}
impl Stage {
    fn key(self) -> &'static str {
        match self {
            Self::Checkpoint => "checkpoint",
            Self::Team => "team",
            Self::Independent => "independent",
        }
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Observed {
    Pass,
    Fail,
    Unverified,
}

#[derive(Clone, Copy)]
pub struct Check<'a> {
    /// None denotes Chief. Independent verification requires a reviewer job.
    pub job: Option<&'a str>,
    pub stage: Stage,
    pub key: &'a str,
    pub scope: &'a str,
    pub verifier_version: &'a str,
    /// Canonical, non-secret check configuration. Only its digest is stored.
    pub configuration: &'a [u8],
    /// Verified workspace-relative paths paired with their current bytes.
    pub inputs: &'a [(&'a str, &'a [u8])],
}

fn digest(bytes: &[u8]) -> String {
    format!("sha256:v1:{:x}", Sha256::digest(bytes))
}

impl Check<'_> {
    fn manifest(&self) -> Result<(Value, String)> {
        for key in [self.key, self.scope, self.verifier_version]
            .into_iter()
            .chain(self.job)
        {
            if key.trim().is_empty() || key.trim() != key || key.chars().any(char::is_control) {
                return Err("Invalid verification identity".into());
            }
        }
        let mut files = BTreeMap::new();
        for &(name, content) in self.inputs {
            if name.contains('\\')
                || name.chars().any(char::is_control)
                || name.split('/').any(|p| matches!(p, "" | "." | ".."))
                || files.insert(name, digest(content)).is_some()
            {
                return Err("Expected distinct relative protected inputs".into());
            }
        }
        let manifest = json!({"version":1,"files":files,"verifierVersion":self.verifier_version,
            "configurationDigest":digest(self.configuration)});
        let identity = json!([
            "ion-evidence",
            1,
            self.scope,
            self.stage.key(),
            self.key,
            manifest
        ]);
        Ok((manifest, digest(identity.to_string().as_bytes())))
    }
}

/// A missing check, a changed input, or a different stage can never inherit a pass.
pub fn current(db: &Connection, turn: &str, check: Check<'_>) -> Result<Observed> {
    let (_, hash) = check.manifest()?;
    let row: Option<(String, Option<String>)> = db
        .query_row(
            "SELECT observed,input_digest FROM evidence WHERE turn_id=?1 AND job_id IS ?2
         AND stage=?3 AND check_key=?4 AND scope_key=?5 ORDER BY ordinal DESC LIMIT 1",
            params![turn, check.job, check.stage.key(), check.key, check.scope],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(err)?;
    Ok(match row {
        Some((status, Some(saved))) if saved == hash && status == "pass" => Observed::Pass,
        Some((status, Some(saved))) if saved == hash && status == "fail" => Observed::Fail,
        _ => Observed::Unverified,
    })
}

pub fn observe(
    db: &mut Connection,
    w: Write<'_>,
    check: Check<'_>,
    outcome: Observed,
    summary: &str,
) -> Result<String> {
    if check.inputs.is_empty() && outcome != Observed::Unverified {
        return Err("Missing protected inputs".into());
    }
    let status = match outcome {
        Observed::Pass => "pass",
        Observed::Fail => "fail",
        Observed::Unverified => "unverified",
    };
    append(db, w, check, status, summary, None)
}

/// Supply the changed input snapshot and the prior observation ID, never a new verdict.
pub fn invalidate(
    db: &mut Connection,
    w: Write<'_>,
    check: Check<'_>,
    previous: &str,
) -> Result<String> {
    append(
        db,
        w,
        check,
        "superseded",
        "Protected inputs changed. Recheck required.",
        Some(previous),
    )
}

fn append(
    db: &mut Connection,
    w: Write<'_>,
    check: Check<'_>,
    status: &str,
    summary: &str,
    prior: Option<&str>,
) -> Result<String> {
    if summary.trim().is_empty() || w.now < 0 || w.turn.trim().is_empty() {
        return Err("Invalid observation".into());
    }
    let (manifest, hash) = check.manifest()?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let changed = tx.execute(
        "UPDATE profile SET revision=revision+1,first_write_revision=coalesce(first_write_revision,revision+1)
        WHERE singleton=1 AND revision=?1 AND activated_at IS NOT NULL AND (SELECT foreign_keys FROM pragma_foreign_keys)=1
        AND EXISTS(SELECT 1 FROM turns WHERE turn_id=?2 AND origin='native' AND phase IN ('running','waiting','reviewing'))
        AND ((?3 IS NULL AND ?4<>'independent') OR EXISTS(
            SELECT 1 FROM jobs WHERE turn_id=?2 AND job_id=?3 AND origin='native'
            AND status IN ('running','waiting','done')
            AND (?4<>'independent' OR kind='reviewer')))",
        params![w.revision, w.turn, check.job, check.stage.key()],
    ).map_err(err)?;
    if changed != 1 {
        return Err("Inactive profile, stale revision or invalid observation owner".into());
    }
    if let Some(id) = prior {
        let valid: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM (
            SELECT evidence_id,observed,input_digest FROM evidence WHERE turn_id=?1
            AND job_id IS ?2 AND stage=?3 AND check_key=?4 AND scope_key=?5
            ORDER BY ordinal DESC LIMIT 1)
            WHERE evidence_id=?6 AND observed IN ('pass','fail') AND input_digest<>?7)",
                params![
                    w.turn,
                    check.job,
                    check.stage.key(),
                    check.key,
                    check.scope,
                    id,
                    hash
                ],
                |r| r.get(0),
            )
            .map_err(err)?;
        if !valid {
            return Err("No matching current observation with changed inputs".into());
        }
    }
    let id = tx.query_row(
        "INSERT INTO evidence(evidence_id,turn_id,job_id,ordinal,stage,check_key,scope_key,
            input_manifest,input_digest,observed,summary,observed_at,supersedes_id)
        SELECT lower(hex(randomblob(16))),?1,?2,coalesce(max(ordinal),0)+1,?3,?4,?5,?6,?7,?8,?9,?10,?11
        FROM evidence WHERE turn_id=?1 AND job_id IS ?2 RETURNING evidence_id",
        params![w.turn, check.job, check.stage.key(), check.key, check.scope, manifest,
            hash, status, summary, w.now, prior],
        |r| r.get(0),
    ).map_err(err)?;
    if status != "pass" {
        tx.execute(
            "UPDATE turns SET review_state='incomplete' WHERE turn_id=?1",
            [w.turn],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup(db: &Connection) -> Result<()> {
        db.execute_batch("PRAGMA foreign_keys=ON").map_err(err)?;
        db.execute_batch(include_str!("../../migrations/003.sql"))
            .map_err(err)?;
        db.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at,activated_at)
            VALUES(1,'local','g1',0,'epoch','fresh',0,1)").map_err(err)?;
        db.execute_batch(include_str!("../../tests/fixtures/v3/graph.sql"))
            .map_err(err)?;
        Ok(())
    }
    fn check() -> Check<'static> {
        Check {
            job: None,
            stage: Stage::Checkpoint,
            key: "totals",
            scope: "export",
            verifier_version: "1",
            configuration: b"USD",
            inputs: &[("out.csv", b"100")],
        }
    }
    fn w(revision: i64) -> Write<'static> {
        Write {
            turn: "u",
            revision,
            now: 10 + revision,
        }
    }

    #[test]
    fn protected_change_survives_reopen_and_never_promotes_a_checkpoint() -> Result<()> {
        let file = std::env::temp_dir().join(format!(
            "ion-evidence-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut db = Connection::open(&file).map_err(err)?;
        setup(&db)?;
        let original = check();
        let id = observe(&mut db, w(0), original, Observed::Pass, "Totals agree")?;
        assert_eq!(current(&db, "u", original)?, Observed::Pass);
        assert_eq!(
            current(
                &db,
                "u",
                Check {
                    stage: Stage::Team,
                    ..original
                }
            )?,
            Observed::Unverified
        );
        db.execute("UPDATE turns SET review_state='pass' WHERE turn_id='u'", [])
            .map_err(err)?;
        let changed = Check {
            inputs: &[("out.csv", b"101")],
            ..original
        };
        assert_eq!(current(&db, "u", changed)?, Observed::Unverified);
        invalidate(&mut db, w(1), changed, &id)?;
        drop(db);
        let mut db = Connection::open(&file).map_err(err)?;
        db.execute_batch("PRAGMA foreign_keys=ON").map_err(err)?;
        assert_eq!(current(&db, "u", original)?, Observed::Unverified);
        assert_eq!(current(&db, "u", changed)?, Observed::Unverified);
        let team = Check {
            stage: Stage::Team,
            ..changed
        };
        assert_eq!(current(&db, "u", team)?, Observed::Unverified);
        observe(
            &mut db,
            w(2),
            team,
            Observed::Unverified,
            "Registered check unavailable",
        )?;
        assert!(db.query_row("SELECT EXISTS(SELECT 1 FROM evidence a JOIN evidence b ON b.supersedes_id=a.evidence_id
            JOIN turns t ON t.turn_id=a.turn_id WHERE a.evidence_id=?1 AND a.observed='pass' AND b.observed='superseded'
            AND t.review_state='incomplete') AND EXISTS(SELECT 1 FROM evidence WHERE observed='unverified' AND summary='Registered check unavailable')",
            [&id],|r|r.get::<_,bool>(0)).map_err(err)?);
        drop(db);
        std::fs::remove_file(file).map_err(err)
    }
    #[test]
    fn wrong_owner_scope_and_stale_or_failed_writes_cannot_replace_evidence() -> Result<()> {
        let mut db = Connection::open_in_memory().map_err(err)?;
        setup(&db)?;
        let c = check();
        db.execute("UPDATE jobs SET status='running' WHERE job_id='one'", [])
            .map_err(err)?;
        let id = observe(&mut db, w(0), c, Observed::Fail, "Mismatch")?;
        assert_eq!(current(&db, "u", c)?, Observed::Fail);
        let changed = Check {
            inputs: &[("out.csv", b"102")],
            ..c
        };
        assert!(invalidate(&mut db, w(0), changed, &id).is_err());
        assert!(invalidate(&mut db, w(1), c, &id).is_err());
        assert!(
            invalidate(
                &mut db,
                w(1),
                Check {
                    scope: "unrelated",
                    ..changed
                },
                &id
            )
            .is_err()
        );
        assert!(
            observe(
                &mut db,
                Write { turn: "v", ..w(1) },
                Check {
                    job: Some("one"),
                    ..c
                },
                Observed::Pass,
                "Wrong turn"
            )
            .is_err()
        );
        assert!(
            observe(
                &mut db,
                w(1),
                Check {
                    stage: Stage::Independent,
                    ..c
                },
                Observed::Pass,
                "Wrong role"
            )
            .is_err()
        );
        assert!(
            observe(
                &mut db,
                w(1),
                Check {
                    inputs: &[("../out", b"x")],
                    ..c
                },
                Observed::Pass,
                "Bad path"
            )
            .is_err()
        );
        db.execute_batch("UPDATE profile SET activated_at=NULL")
            .map_err(err)?;
        assert!(invalidate(&mut db, w(1), changed, &id).is_err());
        db.execute_batch("UPDATE profile SET activated_at=1;
            CREATE TRIGGER abort_review BEFORE UPDATE OF review_state ON turns BEGIN SELECT RAISE(ABORT,'rollback'); END;").map_err(err)?;
        assert!(invalidate(&mut db, w(1), changed, &id).is_err());
        assert_eq!(current(&db, "u", c)?, Observed::Fail);
        assert_eq!(
            db.query_row("SELECT revision FROM profile", [], |r| r.get::<_, i64>(0))
                .map_err(err)?,
            1
        );
        Ok(())
    }
}
