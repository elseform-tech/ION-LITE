//! Last-mile evidence checks. The host separately authorizes the recipient and account.
//! Capture workspace evidence outside the writer. Validation uses only SQLite and this snapshot.
use super::{conflict, feedback, observations as obs, policy, store::TTL};
use crate::{Result, err, v3::hash};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Files {
    path: PathBuf,
    markers: Vec<(&'static str, String)>,
    package: Option<String>,
}

pub(super) fn read_files(path: &Path, markers: bool, package: bool) -> Files {
    if !markers && !package {
        return Files::default();
    }
    let Some(root) = obs::Root::open(path) else {
        return Files::default();
    };
    Files {
        path: path.into(),
        markers: if markers { root.markers() } else { vec![] },
        package: if package { root.package_digest() } else { None },
    }
}

struct Entry {
    project: String,
    dept: Option<String>,
    key: String,
    category: String,
    origin: String,
    authority: String,
    content: String,
    digest: String,
    path: String,
    expires: Option<i64>,
}

fn read(db: &Connection, project: &str, id: &str, now: i64) -> Result<Option<Entry>> {
    db.query_row("SELECT department_id,fact_key,category,origin,authority,content,digest,workspace_path,expires_at
      FROM memory_entries JOIN projects USING(project_id)
      WHERE entry_id=? AND project_id=? AND state='active' AND (expires_at IS NULL OR expires_at>?)
      AND (origin='manual' OR authority='default') AND length(CAST(content AS BLOB)) BETWEEN 1 AND 512",
      params![id,project,now],|r|Ok(Entry {
        project:project.to_owned(),dept:r.get(0)?,key:r.get(1)?,category:r.get(2)?,origin:r.get(3)?,
        authority:r.get(4)?,content:r.get(5)?,digest:r.get(6)?,path:r.get(7)?,expires:r.get(8)?,
      })).optional().map_err(err)
}

fn suppressed(db: &Connection, e: &Entry, dept: Option<&str>) -> Result<bool> {
    let sql = if dept.is_some() {
        "SELECT EXISTS(SELECT 1 FROM forgotten_facts WHERE project_id=?1 AND fact_key=?2 AND digest=?3 AND department_id=?4)"
    } else {
        "SELECT EXISTS(SELECT 1 FROM forgotten_facts WHERE project_id=?1 AND fact_key=?2 AND digest=?3 AND department_id IS NULL AND ?4 IS NULL)"
    };
    db.query_row(sql, params![e.project, e.key, e.digest, dept], |r| r.get(0))
        .map_err(err)
}

fn intact(e: &Entry) -> bool {
    let digest = if e.origin == "manual" {
        feedback::digest(&e.key, &e.content, e.dept.is_some())
    } else {
        hash(&json!([e.key, e.content]))[7..].to_string()
    };
    conflict::validate_key(&e.key, &e.authority)
        && e.digest == digest
        && !e.content.is_empty()
        && e.content.trim() == e.content
        && !e.content.chars().any(char::is_control)
}

struct Source {
    task: String,
    turn: String,
    job: Option<String>,
    evidence: Option<String>,
    observed: i64,
    key: String,
}

fn sources(db: &Connection, id: &str, project: &str) -> Result<Vec<Source>> {
    // Use the entry_id primary key prefix rather than a project-wide index.
    let mut stmt = db
        .prepare_cached(
            "SELECT task_id,turn_id,job_id,evidence_id,observed_at,source_key
        FROM memory_sources WHERE entry_id=? AND +project_id=? LIMIT 5",
        )
        .map_err(err)?;
    stmt.query_map(params![id, project], |r| {
        Ok(Source {
            task: r.get(0)?,
            turn: r.get(1)?,
            job: r.get(2)?,
            evidence: r.get(3)?,
            observed: r.get(4)?,
            key: r.get(5)?,
        })
    })
    .map_err(err)?
    .collect::<rusqlite::Result<_>>()
    .map_err(err)
}

fn legacy(e: &Entry, s: &Source) -> bool {
    e.origin == "file"
        && e.dept.is_some()
        && s.job.is_some()
        && s.evidence.is_none()
        && s.key == hash(&json!([s.task, s.turn, s.job, e.key]))[7..]
}

fn native(db: &Connection, e: &Entry, s: &Source, now: i64) -> Result<bool> {
    if e.expires
        .is_some_and(|end| end != s.observed.saturating_add(TTL))
    {
        return Ok(false);
    }
    let old = legacy(e, s);
    if !old && s.key != hash(&json!([s.task, s.turn, s.job, s.evidence, e.key]))[7..] {
        return Ok(false);
    }
    db.query_row("SELECT EXISTS(SELECT 1 FROM turns t JOIN tasks a USING(task_id)
      JOIN submissions b USING(task_id,turn_id,project_id)
      WHERE t.turn_id=?1 AND a.task_id=?2 AND a.project_id=?3 AND t.origin='native'
      AND t.phase='terminal' AND t.outcome='done' AND t.ended_at<=?4
      AND ?5 BETWEEN t.created_at AND t.ended_at
      AND ((?6 AND json_type(t.verification_policy,'$.memory') IS NULL) OR
       (NOT ?6 AND t.verification_policy->>'$.memory.eligible'=1 AND t.verification_policy->>'$.memory.skip'=0
         AND t.verification_policy->>'$.memory.version'=1
         AND (?7 OR t.verification_policy->>'$.memory.share'=1)
         AND (?8<>'file' OR t.verification_policy->>'$.memory.files'=1)
         AND ((?8='file' AND ?9<>'project.package-json') OR t.verification_policy->>'$.memory.feedback'=1)
         AND (?8='check' OR ?5=t.ended_at))))",
      params![s.turn,s.task,e.project,now,s.observed,old,e.dept.is_some(),e.origin,e.key],|r|r.get(0)).map_err(err)
}

