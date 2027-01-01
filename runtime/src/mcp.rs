//! Model Context Protocol over stdio. See docs/mcp-design.md.
//!
//! Serves the stateless revision and, after `initialize`, the older handshake
//! revisions. One headless app per process; requests run in order.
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

/// A painted view. `bounds` is [x, y, width, height] in framebuffer pixels.
#[derive(Clone)]
pub struct View {
    pub class: String,
    pub id: Option<String>,
    pub text: String,
    pub bounds: [usize; 4],
    pub clickable: bool,
}
impl View {
    fn json(&self) -> Value {
        let [x, y, width, height] = self.bounds;
        json!({
            "class": self.class,
            "id": self.id,
            "text": self.text,
            "bounds": {"x": x, "y": y, "width": width, "height": height},
            "clickable": self.clickable,
        })
    }
    fn contains(&self, px: usize, py: usize) -> bool {
        let [x, y, w, h] = self.bounds;
        (x..x + w).contains(&px) && (y..y + h).contains(&py)
    }
}
pub trait Phone {
    /// Views in paint order; the last one is on top.
    fn views(&self) -> Vec<View>;
    /// None when the app reaches something the runtime does not support.
    fn tap(&mut self, x: usize, y: usize) -> Option<()>;
    fn png(&self) -> Option<Vec<u8>>;
}

struct Fault(i64, String, Option<Value>);
fn fault(code: i64, message: impl Into<String>) -> Fault {
    Fault(code, message.into(), None)
}
struct Server<P> {
    phone: P,
    legacy: bool,
    stopped: bool,
}

pub fn serve(phone: impl Phone, mut input: impl BufRead, mut out: impl Write) -> io::Result<()> {
    let mut server = Server {
        phone,
        legacy: false,
        stopped: false,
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
            "screenshot" | "dump_ui" => &[],
            "tap" => &["x", "y"],
            _ => return Err(fault(PARAMS, format!("Unknown tool: {name}"))),
        };
        if let Some(extra) = args.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Ok(failed(&format!("Unknown argument: {extra}")));
        }
        if self.stopped {
            return Ok(failed(STOPPED));
        }
        Ok(match name {
            "screenshot" => match self.phone.png() {
                Some(png) => json!({
                    "content": [{"type": "image", "data": base64(&png), "mimeType": "image/png"}],
                    "isError": false,
                }),
                None => failed("Could not encode the framebuffer"),
            },
            "dump_ui" => {
                let views: Vec<_> = self.phone.views().iter().map(View::json).collect();
                structured(json!({"views": views}))
            }
            _ => self.tap(args),
        })
    }

    fn tap(&mut self, args: &Map<String, Value>) -> Value {
        use crate::screen::{H, W};
        let axis = |key: &str, size: usize| {
            let n = usize::try_from(args.get(key)?.as_u64()?).ok()?;
            (n < size).then_some(n)
        };
        let (Some(x), Some(y)) = (axis("x", W), axis("y", H)) else {
            let (right, bottom) = (W - 1, H - 1);
            return failed(&format!(
                "x must be an integer from 0 to {right} and y from 0 to {bottom}"
            ));
        };
        let mut views = self.phone.views();
        let top = views.iter().rposition(|v| v.clickable && v.contains(x, y));
        let target = top.map(|i| views.swap_remove(i).json());
        if self.phone.tap(x, y).is_none() {
            self.stopped = true;
            return failed(STOPPED);
        }
        structured(json!({"target": target}))
    }
}

const STOPPED: &str =
    "The app used something this runtime does not support and was stopped. Restart the server.";
