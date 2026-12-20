//! Bounded projections. Use the same read transaction for a consistent multi-page view.
use rusqlite::{Connection, Result, params};

#[derive(Debug)]
pub struct SidebarCursor {
    pub pinned: bool,
    pub position: i64,
    pub task_id: String,
}

#[derive(Debug)]
pub struct SidebarRow {
    pub cursor: SidebarCursor,
    pub title: String,
    pub latest_status: Option<String>,
    pub last_activity_at: Option<i64>,
}

const SIDEBAR: &str = "SELECT pinned,position,task_id,title,
    (SELECT coalesce(outcome,phase) FROM turns WHERE task_id=t.task_id ORDER BY seq DESC LIMIT 1), last_activity_at
    FROM tasks t WHERE project_id=? AND archived=? AND pinned=? AND (position,task_id)>(?,?)
    ORDER BY position,task_id LIMIT ?";

/// Up to 50 tasks, pinned first. Continue from the last row's cursor.
pub fn sidebar(
    db: &Connection,
    project: &str,
    archived: bool,
    after: Option<&SidebarCursor>,
) -> Result<Vec<SidebarRow>> {
    sidebar_limit(db, project, archived, after, 50)
}

pub(super) fn sidebar_limit(
    db: &Connection,
    project: &str,
    archived: bool,
    after: Option<&SidebarCursor>,
    limit: usize,
) -> Result<Vec<SidebarRow>> {
    let mut statement = db.prepare_cached(SIDEBAR)?;
    let mut rows = Vec::new();
    // Seek each bucket directly despite the mixed DESC/ASC ordering.
    for pinned in [true, false] {
        if pinned && (archived || after.is_some_and(|c| !c.pinned)) {
            continue;
        }
        let (position, id) = after
            .filter(|c| c.pinned == pinned)
            .map_or((-1, ""), |c| (c.position, c.task_id.as_str()));
        for row in statement.query_map(
            params![project, archived, pinned, position, id, limit - rows.len()],
            |r| {
                Ok(SidebarRow {
                    cursor: SidebarCursor {
                        pinned: r.get(0)?,
                        position: r.get(1)?,
                        task_id: r.get(2)?,
                    },
                    title: r.get(3)?,
                    latest_status: r.get(4)?,
                    last_activity_at: r.get(5)?,
                })
            },
        )? {
            rows.push(row?);
        }
        if rows.len() == limit {
            break;
        }
    }
    Ok(rows)
}

#[derive(Debug)]
pub struct TurnRow {
    pub turn_id: String,
    pub seq: i64,
    pub prompt: String,
    pub phase: String,
    pub outcome: Option<String>,
}

const CHAT: &str = "SELECT turn_id,seq,prompt,phase,outcome FROM turns
    WHERE task_id=?1 AND seq<=?2 AND EXISTS(SELECT 1 FROM tasks WHERE project_id=?3 AND task_id=?1)
    ORDER BY seq DESC LIMIT 10";

/// Latest ten in display order. Pass the first sequence to read older turns.
pub fn chat(
    db: &Connection,
    project: &str,
    task: &str,
    before: Option<i64>,
) -> Result<Vec<TurnRow>> {
    let upper = before.map_or(i64::MAX, |seq| seq.saturating_sub(1));
    let mut turns = db
        .prepare_cached(CHAT)?
        .query_map(params![task, upper, project], |r| {
            Ok(TurnRow {
                turn_id: r.get(0)?,
                seq: r.get(1)?,
                prompt: r.get(2)?,
                phase: r.get(3)?,
                outcome: r.get(4)?,
            })
        })?
        .collect::<Result<Vec<_>>>()?;
    turns.reverse();
    Ok(turns)
}

#[derive(Debug)]
pub struct EventRow {
    pub event_id: String,
    pub event_seq: i64,
    pub job_id: Option<String>,
    pub kind: String,
    pub recorded_at: Option<i64>,
    pub display_text: Option<String>,
}

const EVENTS: &str = "SELECT event_id,event_seq,job_id,kind,recorded_at,
    CASE WHEN coalesce(json_extract(payload,'$.private'),0)<>0 THEN NULL
         WHEN kind='message' AND json_type(payload,'$.text')='text' THEN payload->>'$.text'
         WHEN kind IN ('progress','activity','finding','help','resolution','recovery','legacy')
          AND json_type(payload,'$.summary')='text' THEN payload->>'$.summary' END
    FROM turn_events WHERE turn_id=?1 AND event_seq>?2 AND EXISTS(
      SELECT 1 FROM turns JOIN tasks USING(task_id)
      WHERE turn_id=?1 AND task_id=?3 AND project_id=?4)
    ORDER BY event_seq LIMIT 100";

