use std::process::Command;
fn probe(file: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_phone-runtime"))
        .arg(file)
        .output()
        .unwrap()
}
#[test]
fn runs_activity() {
    let out = probe("target/hello.apk");
    assert!(out.status.success());
    assert_eq!(out.stdout, b"Hello from API 37\n");
}
#[test]
fn runs_changed_dex() {
    assert_eq!(probe("target/other.apk").stdout, b"A second greeting\n");
}
#[test]
fn fails_closed() {
    for path in ["Main.java", "target/negative.apk", "target/missing.apk"] {
        let out = probe(path);
        assert!(!out.status.success() && out.stdout.is_empty());
    }
}
