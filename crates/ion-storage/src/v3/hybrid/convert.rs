use crate::{Result, err, v3::hash};
use rusqlite::{Transaction, params};
use serde_json::json;

const TTL: i64 = 30 * 86_400_000;
const INVALID: &str = "Invalid v4 memory inventory";

pub(super) fn copy(tx: &Transaction<'_>, revision: i64) -> Result<()> {
    tx.execute(
        "INSERT INTO memory_settings(project_id,mode,scope_key,learn_files,policy_revision)
         SELECT project_id,mode,scope_key,mode='auto',? FROM old_memory_settings",
        [revision],
    )
    .map_err(err)?;
    tx.execute(
        "INSERT INTO forgotten_facts
         SELECT project_id,department_id,fact_key,digest,? FROM old_forgotten_facts",
        [revision],
    )
    .map_err(err)?;
    let mut notes = tx.prepare(
        "SELECT entry_id,project_id,department_id,fact_key,content,pinned,source_job,digest,updated_at
         FROM old_department_memory",
    ).map_err(err)?;
    let mut rows = notes.query([]).map_err(err)?;
    while let Some(row) = rows.next().map_err(err)? {
        note(tx, row, revision)?;
    }
    verify(tx, revision)
}

// Frozen v4 host vocabulary. Migration must not consult today's checkout.
fn marker_body(key: &str, text: &str) -> bool {
    match key {
        "project.packages" => matches!(
            text,
            "Project root contains package-lock.json (npm lockfile)."
                | "Project root contains pnpm-lock.yaml (pnpm lockfile)."
                | "Project root contains yarn.lock (Yarn lockfile)."
                | "Project root contains bun.lock (Bun lockfile)."
                | "Project root contains bun.lockb (Bun lockfile)."
        ),
        "project.build" => text == "Project root contains a Rust Cargo manifest.",
        "project.checks" => {
            text == "Project root contains Python project configuration in pyproject.toml."
        }
        "project.tests" => {
            let mut names = [
                "vitest.config.ts",
                "jest.config.js",
                "playwright.config.ts",
                "pytest.ini",
            ]
            .into_iter();
            text.strip_prefix("Root test configuration includes ")
                .and_then(|list| list.strip_suffix('.'))
                .is_some_and(|list| list.split(", ").all(|item| names.any(|name| name == item)))
        }
        _ => false,
    }
}

fn manual_key(key: &str, text: &str) -> bool {
    // Editing an observation kept its subject key as a manual override.
    match key {
        "project.packages" | "project.build" | "project.checks" | "project.tests" => true,
        _ if key.starts_with("sha256:") => key == hash(&json!(text)),
        _ => {
            key.len() <= 96
                && key.strip_prefix("pref.").is_some_and(|suffix| {
                    !suffix.is_empty()
                        && suffix
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
                })
        }
    }
}

fn value_digest(key: &str, text: &str, old: Option<String>) -> Result<String> {
    if text.is_empty() || text.trim() != text || text.chars().any(char::is_control) {
        return Err(INVALID.into());
    }
    let digest = hash(&json!([key, text]));
    let digest = digest.strip_prefix("sha256:").ok_or(INVALID)?;
    match old {
        Some(stored) if stored == digest && marker_body(key, text) => Ok(stored),
        None if manual_key(key, text) => Ok(digest.into()),
        _ => Err(INVALID.into()),
    }
}

struct Source {
    task: String,
    turn: String,
    ended: Option<i64>,
}

fn source(tx: &Transaction<'_>, project: &str, dept: &str, job: &str) -> Result<Source> {
    // The recorded department is historical. A later roster edit cannot move a note.
    tx.query_row(
        "SELECT t.task_id,t.turn_id,j.ended_at FROM jobs j
         JOIN turns t ON t.turn_id=j.turn_id
         JOIN tasks a ON a.task_id=t.task_id
         JOIN operations o ON o.operation_id=j.dispatch_id AND o.turn_id=j.turn_id
         WHERE a.project_id=? AND j.actor_snapshot->>'$.department.id'=? AND j.job_id=?
         AND coalesce(j.actor_snapshot->>'$.department.temporary',0)=0
         AND t.origin='native' AND t.phase='terminal' AND t.outcome='done'
         AND j.origin='native' AND j.kind='worker' AND j.temporary=0
         AND j.status='done' AND j.integration IN ('none','installed')
         AND o.state='succeeded' AND o.tool_name='ion_dispatch' AND o.principal_key='chief'",
        params![project, dept, job],
        |r| {
            Ok(Source {
                task: r.get(0)?,
                turn: r.get(1)?,
                ended: r.get(2)?,
            })
        },
    )
    .map_err(err)
}

