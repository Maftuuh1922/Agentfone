//! Window loop for the no-argument Agentfone launcher and the lite home screen.
use crate::launcher::{self, Engine, Home};
use crate::library;
#[cfg(not(target_os = "macos"))]
use crate::screen::W;
use crate::screen::{Frame, H};
use crate::ui::{self, Phone};
use crate::update;
use crate::vm;
use std::{
    path::PathBuf,
    sync::{atomic::Ordering, Arc, Mutex},
    thread,
};

pub enum Next {
    Quit,
    Vm,
}

pub fn run(force: Option<Engine>, skip_picker: bool) -> Option<Next> {
    let mut frame = Frame::new()?;
    let mut window = Host::open()?;
    let mut remember = launcher::remembered().is_some();
    let mut engine = if skip_picker {
        force.or_else(launcher::remembered)
    } else {
        force
    };
    let mut hover = None;
    let mut update_ver = cached_update();
    if update::due() {
        match update::check(false) {
            Ok(Some(release)) => {
                let _ = std::fs::write(
                    launcher::data_dir().join("update-available"),
                    format!("{}\n", release.version),
                );
                update_ver = Some(release.version);
            }
            Ok(None) => {}
            Err(_) => {}
        }
    }
    loop {
        let chosen = match engine {
            Some(Engine::Vm) if launcher::vm_ready() => return Some(Next::Vm),
            Some(Engine::Auto) if launcher::vm_ready() => return Some(Next::Vm),
            Some(Engine::Vm) | Some(Engine::Auto) => {
                match offer_vm(&mut frame, &mut window, engine == Some(Engine::Auto))? {
                    VmOffer::Ready => return Some(Next::Vm),
                    VmOffer::Lite => Engine::Lite,
                    VmOffer::Back => {
                        engine = None;
                        continue;
                    }
                    VmOffer::Quit => return Some(Next::Quit),
                }
            }
            Some(Engine::Lite) => Engine::Lite,
            None => {
                launcher::paint_picker(
                    &mut frame,
                    hover,
                    None,
                    remember,
                    launcher::tick(),
                    None,
                    update_ver.as_deref(),
                )?;
                match window.next(&frame)? {
                    Input::Move(x, y) => {
                        hover = launcher::hit_picker(x, y);
                        continue;
                    }
                    Input::Tap(x, y) if update_ver.is_some() && launcher::hit_banner(x, y) => {
                        apply_update(&mut update_ver);
                        continue;
                    }
                    Input::Tap(x, y) if launcher::hit_remember(x, y) => {
                        remember = !remember;
                        if !remember {
                            launcher::remember(None);
                        }
                        continue;
                    }
                    Input::Tap(x, y) => {
                        let Some(choice) = launcher::hit_picker(x, y) else {
                            continue;
                        };
                        if remember {
                            launcher::remember(Some(choice));
                        }
                        engine = Some(choice);
                        continue;
                    }
                    Input::Idle => continue,
                    Input::Key(_) | Input::Up => continue,
                    Input::Close => return Some(Next::Quit),
                }
            }
        };
        if chosen == Engine::Lite {
            match lite(&mut frame, &mut window, &mut update_ver)? {
                Lite::Switch => {
                    engine = None;
                    hover = None;
                }
                Lite::Quit => return Some(Next::Quit),
            }
        }
    }
}

fn cached_update() -> Option<String> {
    let text = std::fs::read_to_string(launcher::data_dir().join("update-available")).ok()?;
    let version = text.trim();
    if version.is_empty() || !update::newer(version, update::current_version()) {
        None
    } else {
        Some(version.to_owned())
    }
}

fn apply_update(slot: &mut Option<String>) {
    match update::check(true) {
        Ok(Some(release)) => {
            if update::apply(&release).is_ok() {
                *slot = None;
            }
        }
        _ => *slot = None,
    }
}

enum VmOffer {
    Ready,
    Lite,
    Back,
    Quit,
}

