use std::{
    io::Write,
    process::{Command, Stdio},
};
#[test]
#[ignore = "requires real API 37 framework"]
fn click_dispatch() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_phone-runtime"))
        .arg("--ui")
        .arg(std::env::var_os("FRAMEWORK").unwrap())
        .arg("target/ui.apk")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"click 10 10\nclick 180 180\nedit sample\nkey 33\nkey 8\nclick 180 240\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        [
            "Ready to explore",
            "Ready to explore",
            "Ready to explore",
            "Ready to explore | sample",
            "Ready to explore | sample!",
            "Ready to explore | sample",
            "Hello, Android 17! | sample"
        ]
    );
}
#[test]
#[ignore = "requires real framework and TWO_APK from compat.sh"]
fn round_trip() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_phone-runtime"))
        .arg("--ui")
        .arg(std::env::var_os("FRAMEWORK").unwrap())
        .arg(std::env::var_os("TWO_APK").unwrap())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"click 100 600\nedit alpha\nclick 312 600\nclick 100 600\nedit beta\nclick 312 600\nquit\n").unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(text.contains("Message Received | alpha"));
    assert!(text.ends_with("Reply Received | beta | alpha\n"));
}
#[test]
#[ignore = "requires API 37 framework, PHONE_BOOT and RECYCLER_APK from compat.sh"]
fn recycler_population_loop() {
    let out = Command::new(env!("CARGO_BIN_EXE_phone-runtime"))
        .arg("--ui")
        .arg(std::env::var_os("FRAMEWORK").unwrap())
        .arg(std::env::var_os("RECYCLER_APK").unwrap())
        .env("PHONE_TRACE", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let trace = String::from_utf8(out.stderr).unwrap();
    assert!(trace.contains("onCreate pc=0027 op=13"));
    assert_eq!(trace.matches("onCreate pc=003e op=d8").count(), 20);
    assert!(trace.contains("LinkedList size=20\n"));
    assert!(trace.contains("onCreate pc=0041 op=14"));
    assert!(trace.contains("onCreate pc=0048 op=1f"));
    assert!(trace.contains("onCreate pc=0050 op=70"));
    assert!(
        out.status.success(),
        "{}",
        &trace[trace.len().saturating_sub(320)..]
    );
    let labels = String::from_utf8(out.stdout).unwrap();
    assert!(
        labels.starts_with("Word 0 | Word 1 | Word 2 | Word 3"),
        "{labels}"
    );
    assert!(labels.contains("Word 9"));
}
