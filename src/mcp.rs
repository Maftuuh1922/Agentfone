//! MCP (Model Context Protocol) server bawaan Gawai.
//!
//! Server stdio JSON-RPC 2.0 tanpa dependensi eksternal. Mendukung revisi
//! stateless `2026-07-28` (`server/discover`) sekaligus handshake klasik
//! `initialize` sampai `2025-11-25`, sehingga bisa dipakai OpenCode V2,
//! Claude Desktop, dan klien MCP lain.
//!
//! Koneksi ke emulator bersifat *lazy*: saat tool pertama dipanggil, server
//! menempel ke Android Emulator yang sudah berjalan di port 5554 atau
//! menyalakan emulator resmi headless (QEMU) lalu mematikannya rapi saat
//! stdin ditutup. Bila emulator sudah berjalan sebelumnya, ia tidak dimatikan.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use crate::engine::{
    adb_booted, cleanup, console_alive, display_size, escape_input_text, evdev_keycode, log_path,
    logical_size, open_console, probe_fast, query_focus, query_orientation, rotate_display,
    screencap_png, spawn_emulator, FastInput, Sdk, CONSOLE_PORT,
};
use crate::json::Json;

pub const SERVER_NAME: &str = "gawai";
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Revisi MCP stateless terbaru yang didukung (tanpa handshake).
pub const PROTOCOL_2026: &str = "2026-07-28";
/// Revisi tertinggi yang didukung lewat handshake `initialize`.
pub const LATEST_LEGACY: &str = "2025-11-25";
pub const LEGACY_VERSIONS: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

const TTL_LIST_MS: i64 = 300_000;
const TTL_DISCOVER_MS: i64 = 3_600_000;
const KEY_HOLD_MS: u32 = 40;
const MAX_TEXT_CHARS: usize = 4000;

const INSTRUCTIONS: &str = "Gawai (\"Android ringan di Mac Anda\") is a lightweight macOS host for the official headless Android Emulator (QEMU) from the Android SDK. Tool calls lazily attach to an emulator already listening on console port 5554, or start the selected AVD headless and shut it down cleanly when this MCP session ends (an already-running emulator is left running). Coordinates are logical Android screen pixels with origin at the top-left of the CURRENT display; portrait is usually 540x960 and landscape 960x540, and rotate() swaps them. Recommended loop: status -> screenshot (see current screen and dimensions) -> tap/swipe/long_press/text/key -> screenshot again to verify. Use launch_app to open an installed package (list_apps shows third-party packages), and ui_hierarchy to inspect the accessibility/view tree as XML when you need exact widget bounds or text. Typing supports printable ASCII, spaces, Tab, Enter and Backspace. Touch, keys and typing use a fast evdev path when adbd is root and fall back to `adb shell input` automatically. The Android OS itself runs inside the official Emulator engine; Rust is the native host and MCP layer.";

const TOOLS_JSON: &str = r#"[
  {
    "name": "status",
    "description": "Get Gawai status: AVD name, whether this session started the headless emulator or attached to an existing one, console port, current orientation and logical display size, foreground window, input path (evdev fast path or adb fallback), SDK root and product version. Lazily attaches/starts the emulator if needed.",
    "inputSchema": {"type": "object", "properties": {}},
    "annotations": {"readOnlyHint": true}
  },
  {
    "name": "screenshot",
    "description": "Capture the current Android screen as a PNG image (returned as an MCP image content block plus structured metadata with width, height, byte count and orientation). Optionally save the same PNG to 'path' on the host; parent directories are created if needed.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "path": {"type": "string", "description": "Optional host file path to save the PNG screenshot."}
      }
    },
    "annotations": {"readOnlyHint": true}
  },
  {
    "name": "tap",
    "description": "Tap once at logical screen coordinates (x, y) in the current display orientation. Origin is top-left; x must be within 0..width-1 and y within 0..height-1 from screenshot/status.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "x": {"type": "integer", "description": "X coordinate in current logical display pixels (0 = left)."},
        "y": {"type": "integer", "description": "Y coordinate in current logical display pixels (0 = top)."}
      },
      "required": ["x", "y"]
    }
  },
  {
    "name": "swipe",
    "description": "Drag/swipe from (x1, y1) to (x2, y2) in current logical display pixels (top-left origin). Useful for scrolling, unlocking, notification shade or home-screen pages.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "x1": {"type": "integer", "description": "Start X."},
        "y1": {"type": "integer", "description": "Start Y."},
        "x2": {"type": "integer", "description": "End X."},
        "y2": {"type": "integer", "description": "End Y."},
        "duration_ms": {"type": "integer", "minimum": 30, "maximum": 5000, "default": 300, "description": "Gesture duration in milliseconds (default 300)."}
      },
      "required": ["x1", "y1", "x2", "y2"]
    }
  },
  {
    "name": "long_press",
    "description": "Press and hold at (x, y) for duration_ms (default 800 ms) then release. Triggers long-press menus, selection, or drag handles.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "x": {"type": "integer", "description": "X coordinate in current logical display pixels."},
        "y": {"type": "integer", "description": "Y coordinate in current logical display pixels."},
        "duration_ms": {"type": "integer", "minimum": 500, "maximum": 5000, "default": 800, "description": "How long to hold, in milliseconds (default 800)."}
      },
      "required": ["x", "y"]
    }
  },
  {
    "name": "text",
    "description": "Type ASCII text into the focused text field. Supports printable ASCII, spaces, Tab ('\\t'), Enter ('\\n') and Backspace. Set submit=true to press Enter after typing (e.g. search or chat send). Tap the field first so it has focus.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "text": {"type": "string", "description": "Text to type."},
        "submit": {"type": "boolean", "default": false, "description": "Press Enter after typing (default false)."}
      },
      "required": ["text"]
    }
  },
  {
    "name": "key",
    "description": "Send a key event. Accepts a named key (home, back, recents, enter, backspace, tab, escape, up, down, left, right, volume_up, volume_down, mute, power, search, menu, camera) or a numeric Android keycode (0-400, e.g. 3 for HOME, 4 for BACK, 187 for APP_SWITCH).",
    "inputSchema": {
      "type": "object",
      "properties": {
        "key": {"type": ["string", "integer"], "description": "Named key or numeric Android keycode."}
      },
      "required": ["key"]
    }
  },
  {
    "name": "rotate",
    "description": "Rotate the Android display by 90 degrees, toggling upright portrait <-> upright landscape. Works when the foreground app supports rotation (e.g. com.android.settings). If the foreground app is orientation-locked (e.g. the portrait-only launcher), the screen is restored to its previous state and a clear error is returned instead of leaving a sideways framebuffer. On success returns previous_orientation, new orientation, and the new logical display size (screenshot dimensions swap between 540x960 and 960x540).",
    "inputSchema": {"type": "object", "properties": {}}
  },
  {
    "name": "launch_app",
    "description": "Launch the launcher activity of an installed Android app by package name (e.g. 'com.android.settings'). The package name is validated before use. Returns whether monkey reported success and the foreground window afterwards.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "package": {"type": "string", "description": "Android package name, e.g. 'com.android.settings'."}
      },
      "required": ["package"]
    }
  },
  {
    "name": "list_apps",
    "description": "List installed Android packages. By default lists third-party packages (pm list packages -3); set include_system=true to include system packages.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "include_system": {"type": "boolean", "default": false, "description": "Include system packages (default false = third-party only)."}
      }
    },
    "annotations": {"readOnlyHint": true}
  },
  {
    "name": "ui_hierarchy",
    "description": "Dump the current UI hierarchy with uiautomator and return the XML, including resource ids, text/content-desc, class, bounds, clickable and focus state. Useful for finding exact tappable widget coordinates; may take a second or two.",
    "inputSchema": {"type": "object", "properties": {}},
    "annotations": {"readOnlyHint": true}
  },
  {
    "name": "device_info",
    "description": "Android API, ABI, RAM and network interface presence (not internet reachability).",
    "inputSchema": {
      "type": "object",
      "properties": {},
      "required": [],
      "additionalProperties": false
    },
    "annotations": {
      "readOnlyHint": true
    }
  },
  {
    "name": "app_performance",
    "description": "Android gfxinfo frame and jank counters, without resetting stats. Not display FPS.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "package": {
          "type": "string"
        }
      },
      "required": [
        "package"
      ],
      "additionalProperties": false
    },
    "annotations": {
      "readOnlyHint": true
    }
  },
  {
    "name": "wait_for_app",
    "description": "Wait until a package has window focus; verify rendering separately with screenshot.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "package": {
          "type": "string"
        },
        "timeout_ms": {
          "type": "integer",
          "minimum": 100,
          "maximum": 30000
        }
      },
      "required": [
        "package"
      ],
      "additionalProperties": false
    },
    "annotations": {
      "readOnlyHint": true
    }
  },
  {
    "name": "install_apk",
    "description": "Install a local APK by file name from GAWAI_APK_DIR only. Opt-in; replace updates an existing app.",
    "inputSchema": {
      "type": "object",
      "properties": {
        "file": {
          "type": "string"
        },
        "replace": {
          "type": "boolean"
        }
      },
      "required": [
        "file"
      ],
      "additionalProperties": false
    },
    "annotations": {
      "readOnlyHint": false
    }
  }
]"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Legacy,
    V2026,
}

