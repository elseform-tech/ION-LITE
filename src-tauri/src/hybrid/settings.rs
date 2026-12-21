//! Local desktop commands only. Neither note handles nor account fingerprints
//! belong in chat snapshots or model tools.
use super::{Session, scope};
use crate::{lab::Lab, state::*};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

impl Desktop {
    pub fn is_hybrid(&self) -> bool {
        matches!(self.store, Database::V3(Lab::Hybrid(_)))
    }
    fn editing_blocked(&self, project: &str) -> bool {
        self.runs.contains_key(project) || self.has_unsaved_reply() || self.failure.is_some()
    }
    fn check_consent(&self, pid: &str, connection: &Value, epoch: &str) -> Result<(), String> {
        self.project(pid)?;
        if self.editing_blocked(pid)
            || *connection != self.connection
            || epoch != self.consent_epoch
        {
            return Err("Memory or connection changed. Review settings again.".into());
        }
        Ok(())
    }

    pub fn session(&mut self) -> Result<&mut Session, String> {
        let Database::V3(Lab::Hybrid(s)) = &mut self.store else {
            return Err("Expected a v5 Lab".into());
        };
        Ok(s)
    }
}

fn department(data: &Value) -> Option<&str> {
    data["viewDepartment"].as_str().filter(|v| !v.is_empty())
}
fn view(d: &mut Desktop, data: &Value) -> Reply {
    let project = text(&data["project"]);
    let key = d.scope();
    d.session()?.inherit(project, &key)?;
    let mut result = if data["preferences"] == true {
        d.session()?.preferences(project, &key)?
    } else {
        let offset = data["offset"].as_u64().unwrap_or_default() as usize;
        let mut result = d.session()?.dashboard_filtered(
            project,
            &key,
            department(data),
            offset,
            now() as i64,
            if data["read"] == true {
                data
            } else {
                &Value::Null
            },
        )?;
        d.session()?.account_view(project, &key, &mut result)?;
        result
    };
    result["offFailed"] = json!(d.failed_off);
    result["busy"] = json!(d.editing_blocked(project));
    result["destination"] = if d.connection["codexPath"].is_string() {
        json!("Codex")
    } else {
        let name = std::path::Path::new(text(&d.connection["executable"]))
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or("agent");
        json!(format!("Custom ACP · {name}"))
    };
    Ok(result)
}

fn token(fields: Value) -> String {
    format!("{:x}", Sha256::digest(fields.to_string()))
}

fn enable(d: &mut Desktop, data: &Value, account: String) -> Reply {
    let pid = text(&data["project"]);
    let destination = scope(&d.connection, &account);
    let status = d.session()?.preferences(pid, &destination)?;
    if data["policyRevision"] != status["policyRevision"] {
        return Err("Memory settings changed. Reopen Memory.".into());
    }
    let (files, feedback) = if data["mode"] == "auto" {
        (data["files"] == true, data["feedback"] == true)
    } else {
        (false, false)
    };
    let share = data["share"] == true;
    let revision = status["policyRevision"]
        .as_i64()
        .ok_or("Missing revision")?;
    let changed = status["accountChanged"] == true;
    let switched = d.memory_account.as_ref().is_some_and(|old| old != &account);
    d.memory_account = Some(account);
    if changed || switched || data.get("confirmScope").is_some() {
        let expected = token(json!([
            pid,
            destination,
            revision,
            files,
            feedback,
            share,
            d.consent_epoch
        ]));
        if data["confirmScope"] != expected {
            return Ok(json!({"confirmScope":expected}));
        }
    }
    d.session()?
        .set_account(&destination, files, feedback, share, changed)?;
    d.failed_off = false;
    Ok(Value::Null)
}

fn note_action(s: &mut Session, data: &Value, key: &str, at: i64) -> Reply {
    let pid = text(&data["project"]);
    let dept = department(data);
    if let Some(revision) = data["undo"].as_i64() {
        s.undo(pid, key, revision, at)?;
    } else if let Some(id) = data["id"].as_str() {
        let note = s.note(pid, id)?;
        if data["revision"] != note.revision() || note.department() != dept {
            return Err("Note changed. Review it again.".into());
        }
        if data["delete"] == true {
            s.forget(&note)?;
        } else if let Some(pinned) = data["pinned"].as_bool() {
            s.pin(&note, key, pinned, at)?;
        } else if let Some(content) = data["text"].as_str() {
            s.edit(&note, key, content, at)?;
        } else {
            return share(s, data, key, &note, at);
        }
    } else {
        s.add_note(pid, key, dept, text(&data["text"]), false, at)?;
    }
    Ok(Value::Null)
}

fn share(
    s: &mut Session,
    data: &Value,
    key: &str,
    note: &ion_storage::v3::hybrid::learning::Note,
    at: i64,
) -> Reply {
    let pid = text(&data["project"]);
    let preview = s.preview_share(note, key, at)?;
    let v = s.dashboard(pid, key, None, 0, at)?;
    let expected = token(json!([
        pid,
        key,
        note.id(),
        note.revision(),
        preview.content(),
        v["policyRevision"],
        v["contentRevision"]
    ]));
    if data["preview"] == true {
        return Ok(json!({"preview":expected,"text":preview.content()}));
    }
    if data["confirmShare"] != expected {
        return Err("Review the current note before sharing.".into());
    }
    s.confirm_share(preview, key, at)?;
    Ok(Value::Null)
}

pub fn manage(state: &Shared, data: &Value) -> Reply {
    let pid = text(&data["project"]);
    let mut d = state.lock().unwrap();
    d.project(pid)?;
    if data["read"] == true {
        return view(&mut d, data);
    }
    if data["mode"] == "off" {
        return disable(&mut d, data);
    }
    if let Some(exclude) = data["exclude"].as_bool() {
        return exclusion(&mut d, data, exclude);
    }
    if d.editing_blocked(pid) {
        return Err("Finish active work before editing memory.".into());
    }
    let result = if matches!(text(&data["mode"]), "saved" | "auto") {
        let connection = d.connection.clone();
        let epoch = d.consent_epoch.clone();
        drop(d);
        let account = ion_acp::current_account(&connection)?;
        d = state.lock().unwrap();
        d.check_consent(pid, &connection, &epoch)?;
        enable(&mut d, data, account)?
    } else {
        let scope = d.scope();
        note_action(d.session()?, data, &scope, now() as i64)?
    };
    if !result.is_null() {
        return Ok(result);
    }
    d.notify();
    view(&mut d, data)
}

fn exclusion(d: &mut Desktop, data: &Value, exclude: bool) -> Reply {
    let pid = text(&data["project"]);
    if !exclude
        && (d.editing_blocked(pid)
            || d.failed_off
            || data["policyRevision"] != view(d, data)?["policyRevision"])
    {
        return Err("Review the current memory settings before including this project.".into());
    }
    d.consent_epoch = id();
    let scope = d.scope();
    d.session()?.exclude(pid, &scope, exclude)?;
    d.notify();
    view(d, data)
}

fn disable(d: &mut Desktop, data: &Value) -> Reply {
    d.consent_epoch = id();
    d.failed_off = true;
    let saved = d.session()?.account_off();
    d.notify();
    saved?;
    d.failed_off = false;
    view(d, data)
}
