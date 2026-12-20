use crate::{dispatch, state::*};
use ion_mcp::Binding;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

fn tool(name: &str, description: &str, keys: &[&str]) -> Value {
    let mut fields = json!({});
    for k in keys {
        fields[*k] = json!({"type":"string","minLength":1,"maxLength":4000})
    }
    json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":fields,"required":keys,"additionalProperties":false}})
}

pub fn bind(run: &Run, item: &Value, active: Arc<AtomicBool>) -> Result<Option<Binding>, String> {
    if item["review"] == true {
        return Ok(None);
    }
    let mut tools = vec![tool(
        "ion_ask_user",
        "Ask for one clarification. Never solicit credentials.",
        &["question"],
    )];
    if item["id"] == run.turn {
        if item["direct"] != true {
            tools.push(ion_core::scheduler::dispatch_tool());
            tools.push(tool(
                "ion_resolve_help",
                "Record a resolution for a pending help request.",
                &["id", "answer"],
            ));
        }
    } else {
        tools.push(tool(
            "ion_request_help",
            "Record an unresolved blocker for Chief.",
            &["question"],
        ));
        tools.push(tool(
            "ion_share_finding",
            "Send a source-backed finding to Chief.",
            &["source", "finding"],
        ));
    }
    let helper = match run.config["helper"].as_str() {
        Some(p) => PathBuf::from(p),
        None => std::env::current_exe().map_err(|e| e.to_string())?,
    };
    let run = run.clone();
    // Retain full replies only while this assignment can retry them.
    let replies = Mutex::new(HashMap::new());
    let principal = item["id"].clone();
    let bot = item["name"].as_str().unwrap_or("Chief").to_owned();
    Ok(Some(Binding::new(
        &helper,
        tools,
        move |name, args, revoked| {
            if !active.load(Ordering::Acquire) {
                return Err("Assignment not active".into());
            }
            if run.stopped() {
                return Err("Stopped".into());
            }
            if name == "ion_dispatch" {
                let result = dispatch_once(&run, args, &mut replies.lock().unwrap());
                if result.is_err() && !run.stopped() {
                    run.change(true, |task| {
                        last(task)["dispatchError"] = json!(
                            "Ion could not complete a dispatch. Check the assignments in Activity."
                        );
                        Ok(())
                    })?;
                }
                return result;
            }
            let field = |k: &str| {
                args[k]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && s.len() <= 4000)
                    .ok_or("Missing or invalid argument")
            };
            if name == "ion_ask_user" {
                return Ok(run.ask_until(json!({"kind":"question","bot":bot,"questions":[{"id":"answer","question":field("question")?}]}),revoked));
            }
            let mut entry = json!({"id":id(),"at":now(),"from":bot,"to":"Chief","job":principal});
            run.change(true, |task| {
                let turn = last(task);
                if turn["exchanges"].is_null() {
                    turn["exchanges"] = json!([])
                }
                let log = turn["exchanges"]
                    .as_array_mut()
                    .ok_or("Invalid exchange history")?;
                if name == "ion_resolve_help" {
                    let key = field("id")?;
                    let open = log
                        .iter_mut()
                        .find(|e| e["id"] == key && e["status"] == "pending")
                        .ok_or("No pending request")?;
                    open["answer"] = json!(field("answer")?);
                    open["status"] = json!("resolved");
                    entry = open.clone();
                    return Ok(());
                }
                if log.len() >= 24 {
                    return Err("Exchange limit reached".into());
                }
                if name == "ion_request_help" {
                    entry["status"] = json!("pending");
                    entry["kind"] = json!("help");
                    entry["question"] = json!(field("question")?);
                } else {
                    entry["kind"] = json!("finding");
                    entry["question"] = json!(field("source")?);
                    entry["answer"] = json!(field("finding")?);
                }
                log.push(entry.clone());
                Ok(())
            })?;
            Ok(entry)
        },
    )?))
}

// The assignment-local MCP listener handles one call at a time. Never hold the
// desktop lock while waiting for a worker or user.
fn dispatch_once(run: &Run, args: Value, replies: &mut HashMap<String, Reply>) -> Reply {
    let op = args["operationId"]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 128)
        .ok_or("Invalid operationId")?;
    let key = json!([run.project, run.turn, "chief", op]).to_string();
    let hash = format!("{:x}", Sha256::digest(args.to_string()));
    {
        let mut d = run.state.lock().unwrap();
        if !d.store.claim(&key, &hash)? {
            return replies
                .get(&key)
                .cloned()
                .unwrap_or_else(|| Err("Outcome unknown. Inspect before retrying.".into()));
        }
    }
    let result = dispatch::dispatch(run, args).and_then(|jobs| {
        let p = run.read()?;
        let t = list(&p["tasks"][0]["turns"]).last().ok_or("Missing turn")?;
        Ok(json!({"jobs":jobs,"exchanges":t["exchanges"]}))
    });
    run.state
        .lock()
        .unwrap()
        .store
        .finish(&key, &json!({"success":result.is_ok()}))?;
    replies.insert(key, result.clone());
    result
}