fn tools_list() -> &'static Vec<Json> {
    static TOOLS: OnceLock<Vec<Json>> = OnceLock::new();
    TOOLS.get_or_init(|| {
        Json::parse(TOOLS_JSON)
            .expect("TOOLS_JSON harus valid")
            .as_array()
            .expect("TOOLS_JSON harus array")
            .to_vec()
    })
}

fn capabilities() -> Json {
    Json::obj(vec![("tools", Json::obj(Vec::<(&str, Json)>::new()))])
}

fn server_info() -> Json {
    Json::obj(vec![
        ("name", Json::from(SERVER_NAME)),
        ("version", Json::from(SERVER_VERSION)),
    ])
}

fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::obj(pairs)
}

fn rpc_error(id: Json, code: i64, message: &str, data: Option<Json>) -> Json {
    let mut err: Vec<(String, Json)> = vec![
        ("code".into(), Json::from(code)),
        ("message".into(), Json::from(message)),
    ];
    if let Some(data) = data {
        err.push(("data".into(), data));
    }
    obj(vec![
        ("jsonrpc", Json::from("2.0")),
        ("id", id),
        ("error", Json::obj(err)),
    ])
}

fn write_line<W: Write>(out: &mut W, value: &Json) -> io::Result<()> {
    out.write_all(value.to_json().as_bytes())?;
    out.write_all(b"\n")?;
    out.flush()
}

// --- Base64 -----------------------------------------------------------------

/// Base64 standar (RFC 4648, dengan padding `=`).
pub fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

// --- Perangkat Android (koneksi lazy) ---------------------------------------

fn adb_cmd(sdk: &Sdk, args: &[String]) -> Result<(bool, String, String), String> {
    let out = sdk
        .adb_command()
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("gagal menjalankan adb: {e}"))?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

fn fmt_stderr(err: &str) -> String {
    let t = err.trim();
    if t.is_empty() {
        String::new()
    } else {
        format!(": {t}")
    }
}

fn orientation_name(o: u8) -> &'static str {
    match o & 3 {
        1 | 3 => "landscape",
        2 => "reverse_portrait",
        _ => "portrait",
    }
}

/// Sesi terhubung ke satu emulator Android (headless).
struct Device {
    sdk: Sdk,
    owned: bool,
    owned_flag: Arc<AtomicBool>,
    child: Option<Child>,
    fast: Option<FastInput>,
    last_probe: Option<Instant>,
    orientation: u8,
    base_size: (i32, i32),
}

impl Device {
    fn connect(sdk: Sdk) -> Result<Device, String> {
        let owned_flag = Arc::new(AtomicBool::new(false));
        let mut child: Option<Child> = None;
        let owned;

        if console_alive() {
            crate::engine::verify_avd(&sdk)?;
            owned = false;
            // Emulator sudah berjalan (mungkin milik GUI atau sesi lain):
            // tunggu Android selesai boot tanpa pernah mematikannya.
            let deadline = Instant::now() + Duration::from_secs(90);
            while !adb_booted(&sdk) {
                if Instant::now() >= deadline {
                    return Err(format!(
                        "emulator berjalan di port {CONSOLE_PORT} tetapi Android belum selesai boot dalam 90 detik"
                    ));
                }
                thread::sleep(Duration::from_millis(250));
            }
        } else {
            sdk.validate()?;
            child = Some(spawn_emulator(&sdk)?);
            owned = true;
            owned_flag.store(true, Ordering::SeqCst);

            let deadline = Instant::now() + Duration::from_secs(180);
            let mut last_note = Instant::now();
            loop {
                if let Some(ch) = child.as_mut() {
                    if let Ok(Some(status)) = ch.try_wait() {
                        cleanup(child.take(), &sdk, &owned_flag);
                        return Err(format!(
                            "emulator berhenti saat boot (kode {:?}); lihat {}",
                            status.code(),
                            log_path().display()
                        ));
                    }
                }
                if console_alive() && adb_booted(&sdk) {
                    break;
                }
                if Instant::now() >= deadline {
                    cleanup(child.take(), &sdk, &owned_flag);
                    return Err(format!(
                        "Android belum selesai boot dalam 180 detik; lihat {}",
                        log_path().display()
                    ));
                }
                if last_note.elapsed() >= Duration::from_secs(5) {
                    last_note = Instant::now();
                    eprintln!("gawai[mcp]: menunggu Android siap…");
                }
                thread::sleep(Duration::from_millis(250));
            }
        }

        if let Err(e) = open_console() {
            if owned {
                cleanup(child.take(), &sdk, &owned_flag);
            }
            return Err(e);
        }
        let orientation = query_orientation(&sdk).unwrap_or(0);
        let base_size = display_size(&sdk).unwrap_or((540, 960));
        let now = Instant::now();
        let mut fast = probe_fast(&sdk);
        if let Some(f) = fast.as_mut() {
            f.set_orientation(orientation);
        }
        Ok(Device {
            sdk,
            owned,
            owned_flag,
            child,
            fast,
            last_probe: Some(now),
            orientation,
            base_size,
        })
    }

