//! Resolve stored guidance only. The caller checks policy, consent and current
//! workspace evidence separately. A winning note never confers permissions.
use crate::{Result, err};
use rusqlite::{Connection, params};

const PACKAGE: &str = "package.manager";
const EXCEPTION: &str = "package.manager.legacy-importer";

fn manual_key(key: &str) -> bool {
    if let Some(suffix) = key.strip_prefix("pref.") {
        return key.len() <= 96
            && !suffix.is_empty()
            && suffix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b));
    }
    let hex = |s: &str, len| s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit());
    key.strip_prefix("sha256:").is_some_and(|s| hex(s, 64))
        || key.strip_prefix("manual.").is_some_and(|s| hex(s, 32))
}

pub(super) fn validate_key(key: &str, authority: &str) -> bool {
    match key {
        EXCEPTION => authority == "exception",
        PACKAGE
        | "runtime.protocol"
        | "code.formatter"
        | "test.runner"
        | "code.language"
        | "response.format"
        | "response.style"
        | "settings.labels"
        | "dictation.pauses"
        | "qa.keyboard"
        | "qa.offline-startup"
        | "qa.streaming-cancel" => matches!(authority, "default" | "requirement"),
        "project.packages"
        | "project.build"
        | "project.checks"
        | "project.tests"
        | "project.package-json"
        | "package.json.valid" => authority == "default",
        _ => authority == "default" && manual_key(key),
    }
}

// Use the two partial unique indexes. At most two keys in each audience.
// Keep disputed rows in the ordering so their substitutes cannot slip through.
const RULES: &str = "WITH scoped AS (
    SELECT * FROM memory_entries WHERE ?1 AND project_id=?2 AND department_id IS NULL
        AND fact_key IN (?3,?4)
    UNION ALL
    SELECT * FROM memory_entries WHERE project_id=?2 AND department_id=?5
        AND fact_key IN (?3,?4)
)
SELECT entry_id,fact_key,authority,content,state,
    CASE authority WHEN 'exception' THEN 3 WHEN 'requirement' THEN 2
         ELSE department_id IS NOT NULL END AS priority
FROM scoped m WHERE (expires_at IS NULL OR expires_at>?6)
AND (origin='manual' OR EXISTS (
    SELECT 1 FROM memory_sources s JOIN turns t USING(task_id,turn_id)
    LEFT JOIN jobs j USING(turn_id,job_id)
    LEFT JOIN evidence e ON e.turn_id=s.turn_id AND e.job_id=s.job_id AND e.evidence_id=s.evidence_id
    WHERE s.entry_id=m.entry_id AND s.observed_at<=?6
        AND t.origin='native' AND t.phase='terminal' AND t.outcome='done'
        AND (m.origin='user' OR
            (m.origin='file' AND m.fact_key='project.package-json' AND m.department_id IS NULL
             AND s.job_id IS NULL AND s.evidence_id IS NULL) OR
            (j.status='done' AND j.origin='native' AND j.kind='worker' AND j.temporary=0
             AND j.ended_at IS NOT NULL AND j.integration IN ('none','installed')
             AND coalesce(j.actor_snapshot->>'$.department.temporary',0)=0
             AND (m.department_id IS NULL OR j.actor_snapshot->>'$.department.id'=m.department_id)
             AND (m.origin='file' OR (m.origin='check' AND e.observed='pass'
                 AND e.observed_at=s.observed_at AND e.check_key=m.fact_key
                 AND e.stage='team' AND e.scope_key='root'
                 AND NOT EXISTS (SELECT 1 FROM evidence newer WHERE newer.turn_id=e.turn_id
                     AND newer.job_id=e.job_id AND newer.stage=e.stage AND newer.check_key=e.check_key
                     AND newer.scope_key=e.scope_key AND newer.ordinal>e.ordinal)))))
))
ORDER BY priority DESC, department_id IS NOT NULL DESC";

pub(super) fn resolve(
    db: &Connection,
    project: &str,
    department: Option<&str>,
    key: &str,
    component: Option<&str>,
    share: bool,
    now: i64,
) -> Result<Option<String>> {
    let exact = matches!(key, PACKAGE | EXCEPTION) && component == Some("legacy-importer");
    if key == EXCEPTION && !exact {
        return Ok(None);
    }
    let parent = if exact { PACKAGE } else { key };
    let mut stmt = db.prepare_cached(RULES).map_err(err)?;
    let rows = stmt
        .query_map(
            params![
                share,
                project,
                parent,
                exact.then_some(EXCEPTION),
                department,
                now
            ],
            |r| r.try_into(),
        )
        .map_err(err)?;
    choose(rows, parent)
}

type Rule = (String, String, String, String, String, i64);

