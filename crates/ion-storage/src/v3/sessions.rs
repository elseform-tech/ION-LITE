use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Construct only from freshly verified runtime and roster data. The digest
/// covers the effective role, including instructions and department policy.
#[derive(Clone, Copy)]
pub struct LiveScope<'a> {
    pub project_id: &'a str,
    pub task_id: &'a str,
    pub role_key: &'a str,
    pub role_digest: &'a str,
    /// None for Chief, otherwise the permanent member ID and current roster role.
    pub member: Option<(&'a str, &'a str)>,
    pub provider: &'a str,
    pub account_ref: &'a str,
    pub endpoint_ref: &'a str,
    pub adapter_ref: &'a str,
    pub workspace_key: &'a str,
    pub access_class: &'a str,
}

pub struct Binding {
    pub session_id: String,
    pub provider_session_id: String,
}

/// Read-only candidate lookup. The caller must still acquire the exclusive
/// writer and reapply restrictions and tool registrations before resuming.
pub fn current(db: &Connection, scope: &LiveScope<'_>) -> rusqlite::Result<Option<Binding>> {
    let (member, role) = scope.member.unzip();
    if (scope.role_key == "chief") != member.is_none()
        || [
            scope.project_id,
            scope.task_id,
            scope.role_key,
            scope.role_digest,
            scope.provider,
            scope.account_ref,
            scope.endpoint_ref,
            scope.adapter_ref,
            scope.workspace_key,
            scope.access_class,
        ]
        .iter()
        .any(|s| s.trim().is_empty())
    {
        return Ok(None);
    }
    db.query_row(
        "SELECT s.session_id,s.provider_session_id FROM sessions s
         JOIN tasks t ON t.project_id=s.project_id AND t.task_id=s.task_id
         JOIN projects p ON p.project_id=t.project_id AND p.workspace_key=s.workspace_key
         WHERE s.state='current' AND s.id_kind='acp' AND s.verified_at IS NOT NULL
           AND s.project_id=?1 AND s.task_id=?2 AND s.role_key=?3 AND s.role_digest=?4
           AND s.provider=?5 AND s.account_ref=?6 AND s.endpoint_ref=?7 AND s.adapter_ref=?8
           AND s.workspace_key=?9 AND s.access_class=?10 AND s.member_id IS ?11
           AND (?11 IS NULL OR EXISTS (SELECT 1 FROM members m WHERE m.project_id=s.project_id
                AND m.member_id=s.member_id AND m.role=?12))",
        params![
            scope.project_id,
            scope.task_id,
            scope.role_key,
            scope.role_digest,
            scope.provider,
            scope.account_ref,
            scope.endpoint_ref,
            scope.adapter_ref,
            scope.workspace_key,
            scope.access_class,
            member,
            role
        ],
        |row| {
            Ok(Binding {
                session_id: row.get(0)?,
                provider_session_id: row.get(1)?,
            })
        },
    )
    .optional()
}

