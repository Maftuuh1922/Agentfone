use serde_json::{json, Value};
use std::io::{self, BufRead, Read, Write};
mod strict;
const LIMIT: usize = 10 * 1024 * 1024;
fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
fn dispatch(req: Value) -> Option<Value> {
    let method = req["method"].as_str();
    let id = &req["id"];
    if req.as_object().is_some_and(|o| {
        o.keys()
            .any(|k| !matches!(k.as_str(), "jsonrpc" | "method" | "params" | "id"))
    }) || req["jsonrpc"] != "2.0"
        || method.is_none()
        || (req.get("id").is_some() && !(id.is_string() || id.is_i64() || id.is_u64()))
    {
        return Some(error(&Value::Null, -32600, "Invalid request"));
    }
    if id.is_null() {
        return None;
    }
    let empty = json!({});
    let params = req.get("params").unwrap_or(&empty);
    let invalid = || Some(error(id, -32602, "Invalid params"));
    if !params.is_object() {
        return invalid();
    }
    let result = match method? {
        "initialize" => {
            let version = match params["protocolVersion"].as_str() {
                Some(v @ ("2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25")) => v,
                Some(_) => "2025-11-25",
                None => return invalid(),
            };
            json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"gawai-native-mcp","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":TOOLS.iter().map(schema).collect::<Vec<_>>()}),
        "tools/call" => {
            let Some(cmd) = command(params) else {
                return invalid();
            };
            match exchange(&cmd)
                .map_err(|e| format!("mcp.sock: {e}"))
                .and_then(|v| content(&cmd, v))
            {
                Ok(block) => json!({"isError":false,"content":[block]}),
                Err(text) => json!({"isError":true,"content":[{"type":"text","text":text}]}),
            }
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        if input
            .by_ref()
            .take((LIMIT + 1) as u64)
            .read_until(b'\n', &mut line)?
            == 0
        {
            break;
        }
        let reply = if line.len() > LIMIT || !line.ends_with(b"\n") {
            if !line.ends_with(b"\n") {
                input.skip_until(b'\n')?;
            }
            Some(error(&Value::Null, -32700, "Invalid frame"))
        } else {
            match strict::parse(&line) {
                Ok(req) => dispatch(req),
                Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
            }
        };
        if let Some(msg) = reply {
            serde_json::to_writer(&mut output, &msg)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}
type Field = (&'static str, u64, u64);
struct Tool(&'static str, &'static str, &'static [Field]);
const TOOLS: &[Tool] = &[
    Tool("status", "Read guest boot and focus via serial", &[]),
    Tool("screenshot", "Capture guest screen as PNG", &[]),
    Tool("home", "Open Home", &[]),
    Tool("back", "Press Back", &[]),
    Tool("wake", "Wake the guest", &[]),
    Tool("settings", "Open Settings", &[]),
    Tool(
        "tap",
        "Tap guest pixel (x,y)",
        &[("x", 0, 1023), ("y", 0, 767)],
    ),
    Tool(
        "swipe",
        "Swipe between guest pixels over ms milliseconds",
        &[
            ("x1", 0, 1023),
            ("y1", 0, 767),
            ("x2", 0, 1023),
            ("y2", 0, 767),
            ("ms", 50, 2000),
        ],
    ),
];
fn schema(Tool(name, desc, fields): &Tool) -> Value {
    let mut props = json!({});
    let mut required = Vec::new();
    for &(key, min, max) in *fields {
        required.push(key);
        props[key] = json!({"type":"integer","minimum":min,"maximum":max});
    }
    json!({"name":format!("native_{name}"),"description":desc,"inputSchema":{"type":"object","properties":props,"required":required,"additionalProperties":false}})
}
fn command(params: &Value) -> Option<String> {
    if params
        .as_object()?
        .keys()
        .any(|k| !matches!(k.as_str(), "name" | "arguments" | "_meta"))
    {
        return None;
    }
    let name = params["name"].as_str()?.strip_prefix("native_")?;
    let tool = TOOLS.iter().find(|t| t.0 == name)?;
    let empty = json!({});
    let args = params.get("arguments").unwrap_or(&empty).as_object()?;
    if args.len() != tool.2.len() {
        return None;
    }
    let mut cmd = tool.0.to_owned();
    for &(key, min, max) in tool.2 {
        let n = args.get(key)?.as_u64()?;
        if !(min..=max).contains(&n) {
            return None;
        }
        cmd.push_str(&format!(" {n}"));
    }
    cmd.push('\n');
    Some(cmd)
}
use socket2::{Domain, SockAddr, Socket, Type};
use std::{
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::PathBuf,
    time::{Duration, Instant},
};
fn exchange(cmd: &str) -> io::Result<Value> {
    let end = Instant::now() + Duration::from_secs(50);
    let remaining = || {
        end.checked_duration_since(Instant::now())
            .filter(|t| !t.is_zero())
            .ok_or(io::ErrorKind::TimedOut)
    };
    let path = PathBuf::from(std::env::var_os("HOME").ok_or(io::Error::other("HOME missing"))?)
        .join("Library/Application Support/Gawai/native/lineage/mcp.sock");
    let meta = std::fs::symlink_metadata(&path)?;
    // SAFETY: geteuid takes no arguments and cannot fail.
    let uid = unsafe { libc::geteuid() };
    if !meta.file_type().is_socket() || meta.uid() != uid || meta.mode() & 0o7777 != 0o600 {
        return Err(io::Error::other("expected own Unix socket mode 0600"));
    }
    let mut socket = Socket::new(Domain::UNIX, Type::STREAM, None)?;
    socket.connect_timeout(&SockAddr::unix(&path)?, remaining()?)?;
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        let (mut peer, mut group) = (0, 0);
        // SAFETY: socket is live and both output pointers are valid.
        if unsafe { libc::getpeereid(socket.as_raw_fd(), &mut peer, &mut group) } != 0
            || peer != uid
        {
            return Err(io::Error::other("untrusted peer"));
        }
    }
    socket.set_write_timeout(Some(remaining()?))?;
    socket.write_all(cmd.as_bytes())?;
    let mut line = Vec::new();
    let mut buf = [0u8; 16384];
    loop {
        socket.set_read_timeout(Some(remaining()?))?;
        let n = socket.read(&mut buf)?;
        if n == 0 || line.len() + n > LIMIT {
            return Err(io::Error::other("incomplete or oversized response"));
        }
        line.extend_from_slice(&buf[..n]);
        if buf[..n].contains(&b'\n') {
            if !line.ends_with(b"\n") {
                return Err(io::Error::other("trailing data"));
            }
            return Ok(strict::parse(&line)?);
        }
    }
}
fn content(cmd: &str, v: Value) -> Result<Value, String> {
    if v["ok"] != true {
        return Err(v["error"]
            .as_str()
            .unwrap_or("Invalid guest reply")
            .to_owned());
    }
    let fields = v.as_object().unwrap().len();
    match cmd {
        "status\n" => {
            if fields != 3 || !v["boot"].is_boolean() || !v["focus"].is_string() {
                return Err("Invalid status".into());
            }
        }
        "screenshot\n" => {
            use base64::{engine::general_purpose::STANDARD, Engine};
            let data = v["png"].as_str().ok_or("Missing PNG")?;
            let bytes = STANDARD.decode(data).map_err(|_| "Invalid base64")?;
            if fields != 2
                || bytes.len() < 57
                || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
                || !bytes.ends_with(b"\0\0\0\0IEND\xaeB`\x82")
            {
                return Err("Invalid PNG framing".into());
            }
            return Ok(json!({"type":"image","mimeType":"image/png","data":data}));
        }
        _ if fields != 1 => return Err("Invalid ACK".into()),
        _ => {}
    }
    Ok(json!({"type":"text","text":v.to_string()}))
}
