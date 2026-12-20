//! Validate an entire dispatch before any assignment is admitted. Execution belongs to the host.
use super::{Value, field, id, items, json, roster};
use std::collections::HashSet;

pub fn dispatch_tool() -> Value {
    let string = |max: usize| json!({"type":"string","minLength":1,"maxLength":max});
    let temp_id = json!({"type":"string","description":"Required temp: prefix, for example temp:localization. Copy this exact ID into both departmentId fields.","pattern":"^temp:[A-Za-z0-9][A-Za-z0-9_-]{0,39}$"});
    let request = json!({"type":"object","additionalProperties":false,"required":["botId","prompt"],
        "properties":{"botId":string(128),"prompt":string(32000),"roleReason":string(320),
        "model":string(256),"effort":string(256)}});
    let mut assignment = request.clone();
    let extra = json!({
        "readOnly":{"type":"boolean","description":"Set true to prohibit edits. Writers run serially."},
        "reviewOnly":{"type":"boolean","description":"Alias of readOnly."},
        "dependsOn":{"type":"array","uniqueItems":true,"maxItems":11,"items":string(128),"description":"Earlier bot IDs whose successful results are required."},
        "name":string(32),"role":string(2000),"departmentId":{"type":"string","minLength":1,"maxLength":128,"description":"For new grouped specialists, use the same temporaryDepartment.id. Existing roster membership cannot change here."}
    });
    assignment["properties"]
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    json!({"name":"ion_dispatch",
        "description":"Assign distinct roster IDs. A new temp:slug needs name, role and roleReason. A temporary department needs at least two new specialists. Both temporaryDepartment.id and each new botId must be distinct temp:slug strings. Use review for an independent read-only reviewer after all assignments. Reuse operationId on retry.",
        "inputSchema":{"type":"object","additionalProperties":false,"required":["operationId","assignments"],
        "properties":{"operationId":string(128),
        "assignments":{"type":"array","minItems":1,"maxItems":12,"items":assignment},
        "temporaryDepartment":{"type":"object","additionalProperties":false,"required":["id","name","description"],
        "properties":{"id":temp_id,"name":string(32),"description":string(2000)}},
        "review":request}}})
}

fn allowed(data: &Value, keys: &[&str]) -> Result<(), String> {
    let obj = data.as_object().ok_or("Expected a dispatch object.")?;
    if obj.keys().any(|key| !keys.contains(&key.as_str())) {
        return Err("Unsupported dispatch field.".into());
    }
    Ok(())
}

fn temporary_name(
    data: &Value,
    key: &str,
    team: &[Value],
    groups: &[Value],
) -> Result<String, String> {
    let slug = key.strip_prefix("temp:").unwrap_or_default();
    let name = field(&data["name"], 32)?;
    let lower = name.to_lowercase();
    if slug.len() > 40
        || !slug.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        || key.eq_ignore_ascii_case("temp:review")
        || name.contains(['\n', '\r'])
        || matches!(
            lower.as_str(),
            "chief" | "ion" | "ion chief" | "independent reviewer"
        )
        || team.iter().chain(groups).any(|v| {
            v["id"] == key
                || v["name"]
                    .as_str()
                    .is_some_and(|s| s.to_lowercase() == lower)
        })
    {
        return Err("Choose a unique temp:slug and display name. temp:review is reserved.".into());
    }
    Ok(name.to_owned())
}

pub(super) fn route(
    job: &mut Value,
    bot: &Value,
    turn: &Value,
    request: &Value,
    models: &Value,
) -> Result<(), String> {
    let settings = |item: &Value| {
        if item["temporary"] == true {
            turn["overrides"][item["id"].as_str().unwrap_or_default()].clone()
        } else {
            item.clone()
        }
    };
    let member = settings(bot);
    let group = settings(&job["department"]);
    let mut pins = json!({});
    let mut choice = json!({});
    for k in ["model", "effort"] {
        if let Some(v) = request.get(k) {
            choice[k] = json!(field(v, 256)?);
        }
        let pin = member.get(k).or_else(|| group.get(k)).filter(|v| *v != "");
        if let Some(v) = pin {
            pins[k] = v.clone();
            choice[k] = v.clone()
        }
        job[format!("{k}Pinned")] = json!(pin.is_some());
        job[format!("{k}Reason")] = json!(if member.get(k).is_some() {
            "You set this override in Team."
        } else if pin.is_some() {
            "You set this default for the department."
        } else if request.get(k).is_some() {
            "Selected by Chief."
        } else {
            "Automatic selection."
        });
    }
    if items(models).is_empty() && choice == json!({}) {
        for k in ["model", "effort"] {
            job[k] = json!(turn[k].as_str().unwrap_or_default())
        }
        return Ok(());
    }
    if !roster::compatible(&choice, models) && pins != json!({}) {
        choice = pins;
        for k in ["model", "effort"] {
            if choice.get(k).is_none() {
                job[format!("{k}Reason")] = json!("Compatible catalog default.")
            }
        }
    }
    let mut candidates = items(models).iter().filter(|m| {
        (choice["model"].is_null() || choice["model"] == m["id"])
            && (choice["effort"].is_null() || items(&m["efforts"]).contains(&choice["effort"]))
    });
    let m = candidates
        .clone()
        .find(|m| m["isDefault"] == true)
        .or_else(|| candidates.next())
        .ok_or("No compatible model and effort for this assignment.")?;
    job["model"] = json!(field(&m["id"], 256)?);
    let efforts = items(&m["efforts"]);
    job["effort"] = if !choice["effort"].is_null() {
        choice["effort"].clone()
    } else if efforts.contains(&m["defaultEffort"]) {
        m["defaultEffort"].clone()
    } else {
        efforts.first().cloned().unwrap_or_else(|| json!(""))
    };
    Ok(())
}