// Legacy map keys are opaque. Even a v2 account hash cannot establish a live endpoint.
pub(super) fn import(
    db: &Connection,
    project: &str,
    task: &Value,
    origin: &str,
) -> Result<(), String> {
    if !matches!(origin, "electron" | "sqlite1" | "sqlite2") {
        return Ok(());
    }
    let task_id = task["id"].as_str().ok_or("Missing session task")?;
    for field in ["nativeThreads", "threads"] {
        let Some(entries) = task[field].as_object() else {
            continue;
        };
        let native = field == "nativeThreads" || origin == "electron";
        for (key, entry) in entries {
            if key.trim().is_empty()
                || key.split(':').any(|part| {
                    matches!(
                        part,
                        "temp" | "temporary" | "router" | "peer" | "review" | "reviewer"
                    )
                })
            {
                continue;
            }
            let (kind, state, id) = if native {
                ("codex_native", "inactive", entry.as_str())
            } else if key.len() == 64
                && key.bytes().all(|b| b.is_ascii_hexdigit())
                && entry["temporary"] != true
            {
                ("acp", "unverified", entry["sessionId"].as_str())
            } else {
                continue;
            };
            let Some(id) = id.filter(|s| {
                !s.is_empty()
                    && s.len() <= 512
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
            }) else {
                continue;
            };
            let role = if key == "chief" {
                "chief".to_owned()
            } else {
                format!("legacy:{:x}", Sha256::digest(key))
            };
            let identity = serde_json::to_vec(&(project, task_id, kind, &role, id))
                .map_err(|e| e.to_string())?;
            let internal = format!("legacy:{:x}", Sha256::digest(identity));
            db.execute("INSERT INTO sessions(session_id,project_id,task_id,role_key,id_kind,provider_session_id,state)
                VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(session_id) DO NOTHING",
                params![internal,project,task_id,role,kind,id,state]).map_err(|e|e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA foreign_keys=OFF").unwrap();
        db.execute_batch(include_str!("../../migrations/003.sql"))
            .unwrap();
        db
    }

    #[test]
    fn native_import_never_grants_continuity() {
        let db = fixture();
        let task = json!({"id":"t","threads":{"chief":"native-id","temp:worker":"temporary-id","router":"router-id"}});
        import(&db, "p", &task, "electron").unwrap();
        import(
            &db,
            "p",
            &json!({"id":"t","nativeThreads":task["threads"]}),
            "sqlite2",
        )
        .unwrap();
        let rows: i64 = db
            .query_row("SELECT count(*) FROM sessions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1);
        db.query_row("SELECT 1 FROM sessions WHERE id_kind='codex_native' AND role_key='chief' AND state='inactive'
            AND provider_session_id='native-id' AND mapped_from_id IS NULL AND verified_at IS NULL",[],|_|Ok(())).unwrap();
    }

    #[test]
    fn unknown_scope_is_inert() {
        let db = fixture();
        let task = json!({"id":"t","threads":{("a".repeat(64)):{"sessionId":"acp-id","accountScope":"private","grant":true},
            ("b".repeat(64)):{"temporary":true,"sessionId":"temp-id"},"unknown":"untyped"}});
        import(&db, "p", &task, "sqlite2").unwrap();
        let rows: i64 = db
            .query_row("SELECT count(*) FROM sessions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1);
        db.query_row("SELECT 1 FROM sessions WHERE id_kind='acp' AND state='unverified' AND account_ref IS NULL
            AND endpoint_ref IS NULL AND member_id IS NULL AND provider_session_id='acp-id'",[],|_|Ok(())).unwrap();
    }

    #[test]
    fn only_a_current_verified_live_scope_matches() {
        let db = fixture();
        db.execute_batch("PRAGMA foreign_keys=ON;
          INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at)
            VALUES(1,'profile','generation',0,'epoch','fresh',0);
          INSERT INTO projects VALUES('p',1,0,'/work','work','Project','auto',3,2,'{}',0,0);
          INSERT INTO tasks VALUES('t','p',0,'Task',0,0,0,0,0,'{}');
          INSERT INTO members VALUES('p','m',0,NULL,'M','m','worker','edit','avatar',0,NULL,NULL,NULL);").unwrap();
        let live = LiveScope {
            project_id: "p",
            task_id: "t",
            role_key: "member/m",
            role_digest: "d",
            member: Some(("m", "edit")),
            provider: "provider",
            account_ref: "account",
            endpoint_ref: "endpoint",
            adapter_ref: "adapter",
            workspace_key: "work",
            access_class: "restricted",
        };
        import(&db,"p",&json!({"id":"t","threads":{("a".repeat(64)):{"sessionId":"old","accountScope":"private"}}}),"sqlite2").unwrap();
        let miss = |scope: LiveScope<'_>| assert!(current(&db, &scope).unwrap().is_none());
        miss(live);
        db.execute_batch("INSERT INTO sessions VALUES('internal','p','t','member/m','m','d','provider','account','endpoint',
              'adapter','work','restricted','acp','runtime','current',NULL,1,NULL)").unwrap();
        let hit = current(&db, &live).unwrap().unwrap();
        assert_eq!(
            (hit.session_id.as_str(), hit.provider_session_id.as_str()),
            ("internal", "runtime")
        );
        macro_rules! mismatch { ($($field:ident),*) => { $(miss(LiveScope{$field:"other",..live});)* }; }
        mismatch!(
            project_id,
            task_id,
            role_key,
            role_digest,
            provider,
            account_ref,
            endpoint_ref,
            adapter_ref,
            workspace_key,
            access_class
        );
        miss(LiveScope {
            member: Some(("other", "edit")),
            ..live
        });
        miss(LiveScope {
            member: None,
            ..live
        });
        db.execute_batch("UPDATE members SET role='new'").unwrap();
        miss(live);
        db.execute_batch(
            "UPDATE members SET role='edit'; UPDATE projects SET workspace_key='moved'",
        )
        .unwrap();
        miss(live);
        db.execute_batch("UPDATE projects SET workspace_key='work'; INSERT INTO sessions VALUES('chief-id','p','t','chief',NULL,'d','provider','account','endpoint',
             'adapter','work','restricted','acp','chief-runtime','current',NULL,1,NULL)").unwrap();
        let chief = LiveScope {
            role_key: "chief",
            member: None,
            ..live
        };
        assert!(current(&db, &chief).unwrap().is_some());
        for state in ["inactive", "unverified", "revoked"] {
            db.execute(
                "UPDATE sessions SET state=? WHERE session_id='chief-id'",
                [state],
            )
            .unwrap();
            miss(chief);
        }
    }
}