fn decision(db: &Connection, e: &Entry, s: &Source) -> Result<bool> {
    if s.job.is_some() || s.evidence.is_some() {
        return Ok(false);
    }
    let row: Option<(String, Value)> = db
        .query_row(
            "SELECT prompt,recipients FROM turns WHERE turn_id=?
        AND length(CAST(prompt AS BLOB))<=8192 AND length(CAST(recipients AS BLOB))<=65536",
            [&s.turn],
            |r| r.try_into(),
        )
        .optional()
        .map_err(err)?;
    let Some((prompt, recipients)) = row else {
        return Ok(false);
    };
    let targets = targets(db, &e.project, &recipients)?;
    let candidates = feedback::extract(&prompt, &targets, 48);
    let mut matching = candidates
        .iter()
        .filter(|c| c.department == e.dept && c.key == e.key)
        .peekable();
    Ok(matching.peek().is_some()
        && matching.all(|c| c.content == e.content && c.category == e.category))
}

fn targets(db: &Connection, project: &str, recipients: &Value) -> Result<Vec<(String, String)>> {
    let mut targets = policy::bindings(db, project, recipients)?;
    // A department rename preserves the original ID. Never retarget by name alone.
    if let Some(items) = recipients["items"]
        .as_array()
        .filter(|items| items.len() <= 48)
    {
        for item in items.iter().filter(|i| i["kind"] == "department") {
            if let (Some(name), Some(id)) = (item["name"].as_str(), item["id"].as_str()) {
                targets.push((name.into(), id.into()));
            }
        }
    }
    Ok(targets)
}

fn worker(db: &Connection, e: &Entry, s: &Source, job: &str) -> Result<bool> {
    let sql = format!(
        "{} AND j.job_id=?2 AND p.project_id=?3 AND j.ended_at BETWEEN t.created_at AND t.ended_at
        AND (?4 IS NULL OR m.department_id=?4) AND (?5=0 OR ?6<=j.ended_at)",
        obs::WORKERS
    );
    let dept: Option<Option<String>> = db
        .query_row(
            &sql,
            params![s.turn, job, e.project, e.dept, legacy(e, s), s.observed],
            |r| r.get(1),
        )
        .optional()
        .map_err(err)?;
    let Some(dept) = dept else { return Ok(false) };
    if e.dept.is_none() && dept.is_some() && suppressed(db, e, dept.as_deref())? {
        return Ok(false);
    }
    Ok(true)
}

fn promoted(e: &Entry, s: &Source, files: &Files) -> bool {
    e.origin == "file"
        && e.category == "fact"
        && e.dept.is_none()
        && s.job.is_none()
        && s.evidence.is_none()
        && e.content == "The root package.json contains a JSON object."
        && files.package.is_some()
}

fn observed(db: &Connection, e: &Entry, s: &Source, files: &Files) -> Result<bool> {
    if files.path != Path::new(&e.path) {
        return Ok(false);
    }
    if e.key == "project.package-json" {
        return Ok(promoted(e, s, files));
    }
    let Some(job) = s.job.as_deref() else {
        return Ok(false);
    };
    if !worker(db, e, s, job)? {
        return Ok(false);
    }
    if e.origin == "file" {
        return Ok(s.evidence.is_none()
            && e.category == "fact"
            && files
                .markers
                .iter()
                .any(|(key, text)| *key == e.key && *text == e.content));
    }
    verified(db, e, s, job, files)
}

