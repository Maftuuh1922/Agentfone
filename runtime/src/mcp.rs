//! Model Context Protocol over stdio. See docs/mcp-design.md.
//!
//! Serves the stateless revision and, after `initialize`, the older handshake
//! revisions. One headless phone per process; requests run in order.
use serde_json::{json, Map, Value};
use std::io::{self, BufRead, Read, Write};

const MODERN: &str = "2026-07-28";
const LEGACY: [&str; 2] = ["2025-11-25", "2025-06-18"];
const META: &str = "io.modelcontextprotocol/";
const MAX_LINE: u64 = 1 << 20;
const PARSE: i64 = -32700;
const REQUEST: i64 = -32600;
const METHOD: i64 = -32601;
const PARAMS: i64 = -32602;
const VERSION: i64 = -32022;

/// `bounds` is [x, y, width, height] in framebuffer pixels.
#[derive(Clone)]
pub struct View {
    pub class: String,
    pub id: Option<String>,
    pub text: String,
    pub bounds: [usize; 4],
    pub clickable: bool,
    pub long_clickable: bool,
    pub scrollable: bool,
    pub enabled: bool,
    pub focused: bool,
    pub children: Vec<View>,
}
impl View {
    /// The view alone, without its children.
    fn json(&self) -> Value {
        let [x, y, width, height] = self.bounds;
        json!({
            "class": self.class,
            "id": self.id,
            "text": self.text,
            "bounds": {"x": x, "y": y, "width": width, "height": height},
            "clickable": self.clickable,
            "long_clickable": self.long_clickable,
            "scrollable": self.scrollable,
            "enabled": self.enabled,
            "focused": self.focused,
        })
    }
    fn tree(&self) -> Value {
        let mut view = self.json();
        view["children"] = self.children.iter().map(View::tree).collect();
        view
    }
}
pub struct Listing {
    pub package: String,
    pub label: String,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Key {
    Back,
    Home,
    Enter,
    Backspace,
}
const KEYS: [(&str, Key); 4] = [
    ("back", Key::Back),
    ("home", Key::Home),
    ("enter", Key::Enter),
    ("backspace", Key::Backspace),
];
pub enum Failure {
    /// Nothing changed, for the reason given.
    Refused(String),
    /// The app reached something the runtime does not support and is gone.
    Stopped,
}
pub trait Phone {
    fn apps(&self) -> Result<Vec<Listing>, Failure>;
    fn launch(&mut self, package: &str) -> Result<(), Failure>;
    /// Package name of the app on screen, or None on the home screen.
    fn foreground(&self) -> Option<String>;
    fn focused(&self) -> Option<View>;
    /// Root views, with the topmost last.
    fn views(&self) -> Result<Vec<View>, Failure>;
    /// Returns the clickable view that was hit, as it was before the tap.
    fn tap(&mut self, x: usize, y: usize) -> Result<Option<View>, Failure>;
    /// UTF-8 text, including a newline. Control characters other than newline are rejected.
    fn type_text(&mut self, text: &str) -> Result<(), Failure>;
    fn press(&mut self, key: Key) -> Result<(), Failure>;
    fn swipe(&mut self, from: [usize; 2], to: [usize; 2], ms: u32) -> Result<(), Failure>;
    /// Returns pixels moved and pixels still available in that direction.
    fn scroll(
        &mut self,
        direction: &str,
        amount: usize,
        at: [usize; 2],
    ) -> Result<(usize, usize), Failure>;
    fn long_press(&mut self, at: [usize; 2], ms: u32) -> Result<(Option<View>, bool), Failure>;
    fn png(&self) -> Result<Vec<u8>, Failure>;
    /// Called before an action when effects are being recorded.
    fn begin(&mut self) {}
    /// Deliver a new location fix to listeners on the open app.
    fn note_location(&mut self) {}
    /// Effects of the action that just finished. None when tracing is off.
    fn finish(&mut self, _crash: Option<String>) -> Option<Value> {
        None
    }
    fn explain(&self) -> Result<Value, Failure> {
        Err(Failure::Refused("No action has been recorded.".into()))
    }
    fn timeline(&self) -> Result<Value, Failure> {
        Err(Failure::Refused("No timeline is being recorded.".into()))
    }
    fn rewind(&mut self, _step: usize) -> Result<Value, Failure> {
        Err(Failure::Refused("Rewind needs deterministic mode.".into()))
    }
    fn rewind_to_crash(&mut self) -> Result<Value, Failure> {
        Err(Failure::Refused("No crash has been recorded.".into()))
    }
    fn start_phone(
        &mut self,
        _engine: &str,
        _deterministic: bool,
        _seed: u64,
    ) -> Result<Value, Failure> {
        Err(Failure::Refused("phone_start is not available.".into()))
    }
    fn stop_phone(&mut self) -> Result<Value, Failure> {
        Err(Failure::Refused("phone_stop is not available.".into()))
    }
    fn status(&self) -> Result<Value, Failure> {
        Err(Failure::Refused("phone_status is not available.".into()))
    }
    fn reset_phone(&mut self) -> Result<Value, Failure> {
        Err(Failure::Refused("phone_reset is not available.".into()))
    }
    fn snapshot_save(&mut self, _name: &str) -> Result<Value, Failure> {
        Err(Failure::Refused("snapshot_save is not available.".into()))
    }
    fn snapshot_restore(&mut self, _name: &str) -> Result<Value, Failure> {
        Err(Failure::Refused(
            "snapshot_restore is not available.".into(),
        ))
    }
    fn install_apk(&mut self, _path: &str) -> Result<Value, Failure> {
        Err(Failure::Refused("install_apk is not available.".into()))
    }
    fn uninstall_app(&mut self, _package: &str) -> Result<Value, Failure> {
        Err(Failure::Refused("uninstall_app is not available.".into()))
    }
    fn stop_app(&mut self) -> Result<Value, Failure> {
        Err(Failure::Refused("stop_app is not available.".into()))
    }
    fn reload(&mut self, _keep_state: bool) -> Result<Value, Failure> {
        Err(Failure::Refused("reload is not available.".into()))
    }
    fn logs(&self) -> Result<Value, Failure> {
        Err(Failure::Refused("logs is not available.".into()))
    }
    fn tap_element(&mut self, _id: Option<&str>, _text: Option<&str>) -> Result<Value, Failure> {
        Err(Failure::Refused("tap_element is not available.".into()))
    }
    fn wait_for(
        &mut self,
        _id: Option<&str>,
        _text: Option<&str>,
        _timeout_ms: u64,
    ) -> Result<Value, Failure> {
        Err(Failure::Refused("wait_for is not available.".into()))
    }
    fn build_and_run(&mut self, _project: &str) -> Result<Value, Failure> {
        Err(Failure::Refused("build_and_run is not available.".into()))
    }
    fn record_step(&mut self, _tool: &str, _arguments: &Map<String, Value>) {}
}

struct Fault(i64, String, Option<Value>);
fn fault(code: i64, message: impl Into<String>) -> Fault {
    Fault(code, message.into(), None)
}
struct Server<P> {
    phone: P,
    legacy: bool,
    recording: bool,
    tape: Vec<Value>,
}

pub fn serve(phone: impl Phone, mut input: impl BufRead, mut out: impl Write) -> io::Result<()> {
    let mut server = Server {
        phone,
        legacy: false,
        recording: false,
        tape: Vec::new(),
    };
    let mut line = Vec::new();
    loop {
        line.clear();
        input
            .by_ref()
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)?;
        if line.is_empty() {
            return Ok(());
        }
        // There is no way to find the next message in an oversized one.
        if line.len() as u64 > MAX_LINE {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if line.trim_ascii().is_empty() {
            continue;
        }
        if let Some(reply) = server.handle(&line) {
            serde_json::to_writer(&mut out, &reply)?;
            out.write_all(b"\n")?;
            out.flush()?;
        }
    }
}

impl<P: Phone> Server<P> {
    fn handle(&mut self, line: &[u8]) -> Option<Value> {
        let (id, result) = match serde_json::from_slice::<Value>(line) {
            Err(_) => (Value::Null, Err(fault(PARSE, "Parse error"))),
            Ok(message) => {
                let id = message.get("id").cloned();
                let method = message.get("method").and_then(Value::as_str);
                let valid = message.get("jsonrpc") == Some(&json!("2.0"));
                match (id, method) {
                    // Nothing runs concurrently, so a cancellation is late.
                    (None, Some(_)) if valid => return None,
                    (Some(id), Some(method))
                        if valid && (id.is_string() || id.is_i64() || id.is_u64()) =>
                    {
                        let none = Map::new();
                        let result = match message.get("params") {
                            None => self.call(method, &none),
                            Some(Value::Object(params)) => self.call(method, params),
                            Some(_) => Err(fault(PARAMS, "params must be an object")),
                        };
                        (id, result)
                    }
                    _ => (Value::Null, Err(fault(REQUEST, "Invalid request"))),
                }
            }
        };
        Some(match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(Fault(code, message, data)) => {
                let mut error = json!({"code": code, "message": message});
                if let Some(data) = data {
                    error["data"] = data;
                }
                // JSON-RPC uses null for an unreadable id; MCP leaves it out.
                if id.is_null() {
                    json!({"jsonrpc": "2.0", "error": error})
                } else {
                    json!({"jsonrpc": "2.0", "id": id, "error": error})
                }
            }
        })
    }

