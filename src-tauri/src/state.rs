use ion_storage::Store;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::ipc::Channel;

pub type Reply = Result<Value, String>;
pub type Shared = Arc<Mutex<Desktop>>;
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
pub fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}
pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

struct Pending {
    project: String,
    request: Value,
    reply: mpsc::Sender<Value>,
}
pub struct Desktop {
    pub store: Store,
    pub projects: Value,
    pub selected: Option<Value>,
    pub runs: HashMap<String, Arc<AtomicBool>>,
    pub full: HashSet<String>,
    requests: Vec<Pending>,
    pub channel: Option<Channel<u64>>,
    pub version: u64,
    full_version: u64,
    pub connection: Value,
    pub models: Value,
    pub home: PathBuf,
    pub failure: Option<String>,
}
impl Desktop {
    pub fn open(home: &Path, connection: Value) -> Result<Self, String> {
        let store = Store::open(home)?;
        let projects = store.load()?;
        Ok(Self {
            store,
            projects,
            selected: None,
            runs: HashMap::new(),
            full: HashSet::new(),
            requests: vec![],
            channel: None,
            version: 1,
            full_version: 1,
            connection,
            models: json!([]),
            home: home.into(),
            failure: None,
        })
    }
    pub fn notify(&mut self) {
        self.full_version = self.version + 1;
        self.notify_stream();
    }
    fn notify_stream(&mut self) {
        self.version += 1;
        if let Some(ch) = self.channel.as_ref() {
            let _ = ch.send(self.version);
        }
    }
    pub fn snapshot(&mut self, etag: Option<String>) -> Value {
        let version = self.version.to_string();
        if self.selected.is_none() && etag.as_ref() == Some(&version) {
            return Value::Null;
        }
        // A client may miss several notifications. Send all active heads if
        // nothing structural has changed since its last accepted snapshot.
        if self.selected.is_none()
            && etag
                .and_then(|v| v.parse::<u64>().ok())
                .is_some_and(|v| v >= self.full_version && v < self.version)
        {
            let updates: Vec<_> = list(&self.projects).iter()
                .filter(|p| self.runs.contains_key(text(&p["id"])))
                .map(|p| {
                    let request = self.requests.iter().find(|r| p["id"] == r.project).map(|r| &r.request);
                    json!({"project":p["id"], "turn":list(&p["tasks"][0]["turns"]).last(), "request":request})
                }).collect();
            return json!({"projects":{"updates":updates},"version":version,"saveError":self.failure});
        }
        let mut projects = self.projects.clone();
        for p in projects.as_array_mut().unwrap() {
            if let Some(tasks) = p["tasks"].as_array_mut() {
                for task in tasks {
                    if let Some(obj) = task.as_object_mut() {
                        if obj.contains_key("nativeThreads") && !obj.contains_key("threads") {
                            obj.insert("legacySession".into(), json!(true));
                        }
                        for k in ["threads", "nativeThreads", "sessionBindings"] {
                            obj.remove(k);
                        }
                    }
                }
            }
            if let Some(r) = self.requests.iter().find(|r| p["id"] == r.project) {
                p["request"] = r.request.clone()
            }
        }
        json!({"projects":projects,"version":version,"selected":self.selected.take(),"saveError":self.failure})
    }
    pub fn commit(&mut self, next: Value) -> Result<(), String> {
        let result = self.store.save(&next);
        self.check_save(result)?;
        self.projects = next;
        self.notify();
        Ok(())
    }
    fn check_save(&mut self, result: Result<(), String>) -> Result<(), String> {
        if let Err(e) = result {
            for run in self.runs.values() {
                run.store(true, Ordering::Release)
            }
            self.requests.clear();
            self.failure =
                Some("Could not save Ion history. Check disk space and permissions.".into());
            self.notify();
            return Err(e);
        }
        self.failure = None;
        Ok(())
    }
    pub fn project(&self, key: &str) -> Result<&Value, String> {
        list(&self.projects)
            .iter()
            .find(|p| p["id"] == key)
            .ok_or("Project not found.".into())
    }
    pub fn command(&mut self, route: &str, d: &Value) -> Reply {
        let project = text(&d["project"]);
        match route {
            "/api/decision" => {
                let pos = self
                    .requests
                    .iter()
                    .position(|r| r.project == project && r.request["id"] == d["id"])
                    .ok_or("This request has expired.")?;
                let req = &self.requests[pos].request;
                let reply = match text(&d["decision"]) {
                    "decline" => Value::Bool(false),
                    "accept" if req["kind"] != "question" => Value::Bool(true),
                    "answer" if req["kind"] == "question" => {
                        let mut answer = json!({});
                        for q in list(&req["questions"]) {
                            let key = text(&q["id"]);
                            let a = text(&d["answers"][key]["answers"][0]).trim();
                            if a.is_empty() {
                                return Err("Answer each question.".into());
                            }
                            answer[key] = json!({"answers":[a]})
                        }
                        json!({"answers":answer})
                    }
                    _ => return Err("Choose a valid decision.".into()),
                };
                let _ = self.requests.remove(pos).reply.send(reply);
                self.notify();
                return Ok(Value::Null);
            }
            "/api/stop" => {
                let turn = self.project(project)?["tasks"][0]["turns"]
                    .as_array()
                    .and_then(|v| v.last())
                    .ok_or("This turn has already ended.")?;
                if turn["id"] != d["turn"] {
                    return Err("This turn has already ended.".into());
                }
                self.cancel(project)?;
                return Ok(Value::Null);
            }
            "/api/turn" if list(&self.models).is_empty() => {
                return Err("Check the Codex connection in Settings.".into());
            }
            _ => {}
        }
        let mut next = self.projects.clone();
        let reply = ion_core::update(&mut next, route, d, &self.models)?;
        self.commit(next)?;
        Ok(reply)
    }
    pub fn cancel(&mut self, project: &str) -> Result<(), String> {
        self.runs
            .get(project)
            .ok_or("This turn has already ended.")?
            .store(true, Ordering::Release);
        self.requests.retain(|p| p.project != project);
        self.notify();
        Ok(())
    }
}