/// Read forward from the last displayed event sequence, or zero to start.
pub fn events(
    db: &Connection,
    project: &str,
    task: &str,
    turn: &str,
    after: i64,
) -> Result<Vec<EventRow>> {
    db.prepare_cached(EVENTS)?
        .query_map(params![turn, after, task, project], |r| {
            Ok(EventRow {
                event_id: r.get(0)?,
                event_seq: r.get(1)?,
                job_id: r.get(2)?,
                kind: r.get(3)?,
                recorded_at: r.get(4)?,
                display_text: r.get(5)?,
            })
        })?
        .collect()
}

#[test]
fn scoped_indexed_pages() -> Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch("PRAGMA foreign_keys=ON")?;
    db.execute_batch(include_str!("../../migrations/003.sql"))?;
    db.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at)
      VALUES(1,'local','g1',0,'epoch','fresh',0);
      INSERT INTO projects VALUES('p',1,0,'/work','key','Sample','auto',3,2,'{}',NULL,NULL);
      WITH RECURSIVE n(i) AS (VALUES(0) UNION ALL SELECT i+1 FROM n WHERE i<52)
      INSERT INTO tasks(task_id,project_id,position,title,archived,pinned,defaults)
      SELECT 't'||i,'p',i,'chat',i=52,i=51,'{}' FROM n;")?;
    for (start, end) in [(1, 1000), (1001, 10000)] {
        db.execute("WITH RECURSIVE n(i) AS (VALUES(?1) UNION ALL SELECT i+1 FROM n WHERE i<?2)
        INSERT INTO turns(turn_id,task_id,seq,prompt,recipients,limits,access,route,routing,phase,outcome,review_requirement,review_state,verification_policy,origin)
        SELECT 'r'||i,'t0',i,'hello','{}','{}','approval','legacy','{}','terminal','done','none','none','{}','sqlite2' FROM n", params![start,end])?;
        let page = chat(&db, "p", "t0", None)?;
        assert_eq!(
            page.iter().map(|t| t.seq).collect::<Vec<_>>(),
            (end - 9..=end).collect::<Vec<_>>()
        );
        assert_eq!(chat(&db, "p", "t0", Some(page[0].seq))?[9].seq, end - 10);
    }
    let first = sidebar(&db, "p", false, None)?;
    assert_eq!(first.len(), 50);
    assert_eq!(first[0].cursor.task_id, "t51");
    assert_eq!(first[1].latest_status.as_deref(), Some("done"));
    assert_eq!(
        sidebar(&db, "p", false, Some(&first[0].cursor))?[0]
            .cursor
            .task_id,
        "t0"
    );
    let rest = sidebar(&db, "p", false, Some(&first[49].cursor))?;
    assert_eq!((rest.len(), rest[0].cursor.position), (2, 49));
    assert_eq!(sidebar(&db, "p", true, None)?[0].cursor.task_id, "t52");
    db.execute_batch(
        "INSERT INTO turn_events(turn_id,event_seq,event_id,kind,actor_key,payload)
        SELECT 'r1',seq,'e'||seq,'message','chief',json_object('text','visible','token','secret','private',seq=2)
        FROM turns WHERE task_id='t0' AND seq<=101;",
    )?;
    let page = events(&db, "p", "t0", "r1", 0)?;
    assert_eq!(page.len(), 100);
    assert_eq!(page[0].display_text.as_deref(), Some("visible"));
    assert!(page[1].display_text.is_none());
    assert!(!format!("{page:?}").contains("secret"));
    assert_eq!(
        events(&db, "p", "t0", "r1", page[99].event_seq)?[0].event_seq,
        101
    );
    assert!(events(&db, "p", "t1", "r1", 0)?.is_empty());
    assert!(events(&db, "other", "t0", "r1", 0)?.is_empty());
    assert!(chat(&db, "other", "t0", None)?.is_empty());
    assert!(sidebar(&db, "other", false, None)?.is_empty());
    for (sql, key) in [
        (SIDEBAR, "task_sidebar"),
        (CHAT, "task_id=? AND seq"),
        (EVENTS, "turn_id=? AND event_seq"),
    ] {
        let mut stmt = db.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
        let plan = stmt
            .query_map(
                rusqlite::params_from_iter(vec![0; stmt.parameter_count()]),
                |r| r.get::<_, String>(3),
            )?
            .collect::<Result<Vec<_>>>()?
            .join("\n");
        assert!(
            plan.contains(key) && !plan.contains("SCAN ") && !plan.contains("TEMP B-TREE"),
            "{plan}"
        );
    }
    Ok(())
}