    fn call(&mut self, method: &str, params: &Map<String, Value>) -> Result<Value, Fault> {
        let meta = |key: &str| params.get("_meta")?.get(format!("{META}{key}"));
        let modern = match meta("protocolVersion") {
            Some(Value::String(v)) if v == MODERN => {
                if !meta("clientCapabilities").is_some_and(Value::is_object) {
                    return Err(fault(PARAMS, "Missing clientCapabilities in _meta"));
                }
                true
            }
            Some(Value::String(v)) => {
                let data = json!({"supported": [MODERN], "requested": v});
                let message = "Unsupported protocol version".into();
                return Err(Fault(VERSION, message, Some(data)));
            }
            Some(_) => return Err(fault(PARAMS, "protocolVersion must be a string")),
            None => false,
        };
        if !modern {
            match method {
                "initialize" => return self.initialize(params),
                "ping" => return Ok(json!({})),
                _ if self.legacy => {}
                _ => return Err(fault(PARAMS, "Missing protocolVersion in _meta")),
            }
        }
        let mut result = match method {
            "server/discover" if modern => json!({
                "supportedVersions": [MODERN],
                "capabilities": {"tools": {}},
                "instructions": INSTRUCTIONS,
            }),
            "tools/list" => json!({"tools": tools()}),
            "tools/call" => self.tool(params)?,
            _ => return Err(fault(METHOD, format!("Unknown method: {method}"))),
        };
        if modern {
            result["resultType"] = json!("complete");
            result["_meta"] = json!({format!("{META}serverInfo"): info()});
            if method != "tools/call" {
                result["ttlMs"] = json!(3_600_000);
                result["cacheScope"] = json!("public");
            }
        }
        Ok(result)
    }

    fn initialize(&mut self, params: &Map<String, Value>) -> Result<Value, Fault> {
        let wanted = params.get("protocolVersion").and_then(Value::as_str);
        let wanted = wanted.ok_or_else(|| fault(PARAMS, "Missing protocolVersion"))?;
        let version = LEGACY.iter().find(|v| **v == wanted).unwrap_or(&LEGACY[0]);
        self.legacy = true;
        Ok(json!({
            "protocolVersion": version,
            "capabilities": {"tools": {}},
            "serverInfo": info(),
            "instructions": INSTRUCTIONS,
        }))
    }

