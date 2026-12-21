//! V3 keeps summary rows and at most one live tail per project.
//! Reading older pages must never alter writer revision or restore a runtime binding.
#[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
use crate::state::list;
use crate::state::{Database, Desktop, Reply, text};
#[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
use ion_storage::v3::desktop_profile::Profile;
use ion_storage::v3::desktop_read;
use serde_json::{Value, json};

fn tasks<'a>(projects: &'a mut Value, pid: &str) -> Result<&'a mut Vec<Value>, String> {
    projects
        .as_array_mut()
        .and_then(|ps| ps.iter_mut().find(|p| p["id"] == pid))
        .and_then(|p| p["tasks"].as_array_mut())
        .ok_or_else(|| "Project not found.".into())
}

impl Desktop {
    pub(super) fn page(&mut self, route: &str, d: &Value) -> Reply {
        let pid = text(&d["project"]);
        self.project(pid)?;
        let Database::V3(profile) = &self.store else {
            return Err("Expected v3".into());
        };
        if route == "/api/search" {
            let query = d["query"]
                .as_str()
                .filter(|s| !s.trim().is_empty() && s.len() <= 4096)
                .ok_or("Invalid search text")?;
            let mut page = desktop_read::search(&profile.db, pid, query, d["after"].as_str())?;
            for row in page["tasks"].as_array_mut().unwrap() {
                row.as_object_mut().unwrap().remove("threads");
            }
            return Ok(page);
        }
        if route == "/api/activity" {
            let after = d["after"]
                .as_i64()
                .filter(|v| *v > 0)
                .ok_or("Invalid activity cursor")?;
            return desktop_read::activity(
                &profile.db,
                pid,
                text(&d["task"]),
                text(&d["turn"]),
                after,
            );
        }
        if route == "/api/history" {
            let before = if d["before"].is_null() {
                None
            } else {
                Some(
                    d["before"]
                        .as_i64()
                        .filter(|v| *v > 0)
                        .ok_or("Invalid turn cursor")?,
                )
            };
            let page = desktop_read::chat(&profile.db, pid, text(&d["task"]), before)?;
            // The durable head still says running while its final write is pending.
            #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
            let page = {
                let mut page = page;
                let active = &self.project(pid)?["tasks"][0];
                if active["id"] == d["task"]
                    && let Some(head) = list(&active["turns"]).last()
                    && head["unsaved"] == true
                    && let Some(t) = page["turns"].as_array_mut().and_then(|v| v.last_mut())
                    && t["id"] == head["id"]
                {
                    crate::state::mark_unsaved(t, true);
                }
                page
            };
            let rows = tasks(&mut self.projects, pid)?;
            if before.is_none() && !rows.iter().any(|t| t["id"] == page["id"]) {
                rows.push(json!({"id":page["id"],"title":page["title"],"pinned":page["pinned"],
                    "archived":page["archived"],"hasHistory":page["hasHistory"],"searchOnly":true,"turns":[],"threads":{}}));
            }
            return Ok(page);
        }
        let archived = d["archived"]
            .as_bool()
            .ok_or("Expected archive selection")?;
        let after = text(&d["after"]);
        let p = self
            .projects
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|p| p["id"] == pid)
            .unwrap();
        let rows = p["tasks"].as_array_mut().unwrap();
        if !after.is_empty()
            && !rows
                .iter()
                .any(|t| t["id"] == after && (t["archived"] == true) == archived)
        {
            return Err("Invalid sidebar cursor".into());
        }
        // A pin or archive edit may move the last visible row across an unseen
        // bucket. Re-seek from the start once, skipping already visible IDs.
        let key = (pid.to_owned(), archived);
        let mut cursor = if self.reordered.contains(&key) {
            String::new()
        } else {
            after.to_owned()
        };
        let known: std::collections::HashSet<_> = rows
            .iter()
            .filter(|t| t["searchOnly"] != true)
            .map(|t| text(&t["id"]))
            .collect();
        let page = loop {
            let mut page = desktop_read::sidebar(&profile.db, pid, archived, &cursor)?;
            let entries = page["tasks"].as_array_mut().unwrap();
            if let Some(last) = entries.last() {
                cursor = text(&last["id"]).to_owned()
            }
            entries.retain(|t| !known.contains(text(&t["id"])));
            if !entries.is_empty() || page["more"] != true {
                break page;
            }
        };
        self.reordered.remove(&key);
        let mut page = page;
        for row in page["tasks"].as_array_mut().unwrap() {
            row.as_object_mut().unwrap().remove("threads");
            rows.retain(|t| t["id"] != row["id"]);
            rows.push(row.clone());
        }
        p[if archived {
            "moreArchived"
        } else {
            "moreActive"
        }] = page["more"].clone();
        Ok(page)
    }
}