fn offer_vm(frame: &mut Frame, window: &mut Host, auto: bool) -> Option<VmOffer> {
    let manifest = vm::fetch_manifest();
    let (version, size, note) = match &manifest {
        Ok(image) => (image.version.clone(), image.size, String::new()),
        Err(err) => ("belum diterbitkan".into(), vm::PLANNED_SIZE, err.clone()),
    };
    if vm::image_ready() && !vm::needs_download(&version) {
        if launcher::vm_binary().is_some() {
            return Some(VmOffer::Ready);
        }
        // Image is present, but the native VM launcher is not on this machine.
        return wait_note(
            frame,
            window,
            "Gambar VM ada. Peluncur VM belum terpasang.",
            auto,
        );
    }
    loop {
        launcher::paint_consent(
            frame,
            &launcher::Consent {
                version: &version,
                size,
                note: &note,
            },
            launcher::tick(),
        )?;
        match window.next(frame)? {
            Input::Tap(x, y) if launcher::hit_consent_ok(x, y) => {
                if manifest.is_err() {
                    return wait_note(frame, window, "Manifest VM belum bisa diunduh.", auto);
                }
                match download_vm(frame, window, manifest.as_ref().unwrap())? {
                    VmOffer::Ready | VmOffer::Lite | VmOffer::Back | VmOffer::Quit => {
                        return Some(if launcher::vm_ready() {
                            VmOffer::Ready
                        } else if auto {
                            VmOffer::Lite
                        } else {
                            VmOffer::Back
                        });
                    }
                }
            }
            Input::Tap(x, y) if launcher::hit_consent_cancel(x, y) => {
                return Some(if auto { VmOffer::Lite } else { VmOffer::Back });
            }
            Input::Close => return Some(VmOffer::Quit),
            _ => {}
        }
    }
}

fn wait_note(frame: &mut Frame, window: &mut Host, note: &str, auto: bool) -> Option<VmOffer> {
    loop {
        launcher::paint_consent(
            frame,
            &launcher::Consent {
                version: "-",
                size: 0,
                note,
            },
            launcher::tick(),
        )?;
        match window.next(frame)? {
            Input::Tap(_, _) => return Some(if auto { VmOffer::Lite } else { VmOffer::Back }),
            Input::Close => return Some(VmOffer::Quit),
            _ => {}
        }
    }
}

fn download_vm(frame: &mut Frame, window: &mut Host, image: &vm::Image) -> Option<VmOffer> {
    let progress = Arc::new(vm_progress(image.size));
    let flag = progress.clone();
    let version = image.version.clone();
    let worker = image.clone();
    let result = Arc::new(Mutex::new(None));
    let slot = result.clone();
    thread::spawn(move || {
        let outcome = vm::install_image(&worker, &flag);
        *slot.lock().unwrap() = Some(outcome);
    });
    loop {
        let pct = progress.percent();
        launcher::paint_progress(frame, &version, pct, launcher::tick())?;
        if let Some(outcome) = result.lock().unwrap().clone() {
            return Some(match outcome {
                Ok(_) if launcher::vm_binary().is_some() => VmOffer::Ready,
                Ok(_) => VmOffer::Back,
                Err(_) => VmOffer::Back,
            });
        }
        match window.next_wait(frame, 120)? {
            Input::Tap(x, y) if launcher::hit_consent_cancel(x, y) => {
                progress.cancel.store(true, Ordering::Relaxed);
            }
            Input::Close => {
                progress.cancel.store(true, Ordering::Relaxed);
                return Some(VmOffer::Quit);
            }
            _ => {}
        }
    }
}

fn vm_progress(total: u64) -> crate::fetch::Progress {
    crate::fetch::Progress::new(total)
}

enum Lite {
    #[allow(dead_code)]
    Switch,
    Quit,
}

