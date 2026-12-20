//! Save retained temporary identities without modifying the source assignments.
use super::{dispatch::Write, *};
use rusqlite::TransactionBehavior;

pub enum Target<'a> {
    Member(&'a str),
    Department(&'a str),
}

fn field<'a>(v: &'a Value, key: &str, max: usize) -> Result<&'a str> {
    v[key]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= max && !s.contains('\0'))
        .ok_or_else(|| format!("Invalid promotion {key}"))
}

/// Return the permanent ID. A retry resolves before the revision check, even
/// when the original promotion was part of a larger department save.
pub fn save(
    db: &mut Connection,
    w: Write<'_>,
    project: &str,
    target: Target<'_>,
) -> Result<String> {
    let (kind, temp) = match target {
        Target::Member(id) => ("member", id),
        Target::Department(id) => ("department", id),
    };
    if !temp.starts_with("temp:") || temp.len() <= 5 || temp.len() > 128 || w.now < 0 {
        return Err("Invalid temporary identity".into());
    }
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let valid: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM turns JOIN tasks USING(task_id)
        WHERE project_id=? AND turn_id=? AND phase='terminal')
        AND (SELECT activated_at IS NOT NULL FROM profile)
        AND (SELECT foreign_keys FROM pragma_foreign_keys)",
            params![project, w.turn],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !valid {
        return Err("Expected retained terminal turn in the active project".into());
    }
    let key = |kind: &str, id: &str| hash(&json!([1, project, w.turn, kind, id]));
    let previous = |kind: &str, id: &str| -> Result<Option<String>> {
        let saved: Option<String> = tx
            .query_row(
                "SELECT json_extract(m.value,'$.permanentId')
            FROM turn_events e,json_each(e.payload,'$.mappings') m
            WHERE e.turn_id=? AND e.kind='promotion' AND json_extract(m.value,'$.kind')=?
            AND json_extract(m.value,'$.temporaryId')=?",
                params![w.turn, kind, id],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        if let Some(ref permanent) = saved {
            let sql = if kind == "member" {
                "SELECT 1 FROM members WHERE project_id=? AND member_id=? AND promotion_key=?"
            } else {
                "SELECT 1 FROM departments WHERE project_id=? AND department_id=? AND promotion_key=?"
            };
            if !tx
                .prepare(sql)
                .map_err(err)?
                .exists(params![project, permanent, key(kind, id)])
                .map_err(err)?
            {
                return Err(
                    "Saved identity was removed. Create a new roster entry explicitly.".into(),
                );
            }
        }
        Ok(saved)
    };
    if let Some(id) = previous(kind, temp)? {
        return Ok(id);
    }
    let mut actors = Vec::new();
    let mut group = None;
    {
        let mut stmt = tx
            .prepare(
                "SELECT actor_key,actor_snapshot FROM jobs
            WHERE turn_id=? AND temporary=1 AND kind='worker' ORDER BY seq",
            )
            .map_err(err)?;
        let rows = stmt
            .query_map([w.turn], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Value>(1)?))
            })
            .map_err(err)?;
        for row in rows {
            let (id, actor) = row.map_err(err)?;
            if kind == "department" {
                let dept = &actor["department"];
                if dept["id"] != temp {
                    continue;
                }
                let name = field(dept, "name", 32)?.to_owned();
                if group
                    .replace(name.clone())
                    .is_some_and(|prior| prior != name)
                {
                    return Err("Conflicting department snapshots".into());
                }
            } else if id != temp {
                continue;
            }
            if actor["version"] != 1
                || !id.starts_with("temp:")
                || (kind == "department" && id == temp)
            {
                return Err("Invalid temporary snapshot".into());
            }
            let member = (
                id,
                field(&actor, "name", 32)?.to_owned(),
                field(&actor, "kind", 64)?.to_owned(),
                field(&actor, "role", 2000)?.to_owned(),
            );
            if let Some(prior) = actors.iter().find(|(key, _, _, _)| key == &member.0) {
                if prior != &member {
                    return Err("Conflicting worker snapshots".into());
                }
            } else {
                actors.push(member)
            }
        }
    }
    if actors.is_empty() || (group.is_some() && actors.len() < 2) {
        return Err("Missing temporary workers".into());
    }
    if tx.execute("UPDATE profile SET revision=revision+1,first_write_revision=coalesce(first_write_revision,revision+1)
        WHERE singleton=1 AND revision=?",[w.revision]).map_err(err)?!=1 {return Err("Stale revision".into())}
    let mut mappings = Vec::new();
    let mut allocate = |kind: &str, origin: &str, name: &str| -> Result<String> {
        let id: String = tx
            .query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))
            .map_err(err)?;
        if tx.prepare("SELECT 1 FROM members WHERE project_id=?1 AND (name_key=?2 OR member_id=?3)
            UNION ALL SELECT 1 FROM departments WHERE project_id=?1 AND (name_key=?2 OR department_id=?3)").map_err(err)?.exists(
            params![project,name.to_lowercase(),id]).map_err(err)? {return Err("Roster name or ID already in use".into())}
        mappings.push(json!({"kind":kind,"temporaryId":origin,"permanentId":id}));
        Ok(id)
    };
    let mut department = None;
    if let Some(name) = group {
        let id = allocate(kind, temp, &name)?;
        tx.execute("INSERT INTO departments(project_id,department_id,position,name,name_key,purpose,promotion_key)
            SELECT ?1,?2,coalesce(max(position),-1)+1,?3,?4,'',?5 FROM departments WHERE project_id=?1",
            params![project,id,name,name.to_lowercase(),key(kind,temp)]).map_err(err)?;
        department = Some(id);
    }
    for (actor, name, avatar, role) in actors {
        if department.is_some() && previous("member", &actor)?.is_some() {
            return Err("Worker already saved separately. Assign membership explicitly.".into());
        }
        let id = allocate("member", &actor, &name)?;
        tx.execute("INSERT INTO members(project_id,member_id,position,department_id,name,name_key,kind,role,avatar_key,is_reviewer,promotion_key)
            SELECT ?1,?2,coalesce(max(position),-1)+1,?3,?4,?5,?6,?7,?6,0,?8 FROM members WHERE project_id=?1",
            params![project,id,department,name,name.to_lowercase(),avatar,role,key("member",&actor)]).map_err(err)?;
    }
    let result = mappings[0]["permanentId"].as_str().unwrap().to_owned();
    tx.execute("INSERT INTO turn_events(turn_id,event_seq,event_id,kind,actor_key,recorded_at,payload)
        SELECT ?1,coalesce(max(event_seq),0)+1,lower(hex(randomblob(16))),'promotion','user',?2,?3 FROM turn_events WHERE turn_id=?1",
        params![w.turn,w.now,json!({"version":1,"mappings":mappings})]).map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Target::{Department, Member};

    const W: Write<'static> = Write {
        turn: "r",
        revision: 0,
        now: 2,
    };

    fn fixture() -> Result<Connection> {
        let db = Connection::open_in_memory().map_err(err)?;
        db.execute_batch("PRAGMA foreign_keys=ON").map_err(err)?;
        db.execute_batch(include_str!("../../migrations/003.sql"))
            .map_err(err)?;
        db.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at,activated_at)
          VALUES(1,'local','g1',0,'epoch','fresh',0,1);
          INSERT INTO projects VALUES('p',1,0,'/work','key','Sample','auto',3,2,'{}',NULL,NULL),
            ('q',1,1,'/other','key2','Other','auto',3,2,'{}',NULL,NULL);
          INSERT INTO tasks(task_id,project_id,position,title,archived,pinned,defaults)
          VALUES('a','p',0,'private',0,0,'{}');
          INSERT INTO turns(turn_id,task_id,seq,prompt,recipients,limits,access,route,routing,phase,outcome,review_requirement,review_state,verification_policy,origin)
          VALUES('r','a',1,'private','{}','{}','approval','legacy','{}','terminal','done','none','none','{}','sqlite2')").map_err(err)?;
        for (i, name) in ["Ada", "Lin", "Ada"].iter().enumerate() {
            let actor = json!({"version":1,"name":name,"kind":"engineering","role":"Check output","department":{"version":1,"id":"temp:docs","name":"Docs"}});
            db.execute("INSERT INTO jobs(job_id,turn_id,seq,actor_key,temporary,kind,actor_snapshot,routing,assignment,access,execution_scope,status,review_state,integration,origin)
                VALUES(?,'r',?,?,1,'worker',?,'{\"model\":\"old\"}','check','read_only','{}','done','none','none','sqlite2')",
                params![i.to_string(),i+1,format!("temp:{name}"),actor]).map_err(err)?;
        }
        Ok(db)
    }

    #[test]
    fn group_retry_preserves_history_and_resets_authority() -> Result<()> {
        let mut db = fixture()?;
        let snapshots = |db: &Connection| {
            db.query_row(
                "SELECT group_concat(actor_snapshot ORDER BY seq) FROM jobs",
                [],
                |r| r.get::<_, String>(0),
            )
            .map_err(err)
        };
        let before = snapshots(&db)?;
        assert!(save(&mut db, W, "q", Department("temp:docs")).is_err());
        let id = save(&mut db, W, "p", Department("temp:docs"))?;
        assert_ne!(id, "temp:docs");
        assert_eq!(id, save(&mut db, W, "p", Department("temp:docs"))?);
        let ada = save(&mut db, W, "p", Member("temp:Ada"))?;
        assert_ne!(ada, "temp:Ada");
        assert!(db.query_row("SELECT revision=1 AND first_write_revision=1 AND
            (SELECT count(*) FROM members WHERE department_id=? AND model_pin IS NULL AND effort_pin IS NULL AND is_reviewer=0)=2
            AND NOT EXISTS(SELECT 1 FROM sessions) AND (SELECT count(*) FROM turn_events)=1
            AND (SELECT json_array_length(payload,'$.mappings') FROM turn_events)=3 FROM profile",
            [id],|r|r.get::<_,bool>(0)).map_err(err)?);
        assert_eq!(before, snapshots(&db)?);
        db.execute_batch("UPDATE members SET department_id=NULL; DELETE FROM departments")
            .map_err(err)?;
        assert!(
            save(
                &mut db,
                Write { revision: 1, ..W },
                "p",
                Department("temp:docs")
            )
            .unwrap_err()
            .contains("removed")
        );
        Ok(())
    }

    #[test]
    fn member_retry_and_partial_group_conflict() -> Result<()> {
        let mut db = fixture()?;
        let id = save(&mut db, W, "p", Member("temp:Lin"))?;
        assert_eq!(id, save(&mut db, W, "p", Member("temp:Lin"))?);
        let next = Write { revision: 1, ..W };
        assert!(save(&mut db, next, "p", Department("temp:docs")).is_err());
        assert!(
            db.query_row(
                "SELECT revision=1 AND NOT EXISTS(SELECT 1 FROM departments)
          AND (SELECT count(*) FROM members)=1 AND (SELECT department_id IS NULL FROM members)
          AND (SELECT count(*) FROM turn_events)=1 FROM profile",
                [],
                |r| r.get::<_, bool>(0)
            )
            .map_err(err)?
        );
        db.execute("DELETE FROM members WHERE member_id=?", [id])
            .map_err(err)?;
        assert!(
            save(&mut db, next, "p", Member("temp:Lin"))
                .unwrap_err()
                .contains("removed")
        );
        Ok(())
    }
}
