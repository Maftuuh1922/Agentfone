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
    /// Gets printable ASCII only.
    fn type_text(&mut self, text: &str) -> Result<(), Failure>;
    fn press(&mut self, key: Key) -> Result<(), Failure>;
    fn png(&self) -> Result<Vec<u8>, Failure>;
}

struct Fault(i64, String, Option<Value>);
fn fault(code: i64, message: impl Into<String>) -> Fault {
    Fault(code, message.into(), None)
}
struct Server<P> {
    phone: P,
    legacy: bool,
}

pub fn serve(phone: impl Phone, mut input: impl BufRead, mut out: impl Write) -> io::Result<()> {
    let mut server = Server {
        phone,
        legacy: false,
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
            "list_apps" | "dump_ui" | "screenshot" => &[],
            "launch_app" => &["package"],
            "tap" => &["x", "y"],
            "type_text" => &["text"],
            "press_key" => &["key"],
            _ => return Err(fault(PARAMS, format!("Unknown tool: {name}"))),
        };
        if let Some(extra) = args.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Ok(failed(&format!("Unknown argument: {extra}")));
        }
        Ok(self
            .run(name, args)
            .unwrap_or_else(|failure| match failure {
                Failure::Refused(reason) => failed(&reason),
                Failure::Stopped => failed(STOPPED),
            }))
    }

    fn run(&mut self, name: &str, args: &Map<String, Value>) -> Result<Value, Failure> {
        use crate::screen::{H, W};
        let refuse = |reason: String| Err(Failure::Refused(reason));
        let text = |key: &str| args.get(key).and_then(Value::as_str);
        let phone = &mut self.phone;
        Ok(match name {
            "list_apps" => {
                let app = |a: &Listing| json!({"package": a.package, "label": a.label});
                let apps: Vec<_> = phone.apps()?.iter().map(app).collect();
                structured(json!({"apps": apps, "foreground": phone.foreground()}))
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
                let typed = text("text").filter(|t| t.bytes().all(|b| matches!(b, 32..=126)));
                let Some(typed) = typed else {
                    return refuse("text must be a string of printable ASCII characters".into());
                };
                phone.type_text(typed)?;
                structured(json!({"focused": phone.focused().as_ref().map(View::json)}))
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
screenshot to see the result. Tap a text field before type_text.";

fn info() -> Value {
    json!({"name": env!("CARGO_PKG_NAME"), "version": env!("CARGO_PKG_VERSION")})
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
            "enabled": {"type": "boolean"},
            "focused": {"type": "boolean"},
        },
        "required": ["class", "id", "text", "bounds", "clickable", "enabled", "focused"],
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
                in pixels, clickable, enabled, focused, children. Later siblings and roots are on \
                top; an open dialog is the last root.",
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
            "description": "Add text at the end of the focused text field. Printable ASCII only.",
            "inputSchema": input(json!({"text": {"type": "string", "pattern": "^[ -~]*$"}})),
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
    ])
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
        assert_eq!(names.len(), 7);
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
            ("type_text", json!({"text": "ab\n"})),
            ("type_text", json!({"text": "caf\u{e9}"})),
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
