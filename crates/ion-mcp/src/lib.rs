//! Assignment-local MCP stdio bridge for Unix desktops.
use serde_json::{Value, json};
use std::{
    fs::{self, DirBuilder},
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::{
        fs::DirBuilderExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
use uuid::Uuid;

const MAX: usize = 4 * 1024 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const SOCKET: &str = "ION_MCP_SOCKET";
const TOKEN: &str = "ION_MCP_TOKEN";

pub struct Binding {
    socket: PathBuf,
    entry: Value,
    tools: Arc<[Value]>,
    revoked: Arc<AtomicBool>,
    on_revoke: Option<Box<dyn FnOnce() + Send>>,
    listener: Option<thread::JoinHandle<()>>,
}

impl Binding {
    pub fn new(
        executable: &Path,
        tools: Vec<Value>,
        handler: impl Fn(&str, Value, &AtomicBool) -> Result<Value, String> + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let command = executable.to_str().ok_or("Invalid MCP executable path")?;
        if !executable.is_absolute() {
            return Err("Expected absolute MCP executable path".into());
        }
        let dir = Path::new("/tmp").join(format!("ion-{}", Uuid::new_v4()));
        DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|e| e.to_string())?;
        let socket = dir.join("mcp");
        let token = Uuid::new_v4().to_string();
        let server = format!("ion_{}", Uuid::new_v4().simple());
        let tools: Arc<[Value]> = tools.into();
        let revoked = Arc::new(AtomicBool::new(false));
        let mut binding = Self {
            listener: None,
            tools: tools.clone(),
            entry: json!({"name":server,"command":command,"args":["--ion-mcp"],
                "env":[{"name":SOCKET,"value":socket},{"name":TOKEN,"value":token}]}),
            socket,
            revoked: revoked.clone(),
            on_revoke: None,
        };
        let listener = UnixListener::bind(&binding.socket).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        // Serialize requests per assignment so stalled clients cannot create unbounded workers.
        binding.listener = Some(
            thread::Builder::new()
                .name("ion-mcp".into())
                .spawn(move || {
                    while !revoked.load(Ordering::Acquire) {
                        match listener.accept() {
                            Ok((mut stream, _)) => {
                                let _ = serve(&mut stream, &token, &tools, &revoked, &handler);
                            }
                            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                                thread::sleep(Duration::from_millis(20))
                            }
                            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                            Err(_) => break,
                        }
                    }
                })
                .map_err(|e| e.to_string())?,
        );
        Ok(binding)
    }

    pub fn server(&self) -> Value {
        self.entry.clone()
    }

    /// Interrupt a running handler before waiting for its listener to exit.
    pub fn on_revoke(&mut self, interrupt: impl FnOnce() + Send + 'static) {
        self.on_revoke = Some(Box::new(interrupt));
    }

    pub fn allows(&self, server: &str, tool: &str) -> bool {
        self.entry["name"] == server && registered(&self.tools, tool).is_some()
    }
}

fn registered<'a>(tools: &'a [Value], name: &str) -> Option<&'a Value> {
    tools.iter().find(|tool| tool["name"] == name)
}

impl Drop for Binding {
    fn drop(&mut self) {
        self.revoked.store(true, Ordering::Release);
        if let Some(interrupt) = self.on_revoke.take() {
            interrupt();
        }
        let _ = fs::remove_file(&self.socket);
        let _ = fs::remove_dir(self.socket.parent().unwrap());
        if let Some(listener) = self.listener.take() {
            let _ = listener.join();
        }
    }
}

fn frame(reader: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut line = Vec::new();
    if reader.take(MAX as u64 + 1).read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }
    if line.len() > MAX || line.last() != Some(&b'\n') {
        return Err(io::Error::other("Invalid MCP frame length"));
    }
    Ok(Some(serde_json::from_slice(&line)?))
}

fn send(out: &mut impl Write, value: &Value) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(value)?;
    if bytes.len() >= MAX {
        return Err(io::Error::other("MCP response too large"));
    }
    bytes.push(b'\n');
    out.write_all(&bytes)?;
    out.flush()
}