    fn input_mode(&self) -> &'static str {
        if self.fast.is_some() {
            "evdev"
        } else {
            "adb"
        }
    }

    fn dims(&self) -> (i32, i32) {
        logical_size(self.base_size, self.orientation)
    }

    fn refresh_orientation(&mut self) {
        if let Some(o) = query_orientation(&self.sdk) {
            self.orientation = o;
        }
        if let Some(f) = self.fast.as_mut() {
            f.set_orientation(self.orientation);
        }
    }

    fn ensure_fast(&mut self) -> bool {
        let dead = match self.fast.as_mut() {
            Some(f) => !f.alive(),
            None => true,
        };
        if dead {
            self.fast = None;
            let now = Instant::now();
            let can_probe = self
                .last_probe
                .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(4));
            if can_probe {
                self.last_probe = Some(now);
                self.fast = probe_fast(&self.sdk);
                if let Some(f) = self.fast.as_mut() {
                    f.set_orientation(self.orientation);
                }
            }
        }
        self.fast.is_some()
    }

    /// Screenshot logis Android (PNG tegak sesuai orientasi saat ini) lewat
    /// `adb exec-out screencap -p`, bukan PNG framebuffer konsol emulator.
    fn capture_png(&mut self) -> Result<(Vec<u8>, u32, u32), String> {
        screencap_png(&self.sdk).map_err(|e| format!("gagal mengambil screenshot: {e}"))
    }

    fn gesture(
        &mut self,
        from: (i32, i32),
        to: (i32, i32),
        duration_ms: u32,
    ) -> Result<&'static str, String> {
        let (w, h) = self.dims();
        if self.ensure_fast() {
            let sent = self
                .fast
                .as_mut()
                .map(|f| f.gesture(from, to, duration_ms, w, h))
                .unwrap_or(false);
            if sent {
                return Ok("evdev");
            }
            self.fast = None;
        }
        let args: Vec<String> = if from == to && duration_ms <= 200 {
            vec![
                "shell".into(),
                "input".into(),
                "tap".into(),
                from.0.to_string(),
                from.1.to_string(),
            ]
        } else {
            vec![
                "shell".into(),
                "input".into(),
                "swipe".into(),
                from.0.to_string(),
                from.1.to_string(),
                to.0.to_string(),
                to.1.to_string(),
                duration_ms.max(20).to_string(),
            ]
        };
        let (ok, _out, err) = adb_cmd(&self.sdk, &args)?;
        if !ok {
            return Err(format!("adb input gagal{}", fmt_stderr(&err)));
        }
        Ok("adb")
    }

    fn key(&mut self, code: i32) -> Result<&'static str, String> {
        if self.ensure_fast() {
            if let Some(ev) = evdev_keycode(code) {
                let sent = self
                    .fast
                    .as_mut()
                    .map(|f| f.key(ev, KEY_HOLD_MS))
                    .unwrap_or(false);
                if sent {
                    return Ok("evdev");
                }
                self.fast = None;
            }
        }
        self.key_fallback(code)?;
        Ok("adb")
    }

    fn key_fallback(&self, code: i32) -> Result<(), String> {
        let (ok, _out, err) = adb_cmd(
            &self.sdk,
            &[
                "shell".into(),
                "input".into(),
                "keyevent".into(),
                code.to_string(),
            ],
        )?;
        if !ok {
            return Err(format!("adb input keyevent gagal{}", fmt_stderr(&err)));
        }
        Ok(())
    }

    fn input_text_fallback(&self, text: &str) -> Result<(), String> {
        let escaped = escape_input_text(text);
        if escaped.is_empty() {
            return Ok(());
        }
        let (ok, _out, err) = adb_cmd(
            &self.sdk,
            &["shell".into(), "input".into(), "text".into(), escaped],
        )?;
        if !ok {
            return Err(format!("adb input text gagal{}", fmt_stderr(&err)));
        }
        Ok(())
    }

    fn type_text(&mut self, text: &str, submit: bool) -> Result<&'static str, String> {
        if self.ensure_fast() {
            let sent = self.fast.as_mut().map(|f| f.text(text)).unwrap_or(false);
            if sent {
                if submit {
                    return self.key(66);
                }
                return Ok("evdev");
            }
            self.fast = None;
        }
        // Fallback `adb shell input text`: newline/tab/backspace jadi keyevent.
        let mut buf = String::new();
        for ch in text.chars() {
            match ch {
                '\n' => {
                    if !buf.is_empty() {
                        self.input_text_fallback(&buf)?;
                        buf.clear();
                    }
                    self.key_fallback(66)?;
                }
                '\t' => {
                    if !buf.is_empty() {
                        self.input_text_fallback(&buf)?;
                        buf.clear();
                    }
                    self.key_fallback(61)?;
                }
                '\u{8}' | '\u{7f}' => {
                    if !buf.is_empty() {
                        self.input_text_fallback(&buf)?;
                        buf.clear();
                    }
                    self.key_fallback(67)?;
                }
                c => buf.push(c),
            }
        }
        if !buf.is_empty() {
            self.input_text_fallback(&buf)?;
        }
        if submit {
            self.key_fallback(66)?;
        }
        Ok("adb")
    }

    fn rotate(&mut self) -> Result<(u8, u8), String> {
        let (prev, next) = rotate_display(&self.sdk)?;
        self.orientation = next;
        if let Some(f) = self.fast.as_mut() {
            f.set_orientation(next);
        }
        Ok((prev, next))
    }

    fn launch_app(&mut self, package: &str) -> Result<Option<String>, String> {
        let (ok, out, err) = adb_cmd(
            &self.sdk,
            &[
                "shell".into(),
                "monkey".into(),
                "-p".into(),
                package.into(),
                "-c".into(),
                "android.intent.category.LAUNCHER".into(),
                "1".into(),
            ],
        )?;
        let combined = format!("{out}\n{err}");
        let lower = combined.to_ascii_lowercase();
        let failed = !ok
            || lower.contains("no activities found")
            || lower.contains("monkey aborted")
            || lower.contains("events injected: 0")
            || lower.contains("exception");
        if failed {
            let msg = combined.trim();
            return Err(format!(
                "gagal meluncurkan '{package}'{}",
                if msg.is_empty() {
                    String::new()
                } else {
                    format!(": {msg}")
                }
            ));
        }
        thread::sleep(Duration::from_millis(700));
        Ok(query_focus(&self.sdk))
    }

    fn list_apps(&self, include_system: bool) -> Result<Vec<String>, String> {
        let mut args: Vec<String> = vec![
            "shell".into(),
            "pm".into(),
            "list".into(),
            "packages".into(),
        ];
        if !include_system {
            args.push("-3".into());
        }
        let (ok, out, err) = adb_cmd(&self.sdk, &args)?;
        if !ok {
            return Err(format!("pm list packages gagal{}", fmt_stderr(&err)));
        }
        Ok(parse_package_list(&out))
    }

    fn ui_hierarchy(&self) -> Result<String, String> {
        const DUMP: &str = "/sdcard/gawai-ui.xml";
        let mut last_err = String::new();
        let mut dumped = false;
        for attempt in 0..3 {
            let (ok, out, err) = adb_cmd(
                &self.sdk,
                &[
                    "shell".into(),
                    "uiautomator".into(),
                    "dump".into(),
                    DUMP.into(),
                ],
            )?;
            let combined = format!("{out}\n{err}");
            let lower = combined.to_ascii_lowercase();
            if ok && !lower.contains("error") && !lower.contains("exception") {
                dumped = true;
                break;
            }
            last_err = combined.trim().to_string();
            if attempt < 2 {
                thread::sleep(Duration::from_millis(350));
            }
        }
        if !dumped {
            return Err(format!(
                "uiautomator dump gagal{}",
                if last_err.is_empty() {
                    String::new()
                } else {
                    format!(": {last_err}")
                }
            ));
        }
        let (ok, out, err) = adb_cmd(&self.sdk, &["shell".into(), "cat".into(), DUMP.into()])?;
        if !ok || out.trim().is_empty() {
            return Err(format!("gagal membaca dump UI{}", fmt_stderr(&err)));
        }
        let xml = out.trim().to_string();
        if !xml.contains("<hierarchy") {
            let preview: String = xml.chars().take(200).collect();
            return Err(format!("keluaran uiautomator tidak dikenal: {preview}"));
        }
        Ok(xml)
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.fast = None;
        if self.owned {
            cleanup(self.child.take(), &self.sdk, &self.owned_flag);
        } else if let Some(mut ch) = self.child.take() {
            let _ = ch.kill();
            let _ = ch.wait();
        }
    }
}

// --- Argumen & validasi -----------------------------------------------------

fn arg<'a>(args: &'a [(String, Json)], key: &str) -> Option<&'a Json> {
    args.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn arg_u64(
    args: &[(String, Json)],
    key: &str,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64, String> {
    match arg(args, key) {
        None | Some(Json::Null) => Ok(default),
        Some(value) => {
            let n = value
                .as_i64()
                .ok_or_else(|| format!("argument '{key}' must be an integer"))?;
            let u = u64::try_from(n)
                .map_err(|_| format!("argument '{key}' must be in range {min}..={max}, got {n}"))?;
            if u < min || u > max {
                return Err(format!(
                    "argument '{key}' must be in range {min}..={max}, got {u}"
                ));
            }
            Ok(u)
        }
    }
}

fn arg_bool(args: &[(String, Json)], key: &str, default: bool) -> Result<bool, String> {
    match arg(args, key) {
        None | Some(Json::Null) => Ok(default),
        Some(value) => value
            .as_bool()
            .ok_or_else(|| format!("argument '{key}' must be a boolean")),
    }
}

fn arg_str<'a>(args: &'a [(String, Json)], key: &str) -> Result<Option<&'a str>, String> {
    match arg(args, key) {
        None | Some(Json::Null) => Ok(None),
        Some(value) => value
            .as_str()
            .map(Some)
            .ok_or_else(|| format!("argument '{key}' must be a string")),
    }
}

fn req_str<'a>(args: &'a [(String, Json)], key: &str) -> Result<&'a str, String> {
    arg_str(args, key)?.ok_or_else(|| format!("missing required argument '{key}'"))
}

fn arg_coord(args: &[(String, Json)], key: &str) -> Result<i32, String> {
    let value = arg(args, key).ok_or_else(|| format!("missing required argument '{key}'"))?;
    if value.is_null() {
        return Err(format!("missing required argument '{key}'"));
    }
    let n = value
        .as_i64()
        .ok_or_else(|| format!("argument '{key}' must be an integer"))?;
    i32::try_from(n).map_err(|_| format!("argument '{key}' is out of range: {n}"))
}

fn validate_text(text: &str) -> Result<(), String> {
    if text.is_empty() {
        return Err("argument 'text' must not be empty".into());
    }
    let chars = text.chars().count();
    if chars > MAX_TEXT_CHARS {
        return Err(format!(
            "argument 'text' is too long ({chars} characters; maximum {MAX_TEXT_CHARS})"
        ));
    }
    for ch in text.chars() {
        let ok = ch.is_ascii_graphic()
            || ch == ' '
            || ch == '\n'
            || ch == '\t'
            || ch == '\u{8}'
            || ch == '\u{7f}';
        if !ok {
            return Err(format!(
                "character {ch:?} is not supported; only printable ASCII, space, Tab, Enter and Backspace can be typed"
            ));
        }
    }
    Ok(())
}

