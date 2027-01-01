use std::process::Command;
#[test]
fn cannot_use_apk_in_place_of_framework() {
    let out = Command::new(env!("CARGO_BIN_EXE_phone-runtime"))
        .args(["--framework", "target/hello.apk"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("framework rejected"));
}
#[test]
#[ignore = "requires local framework.jar from Android 17 system image"]
fn real_framework() {
    let out = Command::new(env!("CARGO_BIN_EXE_phone-runtime"))
        .arg("--framework")
        .arg(std::env::var_os("FRAMEWORK").unwrap())
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("getText executed"));
    assert!(out.status.success(), "{:?}", out);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("5 read-only DEX mappings"));
    for s in [
        "Landroid/app/Activity;",
        "Landroid/widget/TextView;",
        "Landroid/widget/Button;",
        "Landroid/widget/LinearLayout;",
        "Landroid/view/LayoutInflater;->inflate",
    ] {
        assert!(text.contains(s), "{text}");
    }
}