fn choose(
    rows: impl Iterator<Item = rusqlite::Result<Rule>>,
    parent: &str,
) -> Result<Option<String>> {
    let mut winner = None;
    let mut has_parent = false;
    for row in rows {
        let (id, subject, authority, content, state, rank) = row.map_err(err)?;
        if !validate_key(&subject, &authority) {
            return Ok(None);
        }
        has_parent |= subject == parent;
        // Compare equivalent department and project wording in a common scope.
        let digest = super::feedback::digest(&subject, &content, false);
        if let Some((_, top, value)) = &winner {
            if rank < *top {
                continue;
            }
            if *value != digest {
                return Ok(None);
            }
        }
        if state != "active" {
            return Ok(None);
        }
        winner.get_or_insert((id, rank, digest));
    }
    Ok(winner.filter(|_| has_parent).map(|(id, _, _)| id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Result<Connection> {
        let db = Connection::open_in_memory().map_err(err)?;
        db.execute_batch("PRAGMA foreign_keys=ON;").map_err(err)?;
        db.execute_batch(include_str!("../../../../migrations/003.sql"))
            .map_err(err)?;
        db.execute_batch(include_str!("../../../../migrations/005.sql"))
            .map_err(err)?;
        db.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at,activated_at)
            VALUES(1,'local','g1',1,'e','fresh',0,1)").map_err(err)?;
        db.execute_batch(include_str!("../../../../tests/fixtures/v3/graph.sql"))
            .map_err(err)?;
        db.execute_batch("INSERT INTO memory_settings(project_id,scope_key,mode,policy_revision,share_project)
            VALUES('p',lower(hex(zeroblob(32))),'saved',1,1);
            INSERT INTO memory_entries VALUES
            ('shared','p',NULL,'package.manager','decision','default','manual','Use pnpm.',lower(hex(randomblob(32))),0,'active',1,1,NULL),
            ('local','p','dept','package.manager','decision','default','manual','Use npm.',lower(hex(randomblob(32))),1,'active',1,1,NULL);").map_err(err)?;
        Ok(db)
    }

    fn winner(db: &Connection, component: Option<&str>) -> Option<String> {
        resolve(db, "p", Some("dept"), PACKAGE, component, true, 10).unwrap()
    }

    #[test]
    fn audience_precedence_and_disputed_pins() -> Result<()> {
        let db = fixture()?;
        assert_eq!(winner(&db, None).as_deref(), Some("local"));
        assert_eq!(
            resolve(&db, "p", None, PACKAGE, None, true, 10)?.as_deref(),
            Some("shared")
        );
        assert_eq!(resolve(&db, "p", None, PACKAGE, None, false, 10)?, None);
        db.execute_batch("UPDATE memory_entries SET state='disputed' WHERE entry_id='local'")
            .map_err(err)?;
        assert_eq!(winner(&db, None), None);
        db.execute_batch(
            "UPDATE memory_entries SET authority='requirement' WHERE entry_id='shared'",
        )
        .map_err(err)?;
        assert_eq!(winner(&db, None).as_deref(), Some("shared"));
        db.execute_batch("UPDATE memory_entries SET authority='requirement',state='active' WHERE entry_id='local'").map_err(err)?;
        assert_eq!(winner(&db, None), None);
        db.execute_batch("UPDATE memory_entries SET content='Use pnpm.', digest=(SELECT digest FROM memory_entries WHERE entry_id='shared'),revision=2 WHERE entry_id='local'").map_err(err)?;
        assert_eq!(winner(&db, None).as_deref(), Some("local"));
        Ok(())
    }

    #[test]
    fn equivalent_requirements_survive_different_scope_wording() -> Result<()> {
        let db = fixture()?;
        for (id, text) in [
            ("local", "Always use npm."),
            ("shared", "Use npm for this project."),
        ] {
            let digest = super::super::feedback::digest(PACKAGE, text, id == "local");
            db.execute("UPDATE memory_entries SET authority='requirement',content=?,digest=? WHERE entry_id=?",
                params![text,digest,id]).map_err(err)?;
        }
        assert_eq!(winner(&db, None).as_deref(), Some("local"));
        Ok(())
    }

    #[test]
    fn exception_requires_exact_registered_component() -> Result<()> {
        let db = fixture()?;
        db.execute_batch("UPDATE memory_entries SET authority='requirement' WHERE entry_id='shared';
            UPDATE memory_entries SET fact_key='package.manager.legacy-importer',authority='exception' WHERE entry_id='local'").map_err(err)?;
        assert_eq!(
            winner(&db, Some("legacy-importer")).as_deref(),
            Some("local")
        );
        for other in [None, Some("legacy"), Some("legacy-importer/sub")] {
            assert_eq!(winner(&db, other).as_deref(), Some("shared"));
            assert_eq!(
                resolve(&db, "p", Some("dept"), EXCEPTION, other, true, 10)?,
                None
            );
        }
        db.execute_batch("UPDATE memory_entries SET state='disputed' WHERE entry_id='local'")
            .map_err(err)?;
        assert_eq!(winner(&db, Some("legacy-importer")), None);
        Ok(())
    }

    #[test]
    fn pins_cannot_supply_missing_evidence_and_expiry_is_exclusive() -> Result<()> {
        let db = fixture()?;
        db.execute_batch(
            "UPDATE memory_entries SET fact_key='project.build',origin='file',category='fact',
            expires_at=CASE WHEN pinned=0 THEN 10 END;
            UPDATE turns SET phase='terminal',outcome='done',ended_at=3 WHERE turn_id='u';
            UPDATE jobs SET status='done',ended_at=2,report='ok' WHERE job_id='one';
            INSERT INTO memory_sources VALUES('shared',lower(hex(randomblob(32))),'p','t','u','one',NULL,3);",
        )
        .map_err(err)?;
        assert_eq!(
            resolve(&db, "p", Some("dept"), "project.build", None, true, 9)?.as_deref(),
            Some("shared")
        );
        assert_eq!(
            resolve(&db, "p", Some("dept"), "project.build", None, true, 10)?,
            None
        );
        Ok(())
    }

    #[test]
    fn reject_unknown_subjects_and_authority_escalation() {
        for key in [
            "permission.approval",
            "package.manager.other",
            "pref.",
            "manual.",
            "sha256:1",
            "pref.\0",
        ] {
            assert!(!validate_key(key, "default"));
        }
        assert!(!validate_key("project.build", "requirement"));
        assert!(!validate_key(PACKAGE, "exception"));
        assert!(!validate_key(EXCEPTION, "default"));
        assert!(validate_key(EXCEPTION, "exception"));
    }
}
