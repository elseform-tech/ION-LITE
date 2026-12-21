//! Root metadata and one registered verifier. Never consume a report or check summary.
use super::Candidate;
use crate::{
    Result, err,
    v3::evidence::{self, Check, Observed, Stage},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, path::Path};

pub(super) const KEY: &str = "package.json.valid";
pub(super) const BODY: &str = "The root package.json passed JSON object validation.";
const MAX: u64 = 256 * 1024;

#[cfg(unix)]
pub(super) struct Root(std::fs::File);
#[cfg(unix)]
impl Root {
    pub(super) fn open(path: &Path) -> Option<Self> {
        use rustix::fs::{Mode, OFlags, openat};
        use std::{fs::File, path::Component};
        let mut dir = File::open("/").ok()?;
        path.parent()?;
        let mut parts = path.components();
        if parts.next() != Some(Component::RootDir) {
            return None;
        }
        // Keep a directory descriptor throughout. Reject symlinks in every component.
        for part in parts {
            let Component::Normal(name) = part else {
                return None;
            };
            dir = openat(
                &dir,
                name,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .ok()?
            .into();
        }
        Some(Self(dir))
    }
    fn file(&self, name: &str) -> bool {
        use rustix::fs::{AtFlags, FileType, statat};
        statat(&self.0, name, AtFlags::SYMLINK_NOFOLLOW)
            .is_ok_and(|s| FileType::from_raw_mode(s.st_mode) == FileType::RegularFile)
    }
    fn package(&self) -> Option<Vec<u8>> {
        use rustix::fs::{Mode, OFlags, openat};
        use std::{fs::File, io::Read, os::unix::fs::MetadataExt};
        if !self.file("package.json") {
            return None;
        }
        let input: File = openat(
            &self.0,
            "package.json",
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )
        .ok()?
        .into();
        let info = input.metadata().ok()?;
        if !info.is_file() || info.nlink() != 1 || info.len() > MAX {
            return None;
        }
        let mut bytes = Vec::new();
        input.take(MAX + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 != info.len()
            || !serde_json::from_slice::<Value>(&bytes).ok()?.is_object()
        {
            return None;
        }
        Some(bytes)
    }
}
#[cfg(not(unix))]
pub(super) struct Root;
#[cfg(not(unix))]
impl Root {
    pub(super) fn open(_: &Path) -> Option<Self> {
        None
    }
    fn file(&self, _: &str) -> bool {
        false
    }
    fn package(&self) -> Option<Vec<u8>> {
        None
    }
}

impl Root {
    pub(super) fn markers(&self) -> Vec<(&'static str, String)> {
        markers(|name| self.file(name))
    }

    pub(super) fn package_digest(&self) -> Option<String> {
        self.package().map(|bytes| digest(&bytes))
    }
}

pub fn markers(file: impl Fn(&str) -> bool) -> Vec<(&'static str, String)> {
    let locks = [
        ("package-lock.json", "npm"),
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "Yarn"),
        ("bun.lock", "Bun"),
        ("bun.lockb", "Bun"),
    ];
    let mut result = Vec::new();
    let mut found = locks.into_iter().filter(|(name, _)| file(name));
    if let (Some((name, tool)), None) = (found.next(), found.next()) {
        result.push((
            "project.packages",
            format!("Project root contains {name} ({tool} lockfile)."),
        ));
    }
    if file("Cargo.toml") {
        result.push((
            "project.build",
            "Project root contains a Rust Cargo manifest.".into(),
        ));
    }
    if file("pyproject.toml") {
        result.push((
            "project.checks",
            "Project root contains Python project configuration in pyproject.toml.".into(),
        ));
    }
    let tests = [
        "vitest.config.ts",
        "jest.config.js",
        "playwright.config.ts",
        "pytest.ini",
    ];
    let present: Vec<_> = tests.into_iter().filter(|name| file(name)).collect();
    if !present.is_empty() {
        result.push((
            "project.tests",
            format!("Root test configuration includes {}.", present.join(", ")),
        ))
    }
    result
}

pub(super) const WORKERS:&str="SELECT j.job_id,m.department_id,p.workspace_path,p.project_id FROM jobs j
 JOIN turns t USING(turn_id) JOIN tasks USING(task_id) JOIN projects p USING(project_id)
 JOIN members m ON m.project_id=p.project_id AND m.member_id=j.actor_key
 JOIN operations o ON o.operation_id=j.dispatch_id AND o.turn_id=j.turn_id
 WHERE j.turn_id=?1 AND t.origin='native' AND (t.phase IN ('running','waiting','reviewing') OR t.outcome='done')
 AND j.kind='worker' AND j.origin='native' AND j.temporary=0 AND j.status='done'
 AND j.integration IN ('none','installed') AND o.state='succeeded' AND o.tool_name='ion_dispatch' AND o.principal_key='chief'
 AND m.is_reviewer=0
 AND ((j.actor_snapshot->>'$.department.id'=m.department_id
       AND json_type(j.actor_snapshot,'$.department.id')='text'
       AND json_type(j.actor_snapshot,'$.department.temporary')='false')
      OR (m.department_id IS NULL AND json_type(j.actor_snapshot,'$.department') IS NULL
          AND json_type(j.actor_snapshot,'$.departmentId') IS NULL
          AND j.actor_snapshot->>'$.version'=1
          AND j.actor_snapshot->>'$.name'=m.name
          AND j.actor_snapshot->>'$.kind'=m.kind
          AND j.actor_snapshot->>'$.role'=m.role))";

pub(super) fn check<'a>(job: &'a str, inputs: &'a [(&'a str, &'a [u8])]) -> Check<'a> {
    Check {
        job: Some(job),
        stage: Stage::Team,
        key: KEY,
        scope: "root",
        verifier_version: "1",
        configuration: b"json-object",
        inputs,
    }
}

pub(super) struct Proof {
    pub(super) id: String,
    pub(super) observed: i64,
    manifest: String,
    pub(super) digest: String,
}

impl Proof {
    // A prior input can trigger a new observation, never establish a current pass.
    pub(super) fn registered(&self) -> bool {
        let Ok(value) = serde_json::from_str::<Value>(&self.manifest) else {
            return false;
        };
        let Some(file) = value["files"]["package.json"].as_str() else {
            return false;
        };
        let Some(hex) = file.strip_prefix("sha256:v1:") else {
            return false;
        };
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return false;
        }
        self.matches_package(file)
    }