#[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
pub(super) fn prepare(
    profile: &Profile,
    projects: &mut Value,
    route: &str,
    d: &Value,
) -> Result<(), String> {
    let pid = text(&d["project"]);
    if route == "/api/turn"
        && let Some(id) = d["task"].as_str().filter(|id| !id.is_empty())
    {
        let t = tasks(projects, pid)?
            .iter_mut()
            .find(|t| t["id"] == id)
            .ok_or("Chat not found.")?;
        if list(&t["turns"]).is_empty() {
            let page = desktop_read::chat(&profile.db, pid, id, None)?;
            t["turns"] = page["turns"].clone();
            t["before"] = page["before"].clone();
        }
    }
    if route == "/api/department"
        && let Some(turn) = d["turnId"].as_str()
    {
        let (id,seq):(String,i64)=profile.db.query_row("SELECT task_id,seq FROM turns JOIN tasks USING(task_id) WHERE turn_id=? AND project_id=? AND phase='terminal'",[turn,pid],|r|Ok((r.get(0)?,r.get(1)?))).map_err(|_|"Temporary department not found.")?;
        let t = tasks(projects, pid)?
            .iter_mut()
            .find(|t| t["id"] == id)
            .ok_or("Chat not found.")?;
        if !list(&t["turns"]).iter().any(|v| v["id"] == turn) {
            let mut page = desktop_read::chat(&profile.db, pid, &id, seq.checked_add(1))?;
            let entry = page["turns"]
                .as_array_mut()
                .and_then(|a| a.pop())
                .filter(|v| v["id"] == turn)
                .ok_or("Unknown source turn")?;
            t["turns"].as_array_mut().unwrap().insert(0, entry);
        }
    }
    Ok(())
}

#[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
pub(super) fn save(
    profile: &mut crate::lab::Lab,
    projects: &mut Value,
    route: &str,
    d: &Value,
    scope: &str,
) -> Result<(), String> {
    let pid = text(&d["project"]);
    let rows = tasks(projects, pid)?;
    if route == "/api/chat" {
        let t = rows
            .iter()
            .find(|t| t["id"] == d["task"])
            .ok_or("Chat not found.")?;
        return profile.edit_chat(pid, t);
    }
    let (active, rest) = rows.split_first_mut().ok_or("Missing chat")?;
    let turns = active["turns"].as_array_mut().ok_or("Missing turn")?;
    let seq = turns
        .iter()
        .rev()
        .nth(1)
        .and_then(|t| t["seq"].as_i64())
        .unwrap_or(0)
        + 1;
    turns.last_mut().ok_or("Missing turn")?["seq"] = json!(seq);
    if turns.len() > 10 {
        turns.remove(0);
        active["before"] = active["turns"][0]["seq"].clone();
    }
    active["lastActivityAt"] = list(&active["turns"]).last().unwrap()["at"].clone();
    active["hasHistory"] = json!(true);
    active.as_object_mut().unwrap().remove("searchOnly");
    if profile.admit_task(d, Some(active), scope)?.is_some() {
        return Err("Submission already committed".into());
    }
    for t in rest {
        t["turns"] = json!([]);
        t.as_object_mut().unwrap().remove("before");
    }
    Ok(())
}
