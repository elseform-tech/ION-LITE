use crate::state::*;
use serde_json::{Value, json};
use std::thread;

pub fn dispatch(run: &Run, args: Value) -> Reply {
    supervise(run, args, crate::turns::worker)
}

fn supervise(
    run: &Run,
    args: Value,
    worker: impl Fn(&Run, &Value, Value) -> Reply + Sync,
) -> Reply {
    let mut batch = Vec::new();
    let mut width = 1;
    run.change_with_state(true, |task, desktop| {
        let turn = last(task);
        batch = ion_core::scheduler::plan(
            desktop.project(&run.project)?,
            turn,
            &args,
            &desktop.models,
        )?;
        // A corrected submission can recover an initial rejection before any job was created.
        if list(&turn["jobs"]).is_empty() && turn.get("dispatchError").is_some() {
            turn.as_object_mut().unwrap().remove("dispatchError");
        }
        width = turn["resources"]["parallel"]
            .as_u64()
            .unwrap_or(1)
            .clamp(1, 6) as usize;
        if turn["resources"]["mode"] == "auto" {
            width = width.min(3)
        }
        turn["dispatchCalls"] = json!(turn["dispatchCalls"].as_u64().unwrap_or(0) + 1);
        let jobs = turn["jobs"]
            .as_array_mut()
            .ok_or("Missing assignment list.")?;
        jobs.extend(batch.iter().cloned());
        Ok(())
    })?;

    while batch.iter().any(|j| j["status"] == "queued") {
        if run.stopped() {
            return Err("Stopped".into());
        }
        let ready = next_group(&batch, width);
        if ready.is_empty() {
            return Err("No runnable assignment. Check dependencies.".into());
        }
        let outcomes = thread::scope(|scope| {
            let mut workers = Vec::new();
            for index in ready {
                let job = &batch[index];
                let deps = inputs(&batch, job);
                let worker = &worker;
                workers.push((index, scope.spawn(move || execute(run, job, deps, worker))));
            }
            workers
                .into_iter()
                .map(|(index, handle)| {
                    let result = handle
                        .join()
                        .map_err(|_| "Assignment supervisor failed.".to_string())??;
                    Ok((index, result))
                })
                .collect::<Result<Vec<_>, String>>()
        })?;
        for (index, result) in outcomes {
            batch[index] = result
        }
    }
    Ok(Value::Array(batch))
}

// A writer is a barrier. Later reads cannot observe an intermediate workspace.
fn next_group(batch: &[Value], width: usize) -> Vec<usize> {
    let mut ready = Vec::new();
    for (i, j) in batch
        .iter()
        .enumerate()
        .filter(|(_, j)| j["status"] == "queued")
    {
        if j["readOnly"] != true {
            if ready.is_empty() {
                ready.push(i)
            }
            break;
        }
        if list(&j["dependsOn"]).iter().any(|key| {
            batch
                .iter()
                .any(|b| b["botId"] == *key && b["status"] == "queued")
        }) {
            continue;
        }
        ready.push(i);
        if ready.len() == width {
            break;
        }
    }
    ready
}

fn inputs(batch: &[Value], job: &Value) -> Option<Value> {
    if batch.iter().any(|other| {
        matches!(text(&other["status"]), "failed" | "skipped")
            && (job["readOnly"] != true || other["readOnly"] != true)
    }) {
        return None;
    }
    let mut deps = Vec::new();
    for key in list(&job["dependsOn"]) {
        let prior = batch.iter().find(|j| j["botId"] == *key)?;
        if prior["status"] != "done" {
            return None;
        }
        deps.push(json!({"botId":key,"name":prior["name"],"report":text(&prior["text"]).chars().take(4000).collect::<String>()}));
    }
    Some(Value::Array(deps))
}

fn record<'a>(turn: &'a mut Value, job: &Value) -> Result<&'a mut Value, String> {
    turn["jobs"]
        .as_array_mut()
        .and_then(|jobs| jobs.iter_mut().find(|j| j["id"] == job["id"]))
        .ok_or_else(|| "Assignment expired.".into())
}

fn execute(
    run: &Run,
    job: &Value,
    deps: Option<Value>,
    worker: &impl Fn(&Run, &Value, Value) -> Reply,
) -> Reply {
    let review = job["review"] == true;
    let mut result = json!({"id":job["id"],"botId":job["botId"],"name":job["name"],"review":review,
        "readOnly":job["readOnly"],"model":job["model"],"effort":job["effort"],"text":""});
    let mut launch = Value::Null;
    let outcome = if let Some(deps) = deps {
        run.change(true, |task| {
            let turn = last(task);
            if job["readOnly"] != true && !turn["reviewState"].is_null() {
                for prior in turn["jobs"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .filter(|j| j["review"] == true && j["status"] == "done")
                {
                    prior["superseded"] = json!(true);
                }
                turn["reviewState"] = json!("incomplete");
            }
            let current = record(turn, job)?;
            if current["status"] != "queued" {
                return Err("Assignment already started.".into());
            }
            current["status"] = json!("working");
            current["startedAt"] = json!(now());
            launch = current.clone();
            for key in ["model", "effort"] {
                result[key] = current[key].clone()
            }
            Ok(())
        })?;
        if run.stopped() {
            return Err("Stopped".into());
        }
        Some(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| worker(run, &launch, deps)))
                .unwrap_or_else(|_| Err("Worker execution failed.".into())),
        )
    } else {
        None
    };

    run.change(true, |task| {
        let turn = last(task);
        let current = record(turn, job)?;
        let denied = list(&current["activity"])
            .iter()
            .any(|a| a["decision"] == "decline");
        finish(
            &mut result,
            if denied {
                Some(Err("An action was denied.".into()))
            } else {
                outcome
            },
        );
        for key in ["status", "text", "error", "reviewState", "reviewSummary"] {
            if let Some(value) = result.get(key) {
                current[key] = value.clone()
            }
        }
        current["endedAt"] = json!(now());
        if review {
            turn["reviewState"] = result["reviewState"].clone()
        }
        Ok(())
    })?;
    Ok(result)
}

