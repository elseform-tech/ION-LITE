use super::{Result, Value, active, field, id, items, json};

const DEFAULTS: [(&str, &str, &str); 4] = [
    (
        "engineering",
        "Engineering",
        "Implement changes in the project and verify the result.",
    ),
    (
        "design",
        "Design",
        "Design clear interfaces and review usability and accessibility.",
    ),
    (
        "research",
        "Research",
        "Investigate questions and separate evidence from assumptions.",
    ),
    (
        "qa",
        "QA",
        "Test behavior, reproduce defects and identify regressions.",
    ),
];

pub(super) fn defaults() -> Vec<Value> {
    DEFAULTS.iter().map(|(kind,name,role)|json!({"id":kind,"name":name,"kind":kind,"role":role,"reviewer":*kind=="qa"})).collect()
}

fn find<'a>(list: &'a [Value], key: &Value) -> Option<&'a Value> {
    list.iter().find(|item| item["id"] == *key)
}
fn name(bots: &[Value], groups: &[Value], value: &Value, except: &Value) -> Result<String> {
    let label = field(value, 32)?;
    let lower = label.to_lowercase();
    if matches!(lower.as_str(), "chief" | "ion" | "ion chief")
        || bots.iter().chain(groups).any(|b| {
            b["id"] != *except
                && b["name"]
                    .as_str()
                    .is_some_and(|s| s.to_lowercase() == lower)
        })
    {
        return Err("Choose a unique agent or department name.".into());
    }
    Ok(label.to_owned())
}
pub(super) fn compatible(pins: &Value, models: &Value) -> bool {
    let model = pins["model"].as_str().unwrap_or_default();
    let effort = pins["effort"].as_str().unwrap_or_default();
    (model.is_empty() && effort.is_empty())
        || items(models).iter().any(|m| {
            (model.is_empty() || m["id"] == model)
                && (effort.is_empty() || items(&m["efforts"]).iter().any(|e| e == effort))
        })
}
fn validate(pins: &Value, models: &Value) -> Result<()> {
    if compatible(pins, models) {
        Ok(())
    } else if items(models).is_empty() {
        Err("Connect to Codex before changing model or effort.".into())
    } else {
        Err("Select an available model and compatible reasoning effort.".into())
    }
}
fn inherit(bot: &Value, group: &Value) -> Value {
    let mut pins = json!({});
    for k in ["model", "effort"] {
        if let Some(v) = bot.get(k).filter(|v| *v != "").or_else(|| group.get(k)) {
            pins[k] = v.clone()
        }
    }
    pins
}
pub(super) fn pins(bot: &Value, groups: &[Value]) -> Value {
    inherit(
        bot,
        find(groups, &bot["departmentId"]).unwrap_or(&Value::Null),
    )
}
fn apply_pins(target: &mut Value, data: &Value, required: bool) -> Result<()> {
    for k in ["model", "effort"] {
        if data[k] == "" {
            target.as_object_mut().unwrap().remove(k);
        } else if required || data.get(k).is_some() {
            target[k] = json!(field(&data[k], 256)?);
        }
    }
    Ok(())
}

