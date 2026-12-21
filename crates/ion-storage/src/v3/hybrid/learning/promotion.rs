//! Two private checks may trigger an independent host observation. The transient
//! proof is a writer fence only. Neither its identifiers nor private text are saved.
use super::{Candidate, observations as obs, store::TTL};
use crate::{Result, err, v3::hash};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use std::path::Path;

const KEY: &str = "project.package-json";
const BODY: &str = "The root package.json contains a JSON object.";

fn digest(key: &str, body: &str) -> String {
    hash(&json!([key, body]))[7..].to_string()
}

struct Witness {
    job: String,
    dept: String,
    project: String,
    root: String,
    proof: obs::Proof,
}

fn witness(db: &Connection, turn: &str, job: &str, now: i64) -> Result<Option<Witness>> {
    let Some(proof) = obs::proof(db, turn, job)? else {
        return Ok(None);
    };
    if !proof.registered() {
        return Ok(None);
    }
    let sql = format!(
        "{} AND j.job_id=?2 AND m.department_id IS NOT NULL
        AND j.ended_at BETWEEN t.created_at AND coalesce(t.ended_at,?3)
        AND ?4 BETWEEN t.created_at AND coalesce(t.ended_at,?3)
        AND ?4<=?3 AND ?4>?5 AND coalesce(t.ended_at,?3)<=?3
        AND EXISTS(SELECT 1 FROM memory_settings s WHERE s.project_id=p.project_id
          AND mode='auto' AND share_project=1 AND learn_feedback=1 AND learn_files=1 AND use_open=1)
        AND NOT EXISTS(SELECT 1 FROM forgotten_facts f WHERE f.project_id=p.project_id
          AND f.department_id=m.department_id AND f.fact_key=?6 AND f.digest=?7)
        AND NOT EXISTS(SELECT 1 FROM forgotten_facts f WHERE f.project_id=p.project_id
          AND f.department_id IS NULL AND f.fact_key=?8 AND f.digest=?9)",
        obs::WORKERS
    );
    let Some((dept, root, project)) = db
        .prepare_cached(&sql)
        .map_err(err)?
        .query_row(
            params![
                turn,
                job,
                now,
                proof.observed,
                now.saturating_sub(TTL),
                obs::KEY,
                digest(obs::KEY, obs::BODY),
                KEY,
                digest(KEY, BODY)
            ],
            |r| Ok((r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(err)?
    else {
        return Ok(None);
    };
    Ok(Some(Witness {
        job: job.into(),
        dept,
        project,
        root,
        proof,
    }))
}

struct Prior {
    task: String,
    turn: String,
    job: String,
    id: String,
    key: String,
}

fn prior(db: &Connection, turn: &str, current: &Witness, now: i64) -> Result<Vec<Prior>> {
    // At most four current proofs per key. Bound the audience search as well.
    let mut stmt=db.prepare_cached("WITH roster AS MATERIALIZED
      (SELECT department_id FROM departments WHERE project_id=?1 AND department_id<>?2 ORDER BY position LIMIT 48)
      SELECT s.task_id,s.turn_id,s.job_id,s.evidence_id,s.source_key FROM roster d
      CROSS JOIN memory_entries m ON m.project_id=?1 AND m.department_id=d.department_id AND m.fact_key=?3
      CROSS JOIN memory_sources s ON s.entry_id=m.entry_id AND s.project_id=m.project_id
      JOIN turns t ON t.turn_id=s.turn_id
      JOIN evidence e ON e.evidence_id=s.evidence_id AND e.job_id=s.job_id AND e.turn_id=s.turn_id
      WHERE m.origin='check' AND m.category='lesson' AND m.state='active' AND m.authority='default'
        AND m.digest=?4 AND m.content=?5 AND (m.expires_at IS NULL OR m.expires_at>?6)
        AND s.turn_id<>?7 AND t.phase='terminal' AND t.outcome='done' AND s.observed_at=e.observed_at
        AND s.job_id IS NOT NULL AND s.evidence_id IS NOT NULL AND e.input_digest<>?8
        AND EXISTS(SELECT 1 FROM jobs WHERE job_id=s.job_id AND actor_snapshot->>'$.department.id'=m.department_id)
      ORDER BY s.observed_at DESC,s.source_key LIMIT 48").map_err(err)?;
    stmt.query_map(
        params![
            current.project,
            current.dept,
            obs::KEY,
            digest(obs::KEY, obs::BODY),
            obs::BODY,
            now,
            turn,
            current.proof.digest
        ],
        |r| {
            Ok(Prior {
                task: r.get(0)?,
                turn: r.get(1)?,
                job: r.get(2)?,
                id: r.get(3)?,
                key: r.get(4)?,
            })
        },
    )
    .map_err(err)?
    .collect::<rusqlite::Result<_>>()
    .map_err(err)
}

fn fence(current: &Witness, other: &Witness) -> String {
    hash(&json!([
        current.project,
        current.root,
        current.job,
        current.dept,
        current.proof.id,
        current.proof.fingerprint(),
        current.proof.observed,
        other.job,
        other.dept,
        other.proof.id,
        other.proof.fingerprint(),
        other.proof.observed
    ]))
}

fn pair(db: &Connection, turn: &str, current: &Witness, now: i64) -> Result<Option<String>> {
    for Prior {
        task,
        turn: old,
        job,
        id,
        key,
    } in prior(db, turn, current, now)?
    {
        if key != hash(&json!([task, old, job, id, obs::KEY]))[7..] {
            continue;
        }
        let Some(other) = witness(db, &old, &job, now)? else {
            continue;
        };
        if current.project == other.project
            && current.dept != other.dept
            && id == other.proof.id
            && id != current.proof.id
        {
            return Ok(Some(fence(current, &other)));
        }
    }
    Ok(None)
}

pub(super) fn propose(
    db: &Connection,
    turn: &str,
    candidates: &[Candidate],
    now: i64,
) -> Result<Option<Candidate>> {
    if !db.is_autocommit() || candidates.len() >= 48 {
        return Ok(None);
    }
    for c in candidates
        .iter()
        .filter(|c| c.origin == "check" && c.key == obs::KEY)
    {
        let Some(job) = c.job.as_deref() else {
            continue;
        };
        let Some(current) = witness(db, turn, job, now)? else {
            continue;
        };
        if !obs::valid(db, turn, c)? {
            continue;
        }
        let Some(token) = pair(db, turn, &current, now)? else {
            continue;
        };
        let Some(fresh) = obs::revalidate(db, turn, job, Path::new(&current.root))? else {
            return Ok(None);
        };
        if fresh.fingerprint() != current.proof.fingerprint() {
            return Ok(None);
        }
        return Ok(Some(Candidate {
            department: None,
            key: KEY.into(),
            category: "fact",
            origin: "file",
            content: BODY.into(),
            job: None,
            evidence: None,
            correction: false,
            observed: Some(now),
            proof: Some(json!([job, token]).to_string()),
        }));
    }
    Ok(None)
}

pub(super) fn valid(db: &Connection, turn: &str, c: &Candidate, now: i64) -> Result<bool> {
    if c.key != KEY
        || c.content != BODY
        || c.job.is_some()
        || c.evidence.is_some()
        || c.department.is_some()
        || c.observed != Some(now)
    {
        return Ok(false);
    }
    let done:bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM turns WHERE turn_id=? AND phase='terminal' AND outcome='done' AND ended_at=?)",
        params![turn,now],|r|r.get(0)).map_err(err)?;
    if !done {
        return Ok(false);
    }
    let Some((job, token)) = c
        .proof
        .as_deref()
        .and_then(|v| serde_json::from_str::<(String, String)>(v).ok())
    else {
        return Ok(false);
    };
    let Some(current) = witness(db, turn, &job, now)? else {
        return Ok(false);
    };
    Ok(pair(db, turn, &current, now)? == Some(token))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::v3::{
        dispatch::Write,
        evidence::{self, Check, Observed, Stage},
        hybrid::tests::Lab,
    };
    use std::fs;

    fn observe(
        db: &mut Connection,
        turn: &str,
        job: &str,
        revision: i64,
        body: &[u8],
    ) -> Result<String> {
        evidence::observe(
            db,
            Write {
                turn,
                revision,
                now: revision + 3,
            },
            Check {
                job: Some(job),
                stage: Stage::Team,
                key: obs::KEY,
                scope: "root",
                configuration: b"json-object",
                verifier_version: "1",
                inputs: &[("package.json", body)],
            },
            Observed::Pass,
            "Private report",
        )
    }

    fn fixture(lab: &Lab, old: &[u8]) -> Result<Connection> {
        let mut db = Connection::open_in_memory().map_err(err)?;
        db.execute_batch("PRAGMA foreign_keys=ON;PRAGMA trusted_schema=OFF;")
            .map_err(err)?;
        db.execute_batch(include_str!("../../../../migrations/003.sql"))
            .map_err(err)?;
        db.execute_batch(include_str!("../../../../migrations/005.sql"))
            .map_err(err)?;
        db.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at,activated_at)
            VALUES(1,'local','g1',0,'e','fresh',0,1)").map_err(err)?;
        db.execute_batch(include_str!("../../../../tests/fixtures/v3/graph.sql"))
            .map_err(err)?;
        db.execute(
            "UPDATE projects SET workspace_path=? WHERE project_id='p'",
            [lab.0.to_str()],
        )
        .map_err(err)?;
        db.execute_batch(r#"INSERT INTO memory_settings VALUES('p','auto',hex(zeroblob(32)),1,1,1,1,0,1);
          INSERT INTO departments(project_id,department_id,position,name,name_key,purpose) VALUES('p','build',1,'Build','build','Build');
          UPDATE members SET is_reviewer=0,department_id='build' WHERE member_id='qa';
          UPDATE operations SET state='succeeded',result='{}';
          UPDATE jobs SET status='done',ended_at=2,actor_snapshot='{"department":{"id":"dept","temporary":false}}';"#).map_err(err)?;
        let evidence = observe(&mut db, "u", "one", 0, old)?;
        db.execute_batch(r#"UPDATE turns SET phase='terminal',outcome='done',ended_at=3 WHERE turn_id='u';
          INSERT INTO turns(turn_id,task_id,seq,prompt,recipients,limits,access,route,routing,phase,review_requirement,review_state,verification_policy,origin,created_at)
          VALUES('w','t',2,'Check','{}','{}','approval','coordinator','{}','running','none','none','{}','native',4);
          INSERT INTO operations(operation_id,task_id,turn_id,principal_key,logical_id,tool_name,args_digest,state,result,created_at)
          VALUES('next','t','w','chief','run','ion_dispatch',hex(zeroblob(32)),'succeeded','{}',4);
          INSERT INTO jobs(job_id,turn_id,seq,dispatch_id,actor_key,temporary,kind,actor_snapshot,routing,assignment,access,execution_scope,status,review_state,integration,origin,queued_at,ended_at)
          VALUES('current','w',1,'next','qa',0,'worker','{"department":{"id":"build","temporary":false}}','{}','Read','read_only','{}','done','none','none','native',4,4);"#).map_err(err)?;
        db.execute("INSERT INTO memory_entries VALUES('prior','p','dept',?,'lesson','default','check',?,?,0,'active',1,3,?)",
            params![obs::KEY,obs::BODY,digest(obs::KEY,obs::BODY),TTL+3]).map_err(err)?;
        db.execute(
            "INSERT INTO memory_sources VALUES('prior',?,'p','t','u','one',?,3)",
            params![
                &hash(&json!(["t", "u", "one", evidence, obs::KEY]))[7..],
                evidence
            ],
        )
        .map_err(err)?;
        fs::write(lab.0.join("package.json"), "{}").map_err(err)?;
        observe(&mut db, "w", "current", 1, b"{}")?;
        Ok(db)
    }

    #[test]
    fn common_input_or_changed_root_cannot_promote() -> Result<()> {
        let lab = Lab::new()?;
        let db = fixture(&lab, b"{}")?;
        let checks = obs::collect(&db, "w", true, true, true, 48)?;
        assert_eq!(checks.len(), 1);
        assert!(propose(&db, "w", &checks, 5)?.is_none());
        let db = fixture(&lab, b"{ }")?;
        let checks = obs::collect(&db, "w", true, true, true, 48)?;
        assert!(propose(&db, "w", &checks, TTL + 3)?.is_none());
        fs::write(lab.0.join("package.json"), "[]").map_err(err)?;
        assert!(propose(&db, "w", &checks, 5)?.is_none());
        Ok(())
    }

    #[test]
    fn promotion_requires_live_distinct_unsuppressed_proofs() -> Result<()> {
        let lab = Lab::new()?;
        let mut db = fixture(&lab, b"{ }")?;
        let checks = obs::collect(&db, "w", true, true, true, 48)?;
        let c = propose(&db, "w", &checks, 5)?.ok_or("Missing observation")?;
        assert_eq!(c.content, BODY);
        assert!(c.department.is_none() && c.job.is_none() && c.evidence.is_none());
        db.execute_batch(
            "UPDATE turns SET phase='terminal',outcome='done',ended_at=5 WHERE turn_id='w'",
        )
        .map_err(err)?;
        assert!(valid(&db, "w", &c, 5)?);
        for dept in [Some("dept"), Some("build"), None] {
            let tx = db.transaction().map_err(err)?;
            let (key, body) = if dept.is_some() {
                (obs::KEY, obs::BODY)
            } else {
                (KEY, BODY)
            };
            tx.execute(
                "INSERT INTO forgotten_facts VALUES('p',?,?,?,2)",
                params![dept, key, digest(key, body)],
            )
            .map_err(err)?;
            assert!(!valid(&tx, "w", &c, 5)?);
        }
        for change in [
            "UPDATE memory_settings SET share_project=0",
            "UPDATE memory_settings SET learn_files=0",
            "UPDATE memory_settings SET learn_feedback=0",
            "UPDATE memory_entries SET state='disputed'",
            "DELETE FROM memory_sources",
            "UPDATE memory_sources SET source_key=hex(zeroblob(32))",
            "UPDATE members SET department_id=NULL WHERE member_id='research'",
        ] {
            let tx = db.transaction().map_err(err)?;
            tx.execute_batch(change).map_err(err)?;
            assert!(!valid(&tx, "w", &c, 5)?);
        }
        Ok(())
    }

    use super::super::{
        Session,
        tests::{self as session, SCOPE},
    };
    use crate::v3::{hybrid::tests::count, turns::Outcome};

    fn complete_worker(
        s: &mut Session,
        lab: &Lab,
        turn: &str,
        bot: &str,
        body: &[u8],
    ) -> Result<i64> {
        fs::write(lab.0.join("package.json"), body).map_err(err)?;
        session::workers::verify_package(s, lab, turn, bot, body)?;
        let now = count(&s.profile.db, "SELECT revision FROM profile")? + 1;
        s.finish(turn, now, Outcome::Done, Some("Done"), SCOPE)?;
        Ok(now)
    }

    #[test]
    fn session_persists_only_host_observation_and_respects_forget() -> Result<()> {
        let lab = Lab::new()?;
        let mut s = session::fixture(&lab)?;
        s.configure("p", SCOPE, true, true, true)?;
        complete_worker(&mut s, &lab, "first", "designer", br#"{"name":"private"}"#)?;
        let now = complete_worker(&mut s, &lab, "second", "tester", b"{}")?;
        let db = &s.profile.db;
        let id:String=db.query_row("SELECT entry_id FROM memory_entries JOIN memory_sources USING(entry_id,project_id)
            WHERE project_id='p' AND department_id IS NULL AND origin='file' AND fact_key=? AND content=?
            AND task_id='task-second' AND turn_id='second' AND job_id IS NULL AND evidence_id IS NULL",
            params![KEY,BODY],|r|r.get(0)).map_err(err)?;
        assert_eq!(
            count(
                db,
                "SELECT count(*) FROM memory_sources WHERE job_id IS NULL"
            )?,
            1
        );
        let note = s.note("p", &id)?;
        s.forget(&note)?;
        s.finish("second", now, Outcome::Done, Some("Done"), SCOPE)?;
        complete_worker(&mut s, &lab, "again", "tester", b"{}")?;
        assert_eq!(
            count(
                &s.profile.db,
                "SELECT count(*) FROM memory_entries WHERE department_id IS NULL"
            )?,
            0
        );
        s.close()
    }
}