/// Plan in dependency order. The caller records the accepted operation and increments dispatchCalls.
pub fn plan(
    project: &Value,
    turn: &Value,
    args: &Value,
    models: &Value,
) -> Result<Vec<Value>, String> {
    allowed(
        args,
        &[
            "operationId",
            "assignments",
            "temporaryDepartment",
            "review",
        ],
    )?;
    let op = field(&args["operationId"], 128)?;
    if op != args["operationId"] || op.chars().any(char::is_control) {
        return Err("Invalid operationId.".into());
    }
    let batch = items(&args["assignments"]);
    let history = items(&turn["jobs"]);
    let review = args.get("review");
    let peers = items(&turn["exchanges"])
        .iter()
        .filter(|e| e["kind"] == "peer")
        .count();
    let calls = turn
        .get("dispatchCalls")
        .map_or(Some(0), Value::as_u64)
        .ok_or("Invalid dispatch count.")?;
    if calls >= 6
        || batch.is_empty()
        || history.len() + batch.len() + usize::from(review.is_some()) + peers > 12
    {
        return Err("Expected assignments. Limit 6 dispatches and 12 jobs including reviews and consultations per turn.".into());
    }
    let mut team = items(&project["bots"]).to_vec();
    let mut groups = items(&project["departments"]).to_vec();
    let mut participants = HashSet::new();
    for prior in history {
        let key = prior["botId"]
            .as_str()
            .ok_or("Invalid prior participant.")?;
        participants.insert(key);
        if prior["temporary"] == true && !team.iter().any(|b| b["id"] == key) {
            team.push(
                json!({"id":key,"name":prior["name"],"role":prior["role"],"kind":prior["kind"],
                "temporary":true,"departmentId":prior["department"]["id"]}),
            );
            let dept = &prior["department"];
            if dept["temporary"] == true && !groups.iter().any(|g| g["id"] == dept["id"]) {
                groups.push(dept.clone())
            }
        }
    }
    if let Some(group) = args.get("temporaryDepartment") {
        allowed(group, &["id", "name", "description"])?;
        let key = field(&group["id"], 45)?;
        if !key.starts_with("temp:") {
            return Err("Use a temp:slug for temporaryDepartment.id and the same value for each new specialist’s departmentId.".into());
        }
        let name = temporary_name(group, key, &team, &groups)?;
        if batch.iter().filter(|a| a["departmentId"] == key).count() < 2 {
            return Err("A temporary department needs at least two new specialists.".into());
        }
        groups.push(json!({"id":key,"name":name,"description":field(&group["description"],2000)?,"temporary":true}));
    }
    let mut jobs: Vec<Value> = Vec::new();
    let mut seen = Vec::new();
    for (index, a) in batch.iter().chain(review).enumerate() {
        let is_review = index == batch.len();
        if is_review {
            allowed(a, &["botId", "prompt", "roleReason", "model", "effort"])?
        } else {
            allowed(
                a,
                &[
                    "botId",
                    "prompt",
                    "roleReason",
                    "model",
                    "effort",
                    "readOnly",
                    "reviewOnly",
                    "dependsOn",
                    "name",
                    "role",
                    "departmentId",
                ],
            )?
        }
        let key = field(&a["botId"], 128)?;
        if key != a["botId"] || seen.contains(&a["botId"]) || key == "temp:review" {
            return Err("Use distinct roster IDs in each dispatch.".into());
        }
        let prompt = field(&a["prompt"], 32000)?;
        let mut read_only = is_review;
        for k in ["reviewOnly", "readOnly"] {
            if let Some(v) = a.get(k) {
                read_only = v.as_bool().ok_or("Read-only flags must be boolean.")?;
            }
        }
        if a.get("reviewOnly").is_some() && a["reviewOnly"] != read_only {
            return Err("Conflicting read-only flags.".into());
        }
        let reason = a.get("roleReason").map(|v| field(v, 320)).transpose()?;
        let deps = if is_review {
            let configured = team.iter().find(|b| b["reviewer"] == true);
            if configured.is_some_and(|b| b["id"] != key)
                || !team
                    .iter()
                    .any(|b| b["id"] == key && b["temporary"] != true)
            {
                return Err(
                    "Choose the configured independent reviewer or an eligible permanent teammate."
                        .into(),
                );
            }
            if history.iter().any(|j| {
                j["botId"] == key
                    && j["status"] != "skipped"
                    && j["readOnly"] != true
                    && j["reviewOnly"] != true
                    && j["review"] != true
            }) {
                return Err("An author cannot independently review their own changes.".into());
            }
            seen.clone()
        } else if let Some(deps) = a.get("dependsOn") {
            let deps = deps
                .as_array()
                .ok_or("Expected an array of dependencies.")?;
            if deps
                .iter()
                .enumerate()
                .any(|(i, d)| !seen.contains(d) || deps[..i].contains(d))
            {
                return Err("Dependencies must be distinct earlier bot IDs in this batch.".into());
            }
            deps.clone()
        } else {
            Vec::new()
        };
        if !team.iter().any(|b| b["id"] == key) {
            let name = temporary_name(a, key, &team, &groups)?;
            let role = field(&a["role"], 2000)?;
            reason.ok_or("Explain the capability gap in roleReason.")?;
            if let Some(d) = a.get("departmentId")
                && !groups
                    .iter()
                    .any(|g| g["id"] == *d && g["temporary"] == true)
            {
                return Err("Temporary specialists can only join temporary departments.".into());
            }
            team.push(json!({"id":key,"name":name,"role":role,"kind":if read_only{"research"}else{"engineering"},"temporary":true,"departmentId":a["departmentId"]}));
        }
        let bot = team.iter().find(|b| b["id"] == key).unwrap();
        if ["name", "role"].iter().any(|&k| {
            a.get(k)
                .is_some_and(|v| v.as_str().map(str::trim) != bot[k].as_str())
        }) || a
            .get("departmentId")
            .is_some_and(|v| !v.is_string() || *v != bot["departmentId"])
        {
            return Err(
                "An existing agent cannot be renamed, repurposed or moved during dispatch.".into(),
            );
        }
        let reason = if items(&turn["mentions"]).iter().any(|m| m["id"] == key) {
            "Requested by you."
        } else {
            reason.unwrap_or(if is_review {
                "Assigned independent reviewer."
            } else {
                "Assigned by Chief."
            })
        };
        let mut job = json!({"id":id(),"operationId":op,"botId":key,"name":bot["name"],"role":bot["role"],"kind":bot["kind"],
            "temporary":bot["temporary"]==true,"roleReason":reason,"prompt":prompt,"dependsOn":deps,"readOnly":read_only,
            "reviewOnly":read_only,"review":is_review,"text":"","status":"queued"});
        if let Some(dept) = groups.iter().find(|d| d["id"] == bot["departmentId"]) {
            job["department"] = dept.clone()
        }
        route(&mut job, bot, turn, a, models)?;
        participants.insert(key);
        seen.push(a["botId"].clone());
        jobs.push(job);
    }
    let max = turn["resources"]
        .get("maxAgents")
        .or_else(|| project["resources"].get("maxAgents"))
        .map_or(Some(12), Value::as_u64)
        .filter(|m| (1..=12).contains(m))
        .ok_or("Invalid team limit.")?;
    if participants.len() > max as usize {
        return Err(format!("Team limit of {max} exceeded, including review."));
    }
    if jobs.iter().any(|j| j["readOnly"] == false) {
        if history.iter().any(|j| {
            j["integration"] == "recovery"
                || matches!(j["status"].as_str(), Some("working" | "queued" | "staged"))
                || (matches!(j["status"].as_str(), Some("failed" | "skipped"))
                    && j["resolvedBy"].is_null()
                    && j["review"] != true)
        }) {
            return Err("Resolve pending work and inspect failures before editing.".into());
        }
        for (field, department) in [("mentions", false), ("departmentMentions", true)] {
            for m in items(&turn[field]) {
                if !jobs
                    .iter()
                    .chain(history.iter().filter(|j| j["status"] == "done"))
                    .any(|j| {
                        if department {
                            j["department"]["id"] == m["id"]
                        } else {
                            j["botId"] == m["id"]
                        }
                    })
                {
                    return Err(
                        "Include every requested agent and department before editing.".into(),
                    );
                }
            }
        }
    }
    Ok(jobs)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn project() -> Value {
        json!({"bots":roster::defaults(),"departments":[]})
    }
    fn fixture() -> Value {
        json!({"operationId":"fixture-1","assignments":[{"botId":"engineering","prompt":"Check release","readOnly":true}]})
    }
    #[test]
    fn fixture_and_limits() {
        let p = project();
        let mut args = fixture();
        let mut turn = json!({"dispatchCalls":5,"resources":{"maxAgents":1}});
        let jobs = plan(&p, &turn, &args, &json!([])).unwrap();
        assert_eq!(jobs[0]["status"], "queued");
        assert_eq!(jobs[0]["reviewOnly"], true);
        assert_eq!(jobs[0]["operationId"], "fixture-1");
        assert!(items(&dispatch_tool()["inputSchema"]["required"]).contains(&json!("operationId")));
        turn["dispatchCalls"] = json!(6);
        assert!(plan(&p, &turn, &args, &json!([])).is_err());
        turn["dispatchCalls"] = json!(1);
        turn["jobs"] = json!(vec![jobs[0].clone(); 11]);
        turn["exchanges"] = json!([{"kind":"peer"}]);
        assert!(plan(&p, &turn, &args, &json!([])).is_err());
        turn["jobs"] = json!([]);
        args["review"] = json!({"botId":"qa","prompt":"Verify"});
        assert!(plan(&p, &turn, &args, &json!([])).is_err());
        args["operationId"] = json!("");
        assert!(plan(&p, &json!({}), &args, &json!([])).is_err());
    }
    #[test]
    fn dependencies_and_independent_review() {
        let mut args = fixture();
        args["assignments"]
            .as_array_mut()
            .unwrap()
            .push(json!({"botId":"design","prompt":"Implement","dependsOn":["engineering"]}));
        args["review"] = json!({"botId":"qa","prompt":"Check"});
        let p = project();
        let jobs = plan(&p, &json!({}), &args, &json!([])).unwrap();
        assert_eq!(jobs[1]["readOnly"], false);
        assert_eq!(jobs[2]["review"], true);
        assert_eq!(jobs[2]["readOnly"], true);
        assert_eq!(jobs[2]["dependsOn"], json!(["engineering", "design"]));
        let turn = json!({"jobs":[{"botId":"qa","status":"done","readOnly":false}]});
        assert!(plan(&p, &turn, &args, &json!([])).is_err());
        for deps in [
            json!(["engineering", "engineering"]),
            json!(["qa"]),
            json!(["design"]),
        ] {
            args["assignments"][1]["dependsOn"] = deps;
            assert!(plan(&p, &json!({}), &args, &json!([])).is_err());
        }
    }
    #[test]
    fn temporary_snapshot_and_reuse() {
        let p = project();
        let mut args = json!({"operationId":"first","temporaryDepartment":{"id":"temp:docs","name":"Docs","description":"Technical writing"},
            "assignments":[{"botId":"temp:writer","departmentId":"temp:docs","prompt":"Write","role":"Writer","name":"Ada","roleReason":"Writing"},
            {"botId":"temp:editor","departmentId":"temp:docs","prompt":"Edit","role":"Editor","name":"Bob","roleReason":"Copy editing","reviewOnly":true}]});
        let jobs = plan(&p, &json!({}), &args, &json!([])).unwrap();
        assert_eq!(jobs[0]["department"]["temporary"], true);
        args["assignments"].as_array_mut().unwrap().pop();
        assert!(plan(&p, &json!({}), &args, &json!([])).is_err());
        let turn = json!({"jobs":jobs,"overrides":{"temp:docs":{"model":"b"}}});
        let mut again = json!({"operationId":"second","assignments":[{"botId":"temp:writer","prompt":"Check","readOnly":true}]});
        let models = json!([{"id":"a","efforts":[]},{"id":"b","efforts":["low"]}]);
        let reused = plan(&p, &turn, &again, &models).unwrap();
        assert_eq!(reused[0]["name"], "Ada");
        assert_eq!(reused[0]["model"], "b");
        assert_eq!(reused[0]["effort"], "low");
        again["assignments"][0]["role"] = json!("Another role");
        assert!(plan(&p, &turn, &again, &models).is_err());
    }
}