fn note(tx: &Transaction<'_>, row: &rusqlite::Row<'_>, revision: i64) -> Result<()> {
    type LegacyNote = (
        String,
        String,
        String,
        String,
        String,
        bool,
        Option<String>,
        Option<String>,
        i64,
    );
    let (id, project, dept, key, text, pinned, job, old, updated) =
        LegacyNote::try_from(row).map_err(err)?;
    let digest = value_digest(&key, &text, old)?;
    let proof = job
        .as_deref()
        .map(|j| source(tx, &project, &dept, j))
        .transpose()?;
    let (category, origin) = if proof.is_some() {
        ("fact", "file")
    } else {
        ("convention", "manual")
    };
    let observed = proof
        .as_ref()
        .and_then(|s| s.ended)
        .map(|end| end.min(updated));
    let state = if proof.is_some() && observed.is_none() {
        "disputed"
    } else {
        "active"
    };
    let expiry =
        (proof.is_some() && !pinned).then(|| observed.map_or(0, |t| t.saturating_add(TTL)));
    tx.execute(
        "INSERT INTO memory_entries VALUES(?,?,?,?,?,'default',?,?,?,?,?,?,?,?)",
        params![
            id, project, dept, key, category, origin, text, digest, pinned, state, revision,
            updated, expiry
        ],
    )
    .map_err(err)?;
    if let Some(s) = proof {
        let identity = hash(&json!([s.task, s.turn, job, key]));
        let source_key = identity.strip_prefix("sha256:").ok_or(INVALID)?;
        tx.execute(
            "INSERT INTO memory_sources VALUES(?,?,?,?,?,?,NULL,?)",
            params![
                id,
                source_key,
                project,
                s.task,
                s.turn,
                job,
                observed.unwrap_or(0)
            ],
        )
        .map_err(err)?;
    }
    Ok(())
}

fn verify(tx: &Transaction<'_>, revision: i64) -> Result<()> {
    // Equal totals plus inclusion of every unique original identity rule out extras and losses.
    let valid = tx.query_row(
        "SELECT (SELECT count(*) FROM old_memory_settings)=(SELECT count(*) FROM memory_settings)
         AND (SELECT count(*) FROM old_department_memory)=(SELECT count(*) FROM memory_entries)
         AND (SELECT count(source_job) FROM old_department_memory)=(SELECT count(*) FROM memory_sources)
         AND (SELECT count(*) FROM old_forgotten_facts)=(SELECT count(*) FROM forgotten_facts)
         AND NOT EXISTS (SELECT project_id,mode,scope_key,0,mode='auto',0,?1,0,0 FROM old_memory_settings
                         EXCEPT SELECT * FROM memory_settings)
         AND NOT EXISTS (SELECT project_id,department_id,fact_key,digest,?1 FROM old_forgotten_facts
                         EXCEPT SELECT * FROM forgotten_facts)
         AND NOT EXISTS (SELECT entry_id,project_id,department_id,fact_key,content,pinned,source_job,digest,updated_at
                         FROM old_department_memory EXCEPT
                         SELECT e.entry_id,e.project_id,e.department_id,e.fact_key,e.content,e.pinned,s.job_id,
                                CASE WHEN e.origin='file' THEN e.digest END,e.updated_at
                         FROM memory_entries e LEFT JOIN memory_sources s USING(entry_id))
         AND NOT EXISTS (SELECT 1 FROM memory_entries GROUP BY project_id,department_id HAVING count(*)>200)",
        [revision],
        |r| r.get::<_,bool>(0),
    ).map_err(err)?;
    if !valid {
        return Err(INVALID.into());
    }
    Ok(())
}

#[test]
fn legacy_overrides_and_file_vocabulary() {
    let automatic = |key: &str, text: &str| {
        let digest = hash(&json!([key, text]));
        value_digest(key, text, Some(digest[7..].to_string())).is_ok()
    };
    assert!(value_digest("pref.a-1_b.c", "manual", None).is_ok());
    for key in ["pref.", "pref.a b", "pref.é"] {
        assert!(value_digest(key, "manual", None).is_err());
    }
    assert!(!automatic("pref.display", "manual"));
    assert!(!automatic("project.build", "arbitrary"));
    let tests = |list: &str| {
        automatic(
            "project.tests",
            &format!("Root test configuration includes {list}."),
        )
    };
    assert!(tests("vitest.config.ts, pytest.ini"));
    assert!(!tests("pytest.ini, jest.config.js"));
    assert!(!tests("pytest.ini, pytest.ini"));
}
