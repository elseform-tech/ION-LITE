//! Writer-only API. Caller checks live authority, roster and payload schemas first.
use crate::{Result, err};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// Frozen renderer intent. Recipient identities are ordered (kind, ID), without display labels.
pub struct Intent<'a> {
    pub project: &'a str,
    pub task: Option<&'a str>,
    /// Original epoch and random unique request ID, separated by a colon.
    pub client_operation_id: &'a str,
    pub prompt: &'a str,
    pub recipients: &'a [(&'a str, &'a str)],
    pub pins: &'a Value,
    pub access: &'a str,
}

/// Writer-assigned IDs and validated snapshots are excluded from the retry digest.
pub struct Assignment<'a> {
    pub new_task_id: &'a str,
    pub title: &'a str,
    pub defaults: &'a Value,
    pub turn_id: &'a str,
    pub now: i64,
    pub recipients: &'a Value,
    pub limits: &'a Value,
    pub routing: &'a Value,
    pub verification_policy: &'a Value,
}

#[derive(Debug, PartialEq)]
pub struct Receipt {
    pub task_id: String,
    pub turn_id: String,
}

#[derive(Debug, PartialEq)]
pub enum Admission {
    /// Only this result permits launch, after commit.
    Created(Receipt),
    Replay(Receipt),
}

fn digest(i: &Intent<'_>) -> String {
    let mut intent = json!([
        1,
        i.project,
        i.task,
        i.prompt,
        i.recipients,
        i.pins,
        i.access
    ]);
    intent.sort_all_objects();
    format!("sha256:v1:{:x}", Sha256::digest(intent.to_string()))
}

