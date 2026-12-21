//! Merge two bounded index ranges. Visit expensive live proofs in rank order
//! only until the single recipient budget is filled.
use super::{conflict, feedback, live};
use crate::{Result, err};
use rusqlite::{Connection, params};
use std::{cmp::Reverse, collections::HashSet};

const SCOPED: &str = "SELECT entry_id,fact_key,content,pinned,category='decision',updated_at
    FROM memory_entries WHERE project_id=?1 AND department_id IS ?2 AND state='active'
    AND updated_at<=?3 AND (expires_at IS NULL OR expires_at>?3)
    ORDER BY pinned DESC,updated_at DESC,entry_id LIMIT 200";

struct Note {
    id: String,
    key: String,
    text: String,
    rank: (bool, bool, bool, i64),
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| {
        w.chars().count() >= 3
            && !matches!(
                *w,
                "the"
                    | "and"
                    | "for"
                    | "this"
                    | "use"
                    | "with"
                    | "from"
                    | "project"
                    | "pref"
                    | "manual"
            )
    })
}

fn scoped(
    db: &Connection,
    project: &str,
    dept: Option<&str>,
    now: i64,
    terms: &HashSet<&str>,
) -> Result<Vec<Note>> {
    db.prepare_cached(SCOPED)
        .map_err(err)?
        .query_map(params![project, dept, now], |r| {
            let key: String = r.get(1)?;
            let text: String = r.get(2)?;
            let relevant = words(&key)
                .chain(words(&text.to_lowercase()))
                .any(|w| terms.contains(w));
            Ok(Note {
                id: r.get(0)?,
                key,
                text,
                rank: (r.get(3)?, r.get(4)?, relevant, r.get(5)?),
            })
        })
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)
}

