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
    let replies = Arc::new(Mutex::new(HashMap::new()));
    let dispatches = replies.clone();
    let cancel = run.cancel.clone();
    let principal = item["id"].clone();
    let bot = item["name"].as_str().unwrap_or("Chief").to_owned();
    let mut binding = Binding::new(&helper, tools, move |name, args, revoked| {
        if !active.load(Ordering::Acquire) {
            return Err("Assignment not active".into());
        }
        if run.stopped() {
            return Err("Stopped".into());
        }
        if name == "ion_dispatch" {
            let result = dispatch_once(&run, args, revoked, &mut replies.lock().unwrap());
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
            return Ok(run.ask_until(json!({"kind":"question","bot":bot,"questions":[{"id":"answer","question":field("question")?}]}),revoked,None));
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
    })?;
    // Only dispatch_once holds this lock, from admission through worker exit.
    // Idle teardown (including a discarded speculative Chief) must not stop the turn.
    binding.on_revoke(move || {
        if dispatches.try_lock().is_err() {
            cancel.store(true, Ordering::Release);
        }
    });
    Ok(Some(binding))
}

// The assignment-local MCP listener handles one call at a time. Never hold the
// desktop lock while waiting for a worker or user.
fn dispatch_once(
    run: &Run,
    args: Value,
    revoked: &AtomicBool,
    replies: &mut HashMap<String, (String, Reply)>,
) -> Reply {
    let op = args["operationId"]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 128)
        .ok_or("Invalid operationId")?;
    let key = json!([run.project, run.turn, "chief", op]).to_string();
    let hash = format!("{:x}", Sha256::digest(args.to_string()));
    {
        let mut d = run.state.lock().unwrap();
        if revoked.load(Ordering::Acquire)
            || run.stopped()
            || !d
                .runs
                .get(&run.project)
                .is_some_and(|active| Arc::ptr_eq(active, &run.cancel))
        {
            return Err("Assignment expired.".into());
        }
        let cached = replies.get(&key);
        let fresh = match &mut d.store {
            Database::V2(store) => store.claim(&key, &hash)?,
            #[cfg(any(
                debug_assertions,
                all(unix, any(feature = "recovery-package", feature = "v3-package"))
            ))]
            Database::V3(profile) => {
                // Only a committed outcome permits replay, even on the original connection.
                match ion_storage::v3::dispatch::committed_reply(&profile.db, &run.turn, &args)? {
                    Some(receipt) if cached.is_none() => return Ok(receipt),
                    Some(_) => false,
                    None if cached.is_some_and(|(_, reply)| reply.is_ok()) => {
                        return Err("Missing dispatch receipt. Inspect before retrying.".into());
                    }
                    None => cached.is_none(),
                }
            }
        };
        if !fresh {
            let (prior, reply) = cached.ok_or("Outcome unknown. Inspect before retrying.")?;
            if *prior != hash {
                return Err("Conflicting operation".into());
            }
            return reply.clone();
        }
    }
    let result = dispatch::dispatch(run, args, revoked).and_then(|jobs| {
        let p = run.read()?;
        let t = list(&p["tasks"][0]["turns"]).last().ok_or("Missing turn")?;
        Ok(json!({"jobs":jobs,"exchanges":t["exchanges"]}))
    });
    if let Some(store) = run.state.lock().unwrap().store.legacy() {
        store.finish(&key, &json!({"success":result.is_ok()}))?;
    }
    replies.insert(key, (hash, result.clone()));
    #[cfg(all(debug_assertions, any(test, ion_visual_oracle)))]
    if run.config["interruptDispatch"] == "reply" && result.is_ok() {
        std::process::exit(76);
    }
    result
}
