//! Mesin Gawai.
//!
//! Bagian Android (kernel + ART + system image) dijalankan oleh Android
//! Emulator resmi dari Android SDK dalam mode *headless* (`-no-window`).
//! Modul ini yang:
//! 1. menempel ke emulator yang sudah hidup di port konsol 5554, atau
//!    menyalakannya sendiri (AVD ringan, RAM 1,5 GB, layar 540×960);
//! 2. mengambil frame layar lewat konsol emulator (`screenrecord screenshot`,
//!    ± 50 ms per frame) dan menerbitkannya ke UI;
//! 3. mengirim sentuhan, ketikan, dan tombol lewat jalur cepat evdev
//!    (tulis langsung ke `/dev/input/event*` lewat shell adb yang persisten),
//!    dengan fallback `adb shell input` bila root/evdev tidak tersedia.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::grpc::{RawFrame, StreamClient};

pub const DEFAULT_AVD: &str = "Android_Ultra_Ringan";
pub const CONSOLE_PORT: u16 = 5554;
pub const SERIAL: &str = "emulator-5554";

/// Jeda minimum antar awal penangkapan frame (batas atas ± 22 fps).
/// Jeda antar tangkapan layar saat ada aktivitas/perubahan (sekitar 22 fps)
/// dan saat layar diam (sekitar 2,5 fps, jauh lebih hemat CPU emulator).
const FAST_FRAME_MS: u64 = 45;
const IDLE_FRAME_MS: u64 = 400;
const PNG_IEND: &[u8; 8] = b"IEND\xaeB`\x82";
const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn log_path() -> PathBuf {
    home_dir().join("Library/Logs/gawai.log")
}

fn token_path() -> PathBuf {
    home_dir().join(".emulator_console_auth_token")
}

// --- SDK & AVD --------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Sdk {
    pub root: PathBuf,
    pub adb: PathBuf,
    pub emulator: PathBuf,
    pub avd: String,
}

impl Sdk {
    /// Cari Android SDK (`ANDROID_SDK_ROOT`, `ANDROID_HOME`, atau
    /// `~/Library/Android/sdk`) dan tentukan AVD yang dipakai.
    pub fn detect(avd: Option<String>) -> Result<Sdk, String> {
        let root = std::env::var_os("ANDROID_SDK_ROOT")
            .filter(|v| !v.is_empty())
            .or_else(|| std::env::var_os("ANDROID_HOME").filter(|v| !v.is_empty()))
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join("Library/Android/sdk"));
        let avd = avd
            .or_else(|| {
                std::env::var("GAWAI_AVD")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_else(|| DEFAULT_AVD.to_string());
        Ok(Sdk {
            adb: root.join("platform-tools/adb"),
            emulator: root.join("emulator/emulator"),
            root,
            avd,
        })
    }

    fn base_command(&self, program: &Path) -> Command {
        let mut c = Command::new(program);
        c.env("ANDROID_SDK_ROOT", &self.root)
            .env("ANDROID_HOME", &self.root);
        c
    }

    /// `adb -s emulator-5554 ...`
    pub fn adb_command(&self) -> Command {
        let mut c = self.base_command(&self.adb);
        c.args(["-s", SERIAL]);
        c
    }

    pub fn emulator_command(&self) -> Command {
        self.base_command(&self.emulator)
    }

    pub fn list_avds(&self) -> Result<Vec<String>, String> {
        let out = self
            .emulator_command()
            .arg("-list-avds")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("gagal menjalankan emulator: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "emulator -list-avds gagal (kode {:?})",
                out.status.code()
            ));
        }
        Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.contains(' '))
            .map(str::to_string)
            .collect())
    }

    /// Pastikan `adb`, `emulator`, dan AVD yang diminta ada.
    pub fn validate(&self) -> Result<(), String> {
        if !self.adb.is_file() {
            return Err(format!("adb tidak ada di {}", self.adb.display()));
        }
        if !self.emulator.is_file() {
            return Err(format!("emulator tidak ada di {}", self.emulator.display()));
        }
        let avds = self.list_avds()?;
        if !avds.iter().any(|a| a == &self.avd) {
            let tersedia = if avds.is_empty() {
                "(tidak ada)".to_string()
            } else {
                avds.join(", ")
            };
            return Err(format!(
                "AVD '{}' tidak ditemukan. Tersedia: {tersedia}",
                self.avd
            ));
        }
        Ok(())
    }
}

// --- State bersama UI <-> engine -------------------------------------------

#[derive(Clone)]
pub struct Frame {
    pub seq: u64,
    pub width: u32,
    pub height: u32,
    pub png: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Starting(String),
    Running,
    Error(String),
}

pub struct Shared {
    pub status: Status,
    pub frame: Option<Arc<Frame>>,
    /// Frame RGBA8888 langsung dari gRPC `streamScreenshot` (tanpa PNG).
    pub raw_frame: Option<Arc<RawFrame>>,
    /// Apakah jalur streaming gRPC sedang aktif (UI memakai `raw_frame`).
    pub grpc_active: bool,
    pub fps: f32,
    /// Pesan singkat untuk HUD (mis. hasil putar layar).
    pub notice: Option<(u64, String)>,
    /// Orientasi logis Android (`SurfaceOrientation` 0..3), dipakai untuk
    /// memetakan sentuhan logical → panel sentuh.
    pub orientation: u8,
    /// Rotasi tampilan host 0..3 (putar frame CCW 90°×nilai) yang membuat
    /// frame mentah emulator tegak sesuai layar logis Android.
    pub display_rot: u8,
    /// Ukuran layar logis Android saat ini (mis. 540×960 atau 960×540).
    pub logical_w: u32,
    pub logical_h: u32,
    /// Dinaikkan oleh GUI untuk meminta putar layar (ditangani thread orientasi).
    pub rotate_req: u64,
    pub stream_side: u32,
    last_input: Option<Instant>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputCmd {
    /// Streaming sentuh langsung dari mouse GUI: tekan, geser, lepas.
    TouchDown(i32, i32),
    TouchMove(i32, i32),
    TouchUp(i32, i32),
    Key(i32),
    Text(String),
}

pub struct Engine {
    pub sdk: Sdk,
    pub shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    done: Arc<(Mutex<bool>, Condvar)>,
    input: Sender<InputCmd>,
    activity: Arc<AtomicU64>,
}

impl Engine {
    pub fn start(sdk: Sdk) -> Engine {
        let shared = Arc::new(Mutex::new(Shared {
            status: Status::Starting("Menyiapkan Android…".into()),
            frame: None,
            raw_frame: None,
            grpc_active: false,
            fps: 0.0,
            notice: None,
            orientation: 0,
            display_rot: 0,
            logical_w: 540,
            logical_h: 960,
            rotate_req: 0,
            stream_side: default_stream_side(),
            last_input: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let owned = Arc::new(AtomicBool::new(false));
        let done = Arc::new((Mutex::new(false), Condvar::new()));
        let activity = Arc::new(AtomicU64::new(0));
        let (tx, rx) = mpsc::channel::<InputCmd>();
        // Jalur input cepat (adb shell persisten + evdev) disiapkan di latar
        // belakang sejak awal supaya sentuhan/ketikan pertama tidak menunggu
        // probe. Worker menunggu sebentar di slot ini sebelum mencoba sendiri.
        let warm = Arc::new(WarmSlot::new());
        {
            let sdk = sdk.clone();
            let shared = shared.clone();
            let stop = stop.clone();
            let owned = owned.clone();
            let done = done.clone();
            let activity = activity.clone();
            thread::Builder::new()
                .name("gawai-engine".into())
                .spawn(move || {
                    let result = run_engine(&sdk, &shared, &stop, &owned, &activity, rx, warm);
                    if let Err(err) = result {
                        if !stop.load(Ordering::SeqCst) {
                            eprintln!("gawai: {err}");
                        }
                        set_status(&shared, Status::Error(short_error(&err)));
                    }
                    let (lock, cv) = &*done;
                    if let Ok(mut selesai) = lock.lock() {
                        *selesai = true;
                    }
                    cv.notify_all();
                })
                .expect("thread engine");
        }

        Engine {
            sdk,
            shared,
            stop,
            done,
            input: tx,
            activity,
        }
    }

    pub fn send(&self, cmd: InputCmd) {
        // Bangunkan loop tangkapan layar agar hasil input segera terlihat.
        if let Ok(mut s) = self.shared.lock() {
            s.last_input = Some(Instant::now());
        }
        self.activity.fetch_add(1, Ordering::Relaxed);
        let _ = self.input.send(cmd);
    }

    /// Minta Android memutar layar 90° (potret ↔ lanskap). Thread orientasi
    /// yang menjalankan perintah dan menyelaraskan tampilan; bila aplikasi di
    /// depan terkunci, pesan singkat dikirim lewat `Shared.notice`.
    pub fn request_rotate(&self) {
        if let Ok(mut s) = self.shared.lock() {
            s.rotate_req = s.rotate_req.wrapping_add(1);
        }
        self.activity.fetch_add(1, Ordering::Relaxed);
    }

    /// Minta engine berhenti. Bila emulator dinyalakan oleh aplikasi ini,
    /// emulator dimatikan dengan rapi (snapshot tersimpan untuk boot cepat).
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let (lock, cv) = &*self.done;
        let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let (guard, _) = cv
            .wait_timeout_while(guard, Duration::from_secs(9), |done| !*done)
            .unwrap_or_else(|e| e.into_inner());
        drop(guard);
    }
}

pub(crate) fn dbg(msg: &str) {
    if std::env::var_os("GAWAI_DEBUG").is_some() {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() % 100_000)
            .unwrap_or(0);
        eprintln!("[{}.{:03}] {msg}", ms / 1000, ms % 1000);
    }
}

fn set_status(shared: &Mutex<Shared>, status: Status) {
    if let Ok(mut s) = shared.lock() {
        if s.status != status {
            s.status = status;
        }
    }
}

/// Pesan error pendek untuk HUD (detail lengkap ada di log / `--check`).
fn short_error(err: &str) -> String {
    let lower = err.to_ascii_lowercase();
    if lower.contains("tidak ditemukan") || lower.contains("tidak ada di") {
        "Android SDK / AVD tidak lengkap".to_string()
    } else if lower.contains("kode") || lower.contains("berhenti") {
        "Emulator berhenti — lihat log".to_string()
    } else {
        "Gagal menyalakan emulator".to_string()
    }
}

// --- Utilitas konsol emulator ----------------------------------------------

pub fn read_token() -> Result<String, String> {
    fs::read_to_string(token_path())
        .map(|s| s.trim().to_string())
        .map_err(|e| format!("token konsol tidak terbaca: {e}"))
}

fn console_addr() -> SocketAddr {
    ([127, 0, 0, 1], CONSOLE_PORT).into()
}

pub fn console_alive() -> bool {
    TcpStream::connect_timeout(&console_addr(), Duration::from_millis(250)).is_ok()
}

pub fn verify_avd(sdk: &Sdk) -> Result<(), String> {
    let mut stream = open_console()?;
    verify_connection(sdk, &mut stream)
}
fn verify_connection(sdk: &Sdk, stream: &mut TcpStream) -> Result<(), String> {
    stream
        .write_all(b"avd name\r\n")
        .map_err(|e| e.to_string())?;
    let response = read_response(stream)?;
    let active = response.lines().next().unwrap_or("").trim();
    if active != sdk.avd {
        return Err(format!("AVD aktif: {active}, bukan {}", sdk.avd));
    }
    Ok(())
}

pub fn adb_booted(sdk: &Sdk) -> bool {
    let out = sdk
        .adb_command()
        .args(["shell", "getprop", "sys.boot_completed"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim() == "1",
        _ => false,
    }
}

fn read_response(stream: &mut TcpStream) -> Result<String, String> {
    let mut buf = Vec::with_capacity(256);
    let mut tmp = [0u8; 1024];
    let deadline = Instant::now() + Duration::from_millis(1500);
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => return Err("konsol emulator menutup koneksi".into()),
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                let text = String::from_utf8_lossy(&buf);
                let trimmed = text.trim();
                if trimmed.contains("KO:") || trimmed.starts_with("KO") {
                    return Err(format!("konsol menolak perintah: {trimmed}"));
                }
                if trimmed.ends_with("OK") {
                    return Ok(text.into_owned());
                }
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if Instant::now() >= deadline {
                    return Err("konsol emulator tidak menjawab".into());
                }
            }
            Err(e) => return Err(format!("konsol emulator: {e}")),
        }
    }
}