fn finish(result: &mut Value, outcome: Option<Reply>) {
    let review = result["review"] == true;
    if review {
        result["reviewState"] = json!("incomplete")
    }
    let Some(reply) = outcome else {
        result["status"] = json!("skipped");
        result["error"] =
            json!("A prerequisite did not finish. Inspect the work before continuing.");
        return;
    };
    let parsed = reply.and_then(|answer| {
        let value = answer
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("Worker returned no report.")?;
        result["text"] = answer.clone();
        if review {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Review {
                verdict: String,
                summary: String,
            }
            let report: Review =
                serde_json::from_str(value).map_err(|_| "Reviewer returned invalid JSON.")?;
            let summary = report.summary.trim();
            if !matches!(report.verdict.as_str(), "pass" | "changes") || summary.is_empty() {
                return Err("Reviewer must return a pass or changes verdict and a summary.".into());
            }
            result["reviewState"] = json!(report.verdict);
            result["reviewSummary"] = json!(summary);
        }
        Ok(())
    });
    if let Err(e) = parsed {
        result["status"] = json!("failed");
        result["error"] = json!(e);
    } else {
        result["status"] = json!("done")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn reviewer_must_supply_a_valid_verdict_and_summary() {
        for value in [
            "pass",
            r#"{"verdict":"pass","summary":" "}"#,
            r#"{"verdict":"ok","summary":"fine"}"#,
            r#"{"verdict":"changes","verdict":"pass","summary":"conflicting"}"#,
        ] {
            let mut result = json!({"review":true});
            finish(&mut result, Some(Ok(json!(value))));
            assert_eq!(result["status"], "failed");
            assert_eq!(result["reviewState"], "incomplete");
        }
        let mut result = json!({"review":true});
        finish(
            &mut result,
            Some(Ok(json!(
                r#"{"verdict":"changes","summary":"Missing output."}"#
            ))),
        );
        assert_eq!(result["reviewState"], "changes");
        assert_eq!(result["reviewSummary"], "Missing output.");
    }

    #[test]
    fn failed_prerequisite_skips_dependents_and_writes() {
        let jobs = json!([
            {"botId":"a","status":"failed","readOnly":true},
            {"botId":"b","status":"queued","readOnly":true,"dependsOn":["a"]},
            {"botId":"c","status":"queued","readOnly":true},
            {"botId":"d","status":"queued","readOnly":false},
            {"botId":"e","status":"queued","readOnly":true}]);
        assert_eq!(next_group(list(&jobs), 2), vec![1, 2]);
        assert_eq!(next_group(list(&jobs), 1), vec![1]);
        assert!(inputs(list(&jobs), &jobs[1]).is_none());
        assert!(inputs(list(&jobs), &jobs[2]).is_some());
        assert!(inputs(list(&jobs), &jobs[3]).is_none());
    }

    #[test]
    fn dispatch_commits_before_execution_and_returns_review() {
        let dir = std::env::temp_dir().join(format!("ion-dispatch-{}", id()));
        {
            let state = Arc::new(Mutex::new(Desktop::open(&dir, json!({})).unwrap()));
            let run = {
                let mut d = state.lock().unwrap();
                d.models = json!([{"id":"test","efforts":[]},{"id":"next","efforts":[]}]);
                let p = d.command("/api/project", &json!({"cwd":dir})).unwrap();
                let t = d
                    .command("/api/turn", &json!({"project":p,"prompt":"Check export"}))
                    .unwrap();
                Run::begin(&state, &mut d, text(&p), text(&t)).unwrap()
            };
            let args = json!({"operationId":"fixture-1","assignments":[
                {"botId":"research","prompt":"Read requirements","readOnly":true},
                {"botId":"design","prompt":"Read prototype","readOnly":true},
                {"botId":"engineering","prompt":"Implement","dependsOn":["research","design"]}],
                "review":{"botId":"qa","prompt":"Check"}});
            let (send, recv) = std::sync::mpsc::channel();
            let waiting = Mutex::new(recv);
            let result = supervise(&run, args, |run, job, deps| {
                let p = run.read()?;
                let t = &p["tasks"][0]["turns"][0];
                assert_eq!(t["dispatchCalls"], 1);
                assert_eq!(list(&t["jobs"]).len(), 4);
                assert!(
                    list(&t["jobs"])
                        .iter()
                        .any(|j| j["id"] == job["id"] && j["status"] == "working")
                );
                match text(&job["botId"]) {
                    "research" => waiting
                        .lock()
                        .unwrap()
                        .recv_timeout(std::time::Duration::from_secs(3))
                        .unwrap(),
                    "design" => {
                        run.state.lock().unwrap().command("/api/routing",&json!({"project":run.project,"botId":"engineering","model":"next","effort":""}))?;
                        send.send(()).unwrap()
                    }
                    "engineering" => {
                        assert_eq!(job["model"],"next");
                        assert_eq!(list(&deps).len(), 2)
                    },
                    "qa" => {
                        assert_eq!(list(&deps).len(), 3);
                        return Ok(json!(r#"{"verdict":"pass","summary":"Verified export."}"#));
                    }
                    _ => unreachable!(),
                }
                Ok(json!("Complete"))
            })
            .unwrap();
            assert!(list(&result).iter().all(|j| j["status"] == "done"));
            assert_eq!(
                run.read().unwrap()["tasks"][0]["turns"][0]["reviewState"],
                "pass"
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