fn lite(frame: &mut Frame, window: &mut Host, update_ver: &mut Option<String>) -> Option<Lite> {
    let jar = launcher::framework();
    let getter = jar.as_deref().and_then(ui::getter);
    let mut note = if getter.is_none() {
        "framework.jar belum ada".to_owned()
    } else {
        String::new()
    };
    let mut apps = library::list();
    let mut phone: Option<Phone> = None;
    let mut parked: Vec<(String, Phone)> = Vec::new();
    let mut settings = false;
    let mut browse: Option<(PathBuf, Vec<launcher::Browse>)> = None;
    let mut pane = launcher::Pane::Home;
    let mut query = String::new();
    let mut notices: Vec<String> = Vec::new();
    let mut wallpaper = true;
    let mut menu: Option<usize> = None;
    let mut press: Option<(usize, usize)> = None;
    let mut held = false;
    loop {
        let clock = launcher::clock();
        if let Some(open) = phone.as_mut() {
            let mut pixels = open.pixels().to_vec();
            launcher::paint_chrome(&mut pixels, &clock, "LITE");
            frame.pixels.copy_from_slice(&pixels);
            frame.damage = Some([0, H]);
        } else {
            let view_browse = browse.as_ref().map(|(_, entries)| entries.as_slice());
            let recent_names: Vec<String> = parked.iter().map(|(name, _)| name.clone()).collect();
            let ram = rss_label();
            let place = location_label();
            launcher::paint_home(
                frame,
                &Home {
                    apps: &apps,
                    note: &note,
                    engine: "LITE",
                    clock: &clock,
                    update: update_ver.as_deref(),
                    settings,
                    updates_on: update::updates_enabled(),
                    browse: view_browse,
                    pane,
                    query: &query,
                    notices: &notices,
                    recents: &recent_names,
                    wallpaper,
                    menu,
                    ram: &ram,
                    network: crate::radio::network_on(),
                    location: &place,
                },
                launcher::tick(),
            )?;
        }
        let wait = if press.is_some() && !held {
            480
        } else {
            u32::MAX
        };
        match window.next_wait(frame, wait)? {
            Input::Move(x, y) => {
                if let Some((px, py)) = press {
                    if y + 40 < py && phone.is_none() {
                        pane = launcher::Pane::Drawer;
                        press = None;
                    } else if py < 28 && y > py + 40 {
                        pane = launcher::Pane::Shade;
                        press = None;
                    }
                    let _ = (x, px);
                }
            }
            Input::Idle => {
                if let (Some((x, y)), false) = (press, held) {
                    held = true;
                    if phone.is_none() && pane == launcher::Pane::Home {
                        let top = launcher::home_top(update_ver.is_some());
                        menu = launcher::hit_app(apps.len(), x, y, top)
                            .or_else(|| launcher::hit_dock(apps.len(), x, y));
                    }
                }
            }
            Input::Up => {
                if let Some((x, y)) = press.take() {
                    if !held {
                        if let Some(open) = phone.as_mut() {
                            if let Some(nav) = launcher::hit_nav(x, y) {
                                match nav {
                                    0 => {
                                        if open.back()? {
                                            phone = None;
                                        }
                                    }
                                    1 => {
                                        if let Some(open) = phone.take() {
                                            park(&mut parked, open, "Aplikasi");
                                        }
                                        pane = launcher::Pane::Home;
                                    }
                                    _ => {
                                        if let Some(open) = phone.take() {
                                            park(&mut parked, open, "Aplikasi");
                                        }
                                        pane = launcher::Pane::Recents;
                                    }
                                }
                            } else if (28..600).contains(&y) {
                                open.tap(x, y)?;
                                if let Some(text) = open.toast() {
                                    if notices.last() != Some(&text) {
                                        notices.push(text);
                                    }
                                }
                            }
                            held = false;
                            continue;
                        }
                        home_tap(
                            x,
                            y,
                            &mut pane,
                            &mut query,
                            &mut menu,
                            &mut wallpaper,
                            &mut settings,
                            &mut phone,
                            &mut parked,
                            &mut apps,
                            &mut note,
                            &mut browse,
                            &getter,
                            update_ver,
                        );
                    }
                }
                held = false;
            }
            Input::Close => return Some(Lite::Quit),
            Input::Key(key) => {
                if let Some(open) = phone.as_mut() {
                    open.key(key)?;
                } else if pane == launcher::Pane::Drawer {
                    if key == 8 {
                        query.pop();
                    } else if (32..127).contains(&key) {
                        query.push(char::from_u32(key as u32).unwrap_or('?'));
                    }
                }
            }
            Input::Tap(x, y) => {
                press = Some((x, y));
                held = false;
            }
        }
        if phone.is_none() && browse.is_none() {
            apps = library::list();
        }
    }
}

