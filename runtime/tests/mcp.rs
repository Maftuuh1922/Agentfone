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
        Self::start_with(apps, &[])
    }
    fn start_with(apps: &Path, flags: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_phone-runtime"))
            .arg("--mcp")
            .args(flags)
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

fn drive(phone: &mut Client, package: &str) -> Vec<Value> {
    let mut shots = Vec::new();
    let launch = phone.call("launch_app", json!({"package": package}));
    shots.push(json!({
        "dump": phone.call("dump_ui", json!({})),
        "png": phone.png(),
        "effects": launch["effects"],
    }));
    if package == COURT {
        let plus = phone.view("text", "+3 Points");
        let tapped = phone.call("tap", json!({
            "x": plus["bounds"]["x"].as_u64().unwrap() + plus["bounds"]["width"].as_u64().unwrap() / 2,
            "y": plus["bounds"]["y"].as_u64().unwrap() + plus["bounds"]["height"].as_u64().unwrap() / 2,
        }));
        shots.push(json!({
            "dump": phone.call("dump_ui", json!({})),
            "png": phone.png(),
            "effects": tapped["effects"],
        }));
    } else if package == TWO {
        let field = phone.view("id", "editText_main");
        phone.tap(&field);
        let typed = phone.call("type_text", json!({"text": "Hi"}));
        shots.push(json!({
            "dump": phone.call("dump_ui", json!({})),
            "png": phone.png(),
            "effects": typed["effects"],
        }));
    } else {
        let button = phone.view("id", "button");
        let tapped = phone.call("tap", json!({
            "x": button["bounds"]["x"].as_u64().unwrap() + button["bounds"]["width"].as_u64().unwrap() / 2,
            "y": button["bounds"]["y"].as_u64().unwrap() + button["bounds"]["height"].as_u64().unwrap() / 2,
        }));
        shots.push(json!({
            "dump": phone.call("dump_ui", json!({})),
            "png": phone.png(),
            "effects": tapped["effects"],
        }));
    }
    shots
}

#[test]
#[ignore = "requires real API 37 framework and the CourtCounter, TwoActivities and DialogForAlert APKs"]
fn deterministic_runs_match_byte_for_byte() {
    let apps = Apps::new("det", &["COURT_APK", "TWO_APK", "DIALOG_APK"]);
    let dialog = "com.example.android.dialogforalert";
    for package in [COURT, TWO, dialog] {
        let mut runs = Vec::new();
        for _ in 0..2 {
            let mut phone = Client::start_with(&apps.0, &["--deterministic", "--seed", "7"]);
            runs.push(drive(&mut phone, package));
            phone.close();
        }
        assert_eq!(runs[0], runs[1], "{package}");
        assert!(runs[0][1]["effects"]["ui_diff"].is_object());
    }
}

#[test]
#[ignore = "requires real API 37 framework and COURT_APK from court.sh"]
fn rewind_restores_the_earlier_screen() {
    let apps = Apps::new("rewind", &["COURT_APK"]);
    let mut phone = Client::start_with(&apps.0, &["--deterministic", "--seed", "3"]);
    phone.call(
        "phone_start",
        json!({"engine": "lite", "deterministic": true, "seed": 3}),
    );
    phone.launch(COURT);
    let mut dumps = vec![phone.call("dump_ui", json!({}))];
    let mut shots = vec![phone.png()];
    let plus = phone.view("text", "+3 Points");
    for _ in 0..9 {
        phone.tap(&plus);
        dumps.push(phone.call("dump_ui", json!({})));
        shots.push(phone.png());
    }
    assert_eq!(phone.view("id", "team_a_score")["text"], "27");
    let timeline = phone.call("timeline", json!({}));
    assert_eq!(timeline["steps"].as_array().unwrap().len(), 10);
    let back = phone.call("rewind", json!({"step": 5}));
    assert_eq!(back["step"], 5);
    assert_eq!(phone.call("dump_ui", json!({})), dumps[4]);
    assert_eq!(phone.png(), shots[4]);
    assert_eq!(phone.view("id", "team_a_score")["text"], "12");
    let kept = phone.call("timeline", json!({}));
    assert_eq!(kept["steps"].as_array().unwrap().len(), 5);
    assert_eq!(kept["branches"].as_array().unwrap().len(), 1);
    let explained = phone.call("explain_last_action", json!({}));
    assert!(explained["code"].is_array());
    phone.close();
}

#[test]
#[ignore = "requires real API 37 framework and the crash fixture from xml.sh"]
fn rewind_to_crash_restores_the_step_before() {
    let apk = crash_apk();
    let mut phone = Client::start_with(&apk, &["--deterministic", "--seed", "1"]);
    assert_eq!(phone.view("id", "status")["text"], "ready");
    let before = phone.png();
    let dump = phone.call("dump_ui", json!({}));
    let boom = phone.view("id", "boom");
    let (x, y) = center(&boom);
    let crashed = phone.request("tap", json!({"x": x, "y": y}));
    assert_eq!(crashed["isError"], true, "{crashed}");
    assert!(crashed["structuredContent"]["effects"]["logs"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line == "crash: before stop"));
    assert!(crashed["structuredContent"]["effects"]["code"].is_array());
    let timeline = phone.call("timeline", json!({}));
    let steps = timeline["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 1);
    assert!(steps[0]["crash"].is_string());
    let back = phone.call("rewind_to_crash", json!({}));
    assert_eq!(back["step"], 0);
    assert!(back["crash"].is_string());
    assert!(back["effects"]["code"].is_array());
    assert_eq!(phone.call("dump_ui", json!({})), dump);
    assert_eq!(phone.png(), before);
    phone.close();
}

fn crash_apk() -> std::path::PathBuf {
    std::env::var_os("CRASH_APK")
        .map(Into::into)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("target/crash.apk"))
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

#[test]
#[ignore = "requires real API 37 framework and COURT_APK from court.sh"]
fn lifecycle_install_and_element_tools() {
    let apps = Apps::new("life", &["COURT_APK"]);
    let mut phone = Client::start(&apps.0);
    let status = phone.call("phone_status", json!({}));
    assert_eq!(status["engine"], "lite");
    assert_eq!(status["ready"], true);
    phone.launch(COURT);
    let plus = phone.view("text", "+3 Points");
    phone.tap(&plus);
    phone.call("wait_for", json!({"id": "team_a_score", "text": "3"}));
    let tapped = phone.call("tap_element", json!({"text": "Reset"}));
    assert_eq!(tapped["target"]["text"], "Reset");
    assert!(tapped["effects"]["ui_diff"].is_object());
    assert_eq!(phone.view("id", "team_a_score")["text"], "0");
    phone.tap(&plus);
    let logs = phone.call("logs", json!({}));
    assert!(logs["code"].is_array());
    let saved = phone.png();
    phone.call("snapshot_save", json!({"name": "scored"}));
    phone.call("tap_element", json!({"text": "Reset"}));
    assert_eq!(phone.view("id", "team_a_score")["text"], "0");
    phone.call("snapshot_restore", json!({"name": "scored"}));
    assert_eq!(phone.png(), saved);
    phone.call("stop_app", json!({}));
    assert!(phone.call("list_apps", json!({}))["foreground"].is_null());
    phone.launch(COURT);
    phone.call("reload", json!({"keep_state": false}));
    assert_eq!(phone.view("id", "team_a_score")["text"], "0");
    phone.call("phone_stop", json!({}));
    assert_eq!(phone.call("phone_status", json!({}))["ready"], false);
    let stopped = phone.refused("launch_app", json!({"package": COURT}));
    assert!(stopped.contains("phone_start"));
    assert!(phone
        .refused("press_key", json!({"key": "home"}))
        .contains("phone_start"));
    assert!(phone
        .refused("rewind", json!({"step": 0}))
        .contains("phone_start"));
    phone.call(
        "phone_start",
        json!({"engine": "lite", "deterministic": false, "seed": 0}),
    );
    phone.launch(COURT);
    assert_eq!(
        phone.refused(
            "phone_start",
            json!({"engine": "auto", "deterministic": false, "seed": 0})
        ),
        "The VM engine is not available."
    );
    phone.close();
}

#[test]
#[ignore = "requires real API 37 framework and COURT_APK from court.sh"]
fn build_and_run_opens_the_built_apk() {
    let apps = Apps::new("build", &[]);
    let project = std::env::temp_dir().join(format!("phone-project-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(project.join("app/build/outputs/apk/debug")).unwrap();
    std::fs::create_dir_all(project.join("build/outputs/apk")).unwrap();
    std::fs::write(project.join("build/outputs/apk/stale.apk"), b"stale").unwrap();
    let apk = std::env::var_os("COURT_APK").unwrap();
    let script = format!(
        "#!/bin/sh\ncp '{}' '{}/app/build/outputs/apk/debug/app-debug.apk'\n",
        apk.to_string_lossy(),
        project.display()
    );
    let gradlew = project.join("gradlew");
    std::fs::write(&gradlew, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(&gradlew).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&gradlew, permissions).unwrap();
    }
    let mut phone = Client::start_with(&apps.0, &["--deterministic", "--seed", "2"]);
    let built = phone.call("build_and_run", json!({"project": project}));
    assert_eq!(built["foreground"], COURT);
    assert_eq!(phone.view("id", "team_a_score")["text"], "0");
    let plus = phone.view("text", "+3 Points");
    phone.tap(&plus);
    assert_eq!(phone.view("id", "team_a_score")["text"], "3");
    let again = phone.call("build_and_run", json!({"project": project}));
    assert_eq!(again["foreground"], COURT);
    assert_eq!(phone.view("id", "team_a_score")["text"], "0");
    let up_to_date = project.join("gradlew");
    std::fs::write(
        &up_to_date,
        "#!/bin/sh\n# The debug APK is already current.\nexit 0\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(&up_to_date).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&up_to_date, permissions).unwrap();
    }
    let current = phone.call("build_and_run", json!({"project": project}));
    assert_eq!(current["foreground"], COURT);
    let built_steps = phone.call("timeline", json!({}));
    let build_step = built_steps["steps"]
        .as_array()
        .unwrap()
        .iter()
        .rposition(|step| step["tool"] == "build_and_run")
        .unwrap() as u64
        + 1;
    phone.tap(&plus);
    assert_eq!(phone.view("id", "team_a_score")["text"], "3");
    phone.call("rewind", json!({"step": build_step}));
    assert_eq!(phone.view("id", "team_a_score")["text"], "0");
    phone.call("uninstall_app", json!({"package": COURT}));
    assert!(phone.call("list_apps", json!({}))["apps"]
        .as_array()
        .unwrap()
        .is_empty());
    phone.close();
    let _ = std::fs::remove_dir_all(&project);
}

#[test]
#[ignore = "requires real API 37 framework and COURT_APK from court.sh"]
fn install_and_rewind_do_not_repeat_catalog_changes() {
    let apps = Apps::new("catalog", &[]);
    let source = std::env::temp_dir().join(format!("phone-source-{}.apk", std::process::id()));
    std::fs::copy(std::env::var_os("COURT_APK").unwrap(), &source).unwrap();
    let before = std::fs::read(&source).unwrap();
    let mut phone = Client::start_with(&apps.0, &["--deterministic", "--seed", "4"]);
    phone.call("install_apk", json!({"path": source}));
    assert_eq!(std::fs::read(&source).unwrap(), before);
    phone.launch(COURT);
    let refused = phone.refused("rewind", json!({"step": 0}));
    assert!(refused.contains("install"));
    let timeline = phone.call("timeline", json!({}));
    let install_step = timeline["steps"].as_array().unwrap().len() as u64;
    phone.call("rewind", json!({"step": install_step}));
    assert_eq!(
        phone.call("list_apps", json!({}))["apps"][0]["package"],
        COURT
    );
    phone.call("record", json!({"action": "start"}));
    phone.launch(COURT);
    phone.call("install_apk", json!({"path": source}));
    let tape = phone.call("record", json!({"action": "stop"}));
    assert_eq!(tape["actions"].as_array().unwrap().len(), 1);
    assert_eq!(tape["actions"][0]["tool"], "launch_app");
    let replayed = phone.refused(
        "replay",
        json!({"actions": [{"tool": "install_apk", "arguments": {"path": source}}]}),
    );
    assert!(replayed.contains("recorded phone actions"));
    phone.close();
    let _ = std::fs::remove_file(&source);
}

#[test]
#[ignore = "requires real API 37 framework and COURT_APK from court.sh"]
fn rewind_to_uninstall_does_not_reopen_the_removed_apk() {
    let apps = Apps::new("gone", &["COURT_APK"]);
    let mut phone = Client::start_with(&apps.0, &["--deterministic", "--seed", "5"]);
    phone.launch(COURT);
    phone.call("uninstall_app", json!({"package": COURT}));
    let timeline = phone.call("timeline", json!({}));
    let step = timeline["steps"].as_array().unwrap().len() as u64;
    assert_eq!(
        timeline["steps"][step as usize - 1]["tool"],
        "uninstall_app"
    );
    phone.call("rewind", json!({"step": step}));
    assert!(phone.call("list_apps", json!({}))["foreground"].is_null());
    assert!(phone.call("list_apps", json!({}))["apps"]
        .as_array()
        .unwrap()
        .is_empty());
    phone.close();
}

#[test]
#[ignore = "requires real API 37 framework and COURT_APK from court.sh"]
fn snapshot_restore_is_a_rewind_barrier() {
    let apps = Apps::new("snap", &["COURT_APK"]);
    let mut phone = Client::start_with(&apps.0, &["--deterministic", "--seed", "6"]);
    phone.launch(COURT);
    phone.call("snapshot_save", json!({"name": "start"}));
    let plus = phone.view("text", "+3 Points");
    phone.tap(&plus);
    phone.call("snapshot_restore", json!({"name": "start"}));
    assert_eq!(phone.view("id", "team_a_score")["text"], "0");
    let timeline = phone.call("timeline", json!({}));
    let step = timeline["steps"].as_array().unwrap().len() as u64;
    assert_eq!(
        timeline["steps"][step as usize - 1]["tool"],
        "snapshot_restore"
    );
    phone.tap(&plus);
    phone.call("rewind", json!({"step": step}));
    assert_eq!(phone.view("id", "team_a_score")["text"], "0");
    assert!(phone
        .refused("rewind", json!({"step": step - 1}))
        .contains("snapshot restore"));
    phone.close();
}

#[test]
#[ignore = "requires real API 37 framework and the swap fixtures from xml.sh"]
fn replacing_an_installed_apk_drops_the_running_session() {
    let apps = Apps::new("swap", &[]);
    let first = swap_apk("SWAP_A_APK", "swap-a.apk");
    let second = swap_apk("SWAP_B_APK", "swap-b.apk");
    let mut phone = Client::start(&apps.0);
    phone.call("install_apk", json!({"path": first}));
    phone.launch("dev.lab.swap");
    assert_eq!(phone.view("id", "status")["text"], "one");
    let bad = std::env::temp_dir().join(format!("phone-bad-{}.apk", std::process::id()));
    std::fs::write(&bad, b"no zip").unwrap();
    assert!(phone
        .refused("install_apk", json!({"path": bad}))
        .contains("readable"));
    assert_eq!(phone.view("id", "status")["text"], "one");
    phone.call("install_apk", json!({"path": second}));
    phone.launch("dev.lab.swap");
    assert_eq!(phone.view("id", "status")["text"], "two");
    phone.close();
    let _ = std::fs::remove_file(&bad);
}

#[test]
#[ignore = "requires real API 37 framework and DIALOG_APK from compat.sh"]
fn dialog_buttons_run_their_listeners() {
    let apk = std::env::var_os("DIALOG_APK").unwrap();
    let mut phone = Client::start(Path::new(&apk));
    let button = phone.view("id", "button");
    phone.tap(&button);
    let ok = phone.view("text", "OK");
    phone.tap(&ok);
    assert_eq!(phone.view("text", "Pressed OK")["text"], "Pressed OK");
    assert!(phone
        .roots()
        .iter()
        .all(|root| find(root, "text", "OK").is_none()));
    phone.tap(&button);
    let cancel = phone.view("text", "Cancel");
    phone.tap(&cancel);
    assert_eq!(
        phone.view("text", "Pressed Cancel")["text"],
        "Pressed Cancel"
    );
    phone.close();
}

#[test]
#[ignore = "requires real API 37 framework and DROID_APK from compat.sh"]
fn droidcafe_fab_opens_the_order_screen() {
    let apk = std::env::var_os("DROID_APK").unwrap();
    let mut phone = Client::start(Path::new(&apk));
    let fab = phone.view("id", "fab");
    assert_eq!(fab["class"], "FloatingActionButton");
    assert_eq!(fab["clickable"], true);
    phone.tap(&fab);
    assert_eq!(phone.roots()[0]["class"], "ConstraintLayout");
    phone.press("back");
    assert_eq!(phone.view("id", "fab")["class"], "FloatingActionButton");
    phone.close();
}

#[test]
#[ignore = "requires real API 37 framework, PHONE_BOOT and RECYCLER_APK from compat.sh"]
fn recycler_scrolls_and_rows_run_their_clicks() {
    let apk = std::env::var_os("RECYCLER_APK").unwrap();
    let mut phone = Client::start(Path::new(&apk));
    assert_eq!(phone.view("text", "Word 0")["clickable"], true);
    phone.call(
        "scroll",
        json!({"direction": "down", "amount": 240, "x": 180, "y": 300}),
    );
    let row = phone.view("text", "Word 6");
    phone.tap(&row);
    assert_eq!(
        phone.view("text", "Clicked! Word 6")["text"],
        "Clicked! Word 6"
    );
    let fab = phone.view("id", "fab");
    phone.tap(&fab);
    assert_eq!(phone.view("text", "+ Word 20")["text"], "+ Word 20");
    phone.close();
}

#[test]
#[ignore = "requires real API 37 framework, PHONE_BOOT and ARRAY_APK from compat.sh"]
fn arraylist_adapter_fills_the_same_list() {
    let apk = std::env::var_os("ARRAY_APK").unwrap();
    let mut phone = Client::start(Path::new(&apk));
    assert_eq!(phone.view("text", "Word 0")["text"], "Word 0");
    let row = phone.view("text", "Word 1");
    phone.tap(&row);
    assert_eq!(
        phone.view("text", "Clicked! Word 1")["text"],
        "Clicked! Word 1"
    );
    phone.close();
}

#[test]
#[ignore = "requires real API 37 framework and TWO_APK from compat.sh"]
fn type_text_keeps_utf8_and_a_newline() {
    let apk = std::env::var_os("TWO_APK").unwrap();
    let mut phone = Client::start(Path::new(&apk));
    let field = phone.view("id", "editText_main");
    phone.tap(&field);
    let typed = phone.call("type_text", json!({"text": "café\nnext"}));
    assert_eq!(typed["focused"]["text"], "café\nnext");
    phone.close();
}

#[test]
#[ignore = "requires real API 37 framework and the multi-dex fixture from multidex.sh"]
fn second_dex_supplies_the_screen_text() {
    let apk = swap_apk("MULTI_APK", "multidex.apk");
    let mut phone = Client::start(&apk);
    assert_eq!(phone.view("id", "status")["text"], "from classes2");
    phone.close();
}

fn swap_apk(variable: &str, name: &str) -> std::path::PathBuf {
    std::env::var_os(variable)
        .map(Into::into)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target")
                .join(name)
        })
}