    pub(super) fn matches_package(&self, file: &str) -> bool {
        let manifest = package_manifest(file);
        let identity = json!(["ion-evidence", 1, "root", "team", KEY, manifest]);
        let canonical = manifest.to_string();
        self.manifest == canonical && self.digest == digest(identity.to_string().as_bytes())
    }

    pub(super) fn fingerprint(&self) -> String {
        let bytes = json!([self.manifest, self.digest]).to_string();
        format!("{:x}", Sha256::digest(bytes.as_bytes()))
    }
}

pub(super) fn proof(db: &Connection, turn: &str, job: &str) -> Result<Option<Proof>> {
    db.query_row(
        "SELECT evidence_id,observed_at,input_manifest,input_digest FROM
        (SELECT evidence_id,observed_at,input_manifest,input_digest,observed FROM evidence
         WHERE turn_id=? AND job_id=? AND stage='team' AND check_key=? AND scope_key='root'
         ORDER BY ordinal DESC LIMIT 1) WHERE observed='pass' AND observed_at IS NOT NULL
         AND length(CAST(input_manifest AS BLOB))<1024 AND length(CAST(input_digest AS BLOB))=74",
        params![turn, job, KEY],
        |r| {
            Ok(Proof {
                id: r.get(0)?,
                observed: r.get(1)?,
                manifest: r.get(2)?,
                digest: r.get(3)?,
            })
        },
    )
    .optional()
    .map_err(err)
}

fn digest(data: &[u8]) -> String {
    format!("sha256:v1:{:x}", Sha256::digest(data))
}
fn package_manifest(file: &str) -> Value {
    json!({"version":1,"files":{"package.json":file},"verifierVersion":"1","configurationDigest":digest(b"json-object")})
}

fn verified(
    db: &Connection,
    turn: &str,
    job: &str,
    root: &Root,
    bytes: &std::cell::OnceCell<Option<Vec<u8>>>,
) -> Result<Option<Proof>> {
    let Some(saved) = proof(db, turn, job)? else {
        return Ok(None);
    };
    let Some(input) = bytes.get_or_init(|| root.package()) else {
        return Ok(None);
    };
    let expected = package_manifest(&digest(input));
    let canonical = expected.to_string();
    if saved.manifest != canonical
        || evidence::current(db, turn, check(job, &[("package.json", input)]))? != Observed::Pass
    {
        return Ok(None);
    }
    Ok(Some(saved))
}

pub(super) fn revalidate(
    db: &Connection,
    turn: &str,
    job: &str,
    path: &Path,
) -> Result<Option<Proof>> {
    let Some(dir) = Root::open(path) else {
        return Ok(None);
    };
    verified(db, turn, job, &dir, &std::cell::OnceCell::new())
}

// Release SQLite's read statement before accessing a potentially slow workspace.
type Worker = (String, Option<String>, String);
fn workers(db: &Connection, turn: &str) -> Result<Vec<Worker>> {
    let mut stmt = db
        .prepare(&format!("{WORKERS} ORDER BY j.seq LIMIT 48"))
        .map_err(err)?;
    stmt.query_map([turn], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)
}