/// Baca `grpc.port` + `grpc.token` dari berkas `pid_<pid>.ini` yang ditulis
/// emulator di `~/Library/Caches/TemporaryItems/avd/running/`.
fn grpc_info() -> Option<(u16, String)> {
    let dir = home_dir().join("Library/Caches/TemporaryItems/avd/running");

    for entry in fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if !path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("pid_") && n.ends_with(".ini"))
        {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let mut port = None;
        let mut token = None;
        let mut serial_ok = false;
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("grpc.port=") {
                port = v.trim().parse::<u16>().ok();
            } else if let Some(v) = line.strip_prefix("grpc.token=") {
                token = Some(v.trim().to_string());
            } else if line.trim() == "port.serial=5554" {
                serial_ok = true;
            }
        }
        if let (Some(p), Some(t)) = (port, token) {
            let info = (p, t);
            if serial_ok {
                return Some(info);
            }
        }
    }
    None
}

/// Pastikan endpoint gRPC aktif di emulator (bisa dinyalakan saat jalan lewat
/// perintah konsol `grpc <port>`, tanpa restart emulator).
fn ensure_grpc() -> Result<(u16, String), String> {
    if let Some(info) = grpc_info() {
        return Ok(info);
    }
    const GRPC_PORT: u16 = 8554;
    let mut stream = open_console()?;
    stream
        .write_all(format!("grpc {GRPC_PORT}\r\n").as_bytes())
        .map_err(|e| format!("konsol gRPC: {e}"))?;
    let _ = read_response(&mut stream)?;
    let deadline = Instant::now() + Duration::from_millis(1600);
    while Instant::now() < deadline {
        if let Some((p, t)) = grpc_info() {
            if p == GRPC_PORT {
                return Ok((p, t));
            }
        }
        thread::sleep(Duration::from_millis(60));
    }
    grpc_info().ok_or_else(|| "token gRPC belum muncul".to_string())
}

/// Ukuran permintaan stream: sisi terpanjang `max_side`, rasio mengikuti layar.
fn stream_dims(shared: &Arc<Mutex<Shared>>) -> (u32, u32) {
    let s = shared.lock().unwrap_or_else(|e| e.into_inner());
    let (w, h) = s
        .frame
        .as_ref()
        .map(|f| (f.width.max(1), f.height.max(1)))
        .unwrap_or((540, 960));
    scaled_dims(w, h, s.stream_side)
}
fn scaled_dims(w: u32, h: u32, max_side: u32) -> (u32, u32) {
    let scale = (max_side as f64 / w.max(h).max(1) as f64).min(1.0);
    (
        ((w as f64 * scale).round() as u32).max(2),
        ((h as f64 * scale).round() as u32).max(2),
    )
}