#[derive(Clone)]
pub struct Run {
    pub state: Shared,
    pub project: String,
    pub task: String,
    pub turn: String,
    pub cancel: Arc<AtomicBool>,
    pub config: Value,
}
impl Run {
    pub fn begin(
        state: &Shared,
        desktop: &mut Desktop,
        project: &str,
        task: &str,
    ) -> Result<Self, String> {
        let record = &desktop.project(project)?["tasks"][0];
        let turn = text(&record["turns"].as_array().unwrap().last().unwrap()["id"]).to_owned();
        let cancel = Arc::new(AtomicBool::new(false));
        desktop.runs.insert(project.into(), cancel.clone());
        Ok(Self {
            state: state.clone(),
            project: project.into(),
            task: task.into(),
            turn,
            cancel,
            config: desktop.connection.clone(),
        })
    }
    pub fn stopped(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }
    pub fn read(&self) -> Result<Value, String> {
        let d = self.state.lock().unwrap();
        Ok(d.project(&self.project)?.clone())
    }
    pub fn change<F>(&self, durable: bool, edit: F) -> Result<(), String>
    where
        F: FnOnce(&mut Value) -> Result<(), String>,
    {
        self.change_with_state(durable, |task, _| edit(task))
    }

    // Read the roster and model catalog under the same lock as the guarded turn update.
    pub(crate) fn change_with_state(
        &self,
        durable: bool,
        edit: impl FnOnce(&mut Value, &Desktop) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut d = self.state.lock().unwrap();
        if self.stopped() {
            return Err("Stopped".into());
        }
        let index = list(&d.projects)
            .iter()
            .position(|p| p["id"] == self.project)
            .ok_or("Project removed.")?;
        let task = &d.projects[index]["tasks"][0];
        let turn = list(&task["turns"]).last().ok_or("Turn expired.")?;
        if task["id"] != self.task || turn["id"] != self.turn || turn["status"] != "working" {
            return Err("Turn expired.".into());
        }
        // Editors only need the head and (for durable changes) task metadata.
        let mut active = json!({"turns":[turn]});
        if durable {
            for (key, value) in task.as_object().unwrap() {
                if key != "turns" {
                    active[key] = value.clone();
                }
            }
        }
        edit(&mut active, &d)?;
        let [head] = list(&active["turns"]) else {
            return Err("Turn expired.".into());
        };
        if head["id"] != self.turn || head["status"] != "working" {
            return Err("Turn expired.".into());
        }
        if !durable {
            *last(&mut d.projects[index]["tasks"][0]) = last(&mut active).take();
            d.notify_stream();
            return Ok(());
        }
        if active["id"] != self.task {
            return Err("Turn expired.".into());
        }
        // Storage checks the original position but reads only the last turn.
        // Leave the actual history untouched until the transaction succeeds.
        let mut turns = vec![Value::Null; list(&task["turns"]).len() - 1];
        turns.push(last(&mut active).take());
        active["turns"] = Value::Array(turns);
        let result = d.store.save_active_turn(&self.project, &active);
        d.check_save(result)?;
        let original = &mut d.projects[index]["tasks"][0];
        *last(original) = last(&mut active).take();
        active["turns"] = original["turns"].take();
        *original = active;
        d.notify();
        Ok(())
    }
    pub fn ask(&self, req: Value) -> Value {
        self.ask_until(req, &self.cancel)
    }
    pub fn ask_until(&self, mut req: Value, revoked: &AtomicBool) -> Value {
        let (send, recv) = mpsc::channel();
        req["id"] = json!(id());
        {
            let mut d = self.state.lock().unwrap();
            if self.stopped() {
                return Value::Bool(false);
            }
            d.requests.push(Pending {
                project: self.project.clone(),
                request: req.clone(),
                reply: send,
            });
            d.notify()
        }
        while !self.stopped() && !revoked.load(Ordering::Acquire) {
            match recv.recv_timeout(Duration::from_millis(100)) {
                Ok(reply) => return reply,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => {}
            }
        }
        let mut d = self.state.lock().unwrap();
        d.requests.retain(|r| r.request["id"] != req["id"]);
        d.notify();
        Value::Bool(false)
    }
    pub fn finish(&self, outcome: Reply) {
        let mut d = self.state.lock().unwrap();
        d.requests.retain(|r| r.project != self.project);
        let mut projects = d.projects.clone();
        let Some(p) = projects
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|p| p["id"] == self.project)
        else {
            return;
        };
        let t = last(&mut p["tasks"][0]);
        if t["id"] != self.turn {
            return;
        }
        t["endedAt"] = json!(now());
        if self.stopped() {
            t["status"] = json!("stopped");
        } else {
            match outcome {
                Err(e) => {
                    t["status"] = json!("failed");
                    t["error"] = json!(e)
                }
                Ok(answer) => {
                    t["text"] = answer;
                    let missing = list(&t["mentions"]).iter().any(|m| {
                        !list(&t["jobs"])
                            .iter()
                            .any(|j| j["botId"] == m["id"] && j["status"] == "done")
                    }) || list(&t["departmentMentions"]).iter().any(|m| {
                        !list(&t["jobs"])
                            .iter()
                            .any(|j| j["department"]["id"] == m["id"] && j["status"] == "done")
                    });
                    if missing {
                        t["dispatchError"] = json!(
                            "A requested teammate or department did not complete its assignment."
                        )
                    }
                    let incomplete = missing
                        || ((t["reviewRequired"] == true || !t["reviewState"].is_null())
                            && t["reviewState"] != "pass")
                        || !t["dispatchError"].is_null()
                        || list(&t["jobs"]).iter().any(|j| {
                            j["status"] != "done"
                                || (j["review"] == true
                                    && j["superseded"] != true
                                    && j["reviewState"] != "pass")
                        })
                        || list(&t["exchanges"])
                            .iter()
                            .any(|e| e["kind"] == "help" && e["status"] != "resolved");
                    t["status"] = json!(if incomplete { "partial" } else { "done" });
                }
            }
        }
        for job in t["jobs"].as_array_mut().unwrap().iter_mut() {
            if matches!(text(&job["status"]), "working" | "queued") {
                job["status"] = json!("stopped")
            }
            stop_activity(job)
        }
        stop_activity(t);
        d.runs.remove(&self.project);
        self.cancel.store(true, Ordering::Release);
        if d.commit(projects.clone()).is_err() {
            d.projects = projects;
            d.notify()
        }
    }
}
pub fn last(task: &mut Value) -> &mut Value {
    task["turns"].as_array_mut().unwrap().last_mut().unwrap()
}
fn stop_activity(item: &mut Value) {
    if let Some(items) = item["activity"].as_array_mut() {
        for x in items {
            if matches!(text(&x["status"]), "pending" | "inProgress" | "waiting") {
                x["status"] = json!("stopped")
            }
        }
    }
}
