use crate::state::*;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

pub fn dispatch(run: &Run, args: Value, revoked: &AtomicBool) -> Reply {
    supervise(run, args, revoked, crate::turns::worker)
}

fn supervise(
    run: &Run,
    args: Value,
    revoked: &AtomicBool,
    worker: impl Fn(&Run, &Value, Value) -> Reply + Sync,
) -> Reply {
    let mut batch = Vec::new();
    let mut width = 1;
    run.change_with_state(true, Some(&args), |task, desktop| {
        if revoked.load(Ordering::Acquire) {
            return Err("Assignment expired.".into());
        }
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

    #[cfg(all(debug_assertions, any(test, ion_visual_oracle)))]
    if run.config["interruptDispatch"] == "claim" {
        std::process::exit(74);
    }
    while batch.iter().any(|j| j["status"] == "queued") {
        if run.stopped() || revoked.load(Ordering::Acquire) {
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
                workers.push((
                    index,
                    scope.spawn(move || execute(run, job, deps, revoked, worker)),
                ));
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
    revoked: &AtomicBool,
    worker: &impl Fn(&Run, &Value, Value) -> Reply,
) -> Reply {
    let review = job["review"] == true;
    let mut result = json!({"id":job["id"],"botId":job["botId"],"name":job["name"],"review":review,
        "readOnly":job["readOnly"],"model":job["model"],"effort":job["effort"],"text":""});
    let mut launch = Value::Null;
    let outcome = if let Some(deps) = deps {
        run.change(true, |task| {
            if revoked.load(Ordering::Acquire) {
                return Err("Assignment expired.".into());
            }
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
        if run.stopped() || revoked.load(Ordering::Acquire) {
            return Err("Stopped".into());
        }
        Some(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| worker(run, &launch, deps)))
                .unwrap_or_else(|_| Err("Worker execution failed.".into())),
        )
    } else {
        None
    };

    #[cfg(all(debug_assertions, any(test, ion_visual_oracle)))]
    if run.config["interruptDispatch"] == "result" && matches!(outcome, Some(Ok(_))) {
        std::process::exit(75);
    }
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

    #[cfg(debug_assertions)]
    fn dispatch_sandbox() -> (std::path::PathBuf, Run) {
        let dir = std::env::temp_dir().join(format!("ion-dispatch-{}", id()));
        let state = Arc::new(Mutex::new(Desktop::sandbox(&dir, json!({})).unwrap()));
        let run = {
            let mut d = state.lock().unwrap();
            d.models = json!([{"id":"test","efforts":[]}]);
            let p = d.command("/api/project", &json!({"cwd":dir})).unwrap();
            let view = d.snapshot(None);
            let epoch = text(&view["projects"][0]["admissionEpoch"]);
            d.send(&state, &json!({"project":p,"prompt":"Check export","access":"approval","clientOperationId":format!("{epoch}:send")})).unwrap().1.unwrap()
        };
        run.change(true, |task| {
            let turn = last(task);
            turn["startedAt"] = turn["at"].clone();
            Ok(())
        })
        .unwrap();
        (dir, run)
    }

    #[cfg(debug_assertions)]
    #[test]
    fn denied_worker_checkpoint_or_result_never_replays_an_effect() {
        use ion_storage::v3::dispatch::{self, Admission, Outcome, Write};
        use std::sync::atomic::AtomicUsize;

        for (transition, launches) in [("running", 0), ("done", 1)] {
            let (dir, run) = dispatch_sandbox();
            let args = json!({"operationId":"write","assignments":[
                {"botId":"engineering","prompt":"Write once","readOnly":false}]});
            {
                let d = run.state.lock().unwrap();
                let Database::V3(profile) = &d.store else {
                    panic!()
                };
                profile.db.execute_batch(&format!("CREATE TEMP TRIGGER deny_job BEFORE UPDATE OF status ON main.jobs
                    WHEN NEW.status='{transition}' BEGIN SELECT RAISE(ABORT,'denied worker transition'); END;")).unwrap();
            }
            let effects = AtomicUsize::new(0);
            let result = supervise(&run, args.clone(), &AtomicBool::new(false), |_, _, _| {
                effects.fetch_add(1, Ordering::SeqCst);
                Ok(json!("Written"))
            });
            assert!(result.is_err() && run.stopped());
            assert_eq!(effects.load(Ordering::SeqCst), launches);
            {
                let mut d = run.state.lock().unwrap();
                assert!(d.failure.is_some());
                let Database::V3(profile) = &mut d.store else {
                    panic!()
                };
                let db = &mut profile.db;
                let (op, job, revision): (String, String, i64) = db
                    .query_row(
                        "SELECT dispatch_id,job_id,revision FROM jobs,profile WHERE report IS NULL",
                        [],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .unwrap();
                // The host sanitizes save errors. Verify the precise failing storage transition
                // against the rolled-back state, without executing the worker again.
                let w = Write {
                    turn: &run.turn,
                    revision,
                    now: now() as i64,
                };
                let denied = if launches == 0 {
                    dispatch::checkpoint(db, w, &op, &job)
                } else {
                    dispatch::complete(db, w, &op, &job, Outcome::Report("Written"))
                };
                assert_eq!(denied.unwrap_err(), "denied worker transition");
                db.execute_batch("DROP TRIGGER deny_job").unwrap();
            }
            run.finish(result);
            {
                let mut d = run.state.lock().unwrap();
                assert!(d.runs.is_empty() && d.full.is_empty() && d.failure.is_none());
                assert!(d.snapshot(None)["projects"][0]["request"].is_null());
                let Database::V3(profile) = &mut d.store else {
                    panic!()
                };
                let db = &mut profile.db;
                let w = Write {
                    turn: &run.turn,
                    revision: 0,
                    now: now() as i64,
                };
                let retry = dispatch::admit(db, w, &args, &[]).unwrap();
                let expected = if launches == 0 {
                    assert!(matches!(retry, Admission::Replay(_)));
                    "cancelled"
                } else {
                    assert!(matches!(retry, Admission::Unknown(_)));
                    "unknown"
                };
                db.query_row(
                    "SELECT 1 FROM turns t JOIN jobs j USING(turn_id)
                    JOIN operations o ON j.dispatch_id=o.operation_id
                    WHERE t.phase='terminal' AND t.outcome='stopped' AND j.status='stopped'
                    AND j.report IS NULL AND (j.started_at IS NOT NULL)=?1 AND o.state=?2
                    AND (o.result IS NULL)=?1 AND (SELECT count(*) FROM jobs)=1",
                    (launches as i64, expected),
                    |_| Ok(()),
                )
                .unwrap();
            }
            drop(run);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn revoked_assignment_cannot_start_the_next_worker() {
        use std::sync::mpsc;
        use std::time::Duration;
        let (dir, run) = dispatch_sandbox();
        let state = run.state.clone();
        let args = json!({"operationId":"revoke","assignments":[
            {"botId":"research","prompt":"Read requirements","readOnly":true},
            {"botId":"engineering","prompt":"Implement","dependsOn":["research"]}]});
        let revoked = AtomicBool::new(false);
        let (started, calls) = mpsc::channel();
        let (release, blocked) = mpsc::channel();
        let blocked = Mutex::new(blocked);
        let result = thread::scope(|scope| {
            let supervisor = scope.spawn(|| {
                supervise(&run, args, &revoked, |_, job, _| {
                    started.send(job["botId"].clone()).unwrap();
                    if job["botId"] == "research" {
                        blocked
                            .lock()
                            .unwrap()
                            .recv_timeout(Duration::from_secs(5))
                            .unwrap();
                    }
                    Ok(json!("Complete"))
                })
            });
            assert_eq!(
                calls.recv_timeout(Duration::from_secs(5)).unwrap(),
                "research"
            );
            revoked.store(true, Ordering::Release);
            release.send(()).unwrap();
            supervisor.join().unwrap()
        });
        assert_eq!(calls.try_recv().ok(), None, "launched after revocation");
        assert!(result.is_err());
        run.finish(result);
        {
            let d = state.lock().unwrap();
            assert!(d.runs.is_empty() && d.failure.is_none());
            let Database::V3(profile) = &d.store else {
                panic!()
            };
            profile
                .db
                .query_row(
                    "SELECT 1 FROM turns WHERE phase='terminal'
                AND (SELECT count(*) FROM jobs WHERE status='done')=1
                AND (SELECT count(*) FROM jobs WHERE status='stopped' AND started_at IS NULL)=1
                AND NOT EXISTS(SELECT 1 FROM operations WHERE state IN ('admitted','running'))",
                    [],
                    |_| Ok(()),
                )
                .unwrap();
        }
        drop(run);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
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
            let result = supervise(&run, args, &AtomicBool::new(false), |run, job, deps| {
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