/// Thread streaming frame RGBA8888 dari gRPC emulator (frame-driven, ± 60 fps,
/// tanpa PNG). Jika gRPC tidak tersedia, UI otomatis memakai fallback PNG
/// dari loop tangkapan konsol.
fn stream_loop(shared: Arc<Mutex<Shared>>, stop: Arc<AtomicBool>) {
    let mut first_logged = false;
    while !stop.load(Ordering::SeqCst) {
        let (port, token) = match ensure_grpc() {
            Ok(v) => v,
            Err(err) => {
                dbg(&format!("gRPC belum siap: {err}"));
                thread::sleep(Duration::from_millis(500));
                continue;
            }
        };
        let (width, height) = stream_dims(&shared);
        let mut client = match StreamClient::connect(port, &token, width, height) {
            Ok(c) => c,
            Err(err) => {
                dbg(&format!("gRPC sambung gagal: {err}"));
                thread::sleep(Duration::from_millis(400));
                continue;
            }
        };

        dbg(&format!("gRPC stream aktif {width}x{height} port {port}"));
        let mut fps_window = Instant::now();
        let mut frames_in_window = 0u32;
        loop {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            let want = stream_dims(&shared);
            if want != (width, height) {
                dbg(&format!("gRPC ukuran berubah → {}x{}", want.0, want.1));
                break;
            }
            match client.next_frame() {
                Ok(Some(raw)) => {
                    if !first_logged {
                        first_logged = true;
                        dbg(&format!(
                            "gRPC frame pertama {}x{} seq={} ts={}",
                            raw.width, raw.height, raw.seq, raw.timestamp_us
                        ));
                    }
                    frames_in_window += 1;
                    let elapsed = fps_window.elapsed();
                    if elapsed >= Duration::from_secs(1) {
                        let fps = frames_in_window as f32 / elapsed.as_secs_f32();
                        dbg(&format!("gRPC fps={fps:.1}"));
                        if let Ok(mut s) = shared.lock() {
                            s.fps = fps;
                        }
                        frames_in_window = 0;
                        fps_window = Instant::now();
                    }
                    if let Ok(mut s) = shared.lock() {
                        s.grpc_active = true;
                        s.raw_frame = Some(Arc::new(raw));
                        if s.status != Status::Running {
                            s.status = Status::Running;
                        }
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    dbg(&format!("gRPC stream putus: {err}"));
                    break;
                }
            }
        }
        if let Ok(mut s) = shared.lock() {
            s.grpc_active = false;
            // Lepas frame mentah lama agar UI kembali ke fallback PNG konsol.
            s.raw_frame = None;
        }
        thread::sleep(Duration::from_millis(250));
    }
    if let Ok(mut s) = shared.lock() {
        s.grpc_active = false;
        s.raw_frame = None;
    }
}

/// Buka koneksi ke konsol emulator dan autentikasi dengan token AVD.
pub(crate) fn open_console() -> Result<TcpStream, String> {
    let token = read_token()?;
    let mut stream = TcpStream::connect_timeout(&console_addr(), Duration::from_millis(400))
        .map_err(|e| format!("konsol emulator: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(900)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1000)));
    let _ = stream.set_nodelay(true);

    // Buang banner/permintaan autentikasi.
    let _ = stream.set_read_timeout(Some(Duration::from_millis(120)));
    let mut tmp = [0u8; 512];
    while let Ok(n) = stream.read(&mut tmp) {
        if n == 0 {
            break;
        }
    }
    let _ = stream.set_read_timeout(Some(Duration::from_millis(900)));

    stream
        .write_all(format!("auth {token}\r\n").as_bytes())
        .map_err(|e| format!("konsol emulator: {e}"))?;
    let resp = read_response(&mut stream)?;
    if resp.contains("KO") {
        return Err("autentikasi konsol ditolak".into());
    }
    Ok(stream)
}

// --- Penangkapan frame ------------------------------------------------------

pub fn png_dims(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 24 || data[..8] != PNG_SIG || &data[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
    let h = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return None;
    }
    Some((w, h))
}

fn png_complete(data: &[u8]) -> bool {
    data.len() > 45 && data.ends_with(PNG_IEND)
}

/// Ambil dimensi framebuffer emulator saat ini lewat tangkapan layar singkat.
/// Ambil tangkapan layar logis Android (PNG, orientasi tampilan saat ini)
/// lewat `adb exec-out screencap -p`. Berbeda dengan PNG konsol emulator
/// (framebuffer mentah), hasil ini selalu tegak sesuai orientasi Android.
pub(crate) fn screencap_png(sdk: &Sdk) -> Result<(Vec<u8>, u32, u32), String> {
    let out = sdk
        .adb_command()
        .args(["exec-out", "screencap", "-p"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("screencap: {e}"))?;
    if !out.status.success() {
        return Err("screencap gagal dijalankan".into());
    }
    let (w, h) =
        png_dims(&out.stdout).ok_or_else(|| "screencap bukan PNG yang valid".to_string())?;
    Ok((out.stdout, w, h))
}

/// Tangkapan mentah `adb exec-out screencap` (RGBA8888 + header).
fn screencap_raw(sdk: &Sdk) -> Option<Vec<u8>> {
    let out = sdk
        .adb_command()
        .args(["exec-out", "screencap"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(out.stdout)
}

/// Parse header tangkapan mentah `screencap`: (lebar, tinggi, offset piksel).
/// Header 12 byte (w,h,format) atau 16 byte (ada colorspace); piksel RGBA8888.
pub(crate) fn parse_screencap_raw(data: &[u8]) -> Option<(u32, u32, usize)> {
    if data.len() < 16 {
        return None;
    }
    let w = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    let h = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return None;
    }
    let need = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    let off = data.len().checked_sub(need)?;
    if !(12..=64).contains(&off) {
        return None;
    }
    Some((w, h, off))
}

fn lum_rgba(p: &[u8]) -> f32 {
    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
}

fn lum_bgra(p: &[u8]) -> f32 {
    0.299 * p[2] as f32 + 0.587 * p[1] as f32 + 0.114 * p[0] as f32
}

/// Tebak rotasi tampilan yang membuat frame mentah emulator (BGRA) cocok
/// dengan tangkapan logis Android (RGBA): 0 = 0°, 1 = putar 90° CCW,
/// 2 = 180°, 3 = 270° CCW. `None` bila bukti piksel tidak cukup yakin
/// (mis. layar polos), sehingga pemanggil bisa memakai `SurfaceOrientation`.
pub(crate) fn best_display_rotation(
    raw_bgra: &[u8],
    rw: u32,
    rh: u32,
    shot_rgba: &[u8],
    sw: u32,
    sh: u32,
) -> Option<u8> {
    let (rw, rh, sw, sh) = (rw as usize, rh as usize, sw as usize, sh as usize);
    if rw < 8 || rh < 8 || sw < 8 || sh < 8 {
        return None;
    }
    if raw_bgra.len() < rw * rh * 4 || shot_rgba.len() < sw * sh * 4 {
        return None;
    }
    const GRID: usize = 28;
    let mut scores = [0f32; 4];
    for gy in 0..GRID {
        let fy = (gy as f32 + 0.5) / GRID as f32;
        for gx in 0..GRID {
            let fx = (gx as f32 + 0.5) / GRID as f32;
            let sx = ((fx * (sw - 1) as f32).round() as usize).min(sw - 1);
            let sy = ((fy * (sh - 1) as f32).round() as usize).min(sh - 1);
            let so = (sy * sw + sx) * 4;
            let target = lum_rgba(&shot_rgba[so..so + 3]);
            for (r, score) in scores.iter_mut().enumerate() {
                let (rx, ry) = match r {
                    0 => (fx, fy),
                    1 => (1.0 - fy, fx),
                    2 => (1.0 - fx, 1.0 - fy),
                    _ => (fy, 1.0 - fx),
                };
                let bx = ((rx * (rw - 1) as f32).round() as i32).clamp(0, rw as i32 - 1);
                let by = ((ry * (rh - 1) as f32).round() as i32).clamp(0, rh as i32 - 1);
                let mut sum = 0f32;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let x = (bx + dx).clamp(0, rw as i32 - 1) as usize;
                        let y = (by + dy).clamp(0, rh as i32 - 1) as usize;
                        let ro = (y * rw + x) * 4;
                        sum += lum_bgra(&raw_bgra[ro..ro + 3]);
                    }
                }
                *score += (target - sum / 9.0).abs();
            }
        }
    }
    let total = (GRID * GRID) as f32;
    for s in scores.iter_mut() {
        *s /= total;
    }
    let mut best = 0usize;
    for r in 1..4 {
        if scores[r] < scores[best] {
            best = r;
        }
    }
    let mut second = usize::MAX;
    for r in 0..4 {
        if r != best && (second == usize::MAX || scores[r] < scores[second]) {
            second = r;
        }
    }
    let gap = scores[second] - scores[best];
    if scores[best] < 38.0 && gap > 2.0 {
        Some(best as u8)
    } else {
        None
    }
}

/// Putar layar Android 90° (potret ↔ lanskap) lewat `user_rotation` dengan
/// auto-rotate tetap mati. Framebuffer emulator tidak disentuh sama sekali
/// (`adb emu rotate` tidak lagi dipakai), sehingga tidak ada layar terbalik.
/// Bila aplikasi di depan terkunci pada orientasinya, pengaturan dikembalikan
/// dan error yang jelas dikembalikan.
pub(crate) fn rotate_display(sdk: &Sdk) -> Result<(u8, u8), String> {
    let before =
        query_orientation(sdk).ok_or_else(|| "tidak bisa membaca orientasi layar".to_string())?;
    let target = if before & 1 == 0 { 1u8 } else { 0u8 };
    let _ = adb_shell_output(sdk, "settings put system accelerometer_rotation 0");
    let _ = adb_shell_output(sdk, &format!("settings put system user_rotation {target}"));
    let mut last = before;
    for _ in 0..9 {
        thread::sleep(Duration::from_millis(120));
        if let Some(o) = query_orientation(sdk) {
            last = o;
            if (o & 1) == (target & 1) {
                thread::sleep(Duration::from_millis(250));
                if let Some(o2) = query_orientation(sdk) {
                    if (o2 & 1) == (target & 1) {
                        return Ok((before, o2));
                    }
                    last = o2;
                }
            }
        }
    }
    let restore = if before & 1 == 0 { 0 } else { 1 };
    let _ = adb_shell_output(sdk, &format!("settings put system user_rotation {restore}"));
    let msg = if target == 1 {
        "aplikasi yang sedang aktif terkunci potret dan tidak mendukung putar layar"
    } else {
        "aplikasi yang sedang aktif terkunci lanskap dan tidak mendukung putar layar"
    };
    Err(format!("{msg} (orientasi {last})"))
}

pub(crate) fn capture_frame(
    stream: &mut TcpStream,
    dir: &Path,
) -> Result<Option<(Vec<u8>, u32, u32)>, String> {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).map_err(|e| format!("folder frame: {e}"))?;
    let cmd = format!("screenrecord screenshot {}", dir.display());
    stream
        .write_all(format!("{cmd}\r\n").as_bytes())
        .map_err(|e| format!("konsol emulator: {e}"))?;
    let _ = read_response(stream)?;

    // Tunggu file PNG muncul.
    let deadline = Instant::now() + Duration::from_millis(900);
    let file = loop {
        if let Ok(rd) = fs::read_dir(dir) {
            if let Some(Ok(entry)) = rd.into_iter().next() {
                let p = entry.path();
                if p.is_file() {
                    break Some(p);
                }
            }
        }
        if Instant::now() >= deadline {
            break None;
        }
        thread::sleep(Duration::from_millis(2));
    };
    let Some(file) = file else {
        return Ok(None);
    };

    // Tunggu PNG selesai ditulis (chunk IEND ada di akhir berkas).
    let deadline = Instant::now() + Duration::from_millis(700);
    loop {
        if let Ok(data) = fs::read(&file) {
            if png_complete(&data) {
                let (w, h) = png_dims(&data).ok_or_else(|| "PNG tidak dikenal".to_string())?;
                return Ok(Some((data, w, h)));
            }
        }
        if Instant::now() >= deadline {
            return Err("PNG tidak lengkap".into());
        }
        thread::sleep(Duration::from_millis(3));
    }
}

// --- Thread engine ----------------------------------------------------------

fn run_engine(
    sdk: &Sdk,
    shared: &Arc<Mutex<Shared>>,
    stop: &Arc<AtomicBool>,
    owned: &Arc<AtomicBool>,
    activity: &Arc<AtomicU64>,
    rx: Receiver<InputCmd>,
    warm: Arc<WarmSlot>,
) -> Result<(), String> {
    let attached = console_alive();
    let mut child: Option<Child> = None;

    if attached {
        verify_avd(sdk)?;
        set_status(
            shared,
            Status::Starting("Menempel ke Android yang berjalan…".into()),
        );
    } else {
        sdk.validate()?;
        set_status(shared, Status::Starting("Menyalakan Android…".into()));
        child = Some(spawn_emulator(sdk)?);
        owned.store(true, Ordering::SeqCst);
    }

    // Tunggu konsol hidup dan Android selesai boot.
    let boot_start = Instant::now();
    let mut last_msg = boot_start;
    loop {
        if stop.load(Ordering::SeqCst) {
            cleanup(child.take(), sdk, owned);
            return Ok(());
        }
        if let Some(ch) = child.as_mut() {
            if let Ok(Some(status)) = ch.try_wait() {
                return Err(format!(
                    "emulator berhenti (kode {:?}); lihat {}",
                    status.code(),
                    log_path().display()
                ));
            }
        }
        if boot_start.elapsed() >= Duration::from_secs(180) {
            cleanup(child.take(), sdk, owned);
            return Err("Android belum siap setelah 180 detik".into());
        }
        let console_ok = console_alive();
        let booted = console_ok && adb_booted(sdk);
        if console_ok && booted {
            break;
        }
        if last_msg.elapsed() >= Duration::from_secs(3) {
            last_msg = Instant::now();
            let msg = if booted {
                "Menyambung ke layar…"
            } else if console_ok {
                "Menunggu Android siap…"
            } else {
                "Menyalakan Android…"
            };
            set_status(shared, Status::Starting(msg.into()));
        }
        thread::sleep(Duration::from_millis(220));
    }
    if stop.load(Ordering::SeqCst) {
        cleanup(child.take(), sdk, owned);
        return Ok(());
    }

    // Kunci orientasi: auto-rotate dimatikan supaya Android tidak berputar
    // sendiri (mis. saat aplikasi memakai orientasi sensor) dan framebuffer
    // emulator tidak pernah berselisih arah dengan tampilan Android.
    {
        let sdk = sdk.clone();
        let warm = warm.clone();
        let stop = stop.clone();
        let _ = thread::Builder::new()
            .name("gawai-warm".into())
            .spawn(move || {
                if !stop.load(Ordering::SeqCst) {
                    if let Some(f) = probe_fast(&sdk) {
                        warm.put(f);
                        return;
                    }
                }
                warm.close();
            });
    }
    {
        let sdk = sdk.clone();
        let shared = shared.clone();
        let warm = warm.clone();
        thread::Builder::new()
            .name("gawai-input".into())
            .spawn(move || input_worker(sdk, shared, rx, warm))
            .expect("thread input");
    }
    {
        let shared = shared.clone();
        let stop = stop.clone();
        thread::Builder::new()
            .name("gawai-stream".into())
            .spawn(move || stream_loop(shared, stop))
            .expect("thread stream");
    }
    lock_orientation(sdk);
    {
        let sdk = sdk.clone();
        let shared = shared.clone();
        let stop = stop.clone();
        let _ = thread::Builder::new()
            .name("gawai-orient".into())
            .spawn(move || orient_loop(&sdk, &shared, &stop));
    }

    let cap_root = std::env::temp_dir().join(format!("gawai-{}", std::process::id()));
    let cap_dir = cap_root.join("cap");
    let mut stream: Option<TcpStream> = None;
    let mut seq: u64 = 0;
    let mut fail_streak: u32 = 0;
    let mut fps_window = Instant::now();
    let mut frames_in_window: u32 = 0;
    let mut first_frame_logged = false;
    let mut last_png: Option<Vec<u8>> = None;
    let mut last_activity: u64 = 0;
    // Loop tangkapan layar adaptif: cepat saat ada input/perubahan layar,
    // melambat saat layar diam supaya CPU emulator tidak terbebani terus.
    let mut fast_until = Instant::now() + Duration::from_millis(1200);

    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        // A static screen may produce no updates. Keep PNG for stream failure only.
        if shared
            .lock()
            .is_ok_and(|s| s.grpc_active && s.raw_frame.is_some())
        {
            stream = None;
            last_png = None;
            frames_in_window = 0;
            fps_window = Instant::now();
            sleep_interruptible(stop, Duration::from_millis(80));
            continue;
        }
        let act = activity.load(Ordering::Relaxed);
        if act != last_activity {
            last_activity = act;
            fast_until = Instant::now() + Duration::from_millis(900);
        }
        if stream.is_none() {
            match open_console() {
                Ok(s) => stream = Some(s),
                Err(err) => {
                    fail_streak += 1;
                    if fail_streak == 1 {
                        eprintln!("gawai: menyambung ulang konsol: {err}");
                    }
                    if fail_streak >= 5 {
                        mark_offline(shared, &mut child)?;
                    }
                    thread::sleep(Duration::from_millis(250));
                    continue;
                }
            }
        }

        let started = Instant::now();
        let result = capture_frame(stream.as_mut().expect("stream"), &cap_dir);
        match result {
            Ok(Some((png, w, h))) => {
                fail_streak = 0;
                let changed = last_png.as_deref() != Some(png.as_slice());
                let first = seq == 0;
                if changed || first {
                    if changed && !first {
                        // Layar sedang berubah (animasi/ketikan): tetap cepat sebentar.
                        fast_until = fast_until.max(Instant::now() + Duration::from_millis(400));
                    }
                    last_png = Some(png.clone());
                    seq += 1;
                    let frame = Arc::new(Frame {
                        seq,
                        width: w,
                        height: h,
                        png,
                    });
                    if let Ok(mut s) = shared.lock() {
                        s.frame = Some(frame);
                        if s.status != Status::Running {
                            s.status = Status::Running;
                        }
                        if !first_frame_logged {
                            first_frame_logged = true;
                            eprintln!("gawai: frame pertama {w}x{h} (AVD {})", sdk.avd);
                        }
                    }
                    frames_in_window += 1;
                } else if let Ok(mut s) = shared.lock() {
                    if s.status != Status::Running {
                        s.status = Status::Running;
                    }
                }
                let elapsed_win = fps_window.elapsed();
                if elapsed_win >= Duration::from_secs(1) {
                    if let Ok(mut s) = shared.lock() {
                        s.fps = frames_in_window as f32 / elapsed_win.as_secs_f32();
                    }
                    frames_in_window = 0;
                    fps_window = Instant::now();
                }
            }
            Ok(None) => {
                // Konsol menjawab OK tetapi berkas belum muncul; coba lagi.
            }
            Err(err) => {
                fail_streak += 1;
                if fail_streak == 1 {
                    eprintln!("gawai: frame gagal: {err}");
                }
                stream = None;
                if fail_streak >= 5 {
                    mark_offline(shared, &mut child)?;
                }
                thread::sleep(Duration::from_millis(250));
                continue;
            }
        }
        let elapsed = started.elapsed();
        // Saat streaming gRPC aktif, PNG konsol hanya dipakai untuk screenshot
        // MCP/menu ⌘S; jangan dipolling cepat agar tidak bersaing dengan frame
        // RGBA mentah yang sudah 60 fps.
        let interval = if Instant::now() < fast_until {
            FAST_FRAME_MS
        } else {
            IDLE_FRAME_MS
        };
        let target = Duration::from_millis(interval);
        if elapsed < target {
            thread::sleep(target - elapsed);
        }
    }

    let _ = fs::remove_dir_all(&cap_root);
    cleanup(child.take(), sdk, owned);
    Ok(())
}

/// Tandai emulator tidak merespons; bila proses anak sudah mati, laporkan error.
fn mark_offline(shared: &Mutex<Shared>, child: &mut Option<Child>) -> Result<(), String> {
    if let Some(ch) = child.as_mut() {
        if let Ok(Some(status)) = ch.try_wait() {
            return Err(format!(
                "emulator berhenti (kode {:?}); lihat {}",
                status.code(),
                log_path().display()
            ));
        }
    }
    set_status(shared, Status::Error("Emulator tidak merespons".into()));
    Ok(())
}

pub(crate) fn spawn_emulator(sdk: &Sdk) -> Result<Child, String> {
    let log = log_path();
    if let Some(parent) = log.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&log)
        .map_err(|e| format!("log {}: {e}", log.display()))?;
    let file_err = file
        .try_clone()
        .map_err(|e| format!("log {}: {e}", log.display()))?;

    let mut cmd = sdk.emulator_command();
    cmd.arg("-avd")
        .arg(&sdk.avd)
        .args([
            "-no-window",
            "-no-metrics",
            "-no-boot-anim",
            "-no-audio",
            // Renderisasi GLES di GPU host (Intel/Metal di Mac ini) jauh lebih
            // responsif daripada swiftshader; Vulkan tetap Swiftshader.
            "-gpu",
            "host",
            "-feature",
            "-ForceSwiftshader",
            "-cores",
            "2",
            "-memory",
            "1536",
            "-port",
            "5554",
            // Jangan timpa snapshot bersih saat keluar; snapshot `default_boot`
            // dirawat terpisah supaya setiap peluncuran mulai dari launcher tegak.
            "-no-snapshot-save",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::from(file))
        .stderr(Stdio::from(file_err));
    cmd.spawn()
        .map_err(|e| format!("gagal menjalankan emulator: {e}"))
}

/// Matikan emulator dengan rapi (menyimpan snapshot) lalu tunggu proses anak.
pub(crate) fn cleanup(child: Option<Child>, sdk: &Sdk, owned: &AtomicBool) {
    let mut child = child;
    if owned.load(Ordering::SeqCst) {
        let _ = sdk
            .adb_command()
            .args(["emu", "kill"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if let Some(ch) = child.as_mut() {
            let deadline = Instant::now() + Duration::from_secs(6);
            loop {
                match ch.try_wait() {
                    Ok(Some(_)) => break,
                    _ => {
                        if Instant::now() >= deadline {
                            let _ = ch.kill();
                            let _ = ch.wait();
                            break;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        }
        owned.store(false, Ordering::SeqCst);
    }
}

// --- Input (evdev cepat + fallback adb) ------------------------------------

/// Perangkat sentuh virtual AVD (layar sentuh multi-touch virtio).
pub const TOUCH_DEV: &str = "/dev/input/event2";
/// Perangkat keyboard virtual AVD (qwerty2).
pub const KEY_DEV: &str = "/dev/input/event13";

const KEY_HOLD_MS: u32 = 40;

/// Escape teks untuk `adb shell input text`: spasi menjadi `%s`, karakter
/// grafis ASCII di-escape agar tidak ditafsirkan shell perangkat.
pub fn escape_input_text(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            ' ' => out.push_str("%s"),
            'a'..='z' | 'A'..='Z' | '0'..='9' => out.push(ch),
            c if c.is_ascii_graphic() => {
                out.push('\\');
                out.push(c);
            }
            _ => {}
        }
    }
    out
}

/// Satu `struct input_event` 64-bit (24 byte): timeval nol + type/code/value LE.
pub fn input_event_bytes(typ: u16, code: u16, value: i32) -> [u8; 24] {
    let mut b = [0u8; 24];
    b[16..18].copy_from_slice(&typ.to_le_bytes());
    b[18..20].copy_from_slice(&code.to_le_bytes());
    b[20..24].copy_from_slice(&value.to_le_bytes());
    b
}

/// Escape oktal (`\ooo`) untuk `printf` shell perangkat.
pub fn octal_escape(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 4);
    for &b in bytes {
        s.push('\\');
        s.push((b'0' + (b >> 6)) as char);
        s.push((b'0' + ((b >> 3) & 7)) as char);
        s.push((b'0' + (b & 7)) as char);
    }
    s
}

fn events_bytes(events: &[(u16, u16, i32)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(events.len() * 24);
    for &(t, c, v) in events {
        out.extend_from_slice(&input_event_bytes(t, c, v));
    }
    out
}

fn write_dev(dev: &str, events: &[(u16, u16, i32)]) -> String {
    format!("printf '{}' > {dev}", octal_escape(&events_bytes(events)))
}

/// Koordinat layar logis (piksel tampilan saat ini) → koordinat mentah
/// panel sentuh 0..32767, dengan kompensasi orientasi Android (0..3).
///
/// Orientasi 1 dan 3 adalah lanskap; orientasi 3 sudah diverifikasi di
/// emulator (`u = y/h, v = 1 - x/w`).
pub fn raw_touch(x: i32, y: i32, width: i32, height: i32, orientation: u8) -> (u16, u16) {
    let w = width.max(1) as f64;
    let h = height.max(1) as f64;
    let fx = (x as f64 / w).clamp(0.0, 1.0);
    let fy = (y as f64 / h).clamp(0.0, 1.0);
    let (u, v) = match orientation & 3 {
        1 => (1.0 - fy, fx),
        2 => (1.0 - fx, 1.0 - fy),
        3 => (fy, 1.0 - fx),
        _ => (fx, fy),
    };
    (
        (u * 32767.0).round().clamp(0.0, 32767.0) as u16,
        (v * 32767.0).round().clamp(0.0, 32767.0) as u16,
    )
}

fn touch_down_events(pos: (u16, u16), tracking: i32) -> Vec<(u16, u16, i32)> {
    vec![
        // Clear slot 0 even if the previous shell vanished before UP.
        (3, 47, 0),
        (3, 57, -1),
        (0, 0, 0),
        (3, 47, 0),        // ABS_MT_SLOT
        (3, 57, tracking), // ABS_MT_TRACKING_ID
        (3, 53, pos.0 as i32),
        (3, 54, pos.1 as i32),
        (3, 48, 6),   // ABS_MT_TOUCH_MAJOR
        (3, 58, 500), // ABS_MT_PRESSURE
        (1, 330, 1),  // BTN_TOUCH
        (0, 0, 0),    // SYN_REPORT
    ]
}

fn touch_move_events(pos: (u16, u16)) -> Vec<(u16, u16, i32)> {
    vec![
        (3, 47, 0),
        (3, 53, pos.0 as i32),
        (3, 54, pos.1 as i32),
        (3, 58, 500),
        (0, 0, 0),
    ]
}

fn touch_up_events() -> Vec<(u16, u16, i32)> {
    vec![(3, 47, 0), (3, 57, -1), (1, 330, 0), (0, 0, 0)]
}

/// Skrip shell untuk satu gestur sentuh: ketuk (`from == to`), tekan lama,
/// atau geser dengan interpolasi. Dijalankan di shell perangkat, jadi jeda
/// `sleep` terjadi di dalam Android dan tidak membebani host.
#[allow(clippy::too_many_arguments)]
pub fn touch_script(
    from: (i32, i32),
    to: (i32, i32),
    duration_ms: u32,
    width: i32,
    height: i32,
    orientation: u8,
    tracking: i32,
    dev: &str,
) -> String {
    let p0 = raw_touch(from.0, from.1, width, height, orientation);
    let dx = (to.0 - from.0) as f64;
    let dy = (to.1 - from.1) as f64;
    let dist = (dx * dx + dy * dy).sqrt();
    let dur = duration_ms.max(20);
    let mut s = write_dev(dev, &touch_down_events(p0, tracking));
    if dist < 1.0 {
        s.push_str(&format!("; sleep {:.3}; ", dur as f64 / 1000.0));
    } else {
        s.push_str("; ");
        let steps = (dur / 18).clamp(3, 24) as i32;
        let step_ms = dur as f64 / steps as f64;
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let x = (from.0 as f64 + dx * t).round() as i32;
            let y = (from.1 as f64 + dy * t).round() as i32;
            let p = raw_touch(x, y, width, height, orientation);
            s.push_str(&format!("sleep {:.4}; ", step_ms / 1000.0));
            s.push_str(&write_dev(dev, &touch_move_events(p)));
            s.push_str("; ");
        }
    }
    s.push_str(&write_dev(dev, &touch_up_events()));
    s
}

/// Keycode Android → keycode evdev Linux yang dikenali layout `qwerty.kl`
/// perangkat keyboard virtual (mis. HOME=102, BACK=158, APP_SWITCH=580).
pub fn evdev_keycode(android_keycode: i32) -> Option<u16> {
    Some(match android_keycode {
        3 => 102,   // HOME
        4 => 158,   // BACK
        187 => 580, // APP_SWITCH (aplikasi terakhir)
        66 => 28,   // ENTER
        67 => 14,   // DEL (backspace)
        61 => 15,   // TAB
        19 => 103,  // DPAD_UP
        20 => 108,  // DPAD_DOWN
        21 => 105,  // DPAD_LEFT
        22 => 106,  // DPAD_RIGHT
        24 => 115,  // VOLUME_UP
        25 => 114,  // VOLUME_DOWN
        26 => 116,  // POWER
        84 => 127,  // SEARCH
        _ => return None,
    })
}

fn key_events(evdev_code: u16, hold_ms: u32, dev: &str) -> String {
    let down = write_dev(dev, &[(1, evdev_code, 1), (0, 0, 0)]);
    let up = write_dev(dev, &[(1, evdev_code, 0), (0, 0, 0)]);
    format!("{down}; sleep {:.3}; {up}", hold_ms as f64 / 1000.0)
}

/// Karakter ASCII → (keycode evdev, perlu Shift?) pada layout US.
fn char_evdev(ch: char) -> Option<(u16, bool)> {
    let letter = match ch {
        'a' | 'A' => 30,
        'b' | 'B' => 48,
        'c' | 'C' => 46,
        'd' | 'D' => 32,
        'e' | 'E' => 18,
        'f' | 'F' => 33,
        'g' | 'G' => 34,
        'h' | 'H' => 35,
        'i' | 'I' => 23,
        'j' | 'J' => 36,
        'k' | 'K' => 37,
        'l' | 'L' => 38,
        'm' | 'M' => 50,
        'n' | 'N' => 49,
        'o' | 'O' => 24,
        'p' | 'P' => 25,
        'q' | 'Q' => 16,
        'r' | 'R' => 19,
        's' | 'S' => 31,
        't' | 'T' => 20,
        'u' | 'U' => 22,
        'v' | 'V' => 47,
        'w' | 'W' => 17,
        'x' | 'X' => 45,
        'y' | 'Y' => 21,
        'z' | 'Z' => 44,
        _ => 0,
    };
    if letter != 0 {
        return Some((letter, ch.is_ascii_uppercase()));
    }
    let digit = match ch {
        '1' => 2,
        '2' => 3,
        '3' => 4,
        '4' => 5,
        '5' => 6,
        '6' => 7,
        '7' => 8,
        '8' => 9,
        '9' => 10,
        '0' => 11,
        _ => 0,
    };
    if digit != 0 {
        return Some((digit, false));
    }
    Some(match ch {
        '!' => (2, true),
        '@' => (3, true),
        '#' => (4, true),
        '$' => (5, true),
        '%' => (6, true),
        '^' => (7, true),
        '&' => (8, true),
        '*' => (9, true),
        '(' => (10, true),
        ')' => (11, true),
        '-' => (12, false),
        '_' => (12, true),
        '=' => (13, false),
        '+' => (13, true),
        '[' => (26, false),
        '{' => (26, true),
        ']' => (27, false),
        '}' => (27, true),
        ';' => (39, false),
        ':' => (39, true),
        '\'' => (40, false),
        '"' => (40, true),
        '`' => (41, false),
        '~' => (41, true),
        '\\' => (43, false),
        '|' => (43, true),
        ',' => (51, false),
        '<' => (51, true),
        '.' => (52, false),
        '>' => (52, true),
        '/' => (53, false),
        '?' => (53, true),
        ' ' => (57, false),
        '\n' => (28, false),
        '\t' => (15, false),
        '\u{8}' | '\u{7f}' => (14, false),
        _ => return None,
    })
}

/// Byte event keyboard evdev untuk teks ASCII; `None` bila ada karakter yang
/// tidak bisa dipetakan (pemanggil memakai fallback `adb shell input text`).
pub fn text_events(text: &str) -> Option<Vec<u8>> {
    let mut events: Vec<(u16, u16, i32)> = Vec::new();
    for ch in text.chars() {
        let (code, shift) = char_evdev(ch)?;
        if shift {
            events.push((1, 42, 1));
            events.push((0, 0, 0));
        }
        events.push((1, code, 1));
        events.push((0, 0, 0));
        events.push((1, code, 0));
        events.push((0, 0, 0));
        if shift {
            events.push((1, 42, 0));
            events.push((0, 0, 0));
        }
    }
    Some(events_bytes(&events))
}

/// Skrip shell untuk mengetik teks lewat keyboard evdev (dipotong per 48
/// karakter agar tiap `printf` tetap pendek).
pub fn text_script(text: &str, dev: &str) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut chunk = String::new();
    let mut count = 0usize;
    for ch in text.chars() {
        chunk.push(ch);
        count += 1;
        if count == 48 {
            let bytes = text_events(&chunk)?;
            parts.push(format!("printf '{}' > {dev}", octal_escape(&bytes)));
            chunk.clear();
            count = 0;
        }
    }
    if !chunk.is_empty() {
        let bytes = text_events(&chunk)?;
        parts.push(format!("printf '{}' > {dev}", octal_escape(&bytes)));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("; "))
    }
}

// --- Deteksi perangkat & shell persisten ------------------------------------

fn adb_shell_output(sdk: &Sdk, script: &str) -> Option<String> {
    let out = sdk
        .adb_command()
        .args(["shell", script])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

/// Kunci Android dalam orientasi potret dan matikan auto-rotate agar layar
/// tidak berputar sendiri mengikuti sensor emulator.
pub fn lock_orientation(sdk: &Sdk) {
    let _ = adb_shell_output(
        sdk,
        "settings put system accelerometer_rotation 0; settings put system user_rotation 0",
    );
}

/// Beri tahu UI pesan singkat (toast) lewat Shared.
fn publish_notice(shared: &Mutex<Shared>, msg: String) {
    if let Ok(mut s) = shared.lock() {
        let seq = s.notice.as_ref().map_or(0, |(n, _)| *n) + 1;
        s.notice = Some((seq, msg));
    }
}

fn sleep_interruptible(stop: &AtomicBool, dur: Duration) {
    let end = Instant::now() + dur;
    loop {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let now = Instant::now();
        if now >= end {
            return;
        }
        thread::sleep((end - now).min(Duration::from_millis(60)));
    }
}

fn set_orientation_state(
    shared: &Mutex<Shared>,
    orientation: u8,
    display_rot: u8,
    logical_w: u32,
    logical_h: u32,
) -> bool {
    if let Ok(mut s) = shared.lock() {
        if s.orientation != orientation
            || s.display_rot != display_rot
            || s.logical_w != logical_w
            || s.logical_h != logical_h
        {
            s.orientation = orientation;
            s.display_rot = display_rot;
            s.logical_w = logical_w;
            s.logical_h = logical_h;
            return true;
        }
    }
    false
}

/// Selaraskan rotasi tampilan host dengan orientasi logis Android.
/// `SurfaceOrientation` menjadi dasar; bila frame mentah gRPC tersedia,
/// rotasi diverifikasi lewat perbandingan piksel dengan `screencap` sehingga
/// bahkan framebuffer yang terputar pun tetap tampil tegak.
fn calibrate_and_publish(sdk: &Sdk, shared: &Mutex<Shared>, base: (i32, i32), surface: u8) {
    let surface = surface & 3;
    let mut logical = logical_size(base, surface);
    let mut display_rot = surface;
    let shot = screencap_raw(sdk)
        .and_then(|data| parse_screencap_raw(&data).map(|(w, h, off)| (data, w, h, off)));
    if let Some((ref data, w, h, off)) = shot {
        if (w > h) == matches!(surface, 1 | 3) {
            logical = (w as i32, h as i32);
        }
        let raw = shared.lock().ok().and_then(|s| s.raw_frame.clone());
        if let Some(raw) = raw {
            let need = w as usize * h as usize * 4;
            if data.len() >= off + need {
                if let Some(r) = best_display_rotation(
                    &raw.bgra,
                    raw.width,
                    raw.height,
                    &data[off..off + need],
                    w,
                    h,
                ) {
                    display_rot = r;
                }
            }
        }
    }
    if set_orientation_state(
        shared,
        surface,
        display_rot,
        logical.0.max(1) as u32,
        logical.1.max(1) as u32,
    ) {
        dbg(&format!(
            "orientasi: surface={surface} display_rot={display_rot} logis={}x{}",
            logical.0, logical.1
        ));
    }
}

/// Thread pemantau orientasi: memverifikasi arah tampilan secara berkala
/// (aplikasi bisa memaksa lanskap sendiri) dan melayani permintaan putar dari
/// GUI. Tidak pernah memanggil `adb emu rotate`; framebuffer emulator tetap
/// potret alami dan rotasi tampilan dilakukan di host.
fn orient_loop(sdk: &Sdk, shared: &Mutex<Shared>, stop: &AtomicBool) {
    let base = display_size(sdk).unwrap_or((540, 960));
    // Beri waktu transisi setelah lock_orientation sebelum membaca orientasi.
    sleep_interruptible(stop, Duration::from_millis(320));
    let mut last_surface = query_orientation(sdk).unwrap_or(0);
    calibrate_and_publish(sdk, shared, base, last_surface);
    let mut last_req = shared.lock().map(|s| s.rotate_req).unwrap_or(0);
    let mut calibrated_with_raw = shared
        .lock()
        .map(|s| s.raw_frame.is_some())
        .unwrap_or(false);
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        // Avoid launching a new adb + dumpsys every 640 ms on an idle guest.
        let mut waited = 0u32;
        loop {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            let (req_now, recent) = shared
                .lock()
                .map(|s| {
                    (
                        s.rotate_req,
                        s.last_input
                            .is_some_and(|t| t.elapsed() < Duration::from_secs(3)),
                    )
                })
                .unwrap_or((last_req, false));
            if req_now != last_req || waited >= orientation_poll_ms(recent) {
                break;
            }
            sleep_interruptible(stop, Duration::from_millis(80));
            waited += 80;
        }
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let req_now = shared.lock().map(|s| s.rotate_req).unwrap_or(last_req);
        if req_now != last_req {
            last_req = req_now;
            match rotate_display(sdk) {
                Ok((_, next)) => {
                    last_surface = next;
                    sleep_interruptible(stop, Duration::from_millis(260));
                    if let Some(o) = query_orientation(sdk) {
                        last_surface = o;
                    }
                    calibrate_and_publish(sdk, shared, base, last_surface);
                    calibrated_with_raw = true;
                    let name = if last_surface & 1 == 1 {
                        "lanskap"
                    } else {
                        "potret"
                    };
                    publish_notice(shared, format!("Layar diputar ke {name}"));
                }
                Err(e) => {
                    dbg(&format!("putar layar: {e}"));
                    if let Some(o) = query_orientation(sdk) {
                        last_surface = o;
                    }
                    calibrate_and_publish(sdk, shared, base, last_surface);
                    let msg = if e.contains("terkunci potret") {
                        "Aplikasi ini terkunci potret"
                    } else if e.contains("terkunci lanskap") {
                        "Aplikasi ini terkunci lanskap"
                    } else {
                        "Tidak bisa memutar layar"
                    };
                    publish_notice(shared, msg.to_string());
                }
            }
            continue;
        }
        // Kalibrasi ulang sekali begitu frame mentah gRPC pertama tiba.
        if !calibrated_with_raw {
            let has_raw = shared
                .lock()
                .map(|s| s.raw_frame.is_some())
                .unwrap_or(false);
            if has_raw {
                calibrated_with_raw = true;
                calibrate_and_publish(sdk, shared, base, last_surface);
                continue;
            }
        }
        if let Some(o) = query_orientation(sdk) {
            if o != last_surface {
                last_surface = o;
                // Perubahan dari aplikasi (mis. video/game): beri waktu render.
                sleep_interruptible(stop, Duration::from_millis(300));
                if let Some(o2) = query_orientation(sdk) {
                    last_surface = o2;
                }
                calibrate_and_publish(sdk, shared, base, last_surface);
            }
        }
    }
}

/// Orientasi layar Android saat ini (0..3) lewat `dumpsys input`.
pub fn parse_orientation(text: &str) -> Option<u8> {
    let idx = text.find("SurfaceOrientation:")?;
    let rest = text[idx + "SurfaceOrientation:".len()..].trim_start();
    let d = rest.chars().next()?.to_digit(10)?;
    if d <= 3 {
        Some(d as u8)
    } else {
        None
    }
}

pub fn query_orientation(sdk: &Sdk) -> Option<u8> {
    let out = adb_shell_output(sdk, "dumpsys input | grep -m1 SurfaceOrientation")?;
    parse_orientation(&out)
}

/// Jendela yang sedang fokus, mis. `Window{... com.android.settings/...}`.
pub fn query_focus(sdk: &Sdk) -> Option<String> {
    let out = adb_shell_output(sdk, "dumpsys window | grep -m1 mCurrentFocus")?;
    let line = out.lines().find(|l| l.contains("mCurrentFocus="))?;
    let v = line.split("mCurrentFocus=").nth(1)?.trim();
    if v.is_empty() || v == "null" {
        None
    } else {
        Some(v.to_string())
    }
}

fn parse_wxh(s: &str) -> Option<(i32, i32)> {
    let (w, h) = s.trim().split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

pub fn parse_wm_size(text: &str) -> Option<(i32, i32)> {
    let mut physical = None;
    let mut over = None;
    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("Physical size:") {
            physical = parse_wxh(rest);
        } else if let Some(rest) = l.strip_prefix("Override size:") {
            over = parse_wxh(rest);
        }
    }
    over.or(physical)
}

/// Resolusi dasar perangkat (portrait) dari `wm size`.
pub fn display_size(sdk: &Sdk) -> Option<(i32, i32)> {
    let out = adb_shell_output(sdk, "wm size")?;
    parse_wm_size(&out)
}

/// Ukuran layar logis (piksel tampilan) untuk orientasi tertentu.
pub fn logical_size(base: (i32, i32), orientation: u8) -> (i32, i32) {
    if matches!(orientation & 3, 1 | 3) {
        (base.1, base.0)
    } else {
        base
    }
}

/// Jalur input cepat: shell adb persisten + tulis event biner ke evdev.
pub struct FastInput {
    child: Child,
    stdin: std::process::ChildStdin,
    ack: Receiver<bool>,
    pub orientation: u8,
    tracking: i32,
}

impl FastInput {
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn send(&mut self, script: &str) -> bool {
        self.send_checked(script, Duration::from_millis(900))
    }

    fn send_checked(&mut self, script: &str, timeout: Duration) -> bool {
        if !self.alive() {
            return false;
        }
        // A successful pipe write alone says nothing about evdev permissions.
        if writeln!(self.stdin, "{{ {script}; }} && echo GW_OK || echo GW_ERR").is_err() {
            return false;
        }
        match self.ack.recv_timeout(timeout) {
            Ok(ok) => ok,
            Err(_) => {
                let _ = self.child.kill();
                false
            }
        }
    }

    fn start(mut child: Child) -> Option<Self> {
        use std::io::{BufRead, BufReader};
        let stdin = child.stdin.take()?;
        let stdout = child.stdout.take()?;
        let (tx, ack) = mpsc::channel();
        thread::Builder::new()
            .name("gawai-input-ack".into())
            .spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    let ok = match line.trim() {
                        "GW_OK" => true,
                        "GW_ERR" => false,
                        _ => continue,
                    };
                    if tx.send(ok).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            child,
            stdin,
            ack,
            orientation: 0,
            tracking: 500,
        })
    }

    fn next_tracking(&mut self) -> i32 {
        self.tracking = if self.tracking >= 60_000 {
            1
        } else {
            self.tracking + 1
        };
        self.tracking
    }

    pub fn set_orientation(&mut self, orientation: u8) {
        self.orientation = orientation & 3;
    }

    /// Kirim gestur sentuh cepat; `width`/`height` = ukuran layar logis.
    pub fn gesture(
        &mut self,
        from: (i32, i32),
        to: (i32, i32),
        duration_ms: u32,
        width: i32,
        height: i32,
    ) -> bool {
        let tracking = self.next_tracking();
        let script = touch_script(
            from,
            to,
            duration_ms,
            width,
            height,
            self.orientation,
            tracking,
            TOUCH_DEV,
        );
        self.send_checked(
            &script,
            Duration::from_millis(u64::from(duration_ms) + 1500),
        )
    }

    pub fn key(&mut self, evdev_code: u16, hold_ms: u32) -> bool {
        let script = key_events(evdev_code, hold_ms, KEY_DEV);
        self.send(&script)
    }

    pub fn text(&mut self, text: &str) -> bool {
        match text_script(text, KEY_DEV) {
            Some(script) => self.send(&script),
            None => false,
        }
    }
}