fn serve(
    stream: &mut UnixStream,
    token: &str,
    tools: &[Value],
    revoked: &AtomicBool,
    handler: &impl Fn(&str, Value, &AtomicBool) -> Result<Value, String>,
) -> io::Result<()> {
    // macOS inherits O_NONBLOCK from the listener. Bound frame I/O with the
    // socket timeouts even when the peer has not finished its first write.
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let Some(mut envelope) = frame(&mut BufReader::new(&mut *stream))? else {
        return Ok(());
    };
    if envelope["token"] != token || revoked.load(Ordering::Acquire) {
        return Ok(());
    }
    let Some(req) = envelope.get_mut("request").map(Value::take) else {
        return Ok(());
    };
    let id = &req["id"];
    let error = |code, message: &str| json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}});
    if req["jsonrpc"] != "2.0" || !(id.is_string() || id.is_i64() || id.is_u64()) {
        return send(stream, &error(-32600, "Invalid request"));
    }
    let params = &req["params"];
    let result = match req["method"].as_str() {
        Some("initialize") => {
            let version = params["protocolVersion"]
                .as_str()
                .filter(|v| {
                    matches!(
                        *v,
                        "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25"
                    )
                })
                .unwrap_or("2025-11-25");
            json!({"protocolVersion":version,"capabilities":{"tools":{}},
                "serverInfo":{"name":"ion","version":env!("CARGO_PKG_VERSION")}})
        }
        Some("ping") => json!({}),
        Some("tools/list") => json!({"tools":tools}),
        Some("tools/call") => {
            let Some(name) = params["name"].as_str() else {
                return send(stream, &error(-32602, "Missing tool name"));
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let (Some(fields), Some(tool)) = (args.as_object(), registered(tools, name)) else {
                return send(stream, &error(-32602, "Unknown tool or invalid arguments"));
            };
            let schema = &tool["inputSchema"];
            if schema["additionalProperties"] == false
                && fields.keys().any(|k| schema["properties"].get(k).is_none())
            {
                return send(stream, &error(-32602, "Unknown tool or invalid arguments"));
            }
            if revoked.load(Ordering::Acquire) {
                return Ok(());
            }
            let (text, failed) = match handler(name, args, revoked) {
                Ok(Value::String(s)) => (s, false),
                Ok(value) => (value.to_string(), false),
                Err(message) => (message, true),
            };
            json!({"content":[{"type":"text","text":text}],"isError":failed})
        }
        _ => return send(stream, &error(-32601, "Method not found")),
    };
    if revoked.load(Ordering::Acquire) {
        return Ok(());
    }
    let reply = json!({"jsonrpc":"2.0","id":id,"result":result});
    if reply.to_string().len() >= MAX {
        return send(stream, &error(-32603, "MCP response too large"));
    }
    send(stream, &reply)
}

fn bridge(
    input: &mut impl BufRead,
    output: &mut impl Write,
    socket: &Path,
    token: &str,
) -> io::Result<()> {
    while let Some(request) = frame(input)? {
        if request.get("id").is_none() {
            continue;
        }
        let mut stream = UnixStream::connect(socket)?;
        stream.set_write_timeout(Some(IO_TIMEOUT))?;
        stream.set_read_timeout(Some(Duration::from_secs(1800)))?;
        send(&mut stream, &json!({"token":token,"request":request}))?;
        let reply = frame(&mut BufReader::new(stream))?
            .ok_or_else(|| io::Error::other("MCP binding closed"))?;
        send(output, &reply)?;
    }
    Ok(())
}

