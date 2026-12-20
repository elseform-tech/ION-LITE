use serde_json::{Value, json};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

mod mentions;
mod roster;
pub mod scheduler;
#[cfg(test)]
mod tests;

type Result<T> = std::result::Result<T, String>;

fn id() -> Value {
    json!(uuid::Uuid::new_v4().to_string())
}
fn items(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn field(value: &Value, max: usize) -> Result<&str> {
    value
        .as_str()
        .filter(|v| !v.trim().is_empty() && v.encode_utf16().count() <= max)
        .map(str::trim)
        .ok_or_else(|| "Check the length of your input.".into())
}
fn active(p: &Value) -> Option<&Value> {
    items(&p["tasks"])
        .iter()
        .filter_map(|task| items(&task["turns"]).last())
        .find(|t| t["status"] == "working")
}

fn open_project(projects: &mut Vec<Value>, data: &Value) -> Result<Value> {
    let error = "Choose a project folder.";
    let path = Path::new(data["cwd"].as_str().ok_or(error)?);
    if !path.is_absolute() {
        return Err(error.into());
    }
    let cwd = path.canonicalize().map_err(|_| error)?;
    if !cwd.is_dir()
        || cwd.parent().is_none()
        || std::env::home_dir()
            .and_then(|p| p.canonicalize().ok())
            .as_ref()
            == Some(&cwd)
    {
        return Err(error.into());
    }
    let name = cwd.file_name().and_then(|s| s.to_str()).ok_or(error)?;
    let cwd = cwd.to_str().ok_or(error)?;
    if let Some(p) = projects.iter().find(|p| p["cwd"] == cwd) {
        return Ok(p["id"].clone());
    }
    let key = id();
    projects.push(json!({"id":key,"name":name,"cwd":cwd,"bots":roster::defaults(),"tasks":[],"departments":[]}));
    Ok(key)
}

fn resources(value: &Value) -> Result<Value> {
    let mode = value["mode"].as_str().ok_or("Choose a resource mode.")?;
    let preset = match mode {
        "lean" => Some((3, 2)),
        "balanced" => Some((6, 3)),
        "swarm" => Some((12, 6)),
        "auto" | "custom" => None,
        _ => return Err("Choose a resource mode.".into()),
    };
    let number = |key: &str, default: u64| match value.get(key) {
        None => default,
        Some(v) => v.as_u64().unwrap_or(0),
    };
    let max = number(
        "maxAgents",
        preset.map_or(if mode == "auto" { 12 } else { 0 }, |p| p.0),
    );
    let limit = max.min(6);
    let width = number(
        "parallel",
        preset.map_or(if mode == "auto" { limit } else { 0 }, |p| p.1),
    );
    if let Some((agents, parallel)) = preset {
        if max != agents {
            return Err(format!("This mode limits the team to {agents} teammates."));
        }
        if width != parallel {
            return Err(format!(
                "This mode limits work to {parallel} teammates at once."
            ));
        }
    }
    if !(1..=12).contains(&max) {
        return Err("Set the team size limit to a whole number from 1 to 12.".into());
    }
    if !(1..=limit).contains(&width) {
        let range = if limit == 1 {
            "1".into()
        } else {
            format!("a whole number from 1 to {limit}")
        };
        return Err(format!(
            "Set the limit for teammates working at once to {range}."
        ));
    }
    Ok(json!({"mode":mode,"maxAgents":max,"parallel":width}))
}

fn chat(p: &mut Value, data: &Value) -> Result<Value> {
    let task = p["tasks"]
        .as_array_mut()
        .and_then(|tasks| tasks.iter_mut().find(|t| t["id"] == data["task"]))
        .ok_or("Chat not found.")?;
    let mut changes = json!({});
    if let Some(title) = data.get("title") {
        changes["title"] = json!(field(title, 120)?);
    }
    for k in ["pinned", "archived"] {
        if let Some(v) = data.get(k) {
            changes[k] = json!(v.as_bool().ok_or("Invalid chat setting.")?);
        }
    }
    if changes == json!({}) {
        return Err("Choose a chat setting to change.".into());
    }
    if changes["archived"] == true {
        if items(&task["turns"])
            .last()
            .is_some_and(|t| t["status"] == "working")
        {
            return Err("Stop the running task before archiving this chat.".into());
        }
        changes["pinned"] = json!(false);
    }
    if changes["pinned"] == true && changes.get("archived").unwrap_or(&task["archived"]) == true {
        return Err("Restore this chat before pinning it.".into());
    }
    if let Value::Object(changes) = changes {
        task.as_object_mut().ok_or("Invalid chat.")?.extend(changes);
    }
    Ok(task["id"].clone())
}

fn admit(projects: &mut [Value], index: usize, data: &Value, models: &Value) -> Result<Value> {
    let p = &projects[index];
    let access = &data["access"];
    let access = if access.is_null() {
        "approval"
    } else {
        access.as_str().unwrap_or_default()
    };
    if !matches!(access, "approval" | "full") {
        return Err("Unknown access mode.".into());
    }
    let cwd = Path::new(p["cwd"].as_str().ok_or("Project folder changed.")?);
    if !cwd.is_dir() || cwd.canonicalize().as_deref().ok() != Some(cwd) {
        return Err("Project folder changed.".into());
    }
    for other in projects.iter().filter(|p| active(p).is_some()) {
        let root = Path::new(other["cwd"].as_str().ok_or("Project folder changed.")?);
        if root.starts_with(cwd) || cwd.starts_with(root) {
            return Err("A task is running in a parent or child project folder.".into());
        }
    }
    let prompt = field(&data["prompt"], 32000)?;
    let limits = resources(p.get("resources").unwrap_or(&json!({"mode":"auto"})))?;
    let (mentions, groups) = mentions::resolve(
        p,
        prompt,
        data.get("mentions"),
        models,
        limits["maxAgents"].as_u64().unwrap() as usize,
    )?;
    let mut pins = json!({});
    for key in ["model", "effort"] {
        pins[key] = data.get(key).cloned().unwrap_or_else(|| json!(""));
        if !pins[key].is_string() {
            return Err("Select an available model and reasoning effort.".into());
        }
    }
    if !roster::compatible(&pins, models) {
        return Err("Select an available model and reasoning effort.".into());
    }
    let tasks = projects[index]["tasks"]
        .as_array_mut()
        .ok_or("Invalid task list.")?;
    let mut task = if data["task"].is_null() || data["task"] == "" {
        let title = prompt
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(90)
            .collect::<String>();
        json!({"id":id(),"title":title,"threads":{},"turns":[]})
    } else {
        let pos = tasks
            .iter()
            .position(|t| t["id"] == data["task"])
            .ok_or("Task not found.")?;
        if tasks[pos]["archived"] == true {
            return Err("Restore this chat before sending a message.".into());
        }
        if !tasks[pos]["turns"].is_array() {
            return Err("Invalid turn list.".into());
        }
        tasks.remove(pos)
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    task["turns"].as_array_mut().unwrap().push(json!({
        "id":id(),"at":now,"prompt":prompt,"mentions":mentions,"departmentMentions":groups,"resources":limits,
        "access":access,"model":pins["model"],"effort":pins["effort"],"modelPinned":pins["model"]!="",
        "effortPinned":pins["effort"]!="","status":"working","text":"","jobs":[]
    }));
    tasks.insert(0, task);
    Ok(tasks[0]["id"].clone())
}

/// Apply a renderer command to the in-memory project array. The host owns persistence and execution.
pub fn update(projects: &mut Value, route: &str, data: &Value, models: &Value) -> Result<Value> {
    let projects = projects.as_array_mut().ok_or("Invalid project list.")?;
    if route == "/api/project" {
        return open_project(projects, data);
    }
    let i = projects
        .iter()
        .position(|p| p["id"] == data["project"])
        .ok_or("Project not found.")?;
    let p = &mut projects[i];
    match route {
        "/api/resources" => {
            p["resources"] = resources(&data["resources"])?;
            Ok(p["id"].clone())
        }
        "/api/chat" => chat(p, data),
        "/api/routing" => roster::routing(p, data, models),
        _ if active(p).is_some() => Err("A task is running in this project.".into()),
        "/api/bot" | "/api/department" => roster::edit(p, route, data, models),
        "/api/turn" => admit(projects, i, data, models),
        _ => Err("Unknown action.".into()),
    }
}
