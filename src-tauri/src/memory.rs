//! The host owns scope, evidence and prompt construction. No memory tool is
//! exposed to models. Neither note text nor account keys belong in snapshots.
use crate::state::*;
use ion_storage::v3::{desktop_profile::Profile, memory};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Clone)]
pub struct Policy {
    pub automatic: bool,
    pub scope: String,
    pub account: String,
}

fn digest(value: &Value) -> String {
    format!("{:x}", Sha256::digest(value.to_string()))
}

impl Desktop {
    pub fn has_memory(&self) -> bool {
        matches!(&self.store, Database::V3(profile) if self.connection["reviewed"] != true
            && profile.db.query_row("SELECT EXISTS(SELECT 1 FROM memory_settings WHERE mode!='off')", [], |r|r.get::<_,bool>(0)).unwrap_or(false))
    }

    fn memory_profile(&self, pid: &str) -> Result<&Profile, String> {
        self.project(pid)?;
        match &self.store {
            Database::V3(profile) if self.connection["reviewed"] != true => Ok(profile),
            _ => Err("Department memory needs a writable Lab profile.".into()),
        }
    }

    fn scope(&self) -> String {
        self.memory_account
            .as_ref()
            .map(|account| digest(&json!([self.connection, account])))
            .unwrap_or_default()
    }

    pub fn memory_policy(&self, pid: &str) -> Option<Policy> {
        let account = self.memory_account.clone()?;
        let (mode, scope) = memory::settings(&self.memory_profile(pid).ok()?.db, pid).ok()?;
        (mode != "off" && scope == self.scope()).then_some(Policy {
            scope,
            account,
            automatic: mode == "auto",
        })
    }
}

fn rebind_token(pid: &str, stored: &str, proposed: &str, mode: &str) -> Option<String> {
    (!stored.is_empty() && stored != proposed)
        .then(|| digest(&json!([pid, stored, proposed, mode])))
}

pub fn manage(state: &Shared, data: &Value) -> Reply {
    let pid = text(&data["project"]);
    let enabling = matches!(text(&data["mode"]), "auto" | "saved");
    // Never hold the desktop mutex while starting the adapter.
    let verified = if enabling {
        let config = {
            let d = state.lock().unwrap();
            d.memory_profile(pid)?;
            d.connection.clone()
        };
        let account = ion_acp::current_account(&config)?;
        Some((config, account))
    } else {
        None
    };
    let mut d = state.lock().unwrap();
    d.memory_profile(pid)?;
    if data["read"] != true {
        if !d.runs.is_empty() || d.has_unsaved_reply() || d.failure.is_some() {
            return Err(
                "Finish active work and save pending replies before changing memory.".into(),
            );
        }
        if let Some((config, account)) = verified {
            if config != d.connection {
                return Err("Connection changed. Try again.".into());
            }
            let (_, stored) = memory::settings(&d.memory_profile(pid)?.db, pid)?;
            let proposed = digest(&json!([config, account]));
            if let Some(token) = rebind_token(pid, &stored, &proposed, text(&data["mode"]))
                && data["confirmScope"] != token
            {
                return Ok(json!({"confirmScope":token}));
            }
            d.memory_account = Some(account);
        }
        let scope = d.scope();
        let Database::V3(profile) = &mut d.store else {
            unreachable!()
        };
        let mut edit = data.clone();
        let fields = edit.as_object_mut().ok_or("Invalid memory request")?;
        fields.remove("viewDepartment");
        fields.remove("confirmScope");
        profile.edit_memory(pid, &edit, now() as i64, &scope)?;
        d.notify();
    }
    let profile = d.memory_profile(pid)?;
    let mut result = memory::overview(
        &profile.db,
        pid,
        text(&data["viewDepartment"]),
        now() as i64,
    )?;
    let scope = result
        .as_object_mut()
        .unwrap()
        .remove("scopeKey")
        .unwrap_or_default();
    result["paused"] = json!(result["mode"] != "off" && scope != d.scope());
    result["upgrade"] = json!(
        profile
            .db
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .map_err(|e| e.to_string())?
            == 3
    );
    result["busy"] = json!(!d.runs.is_empty() || d.has_unsaved_reply());
    Ok(result)
}