fn approved_apk(dir: &std::path::Path, file: &str) -> Result<String, String> {
    if file.len() > 240
        || file.starts_with('.')
        || !file.ends_with(".apk")
        || !file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_. ".contains(&b))
    {
        return Err("Nama file APK tidak valid".into());
    }
    let path = dir
        .canonicalize()
        .map_err(|_| "Folder APK tidak tersedia")?
        .join(file);
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err("APK harus file biasa, bukan symlink".into());
    }
    path.into_os_string()
        .into_string()
        .map_err(|_| "Path APK bukan UTF-8".into())
}

fn focus_matches(focus: &str, package: &str) -> bool {
    focus
        .split_whitespace()
        .any(|s| s.split_once('/').is_some_and(|(p, _)| p == package))
}

fn validate_package(package: &str) -> Result<(), String> {
    if package.is_empty() || package.len() > 200 {
        return Err(
            "argument 'package' must be a non-empty package name (1-200 characters)".into(),
        );
    }
    if package.starts_with('.') || package.ends_with('.') || !package.contains('.') {
        return Err(format!(
            "invalid Android package name '{package}': expected segments like 'com.example.app'"
        ));
    }
    for seg in package.split('.') {
        let bytes = seg.as_bytes();
        let first_ok = matches!(bytes.first(), Some(b) if b.is_ascii_alphabetic() || *b == b'_');
        let rest_ok = bytes
            .get(1..)
            .unwrap_or(&[])
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_');
        if !first_ok || !rest_ok {
            return Err(format!(
                "invalid Android package name '{package}': each dot-separated segment must match [A-Za-z_][A-Za-z0-9_]*"
            ));
        }
    }
    Ok(())
}

/// Nama tombol atau angka Android keycode → keycode Android (0..=400).
fn parse_key_arg(value: &Json) -> Result<i32, String> {
    match value {
        Json::Int(n) => {
            if (0..=400).contains(n) {
                Ok(*n as i32)
            } else {
                Err(format!("Android keycode must be in range 0..=400, got {n}"))
            }
        }
        Json::Str(raw) => {
            let t = raw.trim();
            if t.is_empty() {
                return Err("argument 'key' must not be empty".into());
            }
            if let Ok(n) = t.parse::<i64>() {
                if (0..=400).contains(&n) {
                    return Ok(n as i32);
                }
                return Err(format!("Android keycode must be in range 0..=400, got {n}"));
            }
            let norm = t.to_ascii_lowercase().replace(['-', ' '], "_");
            let name = norm.strip_prefix("keycode_").unwrap_or(&norm);
            let code = match name {
                "home" => 3,
                "back" => 4,
                "recents" | "recent" | "recent_apps" | "app_switch" | "overview" => 187,
                "enter" | "return" => 66,
                "backspace" | "back_space" | "delete" | "del" => 67,
                "tab" => 61,
                "escape" | "esc" => 111,
                "up" | "dpad_up" => 19,
                "down" | "dpad_down" => 20,
                "left" | "dpad_left" => 21,
                "right" | "dpad_right" => 22,
                "volume_up" | "vol_up" | "volumeup" => 24,
                "volume_down" | "vol_down" | "volumedown" => 25,
                "mute" | "volume_mute" => 164,
                "power" => 26,
                "search" => 84,
                "menu" => 82,
                "camera" => 27,
                "space" => 62,
                "period" | "dot" => 56,
                _ => {
                    return Err(format!(
                        "unknown key '{t}'; use a name like home, back, recents, enter, backspace, tab, escape, up, down, left, right, volume_up, volume_down, power or a numeric Android keycode 0-400"
                    ))
                }
            };
            Ok(code)
        }
        _ => Err("argument 'key' must be a string or an integer Android keycode".into()),
    }
}

fn check_point(x: i32, y: i32, w: i32, h: i32) -> Result<(), String> {
    if x < 0 || x >= w || y < 0 || y >= h || w <= 0 || h <= 0 {
        return Err(format!(
            "point ({x}, {y}) is outside the current {w}x{h} display; use 0 <= x < {w} and 0 <= y < {h} (call screenshot or status first)"
        ));
    }
    Ok(())
}

fn parse_package_list(output: &str) -> Vec<String> {
    let mut set: BTreeSet<String> = BTreeSet::new();
    for line in output.lines() {
        let line = line.trim();
        if let Some(pkg) = line.strip_prefix("package:") {
            let pkg = pkg.trim();
            if !pkg.is_empty() {
                set.insert(pkg.to_string());
            }
        }
    }
    set.into_iter().collect()
}

// --- Server MCP -------------------------------------------------------------

/// Satu sesi server MCP Gawai.
pub struct Server {
    avd: Option<String>,
    device: Option<Device>,
    mode: Mode,
}

impl Server {
    pub fn new(avd: Option<String>) -> Self {
        Server {
            avd,
            device: None,
            mode: Mode::Legacy,
        }
    }

    /// Jalankan server di stdin/stdout proses ini (transport stdio MCP).
    pub fn serve_stdio(&mut self) -> io::Result<()> {
        let stdin = io::stdin();
        let stdout = io::stdout();
        let mut input = stdin.lock();
        let mut output = stdout.lock();
        self.serve(&mut input, &mut output)
    }

    /// Loop utama transport stdio: satu pesan JSON per baris.
    pub fn serve<R: BufRead, W: Write>(&mut self, input: &mut R, out: &mut W) -> io::Result<()> {
        let mut buf = Vec::new();
        loop {
            buf.clear();
            let n = input.read_until(b'\n', &mut buf)?;
            if n == 0 {
                break;
            }
            let response = match std::str::from_utf8(&buf) {
                Ok(text) => {
                    let text = text.trim();
                    if text.is_empty() {
                        None
                    } else {
                        self.handle_message(text)
                    }
                }
                Err(_) => Some(rpc_error(
                    Json::Null,
                    -32700,
                    "Parse error: invalid UTF-8",
                    None,
                )),
            };
            if let Some(resp) = response {
                write_line(out, &resp)?;
            }
        }
        Ok(())
    }

    fn device(&mut self) -> Result<&mut Device, String> {
        if self.device.is_none() {
            let sdk = Sdk::detect(self.avd.clone())?;
            self.device = Some(Device::connect(sdk)?);
        }
        Ok(self.device.as_mut().expect("device"))
    }

    /// Proses satu pesan JSON mentah; `None` untuk notifikasi (tanpa balasan).
    pub fn handle_message(&mut self, text: &str) -> Option<Json> {
        let msg = match Json::parse(text) {
            Ok(j) => j,
            Err(e) => {
                return Some(rpc_error(
                    Json::Null,
                    -32700,
                    &format!("Parse error: {e}"),
                    None,
                ))
            }
        };
        if msg.as_object().is_none() {
            return Some(rpc_error(
                Json::Null,
                -32600,
                "Invalid Request: expected a JSON object",
                None,
            ));
        }
        let id = msg.get("id").cloned();
        let Some(method) = msg.get("method").and_then(Json::as_str) else {
            return Some(rpc_error(
                id.unwrap_or(Json::Null),
                -32600,
                "Invalid Request: missing method",
                None,
            ));
        };
        if msg.get("jsonrpc").and_then(Json::as_str) != Some("2.0") {
            return id
                .map(|id| rpc_error(id, -32600, "Invalid Request: jsonrpc must be '2.0'", None));
        }
        let params = msg.get("params");

        // Sinyal protokol 2026-07-28: _meta["io.modelcontextprotocol/protocolVersion"].
        if let Some(version) = params
            .and_then(|p| p.get("_meta"))
            .and_then(|m| m.get("io.modelcontextprotocol/protocolVersion"))
            .and_then(Json::as_str)
        {
            if version == PROTOCOL_2026 {
                self.mode = Mode::V2026;
            } else {
                return id.map(|id| {
                    rpc_error(
                        id,
                        -32022,
                        "Unsupported protocol version",
                        Some(obj(vec![
                            ("supported", Json::arr(vec![Json::from(PROTOCOL_2026)])),
                            ("requested", Json::from(version)),
                        ])),
                    )
                });
            }
        }

        // Notifikasi (tanpa id) tidak pernah dibalas.
        let id = id?;
        let method = method.to_string();

        match method.as_str() {
            "server/discover" => {
                self.mode = Mode::V2026;
                Some(self.ok_response(id, self.discover_result()))
            }
            "initialize" => {
                let requested = params
                    .and_then(|p| p.get("protocolVersion"))
                    .and_then(Json::as_str)
                    .unwrap_or(LATEST_LEGACY);
                let version = if LEGACY_VERSIONS.contains(&requested) {
                    requested
                } else {
                    LATEST_LEGACY
                };
                self.mode = Mode::Legacy;
                let result = obj(vec![
                    ("protocolVersion", Json::from(version)),
                    ("capabilities", capabilities()),
                    ("serverInfo", server_info()),
                    ("instructions", Json::from(INSTRUCTIONS)),
                ]);
                Some(self.ok_response(id, result))
            }
            "ping"
            | "logging/setLevel"
            | "notifications/initialized"
            | "notifications/cancelled" => {
                Some(self.ok_response(id, Json::obj(Vec::<(&str, Json)>::new())))
            }
            "tools/list" => {
                let mut result = obj(vec![("tools", Json::arr(tools_list().clone()))]);
                self.add_cache_fields(&mut result);
                Some(self.ok_response(id, result))
            }
            "tools/call" => Some(self.handle_tools_call(id, params)),
            other => Some(rpc_error(
                id,
                -32601,
                &format!("Method not found: {other}"),
                None,
            )),
        }
    }

