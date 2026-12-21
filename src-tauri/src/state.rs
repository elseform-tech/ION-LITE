use ion_storage::Store;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::ipc::Channel;

pub type Reply = Result<Value, String>;
const SAVE_ERROR: &str = "Could not save Ion history. Check disk space and permissions.";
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
    deadline: Option<Instant>,
    reply: mpsc::Sender<Value>,
}
pub enum Database {
    V2(Store),
    #[cfg(any(
        debug_assertions,
        all(unix, any(feature = "recovery-package", feature = "v3-package"))
    ))]
    V3(crate::lab::Lab),
}
impl Database {
    pub fn load(&self) -> Reply {
        match self {
            Self::V2(store) => store.load(),
            #[cfg(any(
                debug_assertions,
                all(unix, any(feature = "recovery-package", feature = "v3-package"))
            ))]
            Self::V3(profile) => ion_storage::v3::desktop_read::overview(&profile.db),
        }
    }
    pub fn legacy(&mut self) -> Option<&mut Store> {
        match self {
            Self::V2(store) => Some(store),
            #[cfg(any(
                debug_assertions,
                all(unix, any(feature = "recovery-package", feature = "v3-package"))
            ))]
            Self::V3(_) => None,
        }
    }
}

#[cfg(all(debug_assertions, any(test, ion_visual_oracle)))]
pub enum Recovery {
    Offline,
    Activate(String),
    Renew { prompt: String, previous: String },
    Reopen,
}

