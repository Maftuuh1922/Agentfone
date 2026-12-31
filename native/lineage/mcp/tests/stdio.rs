use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};
fn rpc(input: &str, home: &str) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_gawai-native-mcp"))
        .env("HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}
#[test]
fn handshake() {
    let r = rpc(
        r#"{"jsonrpc":"2.0","method":"initialize","id":"abc","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","method":"ping","id":0}
"#,
        "target/missing",
    );
    assert_eq!(r.len(), 2);
    assert_eq!(r[0]["id"], "abc");
    assert_eq!(r[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(r[1]["result"], json!({}));
}
fn call(name: &str, args: Value) -> String {
    format!(
        "{}\n",
        json!({"jsonrpc":"2.0","method":"tools/call","id":1,"params":{"name":name,"arguments":args}})
    )
}
#[test]
fn schemas_and_invalid() {
    let mut input = String::from("{\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}\n");
    for (name, args) in [
        ("native_tap", json!({"x":1024,"y":0})),
        ("native_tap", json!({"x":1.0,"y":0})),
        ("native_tap", json!({"x":"0\nhome","y":0})),
        ("native_tap", json!({"x":0,"y":768})),
        ("native_home", json!({"cmd":"shell"})),
        ("native_swipe", json!({"x1":0,"x2":1,"y1":0,"y2":1,"ms":49})),
        (
            "native_swipe",
            json!({"x1":0,"x2":1,"y1":0,"y2":1,"ms":2001}),
        ),
        ("native_shell", json!({})),
    ] {
        input += &call(name, args)
    }
    let r = rpc(&input, "target/missing");
    assert_eq!(r[0]["error"]["code"], -32700);
    let tools = r[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 8);
    for tool in tools {
        assert_eq!(tool["inputSchema"]["additionalProperties"], false)
    }
    assert_eq!(r.len(), 10);
    for row in &r[2..] {
        assert_eq!(row["error"]["code"], -32602)
    }
}
#[test]
fn missing() {
    let r = rpc(&call("native_status", json!({})), "target/missing");
    assert_eq!(r[0]["result"]["isError"], true);
    assert!(r[0]["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("mcp.sock"));
}
use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::{fs::PermissionsExt, net::UnixListener},
};
fn fixture(
    label: &str,
    mode: u32,
    input: &str,
    exchanges: Vec<(&'static str, &'static str)>,
) -> Vec<Value> {
    let home = format!("target/{label}-{}", std::process::id());
    let path = format!("{home}/Library/Application Support/Gawai/native/lineage");
    fs::create_dir_all(&path).unwrap();
    let sock = format!("{path}/mcp.sock");
    let listener = UnixListener::bind(&sock).unwrap();
    fs::set_permissions(&sock, fs::Permissions::from_mode(mode)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let worker = std::thread::spawn(move || {
        for (expected, reply) in exchanges {
            let start = std::time::Instant::now();
            let mut s = loop {
                match listener.accept() {
                    Ok((s, _)) => break s,
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            && start.elapsed().as_secs() < 4 =>
                    {
                        std::thread::sleep(std::time::Duration::from_millis(5))
                    }
                    Err(e) => panic!("{expected}: {e}"),
                }
            };
            s.set_nonblocking(false).unwrap();
            let mut line = String::new();
            BufReader::new(&s).read_line(&mut line).unwrap();
            assert_eq!(line, expected);
            s.write_all(reply.as_bytes()).unwrap();
        }
    });
    let out = rpc(input, &home);
    fs::remove_dir_all(home).unwrap();
    worker.join().unwrap();
    out
}
#[test]
fn socket_ack() {
    let input = call("native_tap", json!({"x":1023,"y":0}))
        + &call(
            "native_swipe",
            json!({"x1":0,"y1":767,"x2":1023,"y2":0,"ms":2000}),
        )
        + &call("native_back", json!({}));
    let r = fixture(
        "ack",
        0o600,
        &input,
        vec![
            ("tap 1023 0\n", "{\"ok\":true}\n"),
            (
                "swipe 0 767 1023 0 2000\n",
                "{\"ok\":false,\"error\":\"no ACK\"}\n",
            ),
            ("back\n", "{\"ok\":true}"),
        ],
    );
    assert_eq!(r[0]["result"]["isError"], false);
    assert_eq!(r[1]["result"]["isError"], true);
    assert_eq!(r[1]["result"]["content"][0]["text"], "no ACK");
    assert_eq!(r[2]["result"]["isError"], true);
}
#[test]
fn read_tools() {
    let status = call("native_status", json!({}));
    let shot = call("native_screenshot", json!({}));
    let r=fixture("read",0o600,&(status.clone()+&status+&shot+&shot),vec![("status\n","{\"ok\":true,\"boot\":false,\"focus\":\"waiting\"}\n"),("status\n","{\"ok\":true}\n"),("screenshot\n","{\"ok\":true,\"png\":\"bad\"}\n"),("screenshot\n","{\"ok\":true,\"png\":\"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYGAAAAAEAAH2FzhVAAAAAElFTkSuQmCC\"}\n")]);
    let status: Value =
        serde_json::from_str(r[0]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(status["boot"], false);
    assert_eq!(status["focus"], "waiting");
    for row in &r[1..3] {
        assert_eq!(row["result"]["isError"], true)
    }
    assert_eq!(
        r[3]["result"]["content"][0],
        json!({"type":"image","mimeType":"image/png","data":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYGAAAAAEAAH2FzhVAAAAAElFTkSuQmCC"})
    );
}
#[test]
fn insecure_mode() {
    let r = fixture("mode", 0o666, &call("native_home", json!({})), vec![]);
    assert!(r[0]["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("0600"));
}

#[test]
fn strict_frames() {
    let mut input = " ".repeat(10 * 1024 * 1024);
    input.push('\n');
    input += r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"native_tap","arguments":{"x":1024,"x":0,"y":0}}}
{"jsonrpc":"2.0","id":2,"method":"tools/call","cmd":"extra","params":{"name":"native_home"}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"native_home","extra":1}}
{"jsonrpc":"2.0","method":"tools/call","params":{"name":"native_home"}}
{"jsonrpc":"2.0","id":4,"method":"ping"}
"#;
    let r = rpc(&input, "target/missing");
    assert_eq!(r.len(), 5);
    for row in &r[..4] {
        assert!(row["error"]["code"].is_number(), "{row}")
    }
    assert_eq!(r[4]["id"], 4);
}