    fn discover_result(&self) -> Json {
        obj(vec![
            (
                "supportedVersions",
                Json::arr(vec![Json::from(PROTOCOL_2026)]),
            ),
            ("capabilities", capabilities()),
            ("instructions", Json::from(INSTRUCTIONS)),
            ("ttlMs", Json::from(TTL_DISCOVER_MS)),
            ("cacheScope", Json::from("public")),
        ])
    }

    fn add_cache_fields(&self, result: &mut Json) {
        if self.mode == Mode::V2026 {
            if let Json::Obj(pairs) = result {
                pairs.push(("ttlMs".into(), Json::from(TTL_LIST_MS)));
                pairs.push(("cacheScope".into(), Json::from("public")));
            }
        }
    }

    /// Bungkus `result` menjadi response JSON-RPC; untuk mode 2026 tambahkan
    /// `resultType` dan `_meta.serverInfo` sesuai spesifikasi.
    fn ok_response(&self, id: Json, mut result: Json) -> Json {
        if self.mode == Mode::V2026 {
            if let Json::Obj(pairs) = &mut result {
                pairs.push(("resultType".into(), Json::from("complete")));
                pairs.push((
                    "_meta".into(),
                    obj(vec![("io.modelcontextprotocol/serverInfo", server_info())]),
                ));
            }
        }
        obj(vec![
            ("jsonrpc", Json::from("2.0")),
            ("id", id),
            ("result", result),
        ])
    }

    fn handle_tools_call(&mut self, id: Json, params: Option<&Json>) -> Json {
        let Some(name) = params.and_then(|p| p.get("name")).and_then(Json::as_str) else {
            return rpc_error(
                id,
                -32602,
                "Invalid params: tools/call requires a string 'name'",
                None,
            );
        };
        let no_args: Vec<(String, Json)> = Vec::new();
        let args: &[(String, Json)] = match params.and_then(|p| p.get("arguments")) {
            None | Some(Json::Null) => &no_args,
            Some(Json::Obj(pairs)) => pairs.as_slice(),
            Some(_) => {
                return rpc_error(
                    id,
                    -32602,
                    "Invalid params: 'arguments' must be an object",
                    None,
                )
            }
        };
        let outcome = match name {
            "device_info" | "app_performance" | "wait_for_app" | "install_apk" => {
                self.tool_dev(name, args)
            }
            "status" => self.tool_status(args),
            "screenshot" => self.tool_screenshot(args),
            "tap" => self.tool_tap(args),
            "swipe" => self.tool_swipe(args),
            "long_press" => self.tool_long_press(args),
            "text" => self.tool_text(args),
            "key" => self.tool_key(args),
            "rotate" => self.tool_rotate(args),
            "launch_app" => self.tool_launch_app(args),
            "list_apps" => self.tool_list_apps(args),
            "ui_hierarchy" => self.tool_ui_hierarchy(args),
            _ => return rpc_error(id, -32602, &format!("Unknown tool: {name}"), None),
        };
        match outcome {
            Ok(out) => {
                let mut content = vec![obj(vec![
                    ("type", Json::from("text")),
                    ("text", Json::from(out.text)),
                ])];
                content.extend(out.extra_content);
                let mut fields: Vec<(String, Json)> = vec![("content".into(), Json::arr(content))];
                if let Some(structured) = out.structured {
                    fields.push(("structuredContent".into(), structured));
                }
                let result = Json::obj(fields);
                self.ok_response(id, result)
            }
            Err(message) => {
                let text = format!("Error: {message}");
                let result = obj(vec![
                    (
                        "content",
                        Json::arr(vec![obj(vec![
                            ("type", Json::from("text")),
                            ("text", Json::from(text)),
                        ])]),
                    ),
                    ("isError", Json::from(true)),
                ]);
                self.ok_response(id, result)
            }
        }
    }

    // === TOOL HANDLERS ===

    fn tool_dev(&mut self, name: &str, args: &[(String, Json)]) -> Result<ToolOutcome, String> {
        if name == "install_apk" {
            let file = req_str(args, "file")?;
            let dir = std::env::var_os("GAWAI_APK_DIR")
                .filter(|v| !v.is_empty())
                .ok_or("Set GAWAI_APK_DIR ke folder APK yang diizinkan dulu")?;
            let mut cmd = vec!["install".to_string()];
            if arg_bool(args, "replace", false)? {
                cmd.push("-r".into());
            }
            cmd.push(approved_apk(std::path::Path::new(&dir), file)?);
            let dev = self.device()?;
            crate::engine::verify_avd(&dev.sdk)?;
            let (ok, out, err) = adb_cmd(&dev.sdk, &cmd)?;
            if !ok || !out.lines().any(|l| l.trim() == "Success") {
                return Err(format!("Instalasi gagal: {}", fmt_stderr(&err)));
            }
            return Ok(ToolOutcome::json(obj(vec![(
                "installed",
                Json::from(file),
            )])));
        }
        if name == "device_info" {
            let dev = self.device()?;
            let script = "getprop ro.build.version.sdk; getprop ro.product.cpu.abi; grep -E '^(MemTotal|MemAvailable):' /proc/meminfo; for n in wlan0 eth0; do if test -d /sys/class/net/$n; then echo $n; fi; done";
            let (ok, out, _) = adb_cmd(&dev.sdk, &["shell".into(), script.into()])?;
            let mut lines = out.lines();
            let api = lines
                .next()
                .and_then(|v| v.trim().parse::<i32>().ok())
                .ok_or("API Android tidak tersedia")?;
            let abi = lines.next().ok_or("ABI tidak tersedia")?;
            if !ok {
                return Err("Android tidak merespons".into());
            }
            let mem = |key: &str| {
                out.lines()
                    .find_map(|l| {
                        l.strip_prefix(key)?
                            .split_whitespace()
                            .next()?
                            .parse::<i64>()
                            .ok()
                    })
                    .map(Json::from)
                    .unwrap_or(Json::Null)
            };
            return Ok(ToolOutcome::json(obj(vec![
                ("api", Json::from(api)),
                ("abi", Json::from(abi)),
                ("mem_total_kib", mem("MemTotal:")),
                ("mem_available_kib", mem("MemAvailable:")),
                (
                    "interfaces",
                    Json::arr(
                        lines
                            .filter(|l| matches!(*l, "wlan0" | "eth0"))
                            .map(Json::from)
                            .collect(),
                    ),
                ),
            ])));
        }
        let package = req_str(args, "package")?;
        validate_package(package)?;
        if name == "wait_for_app" {
            let timeout = arg_u64(args, "timeout_ms", 5000, 100, 30000)?;
            let dev = self.device()?;
            let start = Instant::now();
            loop {
                if query_focus(&dev.sdk).is_some_and(|f| focus_matches(&f, package)) {
                    return Ok(ToolOutcome::json(obj(vec![(
                        "focused",
                        Json::from(package),
                    )])));
                }
                if start.elapsed() >= Duration::from_millis(timeout) {
                    return Err("Aplikasi belum mendapat fokus".into());
                }
                thread::sleep(Duration::from_millis(180));
            }
        }
        let dev = self.device()?;
        let (ok, out, _) = adb_cmd(
            &dev.sdk,
            &[
                "shell".into(),
                "dumpsys".into(),
                "gfxinfo".into(),
                package.into(),
            ],
        )?;
        let stats = out
            .lines()
            .map(str::trim)
            .filter(|l| {
                [
                    "Total frames rendered:",
                    "Janky frames:",
                    "50th percentile:",
                    "90th percentile:",
                    "95th percentile:",
                    "99th percentile:",
                ]
                .iter()
                .any(|key| l.starts_with(key))
            })
            .take(6)
            .map(Json::from)
            .collect::<Vec<_>>();
        if !ok || stats.is_empty() {
            return Err("Statistik gfxinfo belum tersedia untuk aplikasi ini".into());
        }
        Ok(ToolOutcome::json(obj(vec![
            ("package", Json::from(package)),
            ("gfxinfo", Json::arr(stats)),
        ])))
    }