pub struct Desktop {
    pub store: Database,
    #[cfg(any(
        debug_assertions,
        all(unix, any(feature = "recovery-package", feature = "v3-package"))
    ))]
    pub migration_source: Option<PathBuf>,
    #[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
    pub(crate) reviewed_prompt: Option<String>,
    #[cfg(any(
        debug_assertions,
        all(unix, any(feature = "recovery-package", feature = "v3-package"))
    ))]
    pub(crate) reordered: HashSet<(String, bool)>,
    epoch: Option<String>,
    pub projects: Value,
    pub selected: Option<Value>,
    pub runs: HashMap<String, Arc<AtomicBool>>,
    pub full: HashSet<String>,
    requests: Vec<Pending>,
    pub channel: Option<Channel<u64>>,
    pub version: u64,
    full_version: u64,
    pub connection: Value,
    #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
    pub memory_account: Option<String>,
    #[cfg(debug_assertions)]
    pub consent_epoch: HashMap<String, String>,
    #[cfg(debug_assertions)]
    pub failed_off: HashSet<String>,
    pub models: Value,
    pub home: PathBuf,
    pub failure: Option<String>,
    // At most one active turn per project. Keep the uncommitted value out of snapshots.
    pending_finals: HashMap<String, (String, Value)>,
}
impl Desktop {
    pub fn open(home: &Path, connection: Value) -> Result<Self, String> {
        Self::with_database(home, connection, Database::V2(Store::open(home)?), None)
    }
    #[cfg(debug_assertions)]
    pub fn sandbox(home: &Path, connection: Value) -> Result<Self, String> {
        Self::from_profile(
            home,
            connection,
            ion_storage::v3::desktop_profile::Profile::open(home)?,
        )
    }
    #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
    pub fn migrated(home: &Path, connection: Value, path: &Path) -> Result<Self, String> {
        use ion_storage::v3::{Source, activation};
        let source = if path.file_name().is_some_and(|s| s == "projects.json") {
            Source::Electron(path)
        } else if path.extension().is_some_and(|s| s == "sqlite3") {
            Source::Sqlite(path)
        } else {
            return Err("Supply a closed projects.json or .sqlite3 rehearsal copy.".into());
        };
        let check = |projects: &Value| crate::migration_scope::validate(home, path, projects);
        check(&json!([]))?;
        let profile = activation::open_checked(home, source, check)?;
        let mut state = Self::from_profile(home, connection, profile)?;
        check(&state.projects)?;
        state.migration_source = Some(path.to_owned());
        Ok(state)
    }
    #[cfg(all(
        unix,
        any(
            feature = "recovery-package",
            all(debug_assertions, any(test, ion_visual_oracle))
        )
    ))]
    pub fn offline(home: &Path, custody: &Path) -> Result<Self, String> {
        let lab = crate::migration_scope::recovery_lab(home, custody)?;
        let profile = ion_storage::v3::recovery::offline(lab, custody)?;
        Self::with_database(
            home,
            json!({"reviewed":true}),
            Database::V3(crate::lab::Lab::Standard(profile)),
            None,
        )
    }
    #[cfg(all(debug_assertions, any(test, ion_visual_oracle)))]
    pub fn reviewed(
        home: &Path,
        mut connection: Value,
        path: &Path,
        custody: &Path,
        mode: Recovery,
    ) -> Result<Self, String> {
        let lab = home.parent().ok_or("Missing rehearsal")?;
        if let Recovery::Activate(p) | Recovery::Renew { prompt: p, .. } = &mode
            && (p.trim().is_empty() || p.trim() != p || p.encode_utf16().count() > 32000)
        {
            return Err("Invalid approved prompt.".into());
        }
        if home != lab.join("profile")
            || (path != lab.join("projects.json") && path != lab.join("closed.sqlite3"))
            || custody.starts_with(lab.parent().ok_or("Missing output")?)
        {
            return Err("Expected disposable migration lab".into());
        }
        // An offline view is authorized by the independent proof, not by the
        // availability of an old source or any project directory.
        if matches!(mode, Recovery::Offline) {
            return Self::offline(home, custody);
        }
        crate::migration_scope::validate(home, path, &json!([]))?;
        let activate = matches!(mode, Recovery::Activate(_) | Recovery::Renew { .. });
        if !activate {
            connection = json!({});
        }
        connection["reviewed"] = json!(true);
        let mut profile = match &mode {
            Recovery::Renew { previous, .. } => {
                ion_storage::v3::recovery::renew(lab, custody, previous)?
            }
            _ => ion_storage::v3::recovery::reviewed(lab, custody, activate)?,
        };
        profile.recover(now() as i64)?;
        let epoch = profile.epoch()?;
        if !activate {
            profile = ion_storage::v3::recovery::pin(profile)?;
        }
        let mut state = Self::with_database(
            home,
            connection,
            Database::V3(crate::lab::Lab::Standard(profile)),
            Some(epoch),
        )?;
        crate::migration_scope::validate(home, path, &state.projects)?;
        state.migration_source = Some(path.to_owned());
        if let Recovery::Activate(prompt) | Recovery::Renew { prompt, .. } = mode {
            state.reviewed_prompt = Some(prompt);
        }
        Ok(state)
    }
    #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
    fn from_profile(
        home: &Path,
        connection: Value,
        mut profile: ion_storage::v3::desktop_profile::Profile,
    ) -> Result<Self, String> {
        if profile
            .db
            .query_row("PRAGMA query_only", [], |row| row.get::<_, bool>(0))
            .map_err(|e| e.to_string())?
        {
            return Err("SQLite v5 is available for offline verification only. Use a separate v3 or v4 Lab profile for chat.".into());
        }
        profile.recover(now() as i64)?;
        let epoch = profile.epoch()?;
        Self::with_database(
            home,
            connection,
            Database::V3(crate::lab::Lab::Standard(profile)),
            Some(epoch),
        )
    }
    #[cfg(debug_assertions)]
    pub fn hybrid(home: &Path, connection: Value, consent: &str) -> Result<Self, String> {
        use ion_storage::v3::{
            desktop_profile::Profile,
            hybrid::{learning::Session, upgrade},
        };
        let mut profile = Profile::open(home)?;
        let version: i64 = profile
            .db
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        match consent {
            "upgrade" => upgrade(&mut profile,true)?,
            "1" if version==5 => (),
            _=>return Err("Use a disposable Lab. ION_V5_SANDBOX=upgrade explicitly converts it to SQLite v5. Older builds cannot open this format.".into())
        }
        let epoch = profile.epoch()?;
        let mut session = Session::open(profile)?;
        session.recover(now() as i64)?;
        Self::with_database(
            home,
            connection,
            Database::V3(crate::lab::Lab::Hybrid(Box::new(session))),
            Some(epoch),
        )
    }
    fn with_database(
        home: &Path,
        connection: Value,
        store: Database,
        epoch: Option<String>,
    ) -> Result<Self, String> {
        let projects = store.load()?;
        Ok(Self {
            store,
            #[cfg(any(
                debug_assertions,
                all(unix, any(feature = "recovery-package", feature = "v3-package"))
            ))]
            migration_source: None,
            #[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
            reviewed_prompt: None,
            #[cfg(any(
                debug_assertions,
                all(unix, any(feature = "recovery-package", feature = "v3-package"))
            ))]
            reordered: HashSet::new(),
            epoch,
            projects,
            selected: None,
            runs: HashMap::new(),
            full: HashSet::new(),
            requests: vec![],
            channel: None,
            version: 1,
            full_version: 1,
            connection,
            #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
            memory_account: None,
            #[cfg(debug_assertions)]
            consent_epoch: HashMap::new(),
            #[cfg(debug_assertions)]
            failed_off: HashSet::new(),
            models: json!([]),
            home: home.into(),
            failure: None,
            pending_finals: HashMap::new(),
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
            #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
            if matches!(self.store, Database::V3(_)) && self.connection["reviewed"] != true {
                p["departmentMemory"] = self.memory_feature();
            }
            if let Some((task, turn)) = self.pending_finals.get(text(&p["id"])) {
                p["pendingSave"] = json!({"task":task,"turn":turn["id"]});
            }
            #[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
            if self.connection["reviewed"] == true {
                if let Some(prompt) = &self.reviewed_prompt {
                    p["recovery"] = json!("approved");
                    p["approvedPrompt"] = json!(prompt);
                } else {
                    p["recovery"] = json!("read-only");
                }
            }
            if let Some(epoch) = &self.epoch
                && p["recovery"] != "read-only"
            {
                p["admissionEpoch"] = json!(epoch);
            }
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
        let result = match &mut self.store {
            Database::V2(store) => store.save(&next),
            #[cfg(all(not(debug_assertions), unix, feature = "recovery-package"))]
            Database::V3(_) => return Err("Recovered history is read-only.".into()),
            #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
            Database::V3(profile) => profile.edit_projects(&next),
        };
        self.check_save(result)?;
        self.projects = next;
        self.notify();
        Ok(())
    }
    fn check_save(&mut self, result: Result<(), String>) -> Result<(), String> {
        if result.is_err() {
            for run in self.runs.values() {
                run.store(true, Ordering::Release)
            }
            self.requests.clear();
            let message = SAVE_ERROR;
            #[cfg(debug_assertions)]
            let message = if self.connection["reviewed"] == true {
                // Custody may have advanced even if the SQLite commit failed.
                if self.reviewed_prompt.take().is_some() {
                    "Ion could not confirm the approved chat was saved. No request was sent. Keep this copy for review."
                } else {
                    "Ion could not confirm the reply was saved. Do not resend. Keep this copy for review."
                }
            } else {
                message
            };
            self.failure = Some(message.into());
            self.notify();
            return Err(message.into());
        }
        if !self.has_unsaved_reply() {
            self.failure = None;
        }
        Ok(())
    }
    pub fn has_unsaved_reply(&self) -> bool {
        !self.pending_finals.is_empty()
    }
    #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
    fn retry_save(&mut self, project: &str, data: &Value) -> Reply {
        let scope = self.scope();
        let expired = "This save is no longer pending.";
        let (task, turn) = self.pending_finals.get(project).ok_or(expired)?;
        let head = &self.project(project)?["tasks"][0];
        if data["task"] != *task
            || data["turn"] != turn["id"]
            || head["id"] != *task
            || list(&head["turns"])
                .last()
                .is_none_or(|t| t["id"] != turn["id"] || t["unsaved"] != true)
        {
            return Err(expired.into());
        }
        let Database::V3(profile) = &mut self.store else {
            return Err(expired.into());
        };
        // Only the host's retained result is writable. Never re-enter the agent.
        let pending = profile
            .retry_task(project, task, turn, &scope)
            .map_err(|_| SAVE_ERROR)?;
        let (_, mut saved) = self.pending_finals.remove(project).unwrap();
        crate::memory::strip(&mut saved);
        if pending {
            saved["effectState"] = json!("pending");
        }
        let p = self
            .projects
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|p| p["id"] == project)
            .unwrap();
        *last(&mut p["tasks"][0]) = saved;
        if !self.has_unsaved_reply() {
            self.failure = None;
        }
        self.notify();
        Ok(Value::Null)
    }
    pub fn project(&self, key: &str) -> Result<&Value, String> {
        list(&self.projects)
            .iter()
            .find(|p| p["id"] == key)
            .ok_or("Project not found.".into())
    }
    // Check an existing send before validating a new turn against a changing roster.
    // The caller holds the same mutex through admission and launch registration.
    pub fn send(&mut self, state: &Shared, data: &Value) -> Result<(Value, Option<Run>), String> {
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        let scope = self.scope();
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        if self.epoch.is_some()
            && let Database::V3(profile) = &mut self.store
            && let Some(task) = profile.admit_task(data, None, &scope)?
        {
            return Ok((json!(task), None));
        }
        let preferences = crate::turns::personalization(data, self.connection["reviewed"] == true)?;
        let task = self.command("/api/turn", data)?;
        let mut run = Run::begin(state, self, text(&data["project"]), text(&task))?;
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        if data["skipMemory"] == true {
            run.memory = None;
        }
        run.preferences = preferences;
        Ok((task, Some(run)))
    }
    pub fn command(&mut self, route: &str, d: &Value) -> Reply {
        let project = text(&d["project"]);
        #[cfg(any(debug_assertions, all(unix, feature = "recovery-package")))]
        if self.connection["reviewed"] == true {
            match route {
                "/api/history" | "/api/sidebar" | "/api/activity" | "/api/search" => {}
                _ if self.epoch.is_none() => return Err("Recovered history is read-only.".into()),
                #[cfg(debug_assertions)]
                "/api/stop" => {}
                #[cfg(debug_assertions)]
                "/api/turn"
                    if self
                        .reviewed_prompt
                        .as_deref()
                        .is_some_and(|p| d["prompt"] == p)
                        && d["access"] == "approval"
                        && d["task"].is_null()
                        && d.get("mentions")
                            .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty))
                        && d.get("departmentMentions").is_none()
                        && !text(&d["model"]).trim().is_empty()
                        && !text(&d["effort"]).trim().is_empty() => {}
                _ => return Err("Only the reviewed new chat is allowed.".into()),
            }
        }
        match route {
            "/api/decision" => {
                let pos = self
                    .requests
                    .iter()
                    .position(|r| {
                        r.project == project
                            && r.request["id"] == d["id"]
                            && self
                                .runs
                                .get(project)
                                .is_some_and(|run| !run.load(Ordering::Acquire))
                            && r.deadline.is_none_or(|end| Instant::now() < end)
                    })
                    .ok_or("This request has expired.")?;
                let req = &self.requests[pos].request;
                let reply = match text(&d["decision"]) {
                    "decline" => Value::Bool(false),
                    "accept" if req["kind"] != "question" => Value::Bool(true),
                    "answer" if req["kind"] == "question" => question_reply(req, d)?,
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
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        if route == "/api/turn"
            && let Some(source) = &self.migration_source
        {
            crate::migration_scope::validate(&self.home, source, &self.projects)?;
        }
        #[cfg(any(
            debug_assertions,
            all(unix, any(feature = "recovery-package", feature = "v3-package"))
        ))]
        if matches!(
            route,
            "/api/history" | "/api/sidebar" | "/api/activity" | "/api/search"
        ) && matches!(self.store, Database::V3(_))
        {
            return self.page(route, d);
        }
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        if route == "/api/retry-save" {
            return self.retry_save(project, d);
        }
        if self.has_unsaved_reply() {
            return Err("Retry saving the pending reply before making changes.".into());
        }
        let mut next = self.projects.clone();
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        if let Database::V3(profile) = &self.store {
            crate::history::prepare(profile, &mut next, route, d)?;
        }
        let reply = ion_core::update(&mut next, route, d, &self.models)?;
        // The core can resolve names from the prompt even without selected chips.
        #[cfg(debug_assertions)]
        if route == "/api/turn" && self.connection["reviewed"] == true {
            let turn = &next[0]["tasks"][0]["turns"][0];
            if !list(&turn["mentions"]).is_empty() || !list(&turn["departmentMentions"]).is_empty()
            {
                return Err("The approved chat cannot address teammates.".into());
            }
        }
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        if route == "/api/project"
            && let Some(source) = &self.migration_source
        {
            crate::migration_scope::validate(&self.home, source, &next)?;
            if next == self.projects {
                return Ok(reply);
            }
        }
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        let scope = self.scope();
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        if matches!(route, "/api/turn" | "/api/chat")
            && let Database::V3(profile) = &mut self.store
        {
            let result = crate::history::save(profile, &mut next, route, d, &scope);
            self.check_save(result)?;
            #[cfg(debug_assertions)]
            if route == "/api/turn" {
                self.reviewed_prompt = None;
            }
            if route == "/api/chat" && (d.get("pinned").is_some() || d.get("archived").is_some()) {
                for archived in [true, false] {
                    self.reordered.insert((project.to_owned(), archived));
                }
            }
            self.projects = next;
            self.notify();
            return Ok(reply);
        }
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        if route == "/api/department" && d.get("turnId").is_some() && self.epoch.is_some() {
            // The temporary actor lookup above must not become a transcript page.
            for (prev, p) in list(&self.projects)
                .iter()
                .zip(next.as_array_mut().unwrap())
            {
                p["tasks"] = prev["tasks"].clone();
            }
        }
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
    #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
    pub memory: Option<crate::memory::Policy>,
    #[cfg(debug_assertions)]
    pub hybrid: bool,
    #[cfg(debug_assertions)]
    pub account: Option<String>,
    pub state: Shared,
    pub project: String,
    pub task: String,
    pub turn: String,
    pub cancel: Arc<AtomicBool>,
    pub config: Value,
    pub preferences: String,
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
            #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
            memory: desktop.memory_policy(project),
            #[cfg(debug_assertions)]
            hybrid: desktop.is_hybrid(),
            #[cfg(debug_assertions)]
            account: desktop.memory_account.clone(),
            project: project.into(),
            task: task.into(),
            turn,
            cancel,
            config: desktop.connection.clone(),
            preferences: String::new(),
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
        self.change_with_state(durable, None, |task, _| edit(task))
    }

    // Read the roster and model catalog under the same lock as the guarded turn update.
    pub(crate) fn change_with_state(
        &self,
        durable: bool,
        _dispatch: Option<&Value>,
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
        let desktop = &mut *d;
        let result = match &mut desktop.store {
            Database::V2(store) => store.save_active_turn(&self.project, &active),
            #[cfg(all(not(debug_assertions), unix, feature = "recovery-package"))]
            Database::V3(_) => return Err("Recovered history is read-only.".into()),
            #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
            Database::V3(profile) => {
                let old = list(&desktop.projects[index]["tasks"][0]["turns"])
                    .last()
                    .ok_or("Turn expired.")?;
                profile.update(old, last(&mut active), _dispatch, now() as i64)
            }
        };
        d.check_save(result)?;
        let original = &mut d.projects[index]["tasks"][0];
        *last(original) = last(&mut active).take();
        active["turns"] = original["turns"].take();
        *original = active;
        d.notify();
        Ok(())
    }
    pub fn ask(&self, req: Value) -> Value {
        self.ask_until(req, &self.cancel, None)
    }
    pub fn ask_until(
        &self,
        mut req: Value,
        revoked: &AtomicBool,
        deadline: Option<Instant>,
    ) -> Value {
        let valid = || {
            !self.stopped()
                && !revoked.load(Ordering::Acquire)
                && deadline.is_none_or(|end| Instant::now() < end)
        };
        let (send, recv) = mpsc::channel();
        req["id"] = json!(id());
        {
            let mut d = self.state.lock().unwrap();
            if !valid() {
                return Value::Bool(false);
            }
            d.requests.push(Pending {
                project: self.project.clone(),
                request: req.clone(),
                deadline,
                reply: send,
            });
            d.notify()
        }
        while valid() {
            let poll = Duration::from_millis(100);
            let wait = deadline.map_or(poll, |end| {
                poll.min(end.saturating_duration_since(Instant::now()))
            });
            match recv.recv_timeout(wait) {
                Ok(reply) if valid() => return reply,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                _ => break,
            }
        }
        let mut d = self.state.lock().unwrap();
        d.requests.retain(|r| r.request["id"] != req["id"]);
        d.notify();
        Value::Bool(false)
    }
    pub fn finish(&self, outcome: Reply) {
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        let facts = self
            .memory
            .as_ref()
            .filter(|m| m.automatic && outcome.is_ok() && !self.stopped())
            .and_then(|_| self.read().ok())
            .map(|p| crate::memory::facts(&p));
        let mut d = self.state.lock().unwrap();
        d.requests.retain(|r| r.project != self.project);
        let mut projects = d.projects.clone();
        let Some(index) = list(&projects).iter().position(|p| p["id"] == self.project) else {
            return;
        };
        let t = last(&mut projects[index]["tasks"][0]);
        if t["id"] != self.turn {
            return;
        }
        let account_unverified = outcome
            .as_ref()
            .is_err_and(|e| e == ion_acp::ACCOUNT_UNVERIFIED);
        if account_unverified {
            d.full.remove(&self.task);
        }
        let ended = now();
        t["endedAt"] = json!(ended);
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
                    let missing = missing_assignment(t);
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
        stop_turn_activity(t);
        d.runs.remove(&self.project);
        self.cancel.store(true, Ordering::Release);
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        let scope = d.scope();
        #[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
        if let Database::V3(profile) = &mut d.store {
            if account_unverified && t["status"] == "failed" {
                t["error"] = json!("account_unverified");
            }
            // A reviewer message alone is not trusted independent evidence.
            if t["reviewRequired"] == true && t["status"] == "done" {
                t["status"] = json!("partial");
                t["reviewState"] = json!("incomplete");
            }
            if t["status"] == "done"
                && let (Some(memory), Some(facts)) = (&self.memory, facts)
            {
                t["memoryScope"] = json!(memory.scope);
                t["memoryFacts"] = facts;
            }
            let result = profile
                .complete_task(t, ended as i64, &scope)
                .map(|pending| {
                    if pending {
                        t["effectState"] = json!("pending");
                    }
                });
            if d.check_save(result).is_ok() {
                crate::memory::strip(t);
                d.projects = projects;
                d.notify();
            } else {
                // Keep only the stream already visible. The final reply did not commit.
                let retry = d.connection["reviewed"] != true;
                if retry {
                    d.pending_finals
                        .insert(self.project.clone(), (self.task.clone(), t.take()));
                }
                mark_unsaved(last(&mut d.projects[index]["tasks"][0]), retry);
            }
            return;
        }
        if d.commit(projects.clone()).is_err() {
            d.projects = projects;
            d.notify()
        }
    }
}
#[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
pub(super) fn mark_unsaved(turn: &mut Value, retry: bool) {
    turn["status"] = json!("stopped");
    if retry {
        turn["unsaved"] = json!(true);
    }
    stop_turn_activity(turn);
}
fn stop_turn_activity(turn: &mut Value) {
    stop_activity(turn);
    if let Some(jobs) = turn["jobs"].as_array_mut() {
        for job in jobs {
            if matches!(text(&job["status"]), "working" | "queued") {
                job["status"] = json!("stopped");
            }
            stop_activity(job);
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

fn question_reply(req: &Value, d: &Value) -> Reply {
    let mut answer = json!({});
    for q in list(&req["questions"]) {
        let key = text(&q["id"]);
        let a = text(&d["answers"][key]["answers"][0]).trim();
        if a.is_empty() {
            return Err("Answer each question.".into());
        }
        answer[key] = json!({"answers":[a]})
    }
    Ok(json!({"answers":answer}))
}

fn missing_assignment(t: &Value) -> bool {
    list(&t["mentions"]).iter().any(|m| {
        !list(&t["jobs"])
            .iter()
            .any(|j| j["botId"] == m["id"] && j["status"] == "done")
    }) || list(&t["departmentMentions"]).iter().any(|m| {
        !list(&t["jobs"])
            .iter()
            .any(|j| j["department"]["id"] == m["id"] && j["status"] == "done")
    })
}
