//! Drive the runtime as an MCP client would: launch it, then use its pipes.
use serde_json::{json, Value};
use std::{
    ffi::OsString,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

struct Client {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    id: u64,
}
impl Client {
    fn start(apk: OsString) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_phone-runtime"))
            .arg("--mcp")
            .arg(std::env::var_os("FRAMEWORK").unwrap())
            .arg(apk)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
            id: 0,
        }
    }
    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.id += 1;
        let request = json!({"jsonrpc": "2.0", "id": self.id, "method": "tools/call", "params": {
            "name": name,
            "arguments": arguments,
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientCapabilities": {},
            },
        }});
        writeln!(self.input, "{request}").unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let mut reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], self.id);
        assert_eq!(reply["result"]["isError"], false, "{reply}");
        reply["result"].take()
    }
    fn views(&mut self) -> Vec<Value> {
        let mut dump = self.call("dump_ui", json!({}));
        let Value::Array(views) = dump["structuredContent"]["views"].take() else {
            panic!("{dump}");
        };
        views
    }
    fn tap(&mut self, view: &Value) {
        let b = |key: &str| view["bounds"][key].as_u64().unwrap();
        let (x, y) = (b("x") + b("width") / 2, b("y") + b("height") / 2);
        let hit = self.call("tap", json!({"x": x, "y": y}));
        assert_eq!(&hit["structuredContent"]["target"], view);
    }
    fn png(&mut self) -> String {
        let shot = self.call("screenshot", json!({}));
        assert_eq!(shot["content"][0]["mimeType"], "image/png");
        shot["content"][0]["data"].as_str().unwrap().into()
    }
    // End of input is the shutdown signal. Nothing may follow on stdout.
    fn close(mut self) {
        drop(self.input);
        let mut rest = String::new();
        self.output.read_line(&mut rest).unwrap();
        assert!(rest.is_empty() && self.child.wait().unwrap().success());
    }
}

#[test]
#[ignore = "requires real API 37 framework and COURT_APK from court.sh"]
fn court_counter_scores_through_tools() {
    let mut phone = Client::start(std::env::var_os("COURT_APK").unwrap());
    let score = |views: &[Value], id: &str| {
        let view = views.iter().find(|v| v["id"] == id).unwrap();
        assert_eq!(
            (&view["class"], &view["clickable"]),
            (&json!("TextView"), &json!(false))
        );
        view["text"].as_str().unwrap().to_owned()
    };
    let (a, b) = ("team_a_score", "team_b_score");
    let views = phone.views();
    let before = phone.png();
    assert_eq!(
        (score(&views, a), score(&views, b)),
        ("0".into(), "0".into())
    );
    // Two buttons share the label; the left column belongs to team A.
    let plus = views
        .iter()
        .filter(|v| v["text"] == "+3 Points" && v["clickable"] == true)
        .min_by_key(|v| v["bounds"]["x"].as_u64())
        .unwrap();
    phone.tap(plus);

    let views = phone.views();
    assert_eq!(
        (score(&views, a), score(&views, b)),
        ("3".into(), "0".into())
    );
    let after = phone.png();
    assert!(after.starts_with("iVBORw0KGgo") && before != after);

    phone.tap(views.iter().find(|v| v["text"] == "Reset").unwrap());
    assert_eq!(score(&phone.views(), a), "0");
    assert_eq!(phone.png(), before);
    phone.close();
}