fn workspace(db: &Connection, turn: &str, enabled: bool) -> Result<Option<(Root, Vec<Worker>)>> {
    if !enabled || !db.is_autocommit() {
        return Ok(None);
    }
    let workers = workers(db, turn)?;
    let dir = workers
        .first()
        .and_then(|(_, _, path)| Root::open(Path::new(path)));
    Ok(dir.map(|root| (root, workers)))
}

pub(super) fn collect(
    db: &Connection,
    turn: &str,
    files: bool,
    feedback: bool,
    share: bool,
    limit: usize,
) -> Result<Vec<Candidate>> {
    let mut out = Vec::new();
    let Some((dir, workers)) = workspace(db, turn, limit > 0 && (files || feedback))? else {
        return Ok(out);
    };
    let package = std::cell::OnceCell::new();
    let mut seen = HashSet::new();
    let facts = if files { dir.markers() } else { Vec::new() };
    for (job, dept, _) in workers {
        let audience = dept.clone().filter(|_| !share);
        if (share || dept.is_some()) && seen.insert(audience.clone()) {
            out.extend(
                facts
                    .iter()
                    .take(limit - out.len())
                    .map(|(key, content)| Candidate {
                        department: audience.clone(),
                        key: key.to_string(),
                        category: "fact",
                        origin: "file",
                        content: content.clone(),
                        job: Some(job.clone()),
                        evidence: None,
                        // Current markers supersede editable file facts at the same scope.
                        correction: true,
                        observed: None,
                        proof: None,
                    }),
            );
        }
        if out.len() == limit {
            break;
        }
        if feedback
            && dept.is_some()
            && let Some(saved) = verified(db, turn, &job, &dir, &package)?
        {
            out.push(Candidate {
                department: dept,
                key: KEY.into(),
                category: "lesson",
                origin: "check",
                content: BODY.into(),
                job: Some(job),
                proof: Some(saved.fingerprint()),
                evidence: Some(saved.id),
                correction: false,
                observed: Some(saved.observed),
            });
            if out.len() == limit {
                break;
            }
        }
    }
    Ok(out)
}

pub(super) fn valid(db: &Connection, turn: &str, c: &Candidate) -> Result<bool> {
    let Some(job) = c.job.as_deref() else {
        return Ok(false);
    };
    let mut stmt = db
        .prepare_cached(&format!(
            "{WORKERS} AND j.job_id=?2 AND (?3 IS NULL OR m.department_id=?3)"
        ))
        .map_err(err)?;
    if !stmt.exists(params![turn, job, c.department]).map_err(err)? {
        return Ok(false);
    }
    if c.origin == "file" {
        return Ok(c.evidence.is_none() && c.proof.is_none());
    }
    if c.origin != "check" || c.key != KEY || c.content != BODY || c.department.is_none() {
        return Ok(false);
    }
    Ok(proof(db, turn, job)?.is_some_and(|saved| {
        c.evidence.as_ref() == Some(&saved.id)
            && c.observed == Some(saved.observed)
            && c.proof.as_ref() == Some(&saved.fingerprint())
    }))
}

#[cfg(all(test, unix))]
pub(super) mod tests {
    use super::*;
    use crate::v3::{dispatch::Write, hybrid::tests::Lab};
    use std::{fs, os::unix::fs::symlink};

