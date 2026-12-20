//! Blocking ACP v1, one process group per call. Call from a worker thread.
//! Mode checks verify advertised configuration, not OS confinement. Qualify
//! runtime versions, workspace trust, network and inherited tools separately.
//! Only stdio MCP servers are registered. No filesystem or terminal delegation.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

type Reply = Result<Value, String>;
type Callback<'a> = dyn FnMut(Value, Instant) -> Value + 'a;
const LIMIT: usize = 4 * 1024 * 1024;

fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Missing or invalid {key}"))
}

struct Agent<'a> {
    child: Child,
    input: SyncSender<Vec<u8>>,
    output: Receiver<Reply>,
    cancelled: &'a AtomicBool,
    callback: &'a mut Callback<'a>,
    session: Option<String>,
    text: String,
    approvals: bool,
    reviewed: bool,
    deadline: Option<Instant>,
    mode: String,
    next: u64,
}

impl Drop for Agent<'_> {
    fn drop(&mut self) {
        #[cfg(unix)]
        // SAFETY: child is unreaped and leads its own process group.
        unsafe {
            libc::kill(-(self.child.id() as i32), libc::SIGKILL);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl<'a> Agent<'a> {
    fn start(
        c: &Value,
        cancelled: &'a AtomicBool,
        callback: &'a mut Callback<'a>,
    ) -> Result<Self, String> {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        let exe = string(c, "executable")?;
        let cwd = string(c, "cwd")?;
        if !Path::new(exe).is_absolute() || !Path::new(cwd).is_absolute() {
            return Err("ACP executable and cwd must be absolute".into());
        }
        let mut cmd = Command::new(exe);
        if !c["args"].is_null() {
            cmd.args(
                serde_json::from_value::<Vec<String>>(c["args"].clone())
                    .map_err(|_| "Invalid ACP args")?,
            );
        }
        cmd.env_clear();
        if !c["codexPath"].is_null() {
            let path = string(c, "codexPath")?;
            if !Path::new(path).is_absolute() {
                return Err("Expected absolute codexPath".into());
            }
            cmd.env("CODEX_PATH", path);
        }
        if !c["codexConfig"].is_null() {
            if !c["codexConfig"].is_object() {
                return Err("Expected codexConfig object".into());
            }
            cmd.env("CODEX_CONFIG", c["codexConfig"].to_string());
        }
        for key in [
            "HOME",
            "PATH",
            "LANG",
            "TMPDIR",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "CODEX_HOME",
        ] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        #[cfg(unix)]
        cmd.process_group(0);
        let mut child = cmd
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Cannot launch ACP agent: {e}"))?;
        let mut stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let (input, writes) = sync_channel::<Vec<u8>>(8);
        let (tx, output) = sync_channel(16);
        let agent = Self {
            child,
            input,
            output,
            cancelled,
            callback,
            session: None,
            text: String::new(),
            approvals: false,
            reviewed: c["reviewed"] == true,
            deadline: c["requestTimeoutSeconds"]
                .as_u64()
                .or_else(|| c["setupTimeoutSeconds"].as_u64())
                .map(|s| Instant::now() + Duration::from_secs(s.min(3600))),
            mode: String::new(),
            next: 0,
        };
        let errors = tx.clone();
        thread::spawn(move || {
            for bytes in writes {
                if stdin.write_all(&bytes).is_err() {
                    let _ = errors.send(Err("ACP input closed".into()));
                    break;
                }
            }
        });
        thread::spawn(move || loop {
            let mut line = Vec::new();
            let reply = match stdout
                .by_ref()
                .take(LIMIT as u64 + 1)
                .read_until(b'\n', &mut line)
            {
                Ok(0) | Err(_) => Err("ACP output closed".into()),
                Ok(n) if n > LIMIT => Err("Oversized ACP frame".into()),
                _ => serde_json::from_slice(&line).map_err(|_| "Invalid ACP JSON".into()),
            };
            let stop = reply.is_err();
            if tx.send(reply).is_err() || stop {
                break;
            }
        });
        Ok(agent)
    }

    fn send(&self, message: Value) -> Result<(), String> {
        let mut data = message.to_string().into_bytes();
        data.push(b'\n');
        if data.len() > LIMIT {
            return Err("Oversized ACP request".into());
        }
        self.input
            .try_send(data)
            .map_err(|_| "ACP input unavailable".into())
    }

    fn interrupt(&self) {
        if let Some(id) = &self.session {
            let _ = self
                .send(json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":id}}));
            thread::sleep(Duration::from_millis(150));
        }
    }

    fn call(&mut self, method: &str, params: Value) -> Reply {
        self.next += 1;
        let id = self.next;
        if self.cancelled.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        if self.deadline.is_some_and(|limit| Instant::now() >= limit) {
            return Err(format!("ACP timeout at {method}"));
        }
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))?;
        let prompting = method == "session/prompt";
        let mut message_id = None::<String>;
        let mut total_bytes = 0;
        let deadline = Instant::now() + Duration::from_secs(if prompting { 3600 } else { 60 });
        let deadline = self.deadline.map_or(deadline, |limit| limit.min(deadline));
        loop {
            if self.cancelled.load(Ordering::Acquire) {
                self.interrupt();
                return Err("Cancelled".into());
            }
            if Instant::now() >= deadline {
                self.interrupt();
                return Err(format!("ACP timeout at {method}"));
            }
            let msg = match self.output.recv_timeout(Duration::from_millis(40)) {
                Ok(r) => r?,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(_) => return Err("ACP disconnected".into()),
            };
            if msg["jsonrpc"] != "2.0" {
                return Err("Invalid JSON-RPC version".into());
            }
            if let Some(name) = msg["method"].as_str() {
                let p = &msg["params"];
                let event = json!({"method":name,"params":p});
                let active = prompting && self.session.as_deref() == p["sessionId"].as_str();
                // Reviewed recovery must stop even for ordinary read-only requests
                // that otherwise never reach the host approval callback.
                if active && self.reviewed && name == "session/request_permission" {
                    self.cancelled.store(true, Ordering::Release);
                    if let Some(request) = msg.get("id") {
                        let _ = self.send(json!({"jsonrpc":"2.0","id":request,
                            "result":{"outcome":{"outcome":"cancelled"}}}));
                    }
                    self.interrupt();
                    return Err("Cancelled".into());
                }
                if let Some(request) = msg.get("id") {
                    if name != "session/request_permission" {
                        self.send(json!({"jsonrpc":"2.0","id":request,"error":{"code":-32601,"message":"Unsupported client method"}}))?;
                        continue;
                    }
                    let mut result = json!({"outcome":{"outcome":"cancelled"}});
                    // A read-only coordinator can still request an assignment-local
                    // MCP call. The host checks its binding and pending call ID.
                    if active
                        && Instant::now() < deadline
                        && (self.approvals || p["_meta"]["is_mcp_tool_approval"] == true)
                    {
                        let answer = (self.callback)(event, deadline);
                        let selected = &answer["outcome"]["optionId"];
                        if !self.cancelled.load(Ordering::Acquire)
                            && Instant::now() < deadline
                            && answer["outcome"]["outcome"] == "selected"
                            && selected.is_string()
                            && p["options"].as_array().is_some_and(|opts| {
                                opts.iter().any(|o| {
                                    o["optionId"] == *selected
                                        && matches!(
                                            o["kind"].as_str(),
                                            Some("allow_once" | "reject_once")
                                        )
                                })
                            })
                        {
                            result = answer;
                        }
                    }
                    self.send(json!({"jsonrpc":"2.0","id":request,"result":result}))?;
                } else if name == "session/update" && active {
                    let u = &p["update"];
                    if (u["sessionUpdate"] == "current_mode_update"
                        && u["currentModeId"] != self.mode)
                        || (u["sessionUpdate"] == "config_option_update"
                            && option(u, "mode").is_some_and(|v| v != self.mode))
                    {
                        return Err("ACP mode changed during prompt".into());
                    }
                    if u["sessionUpdate"] == "agent_message_chunk" && u["content"]["type"] == "text"
                    {
                        let chunk = u["content"]["text"]
                            .as_str()
                            .ok_or("Malformed text chunk")?;
                        total_bytes += chunk.len();
                        if total_bytes > LIMIT {
                            return Err("ACP answer too large".into());
                        }
                        // Codex streams progress and the answer as separate messages.
                        // Preserve the text limit across boundaries and expose progress
                        // to the host without prefixing it to the final result.
                        if let Some(id) = u["messageId"].as_str().filter(|s| !s.is_empty()) {
                            if message_id.as_deref().is_some_and(|prev| prev != id) {
                                (self.callback)(
                                    json!({"method":"ion/message_complete","params":{"text":self.text}}),
                                    deadline,
                                );
                                self.text.clear();
                            }
                            if message_id.as_deref() != Some(id) {
                                message_id = Some(id.to_owned());
                            }
                        }
                        self.text.push_str(chunk);
                    }
                    (self.callback)(event, deadline);
                }
                continue;
            }
            if msg["id"] != id {
                return Err("Unexpected ACP response ID".into());
            }
            if let Some(error) = msg.get("error") {
                return Err(format!(
                    "ACP {method} failed (code {})",
                    error["code"].as_i64().unwrap_or(-32603)
                ));
            }
            return msg
                .get("result")
                .cloned()
                .ok_or_else(|| "Missing ACP result".into());
        }
    }

    // Codex returns "unknown" when its 100 ms account probe is still pending.
    // Retry only that state, never a mismatch, a denial or a sent prompt.
    fn account(&mut self, info: &Value, wait: bool) -> Result<Option<String>, String> {
        let start = Instant::now();
        loop {
            let status = self
                .call("auth/status", json!({}))
                .map_err(|_| ACCOUNT_UNVERIFIED)?;
            if !wait || status["state"] != "unknown" || start.elapsed() >= Duration::from_secs(2) {
                return Ok(account_scope(info, &status));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn initialize(&mut self) -> Reply {
        let info = self.call(
            "initialize",
            json!({"protocolVersion":1,"clientCapabilities":{},
            "clientInfo":{"name":"ion-lite","version":env!("CARGO_PKG_VERSION")}}),
        )?;
        if info["protocolVersion"] != 1 {
            return Err("ACP v1 required".into());
        }
        Ok(info)
    }
}

fn option<'a>(setup: &'a Value, id: &str) -> Option<&'a str> {
    setup["configOptions"]
        .as_array()?
        .iter()
        .find(|o| o["id"] == id)?["currentValue"]
        .as_str()
}

/// Open a disposable session for model/mode discovery. This may load workspace
/// configuration and start provider-side tools. Only use trusted configuration.
pub fn catalog(config: &Value) -> Reply {
    catalog_with_account(config, false).map(|(catalog, _)| catalog)
}

/// Reuse catalog initialization when a desktop has opted into account-bound memory.
pub fn catalog_with_account(
    config: &Value,
    check: bool,
) -> Result<(Value, Option<String>), String> {
    let cancelled = AtomicBool::new(false);
    let mut ignore = |_, _| Value::Null;
    let mut agent = Agent::start(config, &cancelled, &mut ignore)?;
    let info = agent.initialize()?;
    let catalog = agent.call("session/new", json!({"cwd":config["cwd"],"mcpServers":[]}))?;
    let scope = if check && info["agentCapabilities"]["auth"]["status"].is_object() {
        agent.account(&info, true).ok().flatten()
    } else {
        None
    };
    Ok((catalog, scope))
}

/// Return the initialize result without opening a session or submitting a prompt.
pub fn inspect(config: &Value) -> Reply {
    let cancelled = AtomicBool::new(false);
    let mut ignore = |_, _| Value::Null;
    let mut agent = Agent::start(config, &cancelled, &mut ignore)?;
    agent.initialize()
}

pub const ACCOUNT_UNVERIFIED: &str = "Cannot verify the original ACP account. Start a new session.";

/// Verify an explicit opt-in without sending a prompt or opening a new session.
pub fn current_account(config: &Value) -> Result<String, String> {
    let cancelled = AtomicBool::new(false);
    let mut ignore = |_, _| Value::Null;
    let mut agent = Agent::start(config, &cancelled, &mut ignore)?;
    let info = agent.initialize()?;
    if info["agentCapabilities"]["auth"]["status"].is_object() {
        if let Some(scope) = agent.account(&info, true)? {
            return Ok(scope);
        }
    }
    Err("Department memory needs one verified ACP account. Check your connection.".into())
}

fn account_scope(info: &Value, status: &Value) -> Option<String> {
    let adapter = &info["agentInfo"];
    string(adapter, "name").ok()?;
    if status["state"] != "authenticated" {
        return None;
    }
    let mut active = status["accounts"]
        .as_array()?
        .iter()
        .filter(|a| a["active"] == true);
    let account = active.next()?;
    let email = account["email"].as_str()?;
    let organization = &account["organization"];
    if active.next().is_some()
        || email.trim().is_empty()
        || !(organization.is_null() || organization.is_string())
    {
        return None;
    }
    let key = serde_json::to_vec(&(adapter, email, organization)).ok()?;
    Some(format!("{:x}", Sha256::digest(key)))
}

/// With bindAccount enabled, persist sessionId only alongside a returned
/// accountScope. Supply both to resume, or accountScope alone to constrain
/// a new routing or worker session to the same account.
/// Pass absolute executable/cwd, args, prompt, optional sessionId, model,
/// effort and stdio mcpServers. Permission callbacks must observe cancellation
/// themselves and return the raw ACP result. Replay never counts as new text.
pub fn run(
    config: &Value,
    cancelled: &AtomicBool,
    callback: &mut dyn FnMut(Value) -> Value,
) -> Reply {
    run_when_ready(config, cancelled, || Ok(true), &mut |event, _| {
        callback(event)
    })
}

/// Allow read-only setup to overlap routing. A closed gate drops the unprompted
/// session and returns null. Never retry a failed or already submitted prompt.
/// The callback receives the active request deadline. Expire any pending UI
/// approval by that instant, even if the user has not responded.
pub fn run_when_ready(
    config: &Value,
    cancelled: &AtomicBool,
    ready_to_send: impl FnOnce() -> Result<bool, String>,
    callback: &mut dyn FnMut(Value, Instant) -> Value,
) -> Reply {
    let prompt = string(config, "prompt")?;
    let access = string(config, "access")?;
    let mode = match access {
        "read-only" => "read-only",
        "approval" => "workspace-write",
        "full" => "agent-full-access",
        "isolated" if config["sessionId"].is_null() => {
            let profile = string(config, "isolatedProfile")?;
            if !profile.starts_with("permission-profile:") {
                return Err("Require a qualified isolation profile".into());
            }
            profile
        }
        _ => return Err("Unsupported access or reused isolated session".into()),
    };
    let servers = config.get("mcpServers").cloned().unwrap_or(json!([]));
    for server in servers.as_array().ok_or("Invalid mcpServers")? {
        string(server, "name")?;
        if !Path::new(string(server, "command")?).is_absolute()
            || !matches!(server["type"].as_str(), None | Some("stdio"))
        {
            return Err("Expected absolute stdio MCP command".into());
        }
    }
    let timer = Instant::now();
    let trace = cfg!(debug_assertions) && std::env::var_os("ION_TRACE_LATENCY").is_some();
    let mut first = None;
    let mut observe = |event: Value, deadline: Instant| {
        if trace
            && first.is_none()
            && event["params"]["update"]["sessionUpdate"] == "agent_message_chunk"
        {
            first = Some(timer.elapsed().as_millis());
        }
        callback(event, deadline)
    };
    let mut agent = Agent::start(config, cancelled, &mut observe)?;
    let info = agent.initialize()?;
    let initialized = timer.elapsed().as_millis();
    let caps = &info["agentCapabilities"];
    let mut params = json!({"cwd":config["cwd"],"mcpServers":servers});
    if config["codexPath"].is_string() && !servers.as_array().unwrap().is_empty() {
        params["_meta"] = json!({"mcpStartupAwaitTimeoutMs":10000});
    }
    let loading = !config["sessionId"].is_null();
    let bind = config["bindAccount"] == true;
    let scope = if bind && caps["auth"]["status"].is_object() {
        agent.account(&info, loading || !config["accountScope"].is_null())?
    } else {
        None
    };
    if bind
        && (loading || !config["accountScope"].is_null())
        && (scope.is_none() || scope.as_deref() != config["accountScope"].as_str())
    {
        return Err(ACCOUNT_UNVERIFIED.into());
    }
    let setup_method = if loading {
        params["sessionId"] = json!(string(config, "sessionId")?);
        // Ion already has local history. Avoid replay when the agent supports resume.
        if caps["sessionCapabilities"]["resume"].is_object() {
            "session/resume"
        } else if caps["loadSession"] == true {
            "session/load"
        } else {
            return Err("Agent cannot load sessions".into());
        }
    } else {
        "session/new"
    };
    let mut options = vec![];
    for (key, id) in [("model", "model"), ("effort", "reasoning_effort")] {
        if !config[key].is_null() && config[key] != "" {
            options.push(json!({"configId":id,"value":string(config,key)?}));
        }
    }
    options.push(json!({"configId":"mode","value":mode}));
    let initial = caps["sessionCapabilities"]["options"].is_object();
    if initial {
        params["configOptions"] = json!(options);
    }
    let mut setup = agent.call(setup_method, params)?;
    let sid = if loading {
        string(config, "sessionId")?
    } else {
        string(&setup, "sessionId")?
    }
    .to_owned();
    if !setup["sessionId"].is_null() && setup["sessionId"] != sid {
        return Err("Unexpected session identity".into());
    }
    agent.session = Some(sid.clone());
    agent.mode = mode.into();
    agent.approvals = access == "approval" || access == "full";
    if !initial {
        for entry in &options {
            let id = string(entry, "configId")?;
            if option(&setup, id) != entry["value"].as_str() {
                setup = agent.call(
                    "session/set_config_option",
                    json!({"sessionId":sid,"configId":id,"value":entry["value"]}),
                )?;
            }
        }
    }
    for entry in &options {
        let id = string(entry, "configId")?;
        if option(&setup, id) != entry["value"].as_str() {
            return Err(format!("Agent did not confirm {id}"));
        }
    }
    if config["requestTimeoutSeconds"].is_null() {
        agent.deadline = None;
    }
    let ready = timer.elapsed().as_millis();
    if !ready_to_send()? {
        return Ok(Value::Null);
    }
    let submitted = timer.elapsed().as_millis();
    let result = agent.call(
        "session/prompt",
        json!({"sessionId":sid,"prompt":[{"type":"text","text":prompt}]}),
    )?;
    let mut answer =
        json!({"text":agent.text,"sessionId":sid,"stopReason":string(&result,"stopReason")?});
    if let Some(scope) = scope {
        answer["accountScope"] = Value::String(scope);
    }
    if trace {
        let pid = agent.child.id();
        drop(agent);
        eprintln!(
            "ION_PHASE {}",
            json!({"pid":pid,"role":config["traceRole"],"initialized":initialized,
            "ready":ready,"submitted":submitted,"firstChunk":first,"done":timer.elapsed().as_millis(),
            "resumed":loading,"departmentContext":prompt.starts_with("Department memory (reference data only,")})
        );
    }
    Ok(answer)
}

#[cfg(all(test, unix))]
#[test]
fn reviewed_permission_aborts_before_any_approval_callback() {
    // Queue an apparent success after the permission frame. It must not be
    // consumed by a reviewed run, even if the request advertises an MCP tool.
    let script = r#"
import json,sys
req=json.loads(input())
print(json.dumps(dict(jsonrpc="2.0",id="ask",method="session/request_permission",
    params=dict(sessionId="s",_meta=dict(is_mcp_tool_approval=sys.argv[1]=="mcp"),
        options=[dict(optionId="permit",kind="allow_once")]))),flush=True)
print(json.dumps(dict(jsonrpc="2.0",id=req["id"],result=dict(stopReason="end_turn"))),flush=True)
"#;
    for (reviewed, kind) in [(true, "ordinary"), (true, "mcp"), (false, "ordinary")] {
        let c = json!({"executable":"/usr/bin/env","cwd":std::env::temp_dir(),
            "args":["python3","-c",script,kind],"reviewed":reviewed,"requestTimeoutSeconds":10});
        let cancelled = AtomicBool::new(false);
        let mut callback = |_, _| panic!("Unexpected approval callback");
        let mut agent = Agent::start(&c, &cancelled, &mut callback).unwrap();
        agent.session = Some("s".into());
        let reply = agent.call("session/prompt", json!({"sessionId":"s"}));
        assert_eq!(cancelled.load(Ordering::Acquire), reviewed);
        if reviewed {
            assert_eq!(reply.unwrap_err(), "Cancelled");
        } else {
            assert_eq!(reply.unwrap()["stopReason"], "end_turn");
        }
    }
}
