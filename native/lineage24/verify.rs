// Offline validation only. Never execute or print untrusted guest text.
fn verified(log: &str) -> bool {
    let mut phase = 0;
    let mut ready = false;
    for l in log.lines() {
        if l.contains("InitFatalReboot:") || l.contains("Kernel panic") {
            return false;
        }
        if l.contains("generic init first stage started!") {
            phase = 0;
            ready = false;
        }
        if l.starts_with("GW_STATE ") {
            ready = l.trim() == "GW_STATE 1 running running";
            if !ready {
                phase = 0;
            }
        }
        if ready && l.contains("mCurrentFocus=") {
            ready = false;
            if l.contains(".Launcher}")
                || l.contains("trebuchet/")
                || l.contains("com.android.launcher3/")
            {
                phase = if phase >= 2 { 3 } else { 1 };
            } else if phase == 1 && l.contains("com.android.settings/") {
                phase = 2;
            }
        }
    }
    phase == 3
}
fn main() -> std::io::Result<()> {
    use std::io::Read;
    let mut data = Vec::new();
    std::io::stdin()
        .take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut data)?;
    if data.len() > 16 * 1024 * 1024 || !verified(&String::from_utf8_lossy(&data)) {
        eprintln!("Belum terverifikasi: perlu Home -> Settings -> Home dan layanan aktif");
        std::process::exit(2);
    }
    println!("Boot + SurfaceFlinger + Zygote + Home -> Settings -> Home OK");
    Ok(())
}
#[test]
fn rejects_boot_only() {
    assert!(!verified(
        "init: processing action (sys.boot_completed=1) from (x)"
    ));
    assert!(!verified("GW_STATE 1 running running\nmCurrentFocus=null"));
}
#[test]
fn needs_round_trip() {
    let home =
        "GW_STATE 1 running running\nmCurrentFocus=Window{a u0 com.android.launcher3/.Launcher}\n";
    let prefs =
        "GW_STATE 1 running running\nmCurrentFocus=Window{a u0 com.android.settings/.Settings}\n";
    let pair = format!("{home}{prefs}");
    assert!(!verified(&pair));
    assert!(verified(&format!("{pair}{home}")));
    assert!(!verified(&format!("{pair}{home}InitFatalReboot: signal 6")));
}