fn park(parked: &mut Vec<(String, Phone)>, open: Phone, name: &str) {
    if parked.len() >= 2 {
        parked.remove(0);
    }
    parked.push((name.to_owned(), open));
}

fn rss_label() -> String {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return launcher::LITE_RAM.into();
    };
    let kib = status.lines().find_map(|line| {
        line.strip_prefix("VmRSS:")
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|n| n.parse::<u64>().ok())
    });
    match kib {
        Some(kib) => format!("{:.1} MiB", kib as f64 / 1024.0),
        None => launcher::LITE_RAM.into(),
    }
}

fn location_label() -> String {
    match crate::radio::peek_location() {
        Some(fix) => format!("{:.5}, {:.5}", fix.lat, fix.lon),
        None => "Belum diatur".into(),
    }
}

#[allow(clippy::too_many_arguments)]
fn home_tap(
    x: usize,
    y: usize,
    pane: &mut launcher::Pane,
    query: &mut String,
    menu: &mut Option<usize>,
    wallpaper: &mut bool,
    settings: &mut bool,
    phone: &mut Option<Phone>,
    parked: &mut Vec<(String, Phone)>,
    apps: &mut Vec<library::App>,
    note: &mut String,
    browse: &mut Option<(PathBuf, Vec<launcher::Browse>)>,
    getter: &Option<std::rc::Rc<crate::framework::TextGetter>>,
    update_ver: &mut Option<String>,
) {
    if let Some(nav) = launcher::hit_nav(x, y) {
        match nav {
            0 => {
                if *pane != launcher::Pane::Home {
                    *pane = launcher::Pane::Home;
                    *menu = None;
                }
            }
            1 => {
                *pane = launcher::Pane::Home;
                *menu = None;
                query.clear();
            }
            _ => *pane = launcher::Pane::Recents,
        }
        return;
    }
    if launcher::hit_status(y) {
        *pane = if *pane == launcher::Pane::Shade {
            launcher::Pane::Home
        } else {
            launcher::Pane::Shade
        };
        return;
    }
    if let Some(index) = *menu {
        match launcher::hit_menu(y) {
            Some(0) => {
                if let Some(app) = apps.get(index) {
                    *note = format!("{} · {}", app.label, app.package);
                }
            }
            Some(1) => {
                if let Some(app) = apps.get(index) {
                    let _ = library::remove(&app.path);
                    *apps = library::list();
                }
            }
            _ => {}
        }
        *menu = None;
        return;
    }
    if *pane == launcher::Pane::About {
        if launcher::hit_about_wallpaper(y) {
            *wallpaper = !*wallpaper;
        } else if launcher::hit_about_switch(y) {
            *settings = true;
        } else if launcher::hit_about_network(y) {
            crate::radio::set_network(!crate::radio::network_on());
        } else if launcher::hit_about_location(y) {
            *pane = launcher::Pane::Location;
        }
        return;
    }
    if *settings {
        if launcher::hit_settings_switch(x, y) {
            *settings = false;
        } else if launcher::hit_settings_updates(x, y) {
            crate::update::set_updates(!crate::update::updates_enabled());
        } else if launcher::hit_settings_network(x, y) {
            crate::radio::set_network(!crate::radio::network_on());
        } else if launcher::hit_settings_location(x, y) {
            *settings = false;
            *pane = launcher::Pane::Location;
        } else if launcher::hit_settings_close(x, y) {
            *settings = false;
        }
        return;
    }
    if *pane == launcher::Pane::Location {
        match launcher::hit_location_preset(y) {
            Some(0) => crate::radio::set_location(-6.2088, 106.8456, 5.0),
            Some(1) => crate::radio::set_location(-6.9175, 107.6191, 5.0),
            Some(2) => crate::radio::set_location(-7.2575, 112.7521, 5.0),
            Some(3) => *pane = launcher::Pane::Laptop,
            _ => *pane = launcher::Pane::Home,
        }
        return;
    }
    if *pane == launcher::Pane::Laptop {
        if launcher::hit_laptop_deny(x, y) {
            *pane = launcher::Pane::Location;
            return;
        }
        if launcher::hit_laptop_allow(x, y) {
            if let Ok(text) = std::env::var("AGENTFONE_HOST_LOCATION") {
                let mut parts = text.split_whitespace();
                if let (Some(lat), Some(lon)) = (parts.next(), parts.next()) {
                    if let (Ok(lat), Ok(lon)) = (lat.parse(), lon.parse()) {
                        crate::radio::set_location(lat, lon, 20.0);
                    }
                }
            }
        }
        *pane = launcher::Pane::Location;
        return;
    }
    if *pane == launcher::Pane::Shade {
        if x > 170 && (40..72).contains(&y) {
            crate::radio::set_network(!crate::radio::network_on());
        } else {
            *pane = launcher::Pane::Home;
        }
        return;
    }
    if *pane == launcher::Pane::Recents {
        let row = y.saturating_sub(80) / 72;
        if x > 260 {
            if row < parked.len() {
                parked.remove(row);
            }
        } else if let Some((_, open)) = (row < parked.len()).then(|| parked.remove(row)) {
            *phone = Some(open);
            *pane = launcher::Pane::Home;
        }
        return;
    }
    if *pane == launcher::Pane::Drawer {
        if y > 560 && x < 180 {
            *pane = launcher::Pane::About;
            return;
        }
        if y > 560 {
            if let Some(path) = pick_apk() {
                if library::install(&path).is_some() {
                    *apps = library::list();
                    note.clear();
                }
            }
            return;
        }
        if let Some(index) = launcher::hit_drawer_row(apps, query, y) {
            launch_index(index, phone, apps, note, getter);
        }
        return;
    }
    if launcher::hit_drawer_open(y) {
        *pane = launcher::Pane::Drawer;
        return;
    }
    if update_ver.is_some() && launcher::hit_home_banner(x, y) {
        apply_update(update_ver);
        return;
    }
    if let Some((dir, entries)) = browse.as_mut() {
        let top = launcher::home_top(update_ver.is_some());
        if let Some(index) = launcher::hit_browse(entries.len(), x, y, top) {
            let entry = &entries[index];
            if entry.dir {
                *dir = entry.path.clone();
                *entries = launcher::browse(dir);
            } else if library::install(&entry.path).is_some() {
                *browse = None;
                *apps = library::list();
                note.clear();
            } else {
                *note = "APK ditolak".into();
            }
        }
        return;
    }
    let top = launcher::home_top(update_ver.is_some());
    if let Some(index) =
        launcher::hit_dock(apps.len(), x, y).or_else(|| launcher::hit_app(apps.len(), x, y, top))
    {
        launch_index(index, phone, apps, note, getter);
    } else if apps.is_empty() && launcher::hit_app(0, x, y, top).is_some() {
        let start = home_dir();
        *browse = Some((start.clone(), launcher::browse(&start)));
    }
}

