//! Drive the runtime as an MCP client would: launch it, then use its pipes.
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

struct Client {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    id: u64,
}
impl Client {
    fn start(apps: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_phone-runtime"))
            .arg("--mcp")
            .arg(std::env::var_os("FRAMEWORK").unwrap())
            .arg(apps)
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
    fn request(&mut self, name: &str, arguments: Value) -> Value {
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
        reply["result"].take()
    }
    fn call(&mut self, name: &str, arguments: Value) -> Value {
        let mut result = self.request(name, arguments);
        assert_eq!(result["isError"], false, "{result}");
        match result["structuredContent"].take() {
            Value::Null => result,
            content => content,
        }
    }
    fn refused(&mut self, name: &str, arguments: Value) -> String {
        let result = self.request(name, arguments);
        assert_eq!(result["isError"], true, "{result}");
        result["content"][0]["text"].as_str().unwrap().into()
    }
    fn launch(&mut self, package: &str) {
        let state = self.call("launch_app", json!({"package": package}));
        assert_eq!(state["foreground"], package);
    }
    fn press(&mut self, key: &str) -> Value {
        self.call("press_key", json!({"key": key}))
    }
    fn roots(&mut self) -> Vec<Value> {
        let mut dump = self.call("dump_ui", json!({}));
        let Value::Array(roots) = dump["roots"].take() else {
            panic!("{dump}");
        };
        roots
    }
    fn view(&mut self, key: &str, value: &str) -> Value {
        let roots = self.roots();
        let found = roots.iter().find_map(|r| find(r, key, value));
        found
            .unwrap_or_else(|| panic!("no {key} {value} in {roots:?}"))
            .clone()
    }
    fn tap(&mut self, view: &Value) {
        let b = |key: &str| view["bounds"][key].as_u64().unwrap();
        let (x, y) = (b("x") + b("width") / 2, b("y") + b("height") / 2);
        let hit = self.call("tap", json!({"x": x, "y": y}));
        assert_eq!(hit["target"]["bounds"], view["bounds"]);
        assert_eq!(hit["target"]["class"], view["class"]);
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
fn children(view: &Value) -> &Vec<Value> {
    view["children"].as_array().unwrap()
}
fn find<'a>(view: &'a Value, key: &str, value: &str) -> Option<&'a Value> {
    if view[key] == value {
        return Some(view);
    }
    children(view).iter().find_map(|v| find(v, key, value))
}
fn parent<'a>(view: &'a Value, id: &str) -> Option<&'a Value> {
    if children(view).iter().any(|v| v["id"] == id) {
        return Some(view);
    }
    children(view).iter().find_map(|v| parent(v, id))
}
/// A directory holding copies of the named APKs.
struct Apps(PathBuf);
impl Apps {
    fn new(name: &str, variables: &[&str]) -> Self {
        let dir = std::env::temp_dir().join(format!("phone-{name}-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for variable in variables {
            let apk = std::env::var_os(variable).unwrap();
            std::fs::copy(apk, dir.join(format!("{variable}.apk"))).unwrap();
        }
        // Neither of these is an app.
        std::fs::write(dir.join("broken.apk"), "no zip").unwrap();
        std::fs::write(dir.join("notes.txt"), "text").unwrap();
        Self(dir)
    }
}
impl Drop for Apps {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const COURT: &str = "com.example.android.courtcounter";
const TWO: &str = "com.example.android.twoactivities";

#[test]
#[ignore = "requires real API 37 framework and COURT_APK from court.sh"]
fn court_counter_scores_through_tools() {
    let apps = Apps::new("court", &["COURT_APK"]);
    let mut phone = Client::start(&apps.0);
    let list = phone.call("list_apps", json!({}));
    assert_eq!(
        list,
        json!({"apps": [{"package": COURT, "label": "CourtCounter"}], "foreground": null})
    );
    for (name, arguments) in [
        ("dump_ui", json!({})),
        ("screenshot", json!({})),
        ("tap", json!({"x": 1, "y": 1})),
        ("type_text", json!({"text": "a"})),
    ] {
        assert!(phone.refused(name, arguments).contains("No app is open"));
    }
    phone.launch(COURT);

    let roots = phone.roots();
    assert_eq!(roots.len(), 1);
    // The score sits in the column of its team, next to its own buttons.
    let column = parent(&roots[0], "team_a_score").unwrap();
    assert_eq!(
        (&column["class"], &column["clickable"]),
        (&json!("LinearLayout"), &json!(false))
    );
    let texts: Vec<_> = children(column).iter().map(|v| &v["text"]).collect();
    assert_eq!(
        texts,
        ["Team A", "0", "+3 Points", "+2 Points", "Free throw"]
    );
    let score = find(column, "id", "team_a_score").unwrap();
    assert_eq!(
        (&score["class"], &score["clickable"], &score["enabled"]),
        (&json!("TextView"), &json!(false), &json!(true))
    );
    let before = phone.png();
    phone.tap(find(column, "text", "+3 Points").unwrap());
    assert_eq!(phone.view("id", "team_a_score")["text"], "3");
    assert_eq!(phone.view("id", "team_b_score")["text"], "0");
    let after = phone.png();
    assert!(after.starts_with("iVBORw0KGgo") && before != after);

    // Back on the only screen leaves the app, which keeps its state.
    for key in ["back", "home"] {
        assert!(phone.press(key)["foreground"].is_null());
        assert!(phone
            .refused("dump_ui", json!({}))
            .contains("No app is open"));
        phone.launch(COURT);
        assert_eq!(phone.view("id", "team_a_score")["text"], "3");
        assert!(phone.png() == after);
    }
    assert!(phone
        .refused("press_key", json!({"key": "enter"}))
        .contains("focus"));
    assert!(phone
        .refused("launch_app", json!({"package": "dev.missing"}))
        .contains("list_apps"));

    let reset = phone.view("text", "Reset");
    phone.tap(&reset);
    assert_eq!(phone.view("id", "team_a_score")["text"], "0");
    assert!(phone.png() == before);
    phone.close();
}

#[test]
#[ignore = "requires real API 37 framework, COURT_APK from court.sh and TWO_APK from compat.sh"]
fn two_activities_type_and_go_back() {
    let apps = Apps::new("two", &["COURT_APK", "TWO_APK"]);
    let mut phone = Client::start(&apps.0);
    phone.launch(COURT);
    let plus = phone.view("text", "+3 Points");
    phone.tap(&plus);
    phone.launch(TWO);
    assert_eq!(phone.call("list_apps", json!({}))["foreground"], TWO);
    assert_eq!(phone.roots()[0]["class"], "ConstraintLayout");

    assert!(phone
        .refused("type_text", json!({"text": "a"}))
        .contains("focus"));
    let field = phone.view("id", "editText_main");
    phone.tap(&field);
    let typed = phone.call("type_text", json!({"text": "Hello, phone!?"}));
    assert_eq!(typed["focused"]["text"], "Hello, phone!?");
    assert_eq!(typed["focused"]["id"], "editText_main");
    assert!(phone
        .refused("type_text", json!({"text": "x".repeat(128)}))
        .contains("128"));
    assert_eq!(phone.press("backspace")["focused"]["text"], "Hello, phone!");
    // There is no next field, so enter keeps the focus and adds nothing.
    assert_eq!(phone.press("enter")["focused"]["text"], "Hello, phone!");

    let send = phone.view("id", "button_main");
    phone.tap(&send);
    assert_eq!(phone.view("id", "text_message")["text"], "Hello, phone!");
    // Back cancels the second screen: the first one gets no reply.
    assert_eq!(phone.press("back")["foreground"], TWO);
    assert_eq!(phone.view("id", "editText_main")["text"], "Hello, phone!");
    let roots = phone.roots();
    assert!(find(&roots[0], "id", "text_message_reply").is_none());

    phone.tap(&send);
    let field = phone.view("id", "editText_second");
    phone.tap(&field);
    phone.call("type_text", json!({"text": "ok"}));
    let reply = phone.view("id", "button_second");
    phone.tap(&reply);
    assert_eq!(phone.view("id", "text_message_reply")["text"], "ok");

    // Opening another app stopped the first one, so its score is gone.
    phone.launch(COURT);
    assert_eq!(phone.view("id", "team_a_score")["text"], "0");
    phone.close();
}

#[test]
#[ignore = "requires real API 37 framework and DIALOG_APK from compat.sh"]
fn back_closes_a_dialog_first() {
    let apk = std::env::var_os("DIALOG_APK").unwrap();
    // A single APK starts at once.
    let mut phone = Client::start(Path::new(&apk));
    let before = phone.png();
    let button = phone.view("id", "button");
    phone.tap(&button);
    let roots = phone.roots();
    assert_eq!(roots.len(), 2);
    assert_eq!(roots[1]["class"], "AlertDialog");
    assert_eq!(find(&roots[1], "text", "OK").unwrap()["clickable"], true);
    assert_eq!(find(&roots[0], "id", "button").unwrap()["clickable"], false);

    assert!(phone.press("back")["foreground"].is_string());
    assert_eq!(phone.roots().len(), 1);
    assert!(phone.png() == before);
    assert!(phone.press("back")["foreground"].is_null());
    phone.close();
}

const GESTURES: &str = "dev.lab.gestures";

fn gestures() -> std::path::PathBuf {
    std::env::var_os("GESTURES_APK")
        .map(Into::into)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("target/gestures.apk"))
}
fn center(view: &Value) -> (u64, u64) {
    let b = |key: &str| view["bounds"][key].as_u64().unwrap();
    (b("x") + b("width") / 2, b("y") + b("height") / 2)
}

#[test]
#[ignore = "requires real API 37 framework and the gestures fixture from xml.sh"]
fn swipe_scroll_long_press_and_app_back() {
    let apk = gestures();
    let mut phone = Client::start(&apk);
    assert_eq!(phone.view("id", "status")["text"], "ready");

    // A long click that returns true does not also click.
    let hold = phone.view("id", "hold");
    assert_eq!(hold["long_clickable"], true);
    let (x, y) = center(&hold);
    let held = phone.call("long_press", json!({"x": x, "y": y, "duration_ms": 500}));
    assert_eq!(held["handled"], true);
    assert_eq!(held["target"]["id"], "hold");
    assert_eq!(phone.view("id", "status")["text"], "held");

    // Returning false lets the release click through.
    let passed = phone.call("long_press", json!({"id": "pass"}));
    assert_eq!(passed["handled"], false);
    assert_eq!(phone.view("id", "status")["text"], "clicked");
    assert!(phone
        .refused("long_press", json!({"id": "pass", "duration_ms": 200}))
        .contains("400"));

    let attempts = phone.view("id", "log")["text"].clone();
    // The pad records the last touch. A drag leaves it on up, after several moves.
    let pad = phone.view("id", "pad");
    let (x, y) = center(&pad);
    phone.call(
        "swipe",
        json!({"x1": x, "y1": y, "x2": x + 40, "y2": y, "duration_ms": 200}),
    );
    let log = phone.view("id", "log")["text"].as_str().unwrap().to_owned();
    let parts: Vec<_> = log.split(' ').collect();
    assert_eq!(parts[0], "1", "{log}");
    assert_eq!(
        (attempts.as_str(), parts[3], parts[4]),
        (Some("attempts 1"), "12", "0"),
        "{log}"
    );

    let inner = phone.view("id", "inner");
    assert_eq!(inner["scrollable"], true);
    let (x, y) = center(&inner);
    let moved = phone.call(
        "scroll",
        json!({"direction": "down", "amount": 40, "x": x, "y": y}),
    );
    assert_eq!(moved["scrolled"], 40);
    let inner = phone.view("id", "inner");
    let texts: Vec<_> = children(&inner["children"][0])
        .iter()
        .map(|v| v["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts.first().copied(), Some("Inner 2"));
    assert!(!texts.contains(&"Inner 1"));

    let list = phone.view("id", "list");
    let (x, y) = center(&list);
    let moved = phone.call(
        "scroll",
        json!({"direction": "down", "amount": 50, "x": x, "y": y}),
    );
    assert_eq!(moved["scrolled"], 50);
    let rows: Vec<_> = children(&phone.view("id", "list"))
        .iter()
        .map(|v| v["text"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(rows.first().map(String::as_str), Some("Row 2"));

    let across = phone.view("id", "across");
    let (x, y) = center(&across);
    let before = phone.view("text", "Middle")["bounds"]["x"]
        .as_u64()
        .unwrap();
    phone.call(
        "scroll",
        json!({"direction": "right", "amount": 80, "x": x, "y": y}),
    );
    let after = phone.view("text", "Middle")["bounds"]["x"]
        .as_u64()
        .unwrap();
    assert!(after < before);

    // The override runs first. Only the second back, which calls super, leaves.
    assert_eq!(phone.press("back")["foreground"], GESTURES);
    assert_eq!(phone.view("id", "status")["text"], "stay 1");
    assert!(phone.press("back")["foreground"].is_null());
    phone.close();
}