    fn tool_status(&mut self, _args: &[(String, Json)]) -> Result<ToolOutcome, String> {
        let dev = self.device()?;
        dev.refresh_orientation();
        let (w, h) = dev.dims();
        let focus = query_focus(&dev.sdk);
        let value = obj(vec![
            ("ok", Json::from(true)),
            ("product", Json::from("Gawai")),
            ("version", Json::from(SERVER_VERSION)),
            (
                "engine",
                Json::from("Android Emulator resmi (headless QEMU) dari Android SDK"),
            ),
            ("avd", Json::from(dev.sdk.avd.clone())),
            ("attached", Json::from(!dev.owned)),
            ("owned", Json::from(dev.owned)),
            ("console_port", Json::from(CONSOLE_PORT)),
            ("android_ready", Json::from(true)),
            ("orientation", Json::from(dev.orientation)),
            (
                "orientation_name",
                Json::from(orientation_name(dev.orientation)),
            ),
            ("display_width", Json::from(w)),
            ("display_height", Json::from(h)),
            ("base_width", Json::from(dev.base_size.0)),
            ("base_height", Json::from(dev.base_size.1)),
            ("input_mode", Json::from(dev.input_mode())),
            ("foreground", focus.map(Json::from).unwrap_or(Json::Null)),
            ("sdk_root", Json::from(dev.sdk.root.display().to_string())),
        ]);
        Ok(ToolOutcome::json(value))
    }

    fn tool_screenshot(&mut self, args: &[(String, Json)]) -> Result<ToolOutcome, String> {
        let save_path = match arg_str(args, "path")? {
            Some(p) if p.trim().is_empty() => {
                return Err("argument 'path' must not be empty".into())
            }
            other => other.map(str::to_string),
        };
        let dev = self.device()?;
        dev.refresh_orientation();
        let (png, w, h) = dev.capture_png()?;
        let orientation = dev.orientation;
        let mut saved: Option<String> = None;
        if let Some(path) = save_path {
            let p = Path::new(&path);
            if let Some(parent) = p.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| {
                        format!("tidak bisa membuat folder {}: {e}", parent.display())
                    })?;
                }
            }
            fs::write(p, &png).map_err(|e| format!("tidak bisa menulis {path}: {e}"))?;
            saved = Some(path);
        }
        let saved_json = saved.clone().map(Json::from).unwrap_or(Json::Null);
        let structured = obj(vec![
            ("width", Json::from(w)),
            ("height", Json::from(h)),
            ("bytes", Json::from(png.len())),
            ("orientation", Json::from(orientation)),
            (
                "orientation_name",
                Json::from(orientation_name(orientation)),
            ),
            ("saved_to", saved_json),
        ]);
        let caption = format!(
            "Screenshot Gawai {w}×{h} ({} byte, orientasi {}){}",
            png.len(),
            orientation_name(orientation),
            saved
                .as_deref()
                .map(|p| format!(", disimpan ke {p}"))
                .unwrap_or_default()
        );
        Ok(ToolOutcome::image(&png, caption, structured))
    }

    fn tool_tap(&mut self, args: &[(String, Json)]) -> Result<ToolOutcome, String> {
        let x = arg_coord(args, "x")?;
        let y = arg_coord(args, "y")?;
        let dev = self.device()?;
        dev.refresh_orientation();
        let (w, h) = dev.dims();
        check_point(x, y, w, h)?;
        let orientation = dev.orientation;
        let mode = dev.gesture((x, y), (x, y), 60)?;
        Ok(ToolOutcome::json(obj(vec![
            ("ok", Json::from(true)),
            ("action", Json::from("tap")),
            ("x", Json::from(x)),
            ("y", Json::from(y)),
            ("width", Json::from(w)),
            ("height", Json::from(h)),
            ("orientation", Json::from(orientation)),
            ("input_mode", Json::from(mode)),
        ])))
    }

    fn tool_swipe(&mut self, args: &[(String, Json)]) -> Result<ToolOutcome, String> {
        let x1 = arg_coord(args, "x1")?;
        let y1 = arg_coord(args, "y1")?;
        let x2 = arg_coord(args, "x2")?;
        let y2 = arg_coord(args, "y2")?;
        let duration = arg_u64(args, "duration_ms", 300, 30, 5000)? as u32;
        let dev = self.device()?;
        dev.refresh_orientation();
        let (w, h) = dev.dims();
        check_point(x1, y1, w, h)?;
        check_point(x2, y2, w, h)?;
        let orientation = dev.orientation;
        let mode = dev.gesture((x1, y1), (x2, y2), duration)?;
        Ok(ToolOutcome::json(obj(vec![
            ("ok", Json::from(true)),
            ("action", Json::from("swipe")),
            ("x1", Json::from(x1)),
            ("y1", Json::from(y1)),
            ("x2", Json::from(x2)),
            ("y2", Json::from(y2)),
            ("duration_ms", Json::from(duration)),
            ("width", Json::from(w)),
            ("height", Json::from(h)),
            ("orientation", Json::from(orientation)),
            ("input_mode", Json::from(mode)),
        ])))
    }

    fn tool_long_press(&mut self, args: &[(String, Json)]) -> Result<ToolOutcome, String> {
        let x = arg_coord(args, "x")?;
        let y = arg_coord(args, "y")?;
        let duration = arg_u64(args, "duration_ms", 800, 500, 5000)? as u32;
        let dev = self.device()?;
        dev.refresh_orientation();
        let (w, h) = dev.dims();
        check_point(x, y, w, h)?;
        let orientation = dev.orientation;
        let mode = dev.gesture((x, y), (x, y), duration)?;
        Ok(ToolOutcome::json(obj(vec![
            ("ok", Json::from(true)),
            ("action", Json::from("long_press")),
            ("x", Json::from(x)),
            ("y", Json::from(y)),
            ("duration_ms", Json::from(duration)),
            ("width", Json::from(w)),
            ("height", Json::from(h)),
            ("orientation", Json::from(orientation)),
            ("input_mode", Json::from(mode)),
        ])))
    }

    fn tool_text(&mut self, args: &[(String, Json)]) -> Result<ToolOutcome, String> {
        let text = req_str(args, "text")?;
        validate_text(text)?;
        let submit = arg_bool(args, "submit", false)?;
        let n_chars = text.chars().count();
        let dev = self.device()?;
        let mode = dev.type_text(text, submit)?;
        Ok(ToolOutcome::json(obj(vec![
            ("ok", Json::from(true)),
            ("action", Json::from("text")),
            ("characters", Json::from(n_chars)),
            ("submit", Json::from(submit)),
            ("input_mode", Json::from(mode)),
        ])))
    }

    fn tool_key(&mut self, args: &[(String, Json)]) -> Result<ToolOutcome, String> {
        let value =
            arg(args, "key").ok_or_else(|| "missing required argument 'key'".to_string())?;
        if value.is_null() {
            return Err("missing required argument 'key'".into());
        }
        let code = parse_key_arg(value)?;
        let label = match value {
            Json::Str(s) => s.trim().to_string(),
            other => other.to_json(),
        };
        let dev = self.device()?;
        let mode = dev.key(code)?;
        Ok(ToolOutcome::json(obj(vec![
            ("ok", Json::from(true)),
            ("action", Json::from("key")),
            ("key", Json::from(label)),
            ("android_keycode", Json::from(code)),
            ("input_mode", Json::from(mode)),
        ])))
    }

    fn tool_rotate(&mut self, _args: &[(String, Json)]) -> Result<ToolOutcome, String> {
        let dev = self.device()?;
        let (prev, next) = dev.rotate()?;
        let (w, h) = dev.dims();
        Ok(ToolOutcome::json(obj(vec![
            ("ok", Json::from(true)),
            ("action", Json::from("rotate")),
            ("previous_orientation", Json::from(prev)),
            ("orientation", Json::from(next)),
            ("orientation_name", Json::from(orientation_name(next))),
            ("width", Json::from(w)),
            ("height", Json::from(h)),
        ])))
    }

    fn tool_launch_app(&mut self, args: &[(String, Json)]) -> Result<ToolOutcome, String> {
        let package = req_str(args, "package")?.trim().to_string();
        validate_package(&package)?;
        let dev = self.device()?;
        let focus = dev.launch_app(&package)?;
        Ok(ToolOutcome::json(obj(vec![
            ("ok", Json::from(true)),
            ("action", Json::from("launch_app")),
            ("package", Json::from(package)),
            ("launched", Json::from(true)),
            ("foreground", focus.map(Json::from).unwrap_or(Json::Null)),
        ])))
    }

    fn tool_list_apps(&mut self, args: &[(String, Json)]) -> Result<ToolOutcome, String> {
        let include_system = arg_bool(args, "include_system", false)?;
        let dev = self.device()?;
        let packages = dev.list_apps(include_system)?;
        let count = packages.len();
        let list = packages.into_iter().map(Json::from).collect();
        Ok(ToolOutcome::json(obj(vec![
            ("ok", Json::from(true)),
            ("include_system", Json::from(include_system)),
            ("count", Json::from(count)),
            ("packages", Json::arr(list)),
        ])))
    }

    fn tool_ui_hierarchy(&mut self, _args: &[(String, Json)]) -> Result<ToolOutcome, String> {
        let dev = self.device()?;
        let xml = dev.ui_hierarchy()?;
        let bytes = xml.len();
        let structured = obj(vec![
            ("format", Json::from("xml")),
            ("bytes", Json::from(bytes)),
            ("xml", Json::from(xml.clone())),
        ]);
        Ok(ToolOutcome::text(xml, Some(structured)))
    }
}