pub(super) fn routing(p: &mut Value, data: &Value, models: &Value) -> Result<Value> {
    let group = data.get("departmentId").is_some();
    if group == data.get("botId").is_some() {
        return Err("Choose one agent or department.".into());
    }
    let (key, list) = if group {
        ("departmentId", "departments")
    } else {
        ("botId", "bots")
    };
    let key = data[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("Choose an agent or department.")?;
    let mut change = json!({});
    apply_pins(&mut change, data, true)?;
    validate(&change, models)?;
    if let Some(i) = items(&p[list]).iter().position(|v| v["id"] == key) {
        if group {
            for bot in items(&p["bots"])
                .iter()
                .filter(|b| b["departmentId"] == key)
            {
                validate(&inherit(bot, &change), models)?;
            }
        } else {
            change["departmentId"] = p[list][i]["departmentId"].clone();
            validate(&pins(&change, items(&p["departments"])), models)?;
        }
        apply_pins(&mut p[list][i], data, true)?;
    } else {
        let turn = active(p)
            .filter(|t| t["id"] == data["turnId"])
            .ok_or("Temporary routing requires the active turn.")?;
        let mut overrides = turn.get("overrides").cloned().unwrap_or_else(|| json!({}));
        overrides[key] = change;
        let mut found = false;
        for job in items(&turn["jobs"])
            .iter()
            .filter(|j| j["temporary"] == true)
        {
            let dept = &job["department"];
            if if group {
                dept["temporary"] != true || dept["id"] != key
            } else {
                job["botId"] != key
            } {
                continue;
            }
            found = true;
            let member = &overrides[job["botId"].as_str().ok_or("Invalid temporary agent.")?];
            let parent = if dept["temporary"] == true {
                &overrides[dept["id"].as_str().unwrap_or_default()]
            } else {
                dept
            };
            validate(&inherit(member, parent), models)?;
        }
        if !found {
            return Err("Temporary agent or department not found.".into());
        }
        let current = p["tasks"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .filter_map(|t| t["turns"].as_array_mut()?.last_mut())
            .find(|t| t["id"] == data["turnId"])
            .unwrap();
        current["overrides"] = overrides;
    }
    // Refresh only queued assignments. A running process keeps its original options.
    if let Some(turn_id) = active(p).map(|t| t["id"].clone()) {
        let bots = p["bots"].clone();
        let groups = p["departments"].clone();
        let turn = p["tasks"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .filter_map(|task| task["turns"].as_array_mut()?.last_mut())
            .find(|t| t["id"] == turn_id)
            .ok_or("Turn expired.")?;
        let settings =
            json!({"overrides":turn["overrides"],"model":turn["model"],"effort":turn["effort"]});
        for job in turn["jobs"]
            .as_array_mut()
            .ok_or("Missing assignments.")?
            .iter_mut()
            .filter(|j| j["status"] == "queued")
        {
            if (group && job["department"]["id"] != key) || (!group && job["botId"] != key) {
                continue;
            }
            if let Some(dept) = find(items(&groups), &job["department"]["id"]) {
                job["department"] = dept.clone()
            }
            let temporary = json!({"temporary":true,"id":job["botId"]});
            let bot = find(items(&bots), &job["botId"]).unwrap_or(&temporary);
            let mut choice = json!({});
            for field in ["model", "effort"] {
                if job[format!("{field}Pinned")] == false
                    && !job[field].as_str().unwrap_or_default().is_empty()
                {
                    choice[field] = job[field].clone()
                }
            }
            super::scheduler::route(job, bot, &settings, &choice, models)?;
        }
    }
    Ok(json!(key))
}

fn bot(bots: &mut Vec<Value>, groups: &[Value], data: &Value, models: &Value) -> Result<Value> {
    let pos = bots.iter().position(|b| b["id"] == data["id"]);
    if data["remove"] == true {
        return Ok(bots.remove(pos.ok_or("Bot not found.")?)["id"].clone());
    }
    if pos.is_none() && !data["id"].is_null() && data["id"] != "" {
        return Err("Bot not found.".into());
    }
    let old = pos.map(|i| &bots[i]).unwrap_or(&Value::Null);
    let mut next = if old.is_null() {
        json!({"id":id()})
    } else {
        old.clone()
    };
    next["name"] = json!(name(bots, groups, &data["name"], &data["id"])?);
    if !DEFAULTS.iter().any(|(k, _, _)| data["kind"] == *k) {
        return Err("Choose an avatar.".into());
    }
    next["kind"] = data["kind"].clone();
    next["role"] = json!(field(&data["role"], 2000)?);
    if data["departmentId"] == "" {
        next.as_object_mut().unwrap().remove("departmentId");
    } else if let Some(key) = data.get("departmentId") {
        find(groups, key).ok_or("Department not found.")?;
        next["departmentId"] = key.clone();
    }
    apply_pins(&mut next, data, false)?;
    let before = pins(old, groups);
    let after = pins(&next, groups);
    if (!items(models).is_empty() && old["departmentId"] != next["departmentId"])
        || ["model", "effort"]
            .iter()
            .any(|&k| !after[k].is_null() && after[k] != before[k])
    {
        validate(&after, models)?;
    }
    if let Some(reviewer) = data["reviewer"].as_bool() {
        next["reviewer"] = json!(reviewer);
        if reviewer {
            for other in bots.iter_mut() {
                other["reviewer"] = json!(false)
            }
        }
    }
    let key = next["id"].clone();
    if let Some(i) = pos {
        bots[i] = next
    } else {
        bots.push(next)
    }
    Ok(key)
}

fn department(
    p: &Value,
    bots: &mut Vec<Value>,
    groups: &mut Vec<Value>,
    data: &Value,
    models: &Value,
) -> Result<Value> {
    let pos = groups.iter().position(|d| d["id"] == data["id"]);
    if pos.is_none() && !data["id"].is_null() && data["id"] != "" {
        return Err("Department not found.".into());
    }
    let promote = data.get("turnId").is_some() || data.get("temporaryId").is_some();
    if data["remove"] == true {
        let key =
            groups.remove(pos.filter(|_| !promote).ok_or("Department not found.")?)["id"].clone();
        for b in bots.iter_mut().filter(|b| b["departmentId"] == key) {
            b.as_object_mut().unwrap().remove("departmentId");
        }
        return Ok(key);
    }
    let mut group = pos
        .map(|i| groups[i].clone())
        .unwrap_or_else(|| json!({"id":id()}));
    let key = group["id"].clone();
    group["name"] = json!(name(bots, groups, &data["name"], &key)?);
    group["description"] = match data.get("description") {
        None => json!(""),
        Some(v) if v == "" => json!(""),
        Some(v) => json!(field(v, 2000)?),
    };
    if promote {
        if pos.is_some()
            || data.get("memberIds").is_some()
            || ["turnId", "temporaryId"]
                .iter()
                .any(|&k| data[k].as_str().is_none_or(str::is_empty))
        {
            return Err("Choose a temporary department to save.".into());
        }
        if groups.iter().any(|g| {
            g["sourceTurnId"] == data["turnId"] && g["sourceTemporaryId"] == data["temporaryId"]
        }) {
            return Err("This department was already saved.".into());
        }
        group["sourceTurnId"] = data["turnId"].clone();
        group["sourceTemporaryId"] = data["temporaryId"].clone();
        groups.push(group);
        let turn = items(&p["tasks"])
            .iter()
            .flat_map(|t| items(&t["turns"]))
            .find(|t| t["id"] == data["turnId"])
            .ok_or("Temporary department not found.")?;
        let mut members: Vec<&Value> = Vec::new();
        for job in items(&turn["jobs"]).iter().filter(|j| {
            j["temporary"] == true
                && j["department"]["temporary"] == true
                && j["department"]["id"] == data["temporaryId"]
        }) {
            if let Some(prior) = members.iter_mut().find(|j| j["botId"] == job["botId"]) {
                *prior = job
            } else {
                members.push(job)
            }
        }
        if members.is_empty() {
            return Err("Temporary department not found.".into());
        }
        for job in members {
            if job["botId"].as_str().is_none_or(str::is_empty)
                || !DEFAULTS.iter().any(|(k, _, _)| job["kind"] == *k)
            {
                return Err("Invalid temporary agent.".into());
            }
            bot(
                bots,
                groups,
                &json!({"name":job["name"],"role":job["role"],"kind":job["kind"],"departmentId":key,"reviewer":false}),
                models,
            )?;
        }
    } else {
        if let Some(ids) = data.get("memberIds") {
            let ids = ids.as_array().ok_or("Select current team members.")?;
            if ids
                .iter()
                .enumerate()
                .any(|(i, k)| ids[..i].contains(k) || find(bots, k).is_none())
            {
                return Err("Select current team members.".into());
            }
            for member in bots {
                if ids.contains(&member["id"]) {
                    if member["departmentId"] != key
                        && (!items(models).is_empty()
                            || group.get("model").is_some()
                            || group.get("effort").is_some())
                    {
                        validate(&inherit(member, &group), models)?;
                    }
                    member["departmentId"] = key.clone();
                } else if member["departmentId"] == key {
                    member.as_object_mut().unwrap().remove("departmentId");
                }
            }
        }
        if let Some(i) = pos {
            groups[i] = group
        } else {
            groups.push(group)
        }
    }
    Ok(key)
}

pub(super) fn edit(p: &mut Value, route: &str, data: &Value, models: &Value) -> Result<Value> {
    // Stage both lists so a late validation failure cannot partially promote a department.
    let mut bots = items(&p["bots"]).to_vec();
    let mut groups = items(&p["departments"]).to_vec();
    let key = if route == "/api/bot" {
        bot(&mut bots, &groups, data, models)?
    } else {
        department(p, &mut bots, &mut groups, data, models)?
    };
    p["bots"] = Value::Array(bots);
    p["departments"] = Value::Array(groups);
    Ok(key)
}