pub fn stdio() -> Result<(), String> {
    let socket = std::env::var(SOCKET).map_err(|_| "Missing MCP socket")?;
    let token = std::env::var(TOKEN).map_err(|_| "Missing MCP token")?;
    bridge(
        &mut io::stdin().lock(),
        &mut io::stdout().lock(),
        Path::new(&socket),
        &token,
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::PermissionsExt, sync::atomic::AtomicUsize};

    #[test]
    fn assignment_bridge() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let tool = json!({"name":"echo","inputSchema":{"type":"object",
            "additionalProperties":false,"properties":{"value":{},"fail":{}}}});
        let binding = Binding::new(
            Path::new("/bin/ion"),
            vec![tool.clone()],
            move |name, args, _| {
                assert_eq!(name, "echo");
                counter.fetch_add(1, Ordering::Relaxed);
                if args["fail"] == true {
                    Err("denied".into())
                } else {
                    Ok(args)
                }
            },
        )
        .unwrap();
        let entry = binding.server();
        let server = entry["name"].as_str().unwrap();
        let suffix = server.strip_prefix("ion_").unwrap();
        assert_eq!(suffix.len(), 32);
        assert!(suffix.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(binding.allows(server, "echo"));
        assert!(!binding.allows(server, "echo_extra"));
        assert!(!binding.allows("ion", "echo"));
        let other = Binding::new(Path::new("/bin/ion"), vec![tool.clone()], |_, args, _| {
            Ok(args)
        })
        .unwrap();
        assert!(!other.allows(server, "echo"));
        assert_eq!(entry["args"], json!(["--ion-mcp"]));
        assert_eq!(entry["env"][0]["name"], SOCKET);
        assert_eq!(entry["env"][1]["name"], TOKEN);
        let socket = Path::new(entry["env"][0]["value"].as_str().unwrap());
        let token = entry["env"][1]["value"].as_str().unwrap();
        assert_eq!(
            socket
                .parent()
                .unwrap()
                .metadata()
                .unwrap()
                .permissions()
                .mode()
                & 0o077,
            0
        );
        let input = br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":1,"method":"ping"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"other"}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"echo","arguments":42}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"echo","arguments":{"fail":true}}}
{"jsonrpc":"2.0","id":"ok","method":"tools/call","params":{"name":"echo","arguments":{"value":7}}}
{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"echo","arguments":{"value":7,"operationId":"dispatch-1"}}}
"#;
        let mut output = vec![];
        bridge(&mut &input[..], &mut output, socket, token).unwrap();
        let replies: Vec<Value> = output
            .lines()
            .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
            .collect();
        assert_eq!(replies.len(), 8);
        assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(replies[1]["result"], json!({}));
        assert_eq!(replies[2]["result"]["tools"], json!([tool]));
        assert_eq!(replies[3]["error"]["code"], -32602);
        assert_eq!(replies[4]["error"]["code"], -32602);
        assert_eq!(replies[5]["result"]["isError"], true);
        assert_eq!(replies[6]["id"], "ok");
        assert_eq!(replies[6]["result"]["content"][0]["text"], r#"{"value":7}"#);
        assert_eq!(replies[7]["error"]["code"], -32602);
        let call = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"echo\"}}\n";
        assert!(bridge(&mut &call[..], &mut vec![], socket, "wrong").is_err());
        drop(binding);
        assert!(!socket.parent().unwrap().exists());
        assert!(bridge(&mut &call[..], &mut vec![], socket, token).is_err());
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn accepted_socket_waits_for_a_split_frame() {
        let binding = Binding::new(Path::new("/bin/ion"), vec![], |_, _, _| {
            panic!("Ping cannot invoke tools")
        })
        .unwrap();
        let mut client = UnixStream::connect(&binding.socket).unwrap();
        client.set_read_timeout(Some(IO_TIMEOUT)).unwrap();
        let request = json!({"token":binding.entry["env"][1]["value"],
            "request":{"jsonrpc":"2.0","id":9,"method":"ping"}});
        let bytes = request.to_string();
        // Let the nonblocking listener accept before the sender supplies the
        // first byte, then delay the newline so a partial read must also wait.
        thread::sleep(Duration::from_millis(100));
        client.write_all(bytes.as_bytes()).unwrap();
        thread::sleep(Duration::from_millis(100));
        client.write_all(b"\n").unwrap();
        let reply = frame(&mut BufReader::new(client)).unwrap().unwrap();
        assert_eq!(reply, json!({"jsonrpc":"2.0","id":9,"result":{}}));
    }

    #[test]
    fn rejects_incomplete_and_oversized_frames() {
        assert!(frame(&mut &b"{}"[..]).is_err());
        assert!(frame(&mut &vec![b' '; MAX + 1][..]).is_err());
    }
}