    fn tool(&mut self, params: &Map<String, Value>) -> Result<Value, Fault> {
        let name = params.get("name").and_then(Value::as_str);
        let name = name.ok_or_else(|| fault(PARAMS, "Missing tool name"))?;
        let none = Map::new();
        let args = match params.get("arguments") {
            None => &none,
            Some(Value::Object(args)) => args,
            Some(_) => return Err(fault(PARAMS, "arguments must be an object")),
        };
        let allowed: &[&str] = match name {
            "list_apps"
            | "dump_ui"
            | "screenshot"
            | "explain_last_action"
            | "timeline"
            | "rewind_to_crash"
            | "phone_stop"
            | "phone_status"
            | "phone_reset"
            | "stop_app"
            | "logs" => &[],
            "launch_app" | "uninstall_app" => &["package"],
            "tap" => &["x", "y"],
            "type_text" => &["text"],
            "press_key" => &["key"],
            "swipe" => &["x1", "y1", "x2", "y2", "duration_ms"],
            "scroll" => &["direction", "amount", "x", "y"],
            "long_press" => &["x", "y", "id", "duration_ms"],
            "rewind" => &["step"],
            "phone_start" => &["engine", "deterministic", "seed"],
            "record" => &["action"],
            "replay" => &["actions"],
            "snapshot_save" | "snapshot_restore" => &["name"],
            "install_apk" => &["path"],
            "reload" => &["keep_state"],
            "tap_element" | "wait_for" => &["id", "text", "timeout_ms"],
            "build_and_run" => &["project"],
            "set_network" => &["state"],
            "set_location" => &["lat", "lon", "accuracy"],
            "play_route" => &["file", "speed"],
            "clear_location" => &[],
            _ => return Err(fault(PARAMS, format!("Unknown tool: {name}"))),
        };
        if let Some(extra) = args.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Ok(failed(&format!("Unknown argument: {extra}")));
        }
        if name == "record" {
            return Ok(self.record(args));
        }
        if name == "replay" {
            return Ok(self.replay(args));
        }
        let action = matches!(
            name,
            "launch_app"
                | "tap"
                | "type_text"
                | "press_key"
                | "swipe"
                | "scroll"
                | "long_press"
                | "tap_element"
                | "stop_app"
                | "reload"
                | "install_apk"
                | "uninstall_app"
                | "build_and_run"
                | "snapshot_restore"
                | "set_network"
                | "set_location"
                | "play_route"
                | "clear_location"
        );
        if action {
            self.phone.begin();
        }
        let outcome = self.run(name, args);
        Ok(match outcome {
            Ok(mut value) => {
                if action {
                    if let Some(effects) = self.phone.finish(None) {
                        value["structuredContent"]["effects"] = effects;
                        value["content"][0]["text"] = json!(value["structuredContent"].to_string());
                    }
                    self.phone.record_step(name, args);
                    if self.recording && replayable(name) {
                        self.tape.push(json!({"tool": name, "arguments": args}));
                    }
                }
                value
            }
            Err(Failure::Refused(reason)) => failed(&reason),
            Err(Failure::Stopped) => {
                let mut value = failed(STOPPED);
                if action {
                    if let Some(effects) = self.phone.finish(Some(STOPPED.into())) {
                        value["structuredContent"] = json!({"effects": effects});
                    }
                    self.phone.record_step(name, args);
                    if self.recording && replayable(name) {
                        self.tape.push(json!({"tool": name, "arguments": args}));
                    }
                }
                value
            }
        })
    }

    fn record(&mut self, args: &Map<String, Value>) -> Value {
        match args.get("action").and_then(Value::as_str) {
            Some("start") => {
                self.recording = true;
                self.tape.clear();
                structured(json!({"recording": true}))
            }
            Some("stop") => {
                self.recording = false;
                structured(json!({"recording": false, "actions": self.tape.clone()}))
            }
            _ => failed("action must be start or stop"),
        }
    }
    fn replay(&mut self, args: &Map<String, Value>) -> Value {
        let Some(actions) = args.get("actions").and_then(Value::as_array) else {
            return failed("actions must be an array of recorded tool calls");
        };
        if actions.is_empty() {
            return structured(json!({"replayed": 0}));
        }
        let mut last = structured(json!({"replayed": 0}));
        for action in actions {
            let Some(tool) = action.get("tool").and_then(Value::as_str) else {
                return failed("each action needs a tool name");
            };
            if !replayable(tool) {
                return failed("replay only runs recorded phone actions");
            }
            let empty = Map::new();
            let arguments = action
                .get("arguments")
                .and_then(Value::as_object)
                .unwrap_or(&empty);
            let mut params = Map::new();
            params.insert("name".into(), json!(tool));
            params.insert("arguments".into(), Value::Object(arguments.clone()));
            match self.tool(&params) {
                Ok(value) if value["isError"] == false => last = value,
                Ok(value) => return value,
                Err(fault) => return failed(&fault.1),
            }
        }
        last
    }
    fn run(&mut self, name: &str, args: &Map<String, Value>) -> Result<Value, Failure> {
        use crate::screen::{H, W};
        let refuse = |reason: String| Err(Failure::Refused(reason));
        let text = |key: &str| args.get(key).and_then(Value::as_str);
        let phone = &mut self.phone;
        Ok(match name {
            "set_network" => {
                let state = text("state").unwrap_or("");
                if state != "on" && state != "off" {
                    return refuse("state must be on or off".into());
                }
                crate::radio::set_network(state == "on");
                structured(json!({"network": state}))
            }
            "set_location" => {
                let Some(lat) = args.get("lat").and_then(Value::as_f64) else {
                    return refuse("lat must be a number".into());
                };
                let Some(lon) = args.get("lon").and_then(Value::as_f64) else {
                    return refuse("lon must be a number".into());
                };
                let accuracy = args.get("accuracy").and_then(Value::as_f64).unwrap_or(5.0) as f32;
                crate::radio::set_location(lat, lon, accuracy);
                phone.note_location();
                structured(json!({"lat": lat, "lon": lon, "accuracy": accuracy}))
            }
            "play_route" => {
                let Some(file) = text("file") else {
                    return refuse("file must be a GPX path".into());
                };
                let speed = args.get("speed").and_then(Value::as_f64).unwrap_or(1.0);
                match crate::radio::play_route(file, speed) {
                    Ok(points) => {
                        phone.note_location();
                        structured(json!({"points": points, "speed": speed}))
                    }
                    Err(err) => return refuse(err),
                }
            }
            "clear_location" => {
                crate::radio::clear_location();
                structured(json!({"location": null}))
            }
            "list_apps" => {
                let app = |a: &Listing| json!({"package": a.package, "label": a.label});
                let apps: Vec<_> = phone.apps()?.iter().map(app).collect();
                structured(json!({"apps": apps, "foreground": phone.foreground()}))
            }
            "explain_last_action" => structured(phone.explain()?),
            "timeline" => structured(phone.timeline()?),
            "rewind" => {
                let Some(step) = args.get("step").and_then(Value::as_u64) else {
                    return refuse("step must be a step number from timeline".into());
                };
                structured(phone.rewind(step as usize)?)
            }
            "rewind_to_crash" => structured(phone.rewind_to_crash()?),
            "phone_start" => {
                let engine = text("engine").unwrap_or("lite");
                let deterministic = args
                    .get("deterministic")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(0);
                structured(phone.start_phone(engine, deterministic, seed)?)
            }
            "phone_stop" => structured(phone.stop_phone()?),
            "phone_status" => structured(phone.status()?),
            "phone_reset" => structured(phone.reset_phone()?),
            "snapshot_save" => {
                let Some(name) = text("name").filter(|n| !n.is_empty()) else {
                    return refuse("name must be a non-empty string".into());
                };
                structured(phone.snapshot_save(name)?)
            }
            "snapshot_restore" => {
                let Some(name) = text("name").filter(|n| !n.is_empty()) else {
                    return refuse("name must be a non-empty string".into());
                };
                structured(phone.snapshot_restore(name)?)
            }
            "install_apk" => {
                let Some(path) = text("path") else {
                    return refuse("path must be an APK file".into());
                };
                structured(phone.install_apk(path)?)
            }
            "uninstall_app" => {
                let Some(package) = text("package") else {
                    return refuse("package must be a string from list_apps".into());
                };
                structured(phone.uninstall_app(package)?)
            }
            "stop_app" => structured(phone.stop_app()?),
            "reload" => {
                let keep = args
                    .get("keep_state")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                structured(phone.reload(keep)?)
            }
            "logs" => structured(phone.logs()?),
            "tap_element" => {
                let id = text("id");
                let label = text("text");
                if id.is_none() && label.is_none() {
                    return refuse("tap_element needs id or text".into());
                }
                structured(phone.tap_element(id, label)?)
            }
            "wait_for" => {
                let id = text("id");
                let label = text("text");
                if id.is_none() && label.is_none() {
                    return refuse("wait_for needs id or text".into());
                }
                let timeout = args
                    .get("timeout_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(1000);
                if timeout > 10_000 {
                    return refuse("timeout_ms must be an integer from 0 to 10000".into());
                }
                structured(phone.wait_for(id, label, timeout)?)
            }
            "build_and_run" => {
                let Some(project) = text("project") else {
                    return refuse("project must be a directory with gradlew".into());
                };
                structured(phone.build_and_run(project)?)
            }
            "launch_app" => {
                let Some(package) = text("package") else {
                    return refuse("package must be a string from list_apps".into());
                };
                phone.launch(package)?;
                structured(json!({"foreground": phone.foreground()}))
            }
            "screenshot" => json!({
                "content": [
                    {"type": "image", "data": base64(&phone.png()?), "mimeType": "image/png"},
                ],
                "isError": false,
            }),
            "dump_ui" => {
                let roots: Vec<_> = phone.views()?.iter().map(View::tree).collect();
                structured(json!({"foreground": phone.foreground(), "roots": roots}))
            }
            "tap" => {
                let axis = |key: &str, size: usize| {
                    let n = usize::try_from(args.get(key)?.as_u64()?).ok()?;
                    (n < size).then_some(n)
                };
                let (Some(x), Some(y)) = (axis("x", W), axis("y", H)) else {
                    let (right, bottom) = (W - 1, H - 1);
                    return refuse(format!(
                        "x must be an integer from 0 to {right} and y from 0 to {bottom}"
                    ));
                };
                let target = phone.tap(x, y)?;
                structured(json!({"target": target.as_ref().map(View::json)}))
            }
            "type_text" => {
                let typed = text("text").filter(|t| {
                    t.chars()
                        .all(|c| c == '\n' || (!c.is_control() && c != '\u{7f}'))
                });
                let Some(typed) = typed else {
                    return refuse(
                        "text must be UTF-8 without control characters other than newline".into(),
                    );
                };
                phone.type_text(typed)?;
                structured(json!({"focused": phone.focused().as_ref().map(View::json)}))
            }
            "swipe" => {
                let point = |x: &str, y: &str| {
                    let axis = |key: &str, size: usize| {
                        let n = usize::try_from(args.get(key)?.as_u64()?).ok()?;
                        (n < size).then_some(n)
                    };
                    Some([axis(x, W)?, axis(y, H)?])
                };
                let (Some(from), Some(to)) = (point("x1", "y1"), point("x2", "y2")) else {
                    return refuse("swipe needs x1, y1, x2 and y2 on the screen".into());
                };
                let Some(ms) = args.get("duration_ms").and_then(Value::as_u64) else {
                    return refuse("duration_ms must be an integer from 0 to 10000".into());
                };
                if ms > 10_000 {
                    return refuse("duration_ms must be an integer from 0 to 10000".into());
                }
                phone.swipe(from, to, ms as u32)?;
                structured(json!({"foreground": phone.foreground()}))
            }
            "scroll" => {
                let Some(direction) = text("direction") else {
                    return refuse("direction must be up, down, left or right".into());
                };
                let Some(amount) = args.get("amount").and_then(Value::as_u64) else {
                    return refuse("amount must be a positive number of pixels".into());
                };
                if amount == 0 || amount > 10_000 {
                    return refuse("amount must be a positive number of pixels".into());
                }
                let axis = |key: &str, size: usize, default: usize| match args.get(key) {
                    None => Some(default),
                    Some(v) => {
                        let n = usize::try_from(v.as_u64()?).ok()?;
                        (n < size).then_some(n)
                    }
                };
                let (Some(x), Some(y)) = (axis("x", W, W / 2), axis("y", H, H / 2)) else {
                    return refuse("x and y must be on the screen".into());
                };
                let (moved, left) = phone.scroll(direction, amount as usize, [x, y])?;
                structured(json!({"scrolled": moved, "remaining": left}))
            }
            "long_press" => {
                let ms = match args.get("duration_ms") {
                    None => 500,
                    Some(v) => match v.as_u64() {
                        Some(n) if (400..=10_000).contains(&n) => n,
                        _ => {
                            return refuse(
                                "duration_ms must be an integer from 400 to 10000".into(),
                            )
                        }
                    },
                };
                let at = if let Some(id) = text("id") {
                    if args.contains_key("x") || args.contains_key("y") {
                        return refuse("long_press takes either id or x and y".into());
                    }
                    let roots = phone.views()?;
                    let mut hits = Vec::new();
                    for root in &roots {
                        collect_id(root, id, &mut hits);
                    }
                    match hits.as_slice() {
                        [view] => {
                            let [x, y, w, h] = view.bounds;
                            [x + w / 2, y + h / 2]
                        }
                        [] => return refuse(format!("No visible view has id {id}")),
                        _ => return refuse(format!("More than one view has id {id}")),
                    }
                } else {
                    let axis = |key: &str, size: usize| {
                        let n = usize::try_from(args.get(key)?.as_u64()?).ok()?;
                        (n < size).then_some(n)
                    };
                    let (Some(x), Some(y)) = (axis("x", W), axis("y", H)) else {
                        return refuse("long_press needs x and y, or id".into());
                    };
                    [x, y]
                };
                let (target, handled) = phone.long_press(at, ms as u32)?;
                structured(json!({
                    "target": target.as_ref().map(View::json),
                    "handled": handled,
                }))
            }
            _ => {
                let key = text("key").and_then(|name| KEYS.iter().find(|(k, _)| *k == name));
                let Some((_, key)) = key else {
                    let names = KEYS.map(|(k, _)| k).join(", ");
                    return refuse(format!("key must be one of: {names}"));
                };
                phone.press(*key)?;
                structured(json!({
                    "foreground": phone.foreground(),
                    "focused": phone.focused().as_ref().map(View::json),
                }))
            }
        })
    }
}