impl Drop for FastInput {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Coba aktifkan jalur cepat: butuh adbd root (google_apis AVD mendukung
/// `adb root`) dan perangkat input virtual yang bisa ditulis.
pub fn probe_fast(sdk: &Sdk) -> Option<FastInput> {
    probe_fast_inner(sdk, true)
}

fn probe_fast_inner(sdk: &Sdk, allow_root: bool) -> Option<FastInput> {
    let probe = r#"id -u; [ -w /dev/input/event2 ] && [ "$(cat /sys/class/input/event2/device/name)" = virtio_input_multi_touch_1 ] && echo T; [ -w /dev/input/event13 ] && [ "$(cat /sys/class/input/event13/device/name)" = qwerty2 ] && echo K; true"#;
    let usable = |out: &str| {
        let mut lines = out.lines().map(str::trim);
        let root = lines.next() == Some("0");
        let mut t = false;
        let mut k = false;
        for l in lines {
            if l == "T" {
                t = true;
            } else if l == "K" {
                k = true;
            }
        }
        root && t && k
    };
    let mut out = adb_shell_output(sdk, probe);
    if allow_root && out.is_some() && !usable(out.as_deref().unwrap_or("")) {
        // Perangkat hidup tetapi adbd belum root: naik ke root (adbd restart
        // sebentar) lalu coba lagi. Bila adb belum tersambung, jangan buang
        // waktu—kembalikan None agar pemanggil mencoba lagi nanti.
        let _ = sdk
            .adb_command()
            .arg("root")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        for _ in 0..8 {
            thread::sleep(Duration::from_millis(250));
            out = adb_shell_output(sdk, probe);
            if out.as_deref().is_some_and(usable) {
                break;
            }
        }
    }
    if !out.as_deref().is_some_and(usable) {
        return None;
    }
    let child = sdk
        .adb_command()
        .args(["shell", "-T"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    FastInput::start(child)
}

// --- Worker input -----------------------------------------------------------

/// Slot serah-terima jalur input cepat dari thread pemanas ke worker input.
struct WarmSlot {
    inner: Mutex<WarmState>,
    cv: Condvar,
}

struct WarmState {
    fast: Option<FastInput>,
    done: bool,
}

impl WarmSlot {
    fn new() -> WarmSlot {
        WarmSlot {
            inner: Mutex::new(WarmState {
                fast: None,
                done: false,
            }),
            cv: Condvar::new(),
        }
    }

    fn put(&self, fast: FastInput) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.fast = Some(fast);
        g.done = true;
        self.cv.notify_all();
    }

    fn close(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.done = true;
        self.cv.notify_all();
    }

    /// Ambil jalur cepat bila sudah siap; bila pemanas masih bekerja, tunggu
    /// sebentar (maks `wait`) agar tidak menjalankan probe kedua yang berebut.
    fn take(&self, wait: Duration) -> Option<FastInput> {
        let mut g = self.inner.lock().ok()?;
        if g.fast.is_none() && !g.done && !wait.is_zero() {
            let (g2, _) = self
                .cv
                .wait_timeout(g, wait)
                .unwrap_or_else(|e| e.into_inner());
            g = g2;
        }
        g.fast.take()
    }
}

struct InputWorker {
    sdk: Sdk,
    shared: Arc<Mutex<Shared>>,
    fast: Option<FastInput>,
    warm: Arc<WarmSlot>,
    last_probe: Option<Instant>,
    /// Jari sedang menekan di jalur cepat (evdev).
    touch_down: bool,
    /// Posisi mentah terakhir yang dikirim saat jari menekan.
    touch_last_raw: Option<(u16, u16)>,
    /// Bila jalur cepat tidak tersedia saat TouchDown: (x, y, waktu).
    touch_fallback: Option<(i32, i32, Instant)>,
}

impl InputWorker {
    fn ensure_fast(&mut self) -> bool {
        let dead = match self.fast.as_mut() {
            Some(f) => !f.alive(),
            None => true,
        };
        if dead {
            self.fast = None;
            if let Some(f) = self.warm.take(Duration::ZERO) {
                let mut f = f;
                if f.alive() {
                    dbg(&format!(
                        "ensure_fast: ambil dari warm pid={}",
                        f.child.id()
                    ));
                    self.fast = Some(f);
                }
            } else {
                let now = Instant::now();
                let can_probe = self
                    .last_probe
                    .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(4));
                if can_probe {
                    self.last_probe = Some(now);
                    dbg("probe_fast mulai");
                    self.fast = probe_fast_inner(&self.sdk, false);
                    dbg(&format!("probe_fast selesai ok={}", self.fast.is_some()));
                }
            }
        }
        self.fast.is_some()
    }

    /// Ukuran layar logis Android dan orientasinya saat ini (dari thread
    /// orientasi), dipakai untuk memetakan sentuhan ke panel sentuh.
    fn logical_state(&self) -> (i32, i32, u8) {
        let s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let w = if s.logical_w > 0 {
            s.logical_w as i32
        } else {
            540
        };
        let h = if s.logical_h > 0 {
            s.logical_h as i32
        } else {
            960
        };
        (w, h, s.orientation)
    }

    fn adb_input(&self, args: &[String]) {
        let mut c = self.sdk.adb_command();
        c.args(["shell", "input"])
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let _ = c.status();
    }

    /// Jari menyentuh layar: tulis event DOWN ke evdev saat itu juga.
    fn touch_down(&mut self, x: i32, y: i32) {
        if self.touch_down {
            self.touch_release_fast();
        }
        self.touch_fallback = None;
        let (fw, fh, orient) = self.logical_state();
        if self.ensure_fast() {
            if let Some(f) = self.fast.as_mut() {
                f.set_orientation(orient);
            }
            let prepared = self.fast.as_mut().map(|f| {
                let raw = raw_touch(x, y, fw, fh, f.orientation);
                let tracking = f.next_tracking();
                (raw, write_dev(TOUCH_DEV, &touch_down_events(raw, tracking)))
            });
            if let Some((raw, script)) = prepared {
                if self.fast.as_mut().is_some_and(|f| f.send(&script)) {
                    self.touch_down = true;
                    self.touch_last_raw = Some(raw);
                    return;
                }
            }
            self.fast = None;
        }
        // Fallback: catat titik awal; gestur dikirim saat jari dilepas.
        self.touch_fallback = Some((x, y, Instant::now()));
    }

    /// Jari bergeser: kirim event MOVE sehingga layar mengikuti kursor.
    fn touch_move(&mut self, x: i32, y: i32) {
        if !self.touch_down {
            return;
        }
        let (fw, fh, _) = self.logical_state();
        let Some((raw, script)) = self.fast.as_ref().map(|f| {
            let raw = raw_touch(x, y, fw, fh, f.orientation);
            (raw, write_dev(TOUCH_DEV, &touch_move_events(raw)))
        }) else {
            self.touch_down = false;
            self.touch_last_raw = None;
            return;
        };
        if Some(raw) == self.touch_last_raw {
            return;
        }
        let sent = self.fast.as_mut().is_some_and(|f| f.send(&script));
        if sent {
            self.touch_last_raw = Some(raw);
        } else {
            self.fast = None;
            self.touch_down = false;
            self.touch_last_raw = None;
        }
    }

    /// Lepas jari di jalur cepat (event UP).
    fn touch_release_fast(&mut self) {
        self.touch_down = false;
        self.touch_last_raw = None;
        let script = write_dev(TOUCH_DEV, &touch_up_events());
        if let Some(f) = self.fast.as_mut() {
            if f.send(&script) {
                return;
            }
            self.fast = None;
        }
    }

    /// Jari dilepas. Di jalur cepat: kirim posisi akhir lalu UP. Bila tadi
    /// jatuh ke fallback adb: kirim tap/swipe sesuai jarak & lama tekan.
    fn touch_up(&mut self, x: i32, y: i32) {
        if self.touch_down {
            self.touch_move(x, y);
            self.touch_release_fast();
            return;
        }
        let Some((sx, sy, t0)) = self.touch_fallback.take() else {
            return;
        };
        let dt_ms = (t0.elapsed().as_millis().min(10_000)) as u32;
        let dx = x - sx;
        let dy = y - sy;
        let dist = ((dx * dx + dy * dy) as f64).sqrt();
        let args: Vec<String> = if dist <= 14.0 {
            if dt_ms >= 550 {
                // Tekan lama: tahan di posisi awal lalu lepas.
                vec![
                    "swipe".into(),
                    sx.to_string(),
                    sy.to_string(),
                    sx.to_string(),
                    sy.to_string(),
                    dt_ms.max(600).to_string(),
                ]
            } else {
                vec!["tap".into(), sx.to_string(), sy.to_string()]
            }
        } else {
            vec![
                "swipe".into(),
                sx.to_string(),
                sy.to_string(),
                x.to_string(),
                y.to_string(),
                dt_ms.clamp(60, 1200).to_string(),
            ]
        };
        self.adb_input(&args);
    }

    fn key(&mut self, code: i32) {
        if self.ensure_fast() {
            if let Some(ev) = evdev_keycode(code) {
                let sent = self
                    .fast
                    .as_mut()
                    .map(|f| f.key(ev, KEY_HOLD_MS))
                    .unwrap_or(false);
                if sent {
                    return;
                }
                self.fast = None;
            }
        }
        self.adb_input(&["keyevent".into(), code.to_string()]);
    }

    fn text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.ensure_fast() {
            let sent = self.fast.as_mut().map(|f| f.text(text)).unwrap_or(false);
            if sent {
                return;
            }
            // Karakter di luar ASCII / jalur cepat gagal → fallback `input text`.
        }
        let escaped = escape_input_text(text);
        if escaped.is_empty() {
            return;
        }
        self.adb_input(&["text".into(), escaped]);
    }

    fn handle(&mut self, cmd: InputCmd, rx: &Receiver<InputCmd>, pending: &mut Option<InputCmd>) {
        match cmd {
            InputCmd::TouchDown(x, y) => self.touch_down(x, y),
            InputCmd::TouchMove(x, y) => {
                let (x, y) = latest_motion((x, y), rx, pending);
                self.touch_move(x, y);
            }
            InputCmd::TouchUp(x, y) => self.touch_up(x, y),
            InputCmd::Key(code) => self.key(code),
            InputCmd::Text(text) => {
                // Gabungkan ketikan beruntun menjadi satu batch.
                let mut all = text;
                let mut n = 0usize;
                while n < 512 {
                    if let Some(p) = pending.take() {
                        match p {
                            InputCmd::Text(t) => {
                                all.push_str(&t);
                                n += 1;
                            }
                            other => {
                                *pending = Some(other);
                                break;
                            }
                        }
                        continue;
                    }
                    match rx.try_recv() {
                        Ok(InputCmd::Text(t)) => {
                            all.push_str(&t);
                            n += 1;
                        }
                        Ok(other) => {
                            *pending = Some(other);
                            break;
                        }
                        Err(_) => break,
                    }
                }
                self.text(&all);
            }
        }
    }
}

// One acknowledged evdev write can take longer than a pointer sample. Only
// merge adjacent moves already queued; never skip a key or gesture boundary.
fn latest_motion(
    mut pos: (i32, i32),
    rx: &Receiver<InputCmd>,
    pending: &mut Option<InputCmd>,
) -> (i32, i32) {
    if pending.is_none() {
        for _ in 0..128 {
            match rx.try_recv() {
                Ok(InputCmd::TouchMove(x, y)) => pos = (x, y),
                Ok(boundary) => {
                    *pending = Some(boundary);
                    break;
                }
                Err(_) => break,
            }
        }
    }
    pos
}

fn input_worker(sdk: Sdk, shared: Arc<Mutex<Shared>>, rx: Receiver<InputCmd>, warm: Arc<WarmSlot>) {
    let mut worker = InputWorker {
        sdk,
        shared,
        fast: None,
        warm,
        last_probe: Some(Instant::now()),
        touch_down: false,
        touch_last_raw: None,
        touch_fallback: None,
    };
    let mut pending: Option<InputCmd> = None;
    loop {
        let cmd = match pending.take() {
            Some(c) => c,
            None => match rx.recv() {
                Ok(c) => c,
                Err(_) => break,
            },
        };
        worker.handle(cmd, &rx, &mut pending);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_rejects_failed_device_write() {
        let child = Command::new("/bin/sh")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut fast = FastInput::start(child).unwrap();
        assert!(fast.send("true"));
        assert!(!fast.send("false"));
    }

    #[test]
    fn swipe_has_command_boundary_and_release_slot() {
        let swipe = touch_script((100, 800), (100, 200), 300, 540, 960, 0, 502, TOUCH_DEV);
        assert!(!swipe.contains("event2sleep"));
        assert_eq!(touch_up_events().first(), Some(&(3, 47, 0)));
    }

    #[test]
    fn escape_teks_input() {
        assert_eq!(escape_input_text("halo dunia"), "halo%sdunia");
        assert_eq!(escape_input_text("abc123"), "abc123");
        assert_eq!(escape_input_text("a@b.c"), "a\\@b\\.c");
        assert_eq!(escape_input_text("x y!"), "x%sy\\!");
        assert_eq!(escape_input_text("é"), "");
        assert_eq!(escape_input_text(""), "");
    }

    #[test]
    fn dimensi_png_dari_ihdr() {
        let mut data = Vec::new();
        data.extend_from_slice(&PNG_SIG);
        data.extend_from_slice(&[0, 0, 0, 13]);
        data.extend_from_slice(b"IHDR");
        data.extend_from_slice(&540u32.to_be_bytes());
        data.extend_from_slice(&960u32.to_be_bytes());
        data.extend_from_slice(&[8, 6, 0, 0, 0]);
        assert_eq!(png_dims(&data), Some((540, 960)));
        assert_eq!(png_dims(b"bukan png"), None);
        let mut kosong = data.clone();
        kosong[16..20].copy_from_slice(&0u32.to_be_bytes());
        assert_eq!(png_dims(&kosong), None);
    }

    #[test]
    fn perintah_input() {
        assert_eq!(InputCmd::TouchDown(10, 20), InputCmd::TouchDown(10, 20));
        assert_ne!(InputCmd::TouchDown(10, 20), InputCmd::TouchUp(10, 20));
        assert_ne!(InputCmd::TouchMove(10, 20), InputCmd::TouchMove(10, 21));
        assert_ne!(InputCmd::Key(3), InputCmd::Key(4));
    }

    #[test]
    fn event_evdev_24_byte() {
        let b = input_event_bytes(3, 53, 0x1234);
        assert_eq!(b.len(), 24);
        assert_eq!(&b[..16], &[0u8; 16]);
        assert_eq!(&b[16..18], &3u16.to_le_bytes());
        assert_eq!(&b[18..20], &53u16.to_le_bytes());
        assert_eq!(&b[20..24], &0x1234i32.to_le_bytes());
        assert_eq!(octal_escape(&[0, 1, 255, 8]), "\\000\\001\\377\\010");
    }

    #[test]
    fn pemetaan_touch_semua_orientasi() {
        // Portrait 540×960, tengah layar → tengah panel.
        assert_eq!(raw_touch(270, 480, 540, 960, 0), (16384, 16384));
        // Landscape orientasi 3 (sudah diverifikasi di emulator).
        let (u, v) = raw_touch(500, 380, 960, 540, 3);
        assert!((u as i32 - 23058).abs() <= 1, "u={u}");
        assert!((v as i32 - 15701).abs() <= 1, "v={v}");
        // Landscape orientasi 1: rotasi berlawanan.
        let (u, v) = raw_touch(500, 380, 960, 540, 1);
        assert!((u as i32 - 9710).abs() <= 1, "u={u}");
        assert!((v as i32 - 17066).abs() <= 1, "v={v}");
        // Orientasi 2: terbalik.
        let (u, v) = raw_touch(0, 0, 540, 960, 2);
        assert_eq!((u, v), (32767, 32767));
        // Clamp di luar layar.
        assert_eq!(raw_touch(-50, 5000, 540, 960, 0), (0, 32767));
    }

    #[test]
    fn skrip_gestur_dan_teks() {
        let tap = touch_script((100, 200), (100, 200), 60, 540, 960, 0, 501, TOUCH_DEV);
        assert_eq!(tap.matches("printf '").count(), 2);
        assert!(tap.contains("sleep 0.060"));
        assert!(tap.contains("> /dev/input/event2"));
        let swipe = touch_script((100, 800), (100, 200), 300, 540, 960, 0, 502, TOUCH_DEV);
        assert!(swipe.matches("printf '").count() > 4);
        assert!(swipe.contains("sleep 0.0"));
        // Teks ASCII: huruf besar butuh Shift (keycode 42).
        let upper = text_events("A").unwrap();
        assert_eq!(upper.len(), 8 * 24); // Shift turun, A turun/naik, Shift naik + SYN
        assert_eq!(&upper[16..18], &1u16.to_le_bytes());
        assert_eq!(&upper[18..20], &42u16.to_le_bytes());
        assert!(text_events("é").is_none());
        assert!(text_script("halo dunia!", KEY_DEV).is_some());
        assert!(text_script("halo é", KEY_DEV).is_none());
        assert!(text_script("", KEY_DEV).is_none());
    }

    #[test]
    fn header_screencap_mentah() {
        let piksel = vec![0u8; 8 * 6 * 4];
        let mut data16 = Vec::new();
        data16.extend_from_slice(&8u32.to_le_bytes());
        data16.extend_from_slice(&6u32.to_le_bytes());
        data16.extend_from_slice(&1u32.to_le_bytes());
        data16.extend_from_slice(&1u32.to_le_bytes());
        data16.extend_from_slice(&piksel);
        assert_eq!(parse_screencap_raw(&data16), Some((8, 6, 16)));
        let mut data12 = data16[..12].to_vec();
        data12.extend_from_slice(&piksel);
        assert_eq!(parse_screencap_raw(&data12), Some((8, 6, 12)));
        assert_eq!(parse_screencap_raw(&data16[..20]), None);
        let mut kosong = data16.clone();
        kosong[0..4].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(parse_screencap_raw(&kosong), None);
    }

    #[test]
    fn rotasi_tampilan_dari_piksel() {
        // Layar logis 32×48 dengan pola warna terarah (tidak simetris).
        let (sw, sh) = (32usize, 48usize);
        let mut shot = vec![0u8; sw * sh * 4];
        let warna = |x: usize, y: usize| -> (u8, u8, u8) {
            (
                (x * 7 + y * 3 + 10) as u8,
                (y * 5 + x * 2 + 40) as u8,
                (x * 3 + y * 2 + 80) as u8,
            )
        };
        for y in 0..sh {
            for x in 0..sw {
                let (r, g, b) = warna(x, y);
                let o = (y * sw + x) * 4;
                shot[o..o + 4].copy_from_slice(&[r, g, b, 255]);
            }
        }
        for rot in 0..4u8 {
            let (rw, rh) = if rot % 2 == 1 { (sh, sw) } else { (sw, sh) };
            let mut raw = vec![0u8; rw * rh * 4];
            for ry in 0..rh {
                for rx in 0..rw {
                    let rx_n = rx as f32 / (rw - 1) as f32;
                    let ry_n = ry as f32 / (rh - 1) as f32;
                    let (fx, fy) = match rot {
                        0 => (rx_n, ry_n),
                        1 => (ry_n, 1.0 - rx_n),
                        2 => (1.0 - rx_n, 1.0 - ry_n),
                        _ => (1.0 - ry_n, rx_n),
                    };
                    let x = (fx * (sw - 1) as f32).round() as usize;
                    let y = (fy * (sh - 1) as f32).round() as usize;
                    let (r, g, b) = warna(x, y);
                    let o = (ry * rw + rx) * 4;
                    raw[o..o + 4].copy_from_slice(&[b, g, r, 255]);
                }
            }
            assert_eq!(
                best_display_rotation(&raw, rw as u32, rh as u32, &shot, sw as u32, sh as u32),
                Some(rot),
                "rotasi {rot} harus terdeteksi"
            );
        }
        // Layar polos: tidak yakin → None (pemanggil memakai SurfaceOrientation).
        let polos = vec![200u8; sw * sh * 4];
        let raw_polos = vec![200u8; sw * sh * 4];
        assert_eq!(
            best_display_rotation(&raw_polos, sw as u32, sh as u32, &polos, sw as u32, sh as u32),
            None
        );
    }

    #[test]
    fn keycode_dan_orientasi() {
        assert_eq!(evdev_keycode(3), Some(102));
        assert_eq!(evdev_keycode(4), Some(158));
        assert_eq!(evdev_keycode(187), Some(580));
        assert_eq!(evdev_keycode(999), None);
        assert_eq!(parse_orientation("  SurfaceOrientation: 3\n"), Some(3));
        assert_eq!(parse_orientation("tidak ada"), None);
        assert_eq!(parse_orientation("SurfaceOrientation: 9"), None);
        assert_eq!(
            parse_wm_size("Physical size: 540x960\nOverride size: 1080x1920\n"),
            Some((1080, 1920))
        );
        assert_eq!(parse_wm_size("Physical size: 540x960\n"), Some((540, 960)));
        assert_eq!(logical_size((540, 960), 0), (540, 960));
        assert_eq!(logical_size((540, 960), 1), (960, 540));
        assert_eq!(logical_size((540, 960), 2), (540, 960));
        assert_eq!(logical_size((540, 960), 3), (960, 540));
    }
}

#[cfg(test)]
mod location_tests {
    use super::*;
    #[test]
    fn gps_uses_console_order_and_decimal_separator() {
        assert_eq!(
            gps_command(" -6,2 ", "106.81").unwrap(),
            "geo fix 106.810000 -6.200000 10 8\r\n"
        );
        assert!(gps_command("90", "-180").is_ok());
    }
    #[test]
    fn gps_rejects_invalid_coordinates() {
        for (lat, lon) in [
            ("-91", "0"),
            ("0", "180.1"),
            ("NaN", "0"),
            ("0", "inf"),
            ("1\r\nkill", "2"),
            ("", "0"),
        ] {
            assert!(gps_command(lat, lon).is_err());
        }
    }
}

fn gps_command(lat: &str, lon: &str) -> Result<String, String> {
    fn coordinate(raw: &str, max: f64, name: &str) -> Result<f64, String> {
        raw.trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|v| v.abs() <= max)
            .ok_or_else(|| format!("{name} harus antara −{max} dan {max}."))
    }
    let lat = coordinate(lat, 90., "Lintang")?;
    let lon = coordinate(lon, 180., "Bujur")?;
    Ok(format!("geo fix {lon:.6} {lat:.6} 10 8\r\n"))
}

#[cfg(test)]
mod display_policy_tests {
    use super::*;
    #[test]
    fn idle_does_not_poll_like_an_active_drag() {
        assert!(orientation_poll_ms(false) >= 4000);
        assert!(orientation_poll_ms(true) <= 640);
    }
    #[test]
    fn stream_limits_work_without_upscaling() {
        assert_eq!(scaled_dims(540, 960, 480), (270, 480));
        assert_eq!(scaled_dims(960, 540, 640), (640, 360));
        assert_eq!(scaled_dims(320, 480, 960), (320, 480));
    }
    #[test]
    fn keep_awake_preserves_unrelated_power_sources() {
        assert_eq!(ac_mask(2, true), 3);
        assert_eq!(ac_mask(7, false), 6);
    }
}

fn default_stream_side() -> u32 {
    std::env::var("GAWAI_STREAM_MAX_SIDE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(640u32)
        .clamp(160, 1080)
}
fn orientation_poll_ms(recent: bool) -> u32 {
    if recent {
        480
    } else {
        4800
    }
}
fn ac_mask(old: u32, on: bool) -> u32 {
    if on {
        old | 1
    } else {
        old & !1
    }
}

#[cfg(test)]
mod controls_live {
    use super::*;
    #[test]
    #[ignore = "Sends one fixed coordinate to the local test emulator only"]
    fn test_avd_gps() {
        assert_eq!(
            std::env::var("GAWAI_LIVE_TEST").as_deref(),
            Ok("Android_Ultra_Ringan")
        );
        let sdk = Sdk::detect(Some("Android_Ultra_Ringan".to_owned())).unwrap();
        send_fix(&sdk, "-6.21", "106.82").unwrap();
    }
}

/// Authenticate and check the target on the same socket used for the fix.
pub fn send_fix(sdk: &Sdk, lat: &str, lon: &str) -> Result<(), String> {
    let command = gps_command(lat, lon)?;
    let mut stream = open_console().map_err(|_| "Konsol Android belum siap.")?;
    verify_connection(sdk, &mut stream).map_err(|_| "Perangkat aktif tidak cocok.")?;
    stream
        .write_all(command.as_bytes())
        .map_err(|_| "Koneksi GPS terputus.")?;
    read_response(&mut stream).map_err(|_| "Konsol menolak koordinat GPS.")?;
    Ok(())
}

pub fn power_ac(sdk: &Sdk, change: Option<bool>) -> Result<bool, String> {
    const GET: &str = "settings get global stay_on_while_plugged_in";
    verify_avd(sdk).map_err(|_| "Perangkat belum terhubung.")?;
    let read = || {
        adb_shell_output(sdk, GET)
            .and_then(|v| v.trim().parse::<u32>().ok())
            .ok_or("Status daya belum terbaca.")
    };
    let old = read()?;
    if let Some(on) = change {
        let mask = ac_mask(old, on);
        if mask != old {
            let cmd = format!("settings put global stay_on_while_plugged_in {mask}");
            if adb_shell_output(sdk, &cmd).is_none() || read()? != mask {
                return Err("Perubahan daya ditolak Android.".into());
            }
        }
        if on {
            let _ = adb_shell_output(sdk, "input keyevent 224");
        }
        Ok(on)
    } else {
        Ok(old & 1 != 0)
    }
}

#[cfg(test)]
mod motion_queue_tests {
    use super::*;
    #[test]
    fn replay_uses_latest_move_without_swallowing_lift() {
        let (tx, rx) = mpsc::channel();
        for n in 1..=100 {
            tx.send(InputCmd::TouchMove(n, 2)).unwrap();
        }
        tx.send(InputCmd::TouchUp(101, 2)).unwrap();
        tx.send(InputCmd::TouchDown(8, 7)).unwrap();
        let mut pending = None;
        assert_eq!(latest_motion((0, 2), &rx, &mut pending), (100, 2));
        assert_eq!(pending, Some(InputCmd::TouchUp(101, 2)));
        assert_eq!(rx.try_recv().unwrap(), InputCmd::TouchDown(8, 7));
    }
    #[test]
    fn keyboard_is_a_motion_boundary() {
        let (tx, rx) = mpsc::channel();
        tx.send(InputCmd::Key(4)).unwrap();
        tx.send(InputCmd::TouchMove(99, 99)).unwrap();
        let mut pending = None;
        assert_eq!(latest_motion((7, 8), &rx, &mut pending), (7, 8));
        assert_eq!(pending, Some(InputCmd::Key(4)));
        assert_eq!(rx.try_recv().unwrap(), InputCmd::TouchMove(99, 99));
    }
}