/// Read the receipt and epoch in the same snapshot. Never infer absence from a stale epoch.
pub fn lookup(db: &Connection, i: &Intent<'_>) -> Result<Option<Receipt>> {
    let (epoch, stored, task, turn): (String, Option<String>, Option<String>, Option<String>) = db
        .query_row(
            "SELECT admission_epoch,request_digest,task_id,turn_id FROM profile
         LEFT JOIN submissions ON project_id=?1 AND client_operation_id=?2 WHERE singleton=1",
            params![i.project, i.client_operation_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(err)?;
    let Some((sent, id)) = i.client_operation_id.rsplit_once(':') else {
        return Err("Missing admission epoch".into());
    };
    if sent != epoch || id.trim().is_empty() {
        return Err("Stale or invalid submission ID".into());
    }
    match (stored, task, turn) {
        (None, None, None) => Ok(None),
        (Some(d), Some(task_id), Some(turn_id)) if d == digest(i) => {
            Ok(Some(Receipt { task_id, turn_id }))
        }
        _ => Err("Submission conflicts with committed intent".into()),
    }
}

pub fn admit(db: &mut Connection, i: &Intent<'_>, a: &Assignment<'_>) -> Result<Admission> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let result = admit_in(&tx, i, a)?;
    tx.commit().map_err(err)?;
    Ok(result)
}

pub(super) fn admit_in(
    tx: &rusqlite::Transaction<'_>,
    i: &Intent<'_>,
    a: &Assignment<'_>,
) -> Result<Admission> {
    if let Some(receipt) = lookup(tx, i)? {
        return Ok(Admission::Replay(receipt));
    }
    if tx
        .execute(
            "UPDATE profile SET revision=revision+1,
        first_write_revision=coalesce(first_write_revision,revision+1)
        WHERE singleton=1 AND activated_at IS NOT NULL AND (SELECT foreign_keys FROM pragma_foreign_keys)=1",
            [],
        )
        .map_err(err)?
        != 1
    {
        return Err("Inactive profile".into());
    }
    if tx
        .query_row(
            "SELECT 1 FROM tasks JOIN turns USING(task_id)
        WHERE project_id=?1 AND phase<>'terminal' LIMIT 1",
            [i.project],
            |_| Ok(()),
        )
        .optional()
        .map_err(err)?
        .is_some()
    {
        return Err("Project already has an active turn".into());
    }
    let task = i.task.unwrap_or(a.new_task_id);
    if i.task.is_none(){
        tx.execute("INSERT INTO tasks(task_id,project_id,position,title,archived,pinned,last_activity_at,created_at,defaults)
            SELECT ?1,?2,coalesce(max(position)+1,0),?3,0,0,?4,?4,?5 FROM tasks WHERE project_id=?2",
            params![task,i.project,a.title,a.now,a.defaults]).map_err(err)?;
    }else if tx.execute("UPDATE tasks SET last_activity_at=?1 WHERE task_id=?2 AND project_id=?3 AND archived=0",
        params![a.now,task,i.project]).map_err(err)?!=1{
        return Err("Task missing or archived".into())
    }
    // Put the selected conversation first, without transient UNIQUE collisions.
    let position: i64 = tx
        .query_row("SELECT position FROM tasks WHERE task_id=?", [task], |r| {
            r.get(0)
        })
        .map_err(err)?;
    if position > 0 {
        let offset: i64 = tx
            .query_row(
                "SELECT max(position)+1 FROM tasks WHERE project_id=?",
                [i.project],
                |r| r.get(0),
            )
            .map_err(err)?;
        tx.execute(
            "UPDATE tasks SET position=position+? WHERE project_id=? AND position<=?",
            params![offset, i.project, position],
        )
        .map_err(err)?;
        tx.execute("UPDATE tasks SET position=CASE WHEN task_id=? THEN 0 ELSE position-?+1 END WHERE project_id=? AND position>=?",params![task,offset,i.project,offset]).map_err(err)?;
    }
    tx.execute(
        "INSERT INTO turns(turn_id,task_id,seq,prompt,recipients,limits,access,route,routing,
        phase,review_requirement,review_state,verification_policy,created_at,origin)
        SELECT ?1,?2,coalesce(max(seq)+1,1),?3,?4,?5,?6,'pending',?7,
        'admitted','undetermined','none',?8,?9,'native' FROM turns WHERE task_id=?2",
        params![
            a.turn_id,
            task,
            i.prompt,
            a.recipients,
            a.limits,
            i.access,
            a.routing,
            a.verification_policy,
            a.now
        ],
    )
    .map_err(err)?;
    tx.execute("INSERT INTO submissions(project_id,client_operation_id,request_digest,task_id,turn_id,accepted_at)
        VALUES(?1,?2,?3,?4,?5,?6)",params![i.project,i.client_operation_id,digest(i),task,a.turn_id,a.now]).map_err(err)?;
    Ok(Admission::Created(Receipt {
        task_id: task.into(),
        turn_id: a.turn_id.into(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_after_restart_and_failed_admission() -> Result<()> {
        let path = std::env::temp_dir().join(format!(
            "ion-send-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut db = Connection::open(&path).map_err(err)?;
        db.execute_batch("PRAGMA foreign_keys=ON").map_err(err)?;
        db.execute_batch(include_str!("../../migrations/003.sql"))
            .map_err(err)?;
        db.execute_batch("INSERT INTO profile(singleton,profile_id,generation_id,revision,admission_epoch,source_kind,created_at)
            VALUES(1,'profile','g',0,'e','fresh',0);
            INSERT INTO projects VALUES('p',1,0,'/test','key','Test','lean',3,2,'{}',0,0)").map_err(err)?;
        let v = json!({"version":1});
        let mut i = Intent {
            project: "p",
            task: None,
            client_operation_id: "e:id",
            prompt: "hello",
            recipients: &[],
            pins: &v,
            access: "approval",
        };
        let mut a = Assignment {
            new_task_id: "t",
            title: "Hello",
            defaults: &v,
            turn_id: "u",
            now: 1,
            recipients: &v,
            limits: &v,
            routing: &v,
            verification_policy: &v,
        };
        assert_eq!(admit(&mut db, &i, &a).unwrap_err(), "Inactive profile");
        db.execute_batch("UPDATE profile SET activated_at=1;
            CREATE TRIGGER fail BEFORE INSERT ON submissions BEGIN SELECT RAISE(ABORT,'forced failure'); END;").map_err(err)?;
        assert!(
            admit(&mut db, &i, &a)
                .unwrap_err()
                .contains("forced failure")
        );
        assert_eq!(db.query_row("SELECT revision+(SELECT count(*) FROM tasks)+(SELECT count(*) FROM turns) FROM profile",[],|r|r.get::<_,i64>(0)).map_err(err)?,0);
        db.execute_batch("DROP TRIGGER fail").map_err(err)?;
        let Admission::Created(receipt) = admit(&mut db, &i, &a)? else {
            panic!()
        };
        drop(db);
        let mut db = Connection::open(&path).map_err(err)?;
        db.execute_batch("PRAGMA foreign_keys=ON").map_err(err)?;
        a.new_task_id = "other";
        a.turn_id = "other";
        assert_eq!(lookup(&db, &i)?.as_ref(), Some(&receipt));
        assert_eq!(admit(&mut db, &i, &a)?, Admission::Replay(receipt));
        i.prompt = "changed";
        assert!(admit(&mut db, &i, &a).unwrap_err().contains("conflicts"));
        i.client_operation_id = "e:new";
        assert!(admit(&mut db, &i, &a).unwrap_err().contains("active turn"));
        db.execute_batch(
            "UPDATE profile SET admission_epoch='next';
            UPDATE turns SET phase='terminal',outcome='done',ended_at=2",
        )
        .map_err(err)?;
        assert!(admit(&mut db, &i, &a).unwrap_err().contains("Stale"));
        i.client_operation_id = "next:new";
        i.task = Some("t");
        assert!(matches!(admit(&mut db, &i, &a)?, Admission::Created(_)));
        assert!(db.query_row("SELECT revision=2 AND first_write_revision=1 AND (SELECT max(seq) FROM turns)=2 FROM profile",[],|r|r.get::<_,bool>(0)).map_err(err)?);
        drop(db);
        std::fs::remove_file(path).map_err(err)
    }
}