fn launch_index(
    index: usize,
    phone: &mut Option<Phone>,
    apps: &[library::App],
    note: &mut String,
    getter: &Option<std::rc::Rc<crate::framework::TextGetter>>,
) {
    let Some(app) = apps.get(index) else {
        return;
    };
    let Some(getter) = getter.clone() else {
        *note = "framework.jar belum ada".into();
        return;
    };
    match ui::open_phone(getter, &app.path) {
        Some(open) => *phone = Some(open),
        None => *note = "aplikasi ini belum didukung".into(),
    }
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn pick_apk() -> Option<PathBuf> {
    let output = if cfg!(target_os = "macos") {
        std::process::Command::new("osascript")
            .args([
                "-e",
                "POSIX path of (choose file of type {\"apk\"} with prompt \"Pilih APK\")",
            ])
            .output()
            .ok()?
    } else if cfg!(windows) {
        std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = 'APK|*.apk'; if ($d.ShowDialog() -eq 'OK') { $d.FileName }",
            ])
            .output()
            .ok()?
    } else if std::path::Path::new("/usr/bin/zenity").is_file() {
        std::process::Command::new("zenity")
            .args([
                "--file-selection",
                "--file-filter=*.apk",
                "--title=Pilih APK",
            ])
            .output()
            .ok()?
    } else {
        return None;
    };
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let path = PathBuf::from(path);
    path.is_file().then_some(path)
}