fn verified(db: &Connection, e: &Entry, s: &Source, job: &str, files: &Files) -> Result<bool> {
    if e.origin != "check"
        || e.key != obs::KEY
        || e.content != obs::BODY
        || e.dept.is_none()
        || e.category != "lesson"
    {
        return Ok(false);
    }
    let Some(file) = files.package.as_deref() else {
        return Ok(false);
    };
    Ok(obs::proof(db, &s.turn, job)?.is_some_and(|proof| {
        proof.observed == s.observed && proof.matches_package(file) && Some(proof.id) == s.evidence
    }))
}

pub(super) fn valid(
    db: &Connection,
    project: &str,
    id: &str,
    now: i64,
    files: &Files,
) -> Result<bool> {
    if !db.is_autocommit() || now < 0 {
        return Ok(false);
    }
    let Some(e) = read(db, project, id, now)? else {
        return Ok(false);
    };
    if !intact(&e) || suppressed(db, &e, e.dept.as_deref())? {
        return Ok(false);
    }
    let links = sources(db, id, project)?;
    if e.origin == "manual" {
        return Ok(links.is_empty());
    }
    learned(db, &e, links, now, files)
}

fn learned(
    db: &Connection,
    e: &Entry,
    links: Vec<Source>,
    now: i64,
    files: &Files,
) -> Result<bool> {
    if links.len() > 4 {
        return Ok(false);
    }
    for s in links {
        if !native(db, e, &s, now)? {
            continue;
        }
        let accepted = if e.origin == "user" {
            decision(db, e, &s)?
        } else {
            observed(db, e, &s, files)?
        };
        if accepted {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::tests::{DEPT, SCOPE, fixture, run};
    use super::*;
    use crate::v3::{
        dispatch::Write,
        evidence::{self, Observed},
        hybrid::tests::Lab,
    };
    use std::fs;

    #[test]
    fn original_instruction_and_manual_edit_are_independent() -> Result<()> {
        let lab = Lab::new()?;
        let mut s = fixture(&lab)?;
        s.configure("p", SCOPE, false, true, false)?;
        run(&mut s, "user", "Design, always use npm.", DEPT)?;
        let id: String = s
            .profile
            .db
            .query_row("SELECT entry_id FROM memory_entries", [], |r| r.get(0))
            .map_err(err)?;
        assert!(valid(&s.profile.db, "p", &id, 100, &Files::default())?);
        assert!(!valid(&s.profile.db, "q", &id, 100, &Files::default())?);
        s.profile
            .db
            .execute_batch("UPDATE departments SET name='New name' WHERE department_id='d'")
            .map_err(err)?;
        assert!(valid(&s.profile.db, "p", &id, 100, &Files::default())?);
        s.profile.db.execute_batch("UPDATE turns SET prompt='Design, always use npm. Design, always use pnpm.' WHERE turn_id='user'",
            )
            .map_err(err)?;
        assert!(!valid(&s.profile.db, "p", &id, 100, &Files::default())?);
        let note = s.note("p", &id)?;
        s.edit(&note, SCOPE, "Use pnpm.", 101)?;
        assert!(valid(&s.profile.db, "p", &id, 102, &Files::default())?);
        s.profile
            .db
            .execute_batch("UPDATE memory_entries SET content='untrusted'")
            .map_err(err)?;
        assert!(!valid(&s.profile.db, "p", &id, 103, &Files::default())?);
        Ok(())
    }

    fn lab_db(lab: &Lab) -> Result<Connection> {
        let db = obs::tests::fixture(lab)?;
        db.execute_batch(include_str!("../../../../migrations/005.sql"))
            .map_err(err)?;
        db.execute_batch(r#"INSERT INTO memory_settings VALUES('p','auto',hex(zeroblob(32)),1,1,1,1,0,1);
        UPDATE turns SET verification_policy='{"memory":{"eligible":true,"skip":false,"version":1,"files":1,"feedback":1,"share":1}}' WHERE turn_id='u';"#).map_err(err)?;
        Ok(db)
    }

    fn attach(
        db: &Connection,
        key: &str,
        text: &str,
        job: Option<&str>,
        proof: Option<&str>,
        old: bool,
    ) -> Result<()> {
        let dept = if proof.is_some() || old {
            Some("dept")
        } else {
            None
        };
        let (origin, category) = if proof.is_some() {
            ("check", "lesson")
        } else {
            ("file", "fact")
        };
        let digest = hash(&json!([key, text]));
        let identity = if old {
            json!(["t", "u", job, key])
        } else {
            json!(["t", "u", job, proof, key])
        };
        let at = if old { 1 } else { 2 };
        db.execute_batch(
            "UPDATE turns SET phase='terminal',outcome='done',ended_at=2 WHERE turn_id='u'",
        )
        .map_err(err)?;
        db.execute(
            "INSERT INTO memory_entries VALUES('id','p',?,?,?,'default',?,?,?,1,'active',1,2,NULL)",
            params![dept, key, category, origin, text, &digest[7..]],
        )
        .map_err(err)?;
        db.execute(
            "INSERT INTO memory_sources VALUES('id',?,'p','t','u',?,?,?)",
            params![&hash(&identity)[7..], job, proof, at],
        )
        .map_err(err)?;
        Ok(())
    }

    #[test]
    fn snapshot_is_selective_and_bound_to_the_workspace() -> Result<()> {
        let lab = Lab::new()?;
        let other = Lab::new()?;
        let db = lab_db(&lab)?;
        for root in [&lab.0, &other.0] {
            fs::write(root.join("Cargo.toml"), "").map_err(err)?;
            fs::write(root.join("package.json"), "{}").map_err(err)?;
        }
        attach(
            &db,
            "project.build",
            "Project root contains a Rust Cargo manifest.",
            Some("one"),
            None,
            false,
        )?;
        for markers in [false, true] {
            for package in [false, true] {
                let files = read_files(&lab.0, markers, package);
                assert_eq!(files.package.is_some(), package);
                assert_eq!(files.markers.len(), usize::from(markers));
                assert_eq!(valid(&db, "p", "id", 3, &files)?, markers);
            }
        }
        assert!(!valid(
            &db,
            "p",
            "id",
            3,
            &read_files(&other.0, true, true)
        )?);
        Ok(())
    }

    #[test]
    fn pinned_check_requires_the_exact_live_input() -> Result<()> {
        let lab = Lab::new()?;
        let mut db = lab_db(&lab)?;
        let path = lab.0.join("package.json");
        fs::write(&path, "{}").map_err(err)?;
        let id = evidence::observe(
            &mut db,
            Write {
                revision: 0,
                turn: "u",
                now: 2,
            },
            obs::check("one", &[("package.json", b"{}")]),
            Observed::Pass,
            "not a source",
        )?;
        attach(&db, obs::KEY, obs::BODY, Some("one"), Some(&id), false)?;
        assert!(valid(&db, "p", "id", 3, &read_files(&lab.0, false, true))?);
        let captured = read_files(&lab.0, false, true);
        assert!(!valid(&db, "p", "id", 3, &read_files(&lab.0, true, false))?);
        fs::write(&path, "{ }").map_err(err)?;
        assert!(valid(&db, "p", "id", 3, &captured)?);
        assert!(!valid(&db, "p", "id", 3, &read_files(&lab.0, false, true))?);
        fs::write(&path, "{}").map_err(err)?;
        db.execute_batch("UPDATE memory_sources SET source_key=hex(zeroblob(32))")
            .map_err(err)?;
        assert!(!valid(&db, "p", "id", 3, &read_files(&lab.0, false, true))?);
        Ok(())
    }

    #[test]
    fn shared_marker_respects_source_suppression_and_migrated_keys() -> Result<()> {
        let lab = Lab::new()?;
        let file = lab.0.join("Cargo.toml");
        for old in [true, false] {
            let db = lab_db(&lab)?;
            if old {
                db.execute_batch("UPDATE turns SET verification_policy='{}'")
                    .map_err(err)?;
            }
            attach(
                &db,
                "project.build",
                "Project root contains a Rust Cargo manifest.",
                Some("one"),
                None,
                old,
            )?;
            assert!(!valid(&db, "p", "id", 3, &read_files(&lab.0, true, false))?);
            fs::write(&file, "").map_err(err)?;
            assert!(!valid(&db, "p", "id", 3, &read_files(&lab.0, false, true))?);
            assert!(valid(&db, "p", "id", 3, &read_files(&lab.0, true, false))?);
            db.execute_batch("INSERT INTO forgotten_facts SELECT project_id,'dept',fact_key,digest,2 FROM memory_entries").map_err(err)?;
            assert!(!valid(&db, "p", "id", 3, &read_files(&lab.0, true, false))?);
            fs::remove_file(&file).map_err(err)?;
        }
        Ok(())
    }

    #[test]
    fn independent_shared_observation_needs_a_current_object() -> Result<()> {
        let lab = Lab::new()?;
        let mut db = lab_db(&lab)?;
        attach(
            &db,
            "project.package-json",
            "The root package.json contains a JSON object.",
            None,
            None,
            false,
        )?;
        let file = lab.0.join("package.json");
        fs::write(&file, "{}").map_err(err)?;
        assert!(valid(&db, "p", "id", 3, &read_files(&lab.0, false, true))?);
        let files = read_files(&lab.0, false, true);
        let tx = db.transaction().map_err(err)?;
        assert!(!valid(&tx, "p", "id", 3, &files)?);
        tx.rollback().map_err(err)?;
        fs::write(&file, "[]").map_err(err)?;
        assert!(!valid(&db, "p", "id", 3, &read_files(&lab.0, false, true))?);
        Ok(())
    }
}