    pub(in crate::v3::hybrid::learning) fn fixture(lab: &Lab) -> Result<Connection> {
        let db = Connection::open_in_memory().map_err(err)?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
            .map_err(err)?;
        db.execute_batch(include_str!("../../../../migrations/003.sql"))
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
        db.execute_batch(r#"UPDATE operations SET state='succeeded',result='{}';
           UPDATE jobs SET status='done',ended_at=1,report='untrusted',actor_snapshot='{"department":{"id":"dept","temporary":false}}';"#).map_err(err)?;
        Ok(db)
    }

    fn damaged(db: &mut Connection, id: &str, c: &Candidate) -> Result<()> {
        for change in [
            "input_digest='sha256:v1:'||hex(zeroblob(32))",
            "input_manifest='{}'",
            "observed_at=9999",
        ] {
            let tx = db.transaction().map_err(err)?;
            // Simulate damaged evidence inside this rollback-only fixture.
            tx.execute_batch("DROP TRIGGER fixed_evidence")
                .map_err(err)?;
            tx.execute(
                &format!("UPDATE evidence SET {change} WHERE evidence_id=?"),
                [id],
            )
            .map_err(err)?;
            assert!(!valid(&tx, "u", c)?);
            tx.rollback().map_err(err)?;
        }
        Ok(())
    }

    fn changed_input(lab: &Lab, db: &Connection, file: &Path, body: &[u8]) -> Result<()> {
        let get = || collect(db, "u", false, true, true, 48);
        fs::write(file, "{}").map_err(err)?;
        assert!(get()?.is_empty());
        fs::remove_file(file).map_err(err)?;
        fs::write(lab.0.join("other"), body).map_err(err)?;
        symlink("other", file).map_err(err)?;
        assert!(get()?.is_empty());
        fs::remove_file(file).map_err(err)?;
        fs::write(file, body).map_err(err)?;
        Ok(())
    }

    #[test]
    fn ungrouped_workers_only_contribute_shared_files() -> Result<()> {
        let lab = Lab::new()?;
        let db = fixture(&lab)?;
        fs::write(lab.0.join("Cargo.toml"), "").map_err(err)?;
        db.execute_batch(r#"UPDATE members SET department_id=NULL WHERE project_id='p';
           UPDATE jobs SET actor_snapshot='{"version":1,"name":"Research","role":"Read","kind":"research"}' WHERE job_id='one';"#).map_err(err)?;
        assert!(collect(&db, "u", true, true, false, 48)?.is_empty());
        let shared = collect(&db, "u", true, true, true, 48)?;
        assert_eq!(shared.len(), 1);
        let c = &shared[0];
        assert!(c.department.is_none());
        assert!(valid(&db, "u", c)?);
        for snapshot in [
            json!({}),
            json!({"version":1,"name":"Research","role":"Other","kind":"research"}),
            json!({"version":1,"name":"Research","role":"Read","kind":"research","department":{}}),
        ] {
            db.execute(
                "UPDATE jobs SET actor_snapshot=? WHERE job_id='one'",
                [snapshot],
            )
            .map_err(err)?;
            assert!(!valid(&db, "u", c)?);
            assert!(collect(&db, "u", true, true, true, 48)?.is_empty());
        }
        Ok(())
    }

    #[test]
    fn only_current_registered_inputs_and_membership_qualify() -> Result<()> {
        let lab = Lab::new()?;
        let mut db = fixture(&lab)?;
        let file = lab.0.join("package.json");
        let body = br#"{"name":"untrusted"}"#;
        fs::write(&file, body).map_err(err)?;
        let get = |db: &Connection| collect(db, "u", false, true, true, 48);
        assert!(get(&db)?.is_empty());
        let inputs = [("package.json", body.as_slice())];
        let write = |revision| Write {
            revision,
            turn: "u",
            now: revision + 2,
        };
        let id = evidence::observe(
            &mut db,
            write(0),
            check("one", &inputs),
            Observed::Pass,
            "untrusted",
        )?;
        assert!(collect(&db, "u", true, false, true, 48)?.is_empty());
        let result = get(&db)?;
        assert_eq!(result.len(), 1);
        let c = &result[0];
        assert_eq!(c.evidence.as_ref(), Some(&id));
        assert_eq!(c.department.as_deref(), Some("dept"));
        assert_eq!(c.content, BODY);
        assert!(valid(&db, "u", c)?);
        damaged(&mut db, &id, c)?;
        changed_input(&lab, &db, &file, body)?;
        let tx = db.transaction().map_err(err)?;
        tx.execute(
            "UPDATE members SET department_id=NULL WHERE project_id='p'",
            [],
        )
        .map_err(err)?;
        assert!(!valid(&tx, "u", c)?);
        tx.rollback().map_err(err)?;
        evidence::observe(
            &mut db,
            write(1),
            check("one", &inputs),
            Observed::Fail,
            "pass",
        )?;
        assert!(!valid(&db, "u", c)?);
        assert!(get(&db)?.is_empty());
        Ok(())
    }

    #[test]
    fn scoped_files_reject_links_conflicting_locks_and_temporary_workers() -> Result<()> {
        let lab = Lab::new()?;
        let db = fixture(&lab)?;
        for name in ["Cargo.toml", "pytest.ini", "yarn.lock", "bun.lock"] {
            fs::write(lab.0.join(name), "untrusted").map_err(err)?;
        }
        symlink("Cargo.toml", lab.0.join("pyproject.toml")).map_err(err)?;
        symlink(".", lab.0.join("alias")).map_err(err)?;
        assert!(Root::open(&lab.0.join("alias")).is_none());
        let found = collect(&db, "u", true, false, false, 48)?;
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].key, "project.build");
        assert_eq!(found[1].key, "project.tests");
        assert!(
            found
                .iter()
                .all(|c| c.department.as_deref() == Some("dept"))
        );
        let shared = collect(&db, "u", true, false, true, 1)?;
        assert_eq!(shared.len(), 1);
        assert!(shared[0].department.is_none());
        assert!(valid(&db, "u", &shared[0])?);
        db.execute("UPDATE jobs SET temporary=1", []).map_err(err)?;
        assert!(!valid(&db, "u", &shared[0])?);
        assert!(collect(&db, "u", true, false, true, 48)?.is_empty());
        Ok(())
    }
}