struct ToolOutcome {
    text: String,
    structured: Option<Json>,
    extra_content: Vec<Json>,
}

impl ToolOutcome {
    fn json(value: Json) -> Self {
        ToolOutcome {
            text: value.to_json(),
            structured: Some(value),
            extra_content: Vec::new(),
        }
    }

    fn text(text: String, structured: Option<Json>) -> Self {
        ToolOutcome {
            text,
            structured,
            extra_content: Vec::new(),
        }
    }

    fn image(png_bytes: &[u8], caption: String, structured: Json) -> Self {
        let image = obj(vec![
            ("type", Json::from("image")),
            ("data", Json::from(base64_encode(png_bytes))),
            ("mimeType", Json::from("image/png")),
        ]);
        ToolOutcome {
            text: caption,
            structured: Some(structured),
            extra_content: vec![image],
        }
    }
}

/// Jalankan server MCP di stdio proses ini. Saat stdin ditutup, `Server`
/// di-drop sehingga emulator yang dinyalakan sesi ini dimatikan rapi.
pub fn run(avd: Option<String>) -> Result<(), String> {
    let mut server = Server::new(avd);
    server
        .serve_stdio()
        .map_err(|e| format!("MCP stdio: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn developer_bounds() {
        assert!(focus_matches(
            "Window{abc u0 com.android.settings/.Settings}",
            "com.android.settings"
        ));
        assert!(!focus_matches(
            "Window{abc u0 com.android.settingsX/.Settings}",
            "com.android.settings"
        ));
        for name in ["../demo.apk", "test.zip", "-x.apk", "/tmp/app.apk"] {
            assert!(approved_apk(std::path::Path::new("."), name).is_err());
        }
        let mut server = Server::new(None);
        for name in ["wait_for_app", "app_performance"] {
            let response = call(
                &mut server,
                name,
                obj(vec![("package", Json::from("bad;id"))]),
            );
            assert!(tool_error_text(&response).contains("package"));
            assert!(server.device.is_none());
        }
    }

    fn rpc(method: &str, params: Option<Json>) -> Json {
        let mut pairs: Vec<(String, Json)> = vec![
            ("jsonrpc".into(), Json::from("2.0")),
            ("id".into(), Json::from(1)),
            ("method".into(), Json::from(method)),
        ];
        if let Some(p) = params {
            pairs.push(("params".into(), p));
        }
        Json::obj(pairs)
    }

    fn send(server: &mut Server, req: &Json) -> Json {
        server
            .handle_message(&req.to_json())
            .expect("request harus dibalas")
    }

    fn call(server: &mut Server, name: &str, args: Json) -> Json {
        send(
            server,
            &rpc(
                "tools/call",
                Some(obj(vec![("name", Json::from(name)), ("arguments", args)])),
            ),
        )
    }

    fn tool_error_text(resp: &Json) -> String {
        let result = resp.get("result").expect("result");
        assert_eq!(result.get("isError").and_then(Json::as_bool), Some(true));
        let content = result
            .get("content")
            .and_then(Json::as_array)
            .expect("content");
        content[0]
            .get("text")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string()
    }

    #[test]
    fn base64_vektor_standar() {
        let cases = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (input, expected) in cases {
            assert_eq!(base64_encode(input.as_bytes()), expected, "input={input}");
        }
    }

    #[test]
    fn daftar_tool_valid_dan_lengkap() {
        let tools = tools_list();
        assert_eq!(tools.len(), 15);
        let names: Vec<&str> = tools
            .iter()
            .map(|t| t.get("name").and_then(Json::as_str).unwrap())
            .collect();
        assert_eq!(
            names,
            vec![
                "status",
                "screenshot",
                "tap",
                "swipe",
                "long_press",
                "text",
                "key",
                "rotate",
                "launch_app",
                "list_apps",
                "ui_hierarchy",
                "device_info",
                "app_performance",
                "wait_for_app",
                "install_apk"
            ]
        );
        for tool in tools {
            assert!(tool.get("description").and_then(Json::as_str).is_some());
            let schema = tool.get("inputSchema").expect("inputSchema");
            assert_eq!(schema.get("type").and_then(Json::as_str), Some("object"));
            assert!(schema.get("properties").and_then(Json::as_object).is_some());
        }
    }

    #[test]
    fn handshake_legacy_dan_negosiasi_versi() {
        let mut server = Server::new(None);
        let resp = send(
            &mut server,
            &rpc(
                "initialize",
                Some(obj(vec![
                    ("protocolVersion", Json::from("2024-11-05")),
                    ("capabilities", Json::obj(Vec::<(&str, Json)>::new())),
                    (
                        "clientInfo",
                        obj(vec![
                            ("name", Json::from("tes")),
                            ("version", Json::from("1")),
                        ]),
                    ),
                ])),
            ),
        );
        let result = resp.get("result").expect("result");
        assert_eq!(
            result.get("protocolVersion").and_then(Json::as_str),
            Some("2024-11-05")
        );
        let info = result.get("serverInfo").expect("serverInfo");
        assert_eq!(info.get("name").and_then(Json::as_str), Some("gawai"));
        assert_eq!(
            info.get("version").and_then(Json::as_str),
            Some(SERVER_VERSION)
        );
        assert!(result
            .get("capabilities")
            .and_then(|c| c.get("tools"))
            .is_some());
        assert!(result
            .get("instructions")
            .and_then(Json::as_str)
            .unwrap()
            .contains("QEMU"));

        // Versi tak dikenal dinegosiasikan turun ke versi legacy tertinggi.
        let resp = send(
            &mut server,
            &rpc(
                "initialize",
                Some(obj(vec![("protocolVersion", Json::from("2099-01-01"))])),
            ),
        );
        assert_eq!(
            resp.get("result")
                .and_then(|r| r.get("protocolVersion"))
                .and_then(Json::as_str),
            Some(LATEST_LEGACY)
        );
        assert!(resp.get("result").and_then(|r| r.get("ttlMs")).is_none());

        // Notifikasi tanpa id tidak dibalas.
        assert!(server
            .handle_message(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none());
    }

    #[test]
    fn alur_stateless_2026_server_discover() {
        let mut server = Server::new(None);
        let req = Json::parse(
            r#"{"jsonrpc":"2.0","id":7,"method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#,
        )
        .unwrap();
        let resp = send(&mut server, &req);
        let result = resp.get("result").expect("result");
        assert_eq!(
            result
                .get("supportedVersions")
                .and_then(Json::as_array)
                .unwrap()[0]
                .as_str(),
            Some("2026-07-28")
        );
        assert_eq!(
            result.get("resultType").and_then(Json::as_str),
            Some("complete")
        );
        assert_eq!(
            result.get("cacheScope").and_then(Json::as_str),
            Some("public")
        );
        assert!(result
            .get("_meta")
            .and_then(|m| m.get("io.modelcontextprotocol/serverInfo"))
            .is_some());

        let list = send(
            &mut server,
            &rpc(
                "tools/list",
                Some(obj(vec![(
                    "_meta",
                    obj(vec![(
                        "io.modelcontextprotocol/protocolVersion",
                        Json::from(PROTOCOL_2026),
                    )]),
                )])),
            ),
        );
        let result = list.get("result").expect("result");
        assert!(result.get("ttlMs").is_some());
        assert_eq!(
            result.get("resultType").and_then(Json::as_str),
            Some("complete")
        );
        assert_eq!(
            result.get("tools").and_then(Json::as_array).unwrap().len(),
            15
        );

        // Versi protokol salah → error -32022.
        let bad = Json::parse(
            r#"{"jsonrpc":"2.0","id":8,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"1999-01-01"}}}"#,
        )
        .unwrap();
        let resp = send(&mut server, &bad);
        assert_eq!(
            resp.get("error")
                .and_then(|e| e.get("code"))
                .and_then(Json::as_i64),
            Some(-32022)
        );
    }

    #[test]
    fn error_jsonrpc_dasar() {
        let mut server = Server::new(None);
        let resp = server.handle_message("{bukan json").unwrap();
        assert_eq!(
            resp.get("error")
                .and_then(|e| e.get("code"))
                .and_then(Json::as_i64),
            Some(-32700)
        );
        let resp = server.handle_message("[1,2]").unwrap();
        assert_eq!(
            resp.get("error")
                .and_then(|e| e.get("code"))
                .and_then(Json::as_i64),
            Some(-32600)
        );
        let resp = send(&mut server, &rpc("tidak/ada", None));
        assert_eq!(
            resp.get("error")
                .and_then(|e| e.get("code"))
                .and_then(Json::as_i64),
            Some(-32601)
        );
        let resp = call(
            &mut server,
            "tool_tidak_ada",
            Json::obj(Vec::<(&str, Json)>::new()),
        );
        assert_eq!(
            resp.get("error")
                .and_then(|e| e.get("code"))
                .and_then(Json::as_i64),
            Some(-32602)
        );
    }

    #[test]
    fn validasi_argumen_tanpa_menyentuh_emulator() {
        let mut server = Server::new(None);
        let empty = Json::obj(Vec::<(&str, Json)>::new());

        let msg = tool_error_text(&call(&mut server, "tap", empty.clone()));
        assert!(msg.contains("missing required argument 'x'"), "{msg}");

        let msg = tool_error_text(&call(
            &mut server,
            "tap",
            obj(vec![("x", Json::from("abc")), ("y", Json::from(1))]),
        ));
        assert!(msg.contains("argument 'x' must be an integer"), "{msg}");

        let msg = tool_error_text(&call(&mut server, "swipe", empty.clone()));
        assert!(msg.contains("missing required argument 'x1'"), "{msg}");

        let msg = tool_error_text(&call(
            &mut server,
            "swipe",
            obj(vec![
                ("x1", Json::from(1)),
                ("y1", Json::from(1)),
                ("x2", Json::from(2)),
                ("y2", Json::from(2)),
                ("duration_ms", Json::from(5)),
            ]),
        ));
        assert!(msg.contains("range 30..=5000"), "{msg}");

        let msg = tool_error_text(&call(&mut server, "text", empty.clone()));
        assert!(msg.contains("missing required argument 'text'"), "{msg}");
        let msg = tool_error_text(&call(
            &mut server,
            "text",
            obj(vec![("text", Json::from("halo é"))]),
        ));
        assert!(msg.contains("not supported"), "{msg}");
        let msg = tool_error_text(&call(
            &mut server,
            "text",
            obj(vec![("text", Json::from(""))]),
        ));
        assert!(msg.contains("must not be empty"), "{msg}");

        let msg = tool_error_text(&call(&mut server, "key", empty.clone()));
        assert!(msg.contains("missing required argument 'key'"), "{msg}");
        let msg = tool_error_text(&call(
            &mut server,
            "key",
            obj(vec![("key", Json::from("tombol_aneh"))]),
        ));
        assert!(msg.contains("unknown key"), "{msg}");
        let msg = tool_error_text(&call(
            &mut server,
            "key",
            obj(vec![("key", Json::from(999))]),
        ));
        assert!(msg.contains("0..=400"), "{msg}");

        let msg = tool_error_text(&call(&mut server, "launch_app", empty.clone()));
        assert!(msg.contains("missing required argument 'package'"), "{msg}");
        let msg = tool_error_text(&call(
            &mut server,
            "launch_app",
            obj(vec![("package", Json::from("com.foo; rm -rf /"))]),
        ));
        assert!(msg.contains("invalid Android package name"), "{msg}");

        let msg = tool_error_text(&call(
            &mut server,
            "long_press",
            obj(vec![
                ("x", Json::from(1)),
                ("y", Json::from(2)),
                ("duration_ms", Json::from(100)),
            ]),
        ));
        assert!(msg.contains("range 500..=5000"), "{msg}");
    }

    #[test]
    fn helper_validasi_dan_pemetaan() {
        assert_eq!(parse_key_arg(&Json::from("home")).unwrap(), 3);
        assert_eq!(parse_key_arg(&Json::from("KEYCODE_BACK")).unwrap(), 4);
        assert_eq!(parse_key_arg(&Json::from("Recents")).unwrap(), 187);
        assert_eq!(parse_key_arg(&Json::from("volume-up")).unwrap(), 24);
        assert_eq!(parse_key_arg(&Json::from("66")).unwrap(), 66);
        assert_eq!(parse_key_arg(&Json::from(187)).unwrap(), 187);
        assert!(parse_key_arg(&Json::from("")).is_err());
        assert!(parse_key_arg(&Json::from(401)).is_err());
        assert!(parse_key_arg(&Json::Bool(true)).is_err());

        assert!(validate_package("com.android.settings").is_ok());
        assert!(validate_package("a.b_c.d1").is_ok());
        assert!(validate_package("nodot").is_err());
        assert!(validate_package(".com.foo").is_err());
        assert!(validate_package("com..foo").is_err());
        assert!(validate_package("com.foo;id").is_err());
        assert!(validate_package("com.1foo").is_err());

        assert!(validate_text("halo dunia 123!").is_ok());
        assert!(validate_text("baris1\nbaris2\t\u{7f}").is_ok());
        assert!(validate_text("é").is_err());
        assert!(validate_text("a\u{1}").is_err());
        assert!(validate_text("").is_err());

        assert!(check_point(0, 0, 540, 960).is_ok());
        assert!(check_point(539, 959, 540, 960).is_ok());
        assert!(check_point(540, 0, 540, 960).is_err());
        assert!(check_point(-1, 10, 540, 960).is_err());

        assert_eq!(
            parse_package_list("package:com.b\npackage:com.a\nsampah\n\npackage:com.b\n"),
            vec!["com.a".to_string(), "com.b".to_string()]
        );
        assert_eq!(orientation_name(0), "portrait");
        assert_eq!(orientation_name(3), "landscape");
    }

    #[test]
    fn serve_membaca_baris_dan_menulis_json_saja() {
        let mut server = Server::new(None);
        let input = concat!(
            "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
            "\n",
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-11-25\"}}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n",
        );
        let mut reader = io::BufReader::new(input.as_bytes());
        let mut out: Vec<u8> = Vec::new();
        server.serve(&mut reader, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        for line in &lines {
            let v = Json::parse(line).unwrap();
            assert_eq!(v.get("jsonrpc").and_then(Json::as_str), Some("2.0"));
            assert!(v.get("id").is_some());
        }
        let init = Json::parse(lines[0]).unwrap();
        assert_eq!(
            init.get("result")
                .and_then(|r| r.get("protocolVersion"))
                .and_then(Json::as_str),
            Some("2025-11-25")
        );
        let list = Json::parse(lines[1]).unwrap();
        assert_eq!(
            list.get("result")
                .and_then(|r| r.get("tools"))
                .and_then(Json::as_array)
                .unwrap()
                .len(),
            15
        );
    }
}