enum Input {
    Tap(usize, usize),
    Up,
    Move(usize, usize),
    Key(usize),
    Close,
    Idle,
}

struct Host {
    #[cfg(not(target_os = "macos"))]
    window: crate::native::Window,
}

impl Host {
    fn open() -> Option<Self> {
        #[cfg(target_os = "macos")]
        {
            Some(Self {})
        }
        #[cfg(not(target_os = "macos"))]
        {
            Some(Self {
                window: crate::native::Window::open("Agentfone", W, H)?,
            })
        }
    }

    fn next(&mut self, frame: &Frame) -> Option<Input> {
        self.next_wait(frame, u32::MAX)
    }

    fn next_wait(&mut self, frame: &Frame, timeout_ms: u32) -> Option<Input> {
        let timeout = (timeout_ms != u32::MAX).then_some(timeout_ms);
        #[cfg(target_os = "macos")]
        {
            let ms = timeout.map(|ms| ms as i32).unwrap_or(-1);
            let (code, x, y) = ui::pump_wait(frame, ms)?;
            Some(match code {
                1 => Input::Tap(x, y),
                2 => Input::Key(x),
                3 => Input::Move(x, y),
                4 => Input::Idle,
                6 => Input::Up,
                0 => Input::Close,
                _ => return None,
            })
        }
        #[cfg(not(target_os = "macos"))]
        {
            use crate::native::Event;
            Some(
                match self
                    .window
                    .next_wait(&frame.pixels, frame.damage, timeout)?
                {
                    Event::Tap(x, y) => Input::Tap(x, y),
                    Event::Up(_, _) => Input::Up,
                    Event::Move(x, y) => Input::Move(x, y),
                    Event::Key(key) => Input::Key(key),
                    Event::Close => Input::Close,
                    Event::Idle => Input::Idle,
                    Event::Wheel(_, _, _) => Input::Idle,
                },
            )
        }
    }
}

pub fn launch_vm() -> Option<()> {
    let bin = launcher::vm_binary()?;
    let apps = library::ensure()?;
    let mut cmd = std::process::Command::new(&bin);
    cmd.env("AGENTFONE_APPS", apps);
    if let Some(version) = vm::installed_version() {
        cmd.env("AGENTFONE_VM_IMAGE", vm::image_path(&version));
    }
    let name = bin.file_name().and_then(|name| name.to_str()).unwrap_or("");
    if name == "gawai" || name == "gawai.exe" {
        cmd.args(["run", "--display", "--adb"]);
        if crate::radio::network_on() {
            cmd.arg("--internet");
        }
    }
    if let Some(fix) = crate::radio::peek_location() {
        cmd.env("AGENTFONE_LOCATION", format!("{} {}", fix.lat, fix.lon));
    }
    let status = cmd.status().ok()?;
    status.success().then_some(())
}