pub(super) fn select(
    db: &Connection,
    project: &str,
    (dept, share): (Option<&str>, bool),
    task: &str,
    component: Option<&str>,
    now: i64,
    files: &live::Files,
) -> Result<Vec<String>> {
    let context = format!("{} {}", task, component.unwrap_or_default()).to_lowercase();
    let terms = words(&context).collect();
    let mut ranked = Vec::new();
    if share {
        ranked = scoped(db, project, None, now, &terms)?;
    }
    if dept.is_some() {
        ranked.extend(scoped(db, project, dept, now, &terms)?);
    }
    ranked.sort_unstable_by(|a, b| (Reverse(a.rank), &a.id).cmp(&(Reverse(b.rank), &b.id)));
    let mut notes = Vec::new();
    let mut seen = HashSet::new();
    for note in ranked {
        if conflict::resolve(db, project, dept, &note.key, component, share, now)?.as_deref()
            != Some(&note.id)
            || !live::valid(db, project, &note.id, now, files)?
        {
            continue;
        }
        let digest = feedback::digest(&note.key, &note.text, false);
        if notes.contains(&note.text) || seen.contains(&digest) {
            continue;
        }
        notes.push(note.text);
        if serde_json::to_string(&notes).map_err(err)?.len() > 2048 {
            notes.pop();
            continue;
        }
        seen.insert(digest);
        if notes.len() == 3 {
            break;
        }
    }
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::super::{
        Session,
        tests::{SCOPE, fixture},
    };
    use super::*;
    use crate::v3::hybrid::tests::Lab;

    fn select(
        db: &Connection,
        project: &str,
        dept: Option<&str>,
        share: bool,
        task: &str,
        component: Option<&str>,
        now: i64,
    ) -> Result<Vec<String>> {
        super::select(
            db,
            project,
            (dept, share),
            task,
            component,
            now,
            &live::Files::default(),
        )
    }

    fn session(lab: &Lab) -> Result<Session> {
        let mut s = fixture(lab)?;
        s.configure("p", SCOPE, true, true, true)?;
        Ok(s)
    }

    fn add(db: &Connection, dept: Option<&str>, key: &str, text: &str, at: i64) -> Result<()> {
        db.execute(
            "INSERT INTO memory_entries(entry_id,project_id,department_id,fact_key,content,digest,
        category,authority,origin,state,pinned,revision,updated_at)
        VALUES(?1,'p',?2,?3,?4,?5,'preference','default','manual','active',0,1,?6)",
            params![
                format!("{}-{key}", dept.unwrap_or_default()),
                dept,
                key,
                text,
                feedback::digest(key, text, dept.is_some()),
                at
            ],
        )
        .map_err(err)?;
        Ok(())
    }

    fn load(db: &Connection, dept: Option<&str>) -> Result<()> {
        let plan = db
            .prepare(&format!("EXPLAIN QUERY PLAN {SCOPED}"))
            .map_err(err)?
            .query_map(params!["p", dept, 500], |r| r.get::<_, String>(3))
            .map_err(err)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(err)?
            .join(" ");
        assert!(
            plan.contains("SEARCH memory_entries USING INDEX memory_order")
                && !plan.contains("TEMP B-TREE"),
            "{plan}"
        );
        let prefix = dept.unwrap_or("common");
        for i in 1..=200 {
            let text = if dept.is_none() && i == 3 {
                "Archive records".to_string()
            } else {
                format!("{prefix} {i}")
            };
            add(db, dept, &format!("pref.{prefix}{i}"), &text, i)?;
        }
        assert_eq!(scoped(db, "p", dept, 500, &HashSet::new())?.len(), 200);
        Ok(())
    }

    #[test]
    fn both_ranges_share_rank_and_budget() -> Result<()> {
        let lab = Lab::new()?;
        let s = session(&lab)?;
        let db = &s.profile.db;
        let tx = db.unchecked_transaction().map_err(err)?;
        load(&tx, None)?;
        load(&tx, Some("d"))?;
        tx.commit().map_err(err)?;
        db.execute_batch(
            "UPDATE memory_entries SET pinned=1 WHERE content='common 1';
        UPDATE memory_entries SET category='decision' WHERE content='d 2';",
        )
        .map_err(err)?;
        let read = |dept, share, task| select(db, "p", dept, share, task, None, 500);
        assert_eq!(
            read(Some("d"), true, "archive")?,
            ["common 1", "d 2", "Archive records"]
        );
        assert_eq!(read(Some("d"), false, "")?, ["d 2", "d 200", "d 199"]);
        assert_eq!(
            read(None, true, "")?,
            ["common 1", "common 200", "common 199"]
        );
        assert_eq!(read(Some("q"), true, "")?, read(None, true, "")?);
        assert!(read(None, false, "")?.is_empty());
        Ok(())
    }

    #[test]
    fn skip_escaped_overflow_and_duplicates_without_clipping() -> Result<()> {
        let lab = Lab::new()?;
        let s = session(&lab)?;
        let db = &s.profile.db;
        let a = "\"".repeat(512);
        let b = "\\".repeat(512);
        add(db, None, "pref.a", &a, 5)?;
        add(db, Some("d"), "pref.b", &b, 4)?;
        add(db, None, "pref.c", "one", 3)?;
        add(db, Some("d"), "pref.d", "one", 2)?;
        add(db, None, "pref.e", "two", 1)?;
        let notes = select(db, "p", Some("d"), true, "", None, 10)?;
        assert_eq!(notes, [a, "one".into(), "two".into()]);
        assert!(serde_json::to_string(&notes).unwrap().len() <= 2048);
        Ok(())
    }

    #[test]
    fn invalid_and_forgotten_leaders_leave_room_for_stable_ties() -> Result<()> {
        let lab = Lab::new()?;
        let s = session(&lab)?;
        let db = &s.profile.db;
        for key in ["e", "d", "c", "b", "a"] {
            add(db, None, &format!("pref.{key}"), key, 5)?;
        }
        db.execute_batch("UPDATE memory_entries SET content='changed' WHERE content='a';
            INSERT INTO forgotten_facts(project_id,department_id,fact_key,digest,forgotten_revision)
            SELECT project_id,department_id,fact_key,digest,2 FROM memory_entries WHERE content='b'").map_err(err)?;
        assert_eq!(select(db, "p", None, true, "", None, 6)?, ["c", "d", "e"]);
        Ok(())
    }

    #[test]
    fn exact_exception_and_component_relevance() -> Result<()> {
        let lab = Lab::new()?;
        let s = session(&lab)?;
        let db = &s.profile.db;
        add(db, None, "package.manager", "Use npm", 4)?;
        add(
            db,
            Some("d"),
            "package.manager.legacy-importer",
            "Use pnpm",
            1,
        )?;
        add(db, None, "pref.other", "Other", 5)?;
        db.execute_batch("UPDATE memory_entries SET authority='exception' WHERE department_id='d'")
            .map_err(err)?;
        let read = |component| select(db, "p", Some("d"), true, "", component, 10);
        assert_eq!(read(Some("legacy-importer"))?, ["Use pnpm", "Other"]);
        assert_eq!(read(None)?, ["Other", "Use npm"]);
        db.execute_batch("UPDATE memory_entries SET state='disputed' WHERE department_id='d'")
            .map_err(err)?;
        assert_eq!(read(Some("legacy-importer"))?, ["Other"]);
        Ok(())
    }
}