const STOPPED: &str = "The app used something this runtime does not support and was stopped. \
Call launch_app to start it again.";
const INSTRUCTIONS: &str = "Controls Android apps on a small phone. Call list_apps and launch_app \
to open an app. Call dump_ui to find a view, tap the center of its bounds, then call dump_ui or \
screenshot to see the result. Tap a text field before type_text. Use swipe, scroll and long_press \
for drags, scrolling views and long clicks.";

fn info() -> Value {
    json!({"name": "agentfone", "version": env!("CARGO_PKG_VERSION")})
}
fn failed(text: &str) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": true})
}
fn structured(value: Value) -> Value {
    json!({
        "content": [{"type": "text", "text": value.to_string()}],
        "structuredContent": value,
        "isError": false,
    })
}
fn tools() -> Value {
    use crate::screen::{H, W};
    let number = json!({"type": "integer", "minimum": 0});
    let view = json!({
        "type": "object",
        "properties": {
            "class": {"type": "string"},
            "id": {"type": ["string", "null"]},
            "text": {"type": "string"},
            "bounds": {
                "type": "object",
                "properties": {"x": number, "y": number, "width": number, "height": number},
                "required": ["x", "y", "width", "height"],
            },
            "clickable": {"type": "boolean"},
            "long_clickable": {"type": "boolean"},
            "scrollable": {"type": "boolean"},
            "enabled": {"type": "boolean"},
            "focused": {"type": "boolean"},
        },
        "required": ["class", "id", "text", "bounds", "clickable", "long_clickable", "scrollable", "enabled", "focused"],
    });
    let mut node = view.clone();
    node["properties"]["children"] = json!({"type": "array", "items": {"$ref": "#/$defs/view"}});
    node["required"]
        .as_array_mut()
        .unwrap()
        .push(json!("children"));
    let optional = json!({"anyOf": [view, {"type": "null"}]});
    let name = json!({"type": ["string", "null"]});
    let object = |properties: Value| {
        let required: Vec<_> = properties.as_object().unwrap().keys().collect();
        json!({"type": "object", "properties": properties, "required": required})
    };
    let input = |properties: Value| {
        let mut schema = object(properties);
        schema["additionalProperties"] = json!(false);
        schema
    };
    let app = object(json!({"package": {"type": "string"}, "label": {"type": "string"}}));
    let mut dump = object(json!({
        "foreground": name,
        "roots": {"type": "array", "items": {"$ref": "#/$defs/view"}},
    }));
    dump["$defs"] = json!({"view": node});
    let read = json!({"readOnlyHint": true, "openWorldHint": false});
    let write = json!({"readOnlyHint": false, "idempotentHint": false, "openWorldHint": false});
    let host = json!({"readOnlyHint": false, "idempotentHint": false, "openWorldHint": true});
    json!([
        {
            "name": "list_apps",
            "description": "List the apps that launch_app can open, and which one is on screen.",
            "inputSchema": input(json!({})),
            "outputSchema": object(json!({
                "apps": {"type": "array", "items": app},
                "foreground": name,
            })),
            "annotations": read,
        },
        {
            "name": "launch_app",
            "description": "Open an app by package name. An app left with home or back continues \
                where it was. Opening a different app stops the previous one.",
            "inputSchema": input(json!({"package": {"type": "string"}})),
            "outputSchema": object(json!({"foreground": name})),
            "annotations": write,
        },
        {
            "name": "dump_ui",
            "description": "Return the visible views as a tree: class, resource id, text, bounds \
                in pixels, clickable, long_clickable, scrollable, enabled, focused, children. \
                Later siblings and roots are on top; an open dialog is the last root.",
            "inputSchema": input(json!({})),
            "outputSchema": dump,
            "annotations": read,
        },
        {
            "name": "screenshot",
            "description": format!("Return the {W}x{H} screen as a PNG image."),
            "inputSchema": input(json!({})),
            "annotations": read,
        },
        {
            "name": "tap",
            "description": "Tap one pixel. Returns the clickable view that was hit, or null.",
            "inputSchema": input(json!({
                "x": {"type": "integer", "minimum": 0, "maximum": W - 1},
                "y": {"type": "integer", "minimum": 0, "maximum": H - 1},
            })),
            "outputSchema": object(json!({"target": optional})),
            "annotations": write,
        },
        {
            "name": "type_text",
            "description": "Add text at the end of the focused text field. UTF-8, including a newline.",
            "inputSchema": input(json!({"text": {"type": "string"}})),
            "outputSchema": object(json!({"focused": optional})),
            "annotations": write,
        },
        {
            "name": "press_key",
            "description": "back closes the dialog or screen, home leaves the app, enter moves to \
                the next text field, backspace deletes the last character.",
            "inputSchema": input(json!({
                "key": {"type": "string", "enum": KEYS.map(|(k, _)| k)},
            })),
            "outputSchema": object(json!({"foreground": name, "focused": optional})),
            "annotations": write,
        },
        {
            "name": "swipe",
            "description": "Drag one finger from x1,y1 to x2,y2. Sends down, move and up. A drag past 8 pixels can scroll the view under the start point.",
            "inputSchema": input(json!({
                "x1": {"type": "integer", "minimum": 0, "maximum": W - 1},
                "y1": {"type": "integer", "minimum": 0, "maximum": H - 1},
                "x2": {"type": "integer", "minimum": 0, "maximum": W - 1},
                "y2": {"type": "integer", "minimum": 0, "maximum": H - 1},
                "duration_ms": {"type": "integer", "minimum": 0, "maximum": 10000},
            })),
            "outputSchema": object(json!({"foreground": name})),
            "annotations": write,
        },
        {
            "name": "scroll",
            "description": "Scroll the nearest ScrollView, NestedScrollView, ListView or HorizontalScrollView. down and right reveal content that is further in that direction. x and y choose the point; they default to the center of the screen.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "direction": {"type": "string", "enum": ["up", "down", "left", "right"]},
                    "amount": {"type": "integer", "minimum": 1, "maximum": 10000},
                    "x": {"type": "integer", "minimum": 0, "maximum": W - 1},
                    "y": {"type": "integer", "minimum": 0, "maximum": H - 1},
                },
                "required": ["direction", "amount"],
                "additionalProperties": false,
            },
            "outputSchema": object(json!({
                "scrolled": {"type": "integer", "minimum": 0},
                "remaining": {"type": "integer", "minimum": 0},
            })),
            "annotations": write,
        },
        {
            "name": "long_press",
            "description": "Hold one point, or the center of the view with the given id. duration_ms defaults to 500 and must be at least 400. handled is true when OnLongClickListener returned true, which also suppresses the click.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "x": {"type": "integer", "minimum": 0, "maximum": W - 1},
                    "y": {"type": "integer", "minimum": 0, "maximum": H - 1},
                    "id": {"type": "string"},
                    "duration_ms": {"type": "integer", "minimum": 400, "maximum": 10000},
                },
                "additionalProperties": false,
            },
            "outputSchema": object(json!({"target": optional, "handled": {"type": "boolean"}})),
            "annotations": write,
        },
        {
            "name": "explain_last_action",
            "description": "Return the full effects of the last action, including every recorded app method.",
            "inputSchema": input(json!({})),
            "annotations": read,
        },
        {
            "name": "timeline",
            "description": "List the actions recorded since the phone started, with the effects of each one. Earlier branches stay visible and are not run.",
            "inputSchema": input(json!({})),
            "annotations": read,
        },
        {
            "name": "rewind",
            "description": "Restore the phone to its state after the given timeline step. Needs deterministic mode.",
            "inputSchema": input(json!({"step": {"type": "integer", "minimum": 0}})),
            "annotations": write,
        },
        {
            "name": "rewind_to_crash",
            "description": "Restore the phone to the step before the last crash, and return that crash.",
            "inputSchema": input(json!({})),
            "annotations": write,
        },
        {
            "name": "phone_start",
            "description": "Start the lite phone again. engine vm or auto reports that the VM is not available.",
            "inputSchema": input(json!({
                "engine": {"type": "string", "enum": ["lite", "vm", "auto"]},
                "deterministic": {"type": "boolean"},
                "seed": {"type": "integer", "minimum": 0},
            })),
            "annotations": write,
        },
        {
            "name": "record",
            "description": "Start or stop recording action tool calls. stop returns the recorded actions.",
            "inputSchema": input(json!({"action": {"type": "string", "enum": ["start", "stop"]}})),
            "annotations": write,
        },
        {
            "name": "replay",
            "description": "Run recorded actions in order on the current phone.",
            "inputSchema": input(json!({"actions": {"type": "array"}})),
            "annotations": write,
        },
        {
            "name": "set_network",
            "description": "Turn host networking on or off. The default is off.",
            "inputSchema": input(json!({"state": {"type": "string", "enum": ["on", "off"]}})),
            "annotations": write,
        },
        {
            "name": "set_location",
            "description": "Set the shared location fix. accuracy is optional and defaults to 5 metres.",
            "inputSchema": input(json!({
                "lat": {"type": "number"},
                "lon": {"type": "number"},
                "accuracy": {"type": "number"},
            })),
            "annotations": write,
        },
        {
            "name": "play_route",
            "description": "Play a GPX track. Each location read advances one point.",
            "inputSchema": input(json!({
                "file": {"type": "string"},
                "speed": {"type": "number"},
            })),
            "annotations": write,
        },
        {
            "name": "clear_location",
            "description": "Clear the shared location fix and any playing route.",
            "inputSchema": input(json!({})),
            "annotations": write,
        },
        {
            "name": "phone_stop",
            "description": "Unload the current app and refuse further actions until phone_start.",
            "inputSchema": input(json!({})),
            "annotations": write,
        },
        {
            "name": "phone_status",
            "description": "Report the lite engine, the open app, and resident memory when the host exposes it.",
            "inputSchema": input(json!({})),
            "annotations": read,
        },
        {
            "name": "phone_reset",
            "description": "Restart the lite phone with the current deterministic settings and an empty timeline.",
            "inputSchema": input(json!({})),
            "annotations": write,
        },
        {
            "name": "snapshot_save",
            "description": "Save the current phone state under a name.",
            "inputSchema": input(json!({"name": {"type": "string"}})),
            "annotations": write,
        },
        {
            "name": "snapshot_restore",
            "description": "Restore a state saved by snapshot_save.",
            "inputSchema": input(json!({"name": {"type": "string"}})),
            "annotations": write,
        },
        {
            "name": "install_apk",
            "description": "Copy an APK into the apps directory. The path is a host file the runtime can read.",
            "inputSchema": input(json!({"path": {"type": "string"}})),
            "annotations": host,
        },
        {
            "name": "uninstall_app",
            "description": "Remove an installed APK from the apps directory.",
            "inputSchema": input(json!({"package": {"type": "string"}})),
            "annotations": host,
        },
        {
            "name": "stop_app",
            "description": "Unload the open app and return to the home screen.",
            "inputSchema": input(json!({})),
            "annotations": write,
        },
        {
            "name": "reload",
            "description": "Open the current APK again. keep_state restores the in-memory app state after the reload.",
            "inputSchema": input(json!({"keep_state": {"type": "boolean"}})),
            "annotations": write,
        },
        {
            "name": "logs",
            "description": "Return Log lines and the app methods from the last action, including a crash.",
            "inputSchema": input(json!({})),
            "annotations": read,
        },
        {
            "name": "tap_element",
            "description": "Tap the center of the unique view with the given id or text.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "text": {"type": "string"},
                },
                "additionalProperties": false,
            },
            "annotations": write,
        },
        {
            "name": "wait_for",
            "description": "Wait until a view with the given id or text is on screen. timeout_ms defaults to 1000.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "text": {"type": "string"},
                    "timeout_ms": {"type": "integer", "minimum": 0, "maximum": 10000},
                },
                "additionalProperties": false,
            },
            "annotations": read,
        },
        {
            "name": "build_and_run",
            "description": "Run ./gradlew assembleDebug in the project, install the APK, and open it.",
            "inputSchema": input(json!({"project": {"type": "string"}})),
            "annotations": host,
        },
    ])
}
pub fn replayable(tool: &str) -> bool {
    matches!(
        tool,
        "launch_app"
            | "tap"
            | "type_text"
            | "press_key"
            | "swipe"
            | "scroll"
            | "long_press"
            | "tap_element"
            | "stop_app"
            | "reload"
    )
}
pub fn collect_id(view: &View, id: &str, out: &mut Vec<View>) {
    if view.id.as_deref() == Some(id) {
        let mut copy = view.clone();
        copy.children.clear();
        out.push(copy);
    }
    for child in &view.children {
        collect_id(child, id, out);
    }
}
fn base64(data: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for part in data.chunks(3) {
        let byte = |i| u32::from(part.get(i).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for i in 0..4 {
            out.push(if i <= part.len() {
                SET[(bits >> (18 - 6 * i)) as usize & 63] as char
            } else {
                '='
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Fake {
        taps: u32,
        typed: String,
        open: bool,
    }
    impl Fake {
        fn field(&self) -> View {
            View {
                class: "EditText".into(),
                id: Some("name".into()),
                text: self.typed.clone(),
                bounds: [10, 10, 20, 20],
                clickable: true,
                long_clickable: false,
                scrollable: false,
                enabled: true,
                focused: true,
                children: vec![],
            }
        }
    }
    impl Phone for Fake {
        fn apps(&self) -> Result<Vec<Listing>, Failure> {
            Ok(vec![Listing {
                package: "dev.test".into(),
                label: "Test".into(),
            }])
        }
        fn launch(&mut self, package: &str) -> Result<(), Failure> {
            self.open = package == "dev.test";
            if self.open {
                Ok(())
            } else {
                Err(Failure::Refused("no such app".into()))
            }
        }
        fn foreground(&self) -> Option<String> {
            self.open.then(|| "dev.test".into())
        }
        fn focused(&self) -> Option<View> {
            Some(self.field())
        }
        fn views(&self) -> Result<Vec<View>, Failure> {
            let mut root = self.field();
            root.class = "LinearLayout".into();
            root.text = self.taps.to_string();
            root.children = vec![self.field()];
            Ok(vec![root])
        }
        fn tap(&mut self, x: usize, _: usize) -> Result<Option<View>, Failure> {
            self.taps += 1;
            if x == 300 {
                return Err(Failure::Stopped);
            }
            Ok((x < 30).then(|| self.field()))
        }
        fn type_text(&mut self, text: &str) -> Result<(), Failure> {
            self.typed.push_str(text);
            Ok(())
        }
        fn press(&mut self, key: Key) -> Result<(), Failure> {
            self.open &= key != Key::Home;
            Ok(())
        }
        fn swipe(&mut self, _: [usize; 2], _: [usize; 2], _: u32) -> Result<(), Failure> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &str,
            amount: usize,
            _: [usize; 2],
        ) -> Result<(usize, usize), Failure> {
            Ok((amount, 0))
        }
        fn long_press(&mut self, _: [usize; 2], _: u32) -> Result<(Option<View>, bool), Failure> {
            Ok((Some(self.field()), true))
        }
        fn png(&self) -> Result<Vec<u8>, Failure> {
            Ok(b"image".to_vec())
        }
    }
    fn exchange(lines: &[Value]) -> Vec<Value> {
        let input: String = lines.iter().map(|v| format!("{v}\n")).collect();
        raw(input.as_bytes())
    }
    fn raw(input: &[u8]) -> Vec<Value> {
        let mut out = Vec::new();
        serve(Fake::default(), input, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        text.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
    fn modern(method: &str, mut params: Value) -> Value {
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": MODERN,
            "io.modelcontextprotocol/clientCapabilities": {},
        });
        json!({"jsonrpc": "2.0", "id": method, "method": method, "params": params})
    }
    fn tool(name: &str, args: Value) -> Value {
        modern("tools/call", json!({"name": name, "arguments": args}))
    }

    #[test]
    fn stateless_requests_need_no_handshake() {
        let out = exchange(&[
            modern("server/discover", json!({})),
            modern("tools/list", json!({})),
            tool("tap", json!({"x": 12, "y": 12})),
            tool("dump_ui", json!({})),
            tool("screenshot", json!({})),
        ]);
        assert_eq!(out[0]["result"]["supportedVersions"], json!([MODERN]));
        assert_eq!(out[0]["id"], "server/discover");
        let names: Vec<_> = out[1]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names.len(), 34);
        let hit = &out[2]["result"]["structuredContent"]["target"];
        assert_eq!(hit["id"], "name");
        let root = &out[3]["result"]["structuredContent"]["roots"][0];
        assert_eq!(root["text"], "1");
        assert_eq!(root["children"][0]["class"], "EditText");
        assert_eq!(root["children"][0]["children"], json!([]));
        assert_eq!(out[4]["result"]["content"][0]["data"], "aW1hZ2U=");
        assert!(out.iter().all(|r| r["result"]["resultType"] == "complete"));
    }
    #[test]
    fn replay_rejects_host_tools_and_accepts_an_empty_list() {
        let out = exchange(&[
            tool("replay", json!({"actions": []})),
            tool(
                "replay",
                json!({"actions": [{"tool": "build_and_run", "arguments": {"project": "/tmp"}}]}),
            ),
            tool(
                "replay",
                json!({"actions": [{"tool": "replay", "arguments": {"actions": []}}]}),
            ),
        ]);
        assert_eq!(out[0]["result"]["isError"], false);
        assert_eq!(out[0]["result"]["structuredContent"]["replayed"], 0);
        assert_eq!(out[1]["result"]["isError"], true);
        assert_eq!(out[2]["result"]["isError"], true);
    }
    #[test]
    fn handshake_clients_get_their_revision() {
        let old = |id: u32, method: &str, params: Value| json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let out = exchange(&[
            old(1, "tools/list", json!({})),
            old(2, "initialize", json!({"protocolVersion": "2025-06-18"})),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            old(
                3,
                "tools/call",
                json!({"name": "tap", "arguments": {"x": 40, "y": 40}}),
            ),
            old(4, "initialize", json!({"protocolVersion": "1999-01-01"})),
        ]);
        assert_eq!(out.len(), 4);
        assert_eq!(out[0]["error"]["code"], PARAMS);
        assert_eq!(out[1]["result"]["protocolVersion"], "2025-06-18");
        let result = &out[2]["result"];
        assert!(result["structuredContent"]["target"].is_null());
        assert!(result.get("resultType").is_none());
        assert_eq!(out[3]["result"]["protocolVersion"], LEGACY[0]);
    }
    #[test]
    fn malformed_messages_get_protocol_errors() {
        let mut version = modern("tools/list", json!({}));
        version["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"] = json!("2030-01-01");
        let mut capabilities = modern("tools/list", json!({}));
        capabilities["params"]["_meta"] =
            json!({"io.modelcontextprotocol/protocolVersion": MODERN});
        let out = exchange(&[
            version,
            capabilities,
            modern("resources/list", json!({})),
            tool("reboot", json!({})),
            json!([modern("tools/list", json!({}))]),
            json!({"jsonrpc": "2.0", "id": null, "method": "ping"}),
        ]);
        let codes: Vec<_> = out.iter().map(|r| r["error"]["code"].clone()).collect();
        assert_eq!(codes, [VERSION, PARAMS, METHOD, PARAMS, REQUEST, REQUEST]);
        assert_eq!(out[0]["error"]["data"]["supported"], json!([MODERN]));
        let out = raw(b"{oops\n\n{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}");
        assert_eq!(out[0]["error"]["code"], PARSE);
        assert!(out[0].get("id").is_none());
        assert_eq!(out[1], json!({"jsonrpc": "2.0", "id": 7, "result": {}}));
    }
    #[test]
    fn apps_open_type_and_close() {
        let out = exchange(&[
            tool("list_apps", json!({})),
            tool("launch_app", json!({"package": "dev.test"})),
            tool("type_text", json!({"text": "a ~"})),
            tool("press_key", json!({"key": "home"})),
        ]);
        let got: Vec<_> = out
            .iter()
            .map(|r| &r["result"]["structuredContent"])
            .collect();
        assert_eq!(
            got[0],
            &json!({"apps": [{"package": "dev.test", "label": "Test"}], "foreground": null})
        );
        assert_eq!(got[1]["foreground"], "dev.test");
        assert_eq!(got[2]["focused"]["text"], "a ~");
        assert!(got[3]["foreground"].is_null());
    }
    #[test]
    fn invalid_arguments_do_not_reach_the_app() {
        let bad = [
            ("tap", json!({"x": 360, "y": 0})),
            ("tap", json!({"x": -1, "y": 0})),
            ("tap", json!({"x": 1.5, "y": 0})),
            ("tap", json!({"x": 1})),
            ("tap", json!({"x": 1, "y": 1, "z": 1})),
            ("type_text", json!({"text": "a\u{1}"})),
            ("type_text", json!({"text": 1})),
            ("press_key", json!({"key": "power"})),
            ("launch_app", json!({"path": "/tmp/a.apk"})),
            ("launch_app", json!({"package": "dev.other"})),
        ];
        let mut lines: Vec<_> = bad.iter().map(|(t, a)| tool(t, a.clone())).collect();
        lines.push(tool("dump_ui", json!({})));
        let out = exchange(&lines);
        let (last, rest) = out.split_last().unwrap();
        assert!(rest.iter().all(|r| r["result"]["isError"] == true));
        let root = &last["result"]["structuredContent"]["roots"][0];
        assert_eq!(
            (&root["text"], &root["children"][0]["text"]),
            (&json!("0"), &json!(""))
        );
    }
    #[test]
    fn unsupported_app_code_is_a_tool_error() {
        let out = exchange(&[
            tool("tap", json!({"x": 300, "y": 0})),
            modern("tools/list", json!({})),
        ]);
        assert_eq!(out[0]["result"]["isError"], true);
        assert_eq!(out[0]["result"]["content"][0]["text"], STOPPED);
        assert!(out[1]["result"]["tools"].is_array());
    }
    #[test]
    fn oversized_line_closes_the_connection() {
        let line = vec![b' '; MAX_LINE as usize + 2];
        assert!(serve(Fake::default(), &line[..], Vec::new()).is_err());
    }
    #[test]
    fn base64_padding() {
        for (data, text) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v")] {
            assert_eq!(base64(data.as_bytes()), text);
        }
    }
}