const INSTRUCTIONS: &str = "Controls one Android app. Call dump_ui to find a view, tap the center \
of its bounds, then call dump_ui or screenshot to see the result.";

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
        },
        "required": ["class", "id", "text", "bounds", "clickable"],
    });
    let target = json!({"anyOf": [view, {"type": "null"}]});
    let empty = json!({"type": "object", "additionalProperties": false});
    let read = json!({"readOnlyHint": true, "openWorldHint": false});
    json!([
        {
            "name": "dump_ui",
            "description": "List the painted views in paint order (last is on top): class, \
                resource id, text, bounds in pixels and whether a tap reaches it.",
            "inputSchema": empty,
            "outputSchema": {
                "type": "object",
                "properties": {"views": {"type": "array", "items": view}},
                "required": ["views"],
            },
            "annotations": read,
        },
        {
            "name": "screenshot",
            "description": format!("Return the {W}x{H} screen as a PNG image."),
            "inputSchema": empty,
            "annotations": read,
        },
        {
            "name": "tap",
            "description": "Tap one pixel. Returns the clickable view that was hit, or null.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "x": {"type": "integer", "minimum": 0, "maximum": W - 1},
                    "y": {"type": "integer", "minimum": 0, "maximum": H - 1},
                },
                "required": ["x", "y"],
                "additionalProperties": false,
            },
            "outputSchema": {
                "type": "object",
                "properties": {"target": target},
                "required": ["target"],
            },
            "annotations": {
                "readOnlyHint": false, "idempotentHint": false, "openWorldHint": false,
            },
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
    struct Fake(u32);
    impl Phone for Fake {
        fn views(&self) -> Vec<View> {
            let view = |class: &str, text: String, bounds, clickable| View {
                class: class.into(),
                id: None,
                text,
                bounds,
                clickable,
            };
            vec![
                view("Button", "under".into(), [0, 0, 20, 20], true),
                view("Button", "+1".into(), [10, 10, 20, 20], true),
                view("TextView", self.0.to_string(), [0, 0, 50, 50], false),
            ]
        }
        fn tap(&mut self, x: usize, _: usize) -> Option<()> {
            self.0 += 1;
            (x < 300).then_some(())
        }
        fn png(&self) -> Option<Vec<u8>> {
            Some(b"image".to_vec())
        }
    }
    fn exchange(lines: &[Value]) -> Vec<Value> {
        let input: String = lines.iter().map(|v| format!("{v}\n")).collect();
        raw(input.as_bytes())
    }
    fn raw(input: &[u8]) -> Vec<Value> {
        let mut out = Vec::new();
        serve(Fake(0), input, &mut out).unwrap();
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
        assert_eq!(names, ["dump_ui", "screenshot", "tap"]);
        let hit = &out[2]["result"]["structuredContent"]["target"];
        assert_eq!(hit["text"], "+1");
        assert_eq!(
            out[3]["result"]["structuredContent"]["views"][2]["text"],
            "1"
        );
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
    fn invalid_taps_do_not_reach_the_app() {
        let bad = [
            json!({"x": 360, "y": 0}),
            json!({"x": -1, "y": 0}),
            json!({"x": 1.5, "y": 0}),
            json!({"x": 1}),
            json!({"x": 1, "y": 1, "z": 1}),
        ];
        let mut lines: Vec<_> = bad.into_iter().map(|a| tool("tap", a)).collect();
        lines.push(tool("dump_ui", json!({})));
        let out = exchange(&lines);
        assert!(out[..5].iter().all(|r| r["result"]["isError"] == true));
        assert_eq!(
            out[5]["result"]["structuredContent"]["views"][2]["text"],
            "0"
        );
    }
    #[test]
    fn unsupported_app_code_stops_the_app_only() {
        let out = exchange(&[
            tool("tap", json!({"x": 300, "y": 0})),
            tool("screenshot", json!({})),
            modern("tools/list", json!({})),
        ]);
        assert_eq!(out[0]["result"]["isError"], true);
        assert_eq!(out[1]["result"]["isError"], true);
        assert!(out[2]["result"]["tools"].is_array());
    }
    #[test]
    fn oversized_line_closes_the_connection() {
        let line = vec![b' '; MAX_LINE as usize + 2];
        assert!(serve(Fake(0), &line[..], Vec::new()).is_err());
    }
    #[test]
    fn base64_padding() {
        for (data, text) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v")] {
            assert_eq!(base64(data.as_bytes()), text);
        }
    }
}