// Only inspect named root markers. Do not copy project paths, scripts, file
// contents or model summaries. Conflicting package managers yield no fact.
fn markers(root: &Path) -> Vec<(&'static str, String)> {
    let file = |name: &str| {
        root.join(name)
            .symlink_metadata()
            .is_ok_and(|m| m.is_file())
    };
    let mut facts = Vec::new();
    let locks = [
        "package-lock.json",
        "pnpm-lock.yaml",
        "yarn.lock",
        "bun.lock",
        "bun.lockb",
    ];
    let found: Vec<_> = locks.iter().filter(|name| file(name)).collect();
    if let [name] = found.as_slice() {
        let tool = match **name {
            "package-lock.json" => "npm",
            "pnpm-lock.yaml" => "pnpm",
            "yarn.lock" => "Yarn",
            _ => "Bun",
        };
        facts.push((
            "project.packages",
            format!("Project root contains {name} ({tool} lockfile)."),
        ));
    }
    if file("Cargo.toml") {
        facts.push((
            "project.build",
            "Project root contains a Rust Cargo manifest.".into(),
        ));
    }
    if file("pyproject.toml") {
        facts.push((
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
    let present: Vec<_> = tests.into_iter().filter(|s| file(s)).collect();
    if !present.is_empty() {
        facts.push((
            "project.tests",
            format!("Root test configuration includes {}.", present.join(", ")),
        ));
    }
    facts
}

pub fn eligible(job: &Value) -> bool {
    job["botId"].is_string()
        && job["temporary"] != true
        && job["review"] != true
        && job["department"]["temporary"] != true
        && job["department"]["id"].is_string()
}

pub fn facts(p: &Value) -> Value {
    let Some(t) = list(&p["tasks"][0]["turns"]).last() else {
        return json!([]);
    };
    let mut facts = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut markers_cache = None;
    for job in list(&t["jobs"])
        .iter()
        .filter(|j| eligible(j) && j["status"] == "done")
    {
        let dept = text(&job["department"]["id"]);
        if !seen.insert(dept) {
            continue;
        }
        let observations = markers_cache.get_or_insert_with(|| markers(Path::new(text(&p["cwd"]))));
        for (key, note) in observations.iter() {
            facts.push(
                json!({"job":job["id"],"key":key,"text":note,"digest":digest(&json!([key,note]))}),
            );
        }
    }
    Value::Array(facts)
}

pub fn strip(t: &mut Value) {
    if let Some(object) = t.as_object_mut() {
        object.remove("memoryScope");
        object.remove("memoryFacts");
    }
}

pub fn notes(run: &Run, p: &Value, job: &Value) -> Vec<String> {
    let Some(policy) = &run.memory else {
        return vec![];
    };
    if !eligible(job) {
        return vec![];
    }
    let dept = text(&job["department"]["id"]);
    if !list(&p["bots"])
        .iter()
        .any(|b| b["id"] == job["botId"] && b["departmentId"] == dept)
    {
        return vec![];
    }
    // File metadata can block on network drives. Keep it outside the desktop lock.
    let current = markers(Path::new(text(&p["cwd"])));
    let d = run.state.lock().unwrap();
    let Ok(profile) = d.memory_profile(&run.project) else {
        return vec![];
    };
    let entries = memory::relevant(
        &profile.db,
        &run.project,
        dept,
        now() as i64,
        &policy.scope,
        |e| {
            e["sourceJob"].is_null()
                || current.iter().any(|(key, note)| {
                    e["key"] == *key
                        && e["text"] == *note
                        && e["digest"] == digest(&json!([key, note]))
                })
        },
    )
    .unwrap_or(Value::Null);
    list(&entries)
        .iter()
        .map(|e| text(&e["text"]).to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rebind_requires_the_same_project_account_and_choice() {
        let token = rebind_token("p", "a", "b", "saved");
        assert!(token.is_some());
        assert_ne!(token, rebind_token("p", "a", "c", "saved"));
        assert_ne!(token, rebind_token("p", "a", "b", "auto"));
        assert_ne!(token, rebind_token("q", "a", "b", "saved"));
        assert!(rebind_token("p", "", "a", "saved").is_none());
        assert!(rebind_token("p", "a", "a", "auto").is_none());
    }

    #[test]
    fn only_unambiguous_root_files_can_teach_a_fact() {
        let root = std::env::temp_dir().join(id());
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("package-lock.json"), "private").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("package-lock.json", root.join("Cargo.toml")).unwrap();
        assert_eq!(
            markers(&root),
            vec![(
                "project.packages",
                "Project root contains package-lock.json (npm lockfile).".into()
            )]
        );
        std::fs::write(root.join("yarn.lock"), "").unwrap();
        assert!(markers(&root).is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
