//! Engine picker and lite home, drawn on the same 360x640 framebuffer as the phone.
use crate::library::App;
use crate::screen::{Frame, H, W};
use crate::vm;
use fontdue::{Font, FontSettings};
use std::{
    fs,
    path::PathBuf,
    sync::OnceLock,
    time::{SystemTime, UNIX_EPOCH},
};

const BG: u32 = 0x000000;
const FG: u32 = 0xf4f4f4;
const MUTED: u32 = 0xb0b0b0;
const DIM: u32 = 0x6e6e6e;
const LINE: u32 = 0x2a2a2a;
const RAISE: u32 = 0x101010;
const HOT: u32 = 0x1a1a1a;

/// CourtCounter X11 idle Rss, median of three launch medians, 1 January 2027.
/// Method: `measure_window.py` on this release, xvfb 1280x1024x24, 10 samples
/// 200 ms apart after a 2 s settle. Launch medians were 7.484, 7.512 and 7.418 MiB.
pub const LITE_RAM: &str = "~7.484 MiB";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Lite,
    Vm,
    Auto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Ready,
    Need,
    Busy(u64),
}

struct Card {
    engine: Engine,
    rect: [usize; 4],
    title: &'static str,
}

const CARDS: [Card; 3] = [
    Card {
        engine: Engine::Lite,
        rect: [20, 214, 320, 92],
        title: "LITE",
    },
    Card {
        engine: Engine::Vm,
        rect: [20, 316, 320, 92],
        title: "VM",
    },
    Card {
        engine: Engine::Auto,
        rect: [20, 418, 320, 92],
        title: "AUTO",
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Home,
    Drawer,
    Recents,
    Shade,
    About,
    Location,
    Laptop,
}

pub struct Home<'a> {
    pub apps: &'a [App],
    pub note: &'a str,
    pub engine: &'a str,
    pub clock: &'a str,
    pub update: Option<&'a str>,
    pub settings: bool,
    pub updates_on: bool,
    pub browse: Option<&'a [Browse]>,
    pub pane: Pane,
    pub query: &'a str,
    pub notices: &'a [String],
    pub recents: &'a [String],
    pub wallpaper: bool,
    pub menu: Option<usize>,
    pub ram: &'a str,
    pub network: bool,
    pub location: &'a str,
}

pub struct Browse {
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
}

pub struct Consent<'a> {
    pub version: &'a str,
    pub size: u64,
    pub note: &'a str,
}

pub fn data_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".agentfone")
}

pub fn remembered() -> Option<Engine> {
    match fs::read_to_string(data_dir().join("engine")).ok()?.trim() {
        "lite" => Some(Engine::Lite),
        "vm" => Some(Engine::Vm),
        "auto" => Some(Engine::Auto),
        _ => None,
    }
}

pub fn remember(engine: Option<Engine>) {
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    match engine {
        Some(Engine::Lite) => {
            let _ = fs::write(dir.join("engine"), "lite");
        }
        Some(Engine::Vm) => {
            let _ = fs::write(dir.join("engine"), "vm");
        }
        Some(Engine::Auto) => {
            let _ = fs::write(dir.join("engine"), "auto");
        }
        None => {
            let _ = fs::remove_file(dir.join("engine"));
        }
    }
}

pub fn vm_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("AGENTFONE_VM") {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut candidates = Vec::new();
    if let Some(home) = home.as_ref() {
        candidates.push(home.join("Applications/Agentfone Phone.app/Contents/MacOS/GawaiPreview"));
        candidates.push(home.join("Applications/Gawai Phone.app/Contents/MacOS/GawaiPreview"));
        candidates.push(home.join(".local/bin/gawai"));
    }
    candidates.push(PathBuf::from(
        "/Applications/Agentfone Phone.app/Contents/MacOS/GawaiPreview",
    ));
    candidates.push(PathBuf::from(
        "/Applications/Gawai Phone.app/Contents/MacOS/GawaiPreview",
    ));
    candidates.push(PathBuf::from("/usr/local/bin/gawai"));
    candidates.push(PathBuf::from("/usr/local/bin/agentfone-vm"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("gawai"));
            candidates.push(dir.join("gawai.exe"));
        }
    }
    if let Some(path) = candidates.into_iter().find(|p| p.is_file()) {
        return Some(path);
    }
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let candidate = dir.join(if cfg!(windows) { "gawai.exe" } else { "gawai" });
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn vm_ready() -> bool {
    vm_binary().is_some() && vm::image_ready()
}

pub fn framework() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("FRAMEWORK") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    // Keep the native Android 12 profile separate from legacy framework files.
    let root = data_dir();
    #[cfg(feature = "blood-dex")]
    let root = root.join("api31");
    let path = root.join("framework.jar");
    path.is_file().then_some(path)
}

fn font() -> Option<&'static Font> {
    static FONT: OnceLock<Option<Font>> = OnceLock::new();
    FONT.get_or_init(|| {
        let paths = [
            "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/System/Library/Fonts/Supplemental/Courier New.ttf",
            "/System/Library/Fonts/Menlo.ttc",
            "C:\\Windows\\Fonts\\consola.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ];
        paths.iter().find_map(|path| {
            Font::from_bytes(
                fs::read(path).ok()?,
                FontSettings {
                    scale: 28.,
                    load_substitutions: false,
                    ..FontSettings::default()
                },
            )
            .ok()
        })
    })
    .as_ref()
}

fn put(pixels: &mut [u32], x: i32, y: i32, color: u32) {
    if x >= 0 && y >= 0 && (x as usize) < W && (y as usize) < H {
        pixels[y as usize * W + x as usize] = color;
    }
}

fn fill(pixels: &mut [u32], rect: [usize; 4], color: u32) {
    let [x, y, w, h] = rect;
    for row in y..(y + h).min(H) {
        for col in x..(x + w).min(W) {
            pixels[row * W + col] = color;
        }
    }
}

fn stroke(pixels: &mut [u32], rect: [usize; 4], color: u32) {
    let [x, y, w, h] = rect;
    fill(pixels, [x, y, w, 1], color);
    fill(pixels, [x, y + h - 1, w, 1], color);
    fill(pixels, [x, y, 1, h], color);
    fill(pixels, [x + w - 1, y, 1, h], color);
}

fn text(
    pixels: &mut [u32],
    font: Option<&Font>,
    s: &str,
    x: usize,
    y: usize,
    size: f32,
    color: u32,
) {
    let Some(font) = font else {
        let cell = (size / 2.).max(6.) as usize;
        for (i, ch) in s.chars().enumerate() {
            if ch == ' ' {
                continue;
            }
            fill(
                pixels,
                [
                    x + i * cell,
                    y.saturating_sub(cell),
                    cell.saturating_sub(1),
                    cell,
                ],
                color,
            );
        }
        return;
    };
    let mut pen = x as f32;
    for ch in s.chars() {
        let (metrics, alpha) = font.rasterize(ch, size);
        for (i, value) in alpha.iter().copied().enumerate() {
            if value < 24 || metrics.width == 0 {
                continue;
            }
            let px = pen.round() as i32 + metrics.xmin + (i % metrics.width) as i32;
            let py = y as i32 - metrics.ymin - metrics.height as i32 + (i / metrics.width) as i32;
            let shade = if value > 140 {
                color
            } else {
                mix(BG, color, value as u32)
            };
            put(pixels, px, py, shade);
        }
        pen += metrics.advance_width;
    }
}

fn text_width(font: Option<&Font>, s: &str, size: f32) -> usize {
    let Some(font) = font else {
        return s.chars().count() * (size / 2.).max(6.) as usize;
    };
    s.chars()
        .map(|ch| font.metrics(ch, size).advance_width)
        .sum::<f32>()
        .round() as usize
}

fn mix(bg: u32, fg: u32, alpha: u32) -> u32 {
    let mut out = 0;
    for shift in [16, 8, 0] {
        let b = (bg >> shift) & 255;
        let f = (fg >> shift) & 255;
        out |= ((f * alpha + b * (255 - alpha)) / 255) << shift;
    }
    out
}

fn logo(pixels: &mut [u32], left: usize, top: usize, side: usize) {
    let side = side.max(1);
    let src = crate::logo::SIDE;
    for y in 0..side {
        for x in 0..side {
            let x0 = x * src / side;
            let x1 = ((x + 1) * src / side).max(x0 + 1).min(src);
            let y0 = y * src / side;
            let y1 = ((y + 1) * src / side).max(y0 + 1).min(src);
            let mut sum = 0u32;
            let mut n = 0u32;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    sum += u32::from(crate::logo::PIXELS[sy * src + sx]);
                    n += 1;
                }
            }
            let gray = (sum / n.max(1)) as u8;
            if gray < 18 {
                continue;
            }
            let color = if gray > 190 {
                FG
            } else if gray > 90 {
                0xc8c8c8
            } else {
                0x7a7a7a
            };
            put(pixels, (left + x) as i32, (top + y) as i32, color);
        }
    }
}

fn crt(pixels: &mut [u32], tick: u64) {
    for y in (0..H).step_by(4) {
        for x in 0..W {
            let p = &mut pixels[y * W + x];
            *p = dim_px(*p, 236);
        }
    }
    for y in 0..H {
        for x in 0..W {
            let dx = x.min(W - 1 - x) as u32;
            let dy = y.min(H - 1 - y) as u32;
            let edge = dx.min(dy);
            if edge < 18 {
                let keep = 180 + edge * 4;
                pixels[y * W + x] = dim_px(pixels[y * W + x], keep.min(255));
            }
        }
    }
    // A single thin band shifts once in a while. The rest of the frame stays still.
    if tick / 900 % 7 == 0 {
        let y = 80 + (tick as usize / 40) % 420;
        if y + 1 < H {
            for x in 0..W {
                pixels[y * W + x] = pixels[(y + 1) * W + x.saturating_sub(1)];
            }
        }
    }
}

fn dim_px(color: u32, keep: u32) -> u32 {
    let mut out = 0;
    for shift in [16, 8, 0] {
        out |= ((((color >> shift) & 255) * keep) / 255) << shift;
    }
    out
}

fn badge_label(badge: Badge) -> String {
    match badge {
        Badge::Ready => "TERSEDIA".into(),
        Badge::Need => "PERLU UNDUH".into(),
        Badge::Busy(pct) => format!("MENGUNDUH {pct}%"),
    }
}

pub fn vm_badge(busy: Option<u64>) -> Badge {
    if let Some(pct) = busy {
        Badge::Busy(pct)
    } else if vm::image_ready() {
        Badge::Ready
    } else {
        Badge::Need
    }
}

fn card_spec(engine: Engine) -> String {
    match engine {
        Engine::Lite => format!("Android 12 · {LITE_RAM}"),
        Engine::Vm if vm::image_ready() && vm_binary().is_some() => {
            "Android 17 · gambar siap".into()
        }
        Engine::Vm if vm::image_ready() => "gambar ada · peluncur belum ada".into(),
        Engine::Vm => "Android 17 · gambar OS terpisah".into(),
        Engine::Auto if vm_ready() => "VM jika siap, selain itu LITE".into(),
        Engine::Auto => "LITE sekarang, VM setelah diunduh".into(),
    }
}

fn glyph(pixels: &mut [u32], engine: Engine, x: usize, y: usize, color: u32) {
    match engine {
        Engine::Lite => {
            stroke(pixels, [x + 8, y + 2, 18, 30], color);
            fill(pixels, [x + 14, y + 26, 6, 2], color);
        }
        Engine::Vm => {
            stroke(pixels, [x + 4, y + 6, 26, 18], color);
            fill(pixels, [x + 10, y + 26, 14, 2], color);
            fill(pixels, [x + 16, y + 24, 2, 4], color);
        }
        Engine::Auto => {
            stroke(pixels, [x + 3, y + 8, 14, 18], color);
            stroke(pixels, [x + 17, y + 8, 14, 18], color);
        }
    }
}

pub fn paint_picker(
    frame: &mut Frame,
    hover: Option<Engine>,
    selected: Option<Engine>,
    remember: bool,
    tick: u64,
    busy: Option<u64>,
    update: Option<&str>,
) -> Option<()> {
    let font = font();
    frame.pixels.fill(BG);
    text(&mut frame.pixels, font, "AGENTFONE", 20, 28, 13., MUTED);
    let ver = concat!("v", env!("CARGO_PKG_VERSION"));
    let vw = text_width(font, ver, 12.);
    text(&mut frame.pixels, font, ver, W - 20 - vw, 28, 12., DIM);
    logo(&mut frame.pixels, (W - 112) / 2, 40, 112);
    text(&mut frame.pixels, font, "Pilih mesin", 20, 176, 26., FG);
    text(
        &mut frame.pixels,
        font,
        "LITE untuk yang ringan. VM untuk Android utuh.",
        20,
        190,
        12.,
        MUTED,
    );
    for card in CARDS {
        let hot = hover == Some(card.engine) || selected == Some(card.engine);
        let [x, y, w, h] = card.rect;
        fill(&mut frame.pixels, card.rect, if hot { HOT } else { RAISE });
        stroke(&mut frame.pixels, card.rect, if hot { FG } else { LINE });
        if hot {
            fill(&mut frame.pixels, [x, y, 3, h], FG);
        }
        glyph(
            &mut frame.pixels,
            card.engine,
            x + 14,
            y + 28,
            if hot { FG } else { MUTED },
        );
        text(&mut frame.pixels, font, card.title, x + 56, y + 36, 22., FG);
        text(
            &mut frame.pixels,
            font,
            &card_spec(card.engine),
            x + 56,
            y + 60,
            12.,
            MUTED,
        );
        let badge = match card.engine {
            Engine::Lite => Badge::Ready,
            Engine::Vm => vm_badge(busy),
            Engine::Auto => Badge::Ready,
        };
        let label = badge_label(badge);
        let bw = text_width(font, &label, 11.) + 12;
        let bx = x + w - 12 - bw;
        stroke(
            &mut frame.pixels,
            [bx, y + 14, bw, 18],
            if hot { FG } else { DIM },
        );
        text(
            &mut frame.pixels,
            font,
            &label,
            bx + 6,
            y + 28,
            11.,
            if matches!(badge, Badge::Ready) {
                FG
            } else {
                MUTED
            },
        );
    }
    fill(
        &mut frame.pixels,
        [20, 530, 16, 16],
        if remember { FG } else { BG },
    );
    stroke(&mut frame.pixels, [20, 530, 16, 16], FG);
    text(&mut frame.pixels, font, "Ingat pilihan", 46, 544, 14., FG);
    if let Some(version) = update {
        banner(&mut frame.pixels, font, version);
    }
    crt(&mut frame.pixels, tick);
    frame.damage = Some([0, H]);
    Some(())
}

fn banner(pixels: &mut [u32], font: Option<&Font>, version: &str) {
    fill(pixels, [0, 604, W, 36], RAISE);
    fill(pixels, [0, 604, W, 1], LINE);
    let label = format!("Update tersedia v{version}");
    text(pixels, font, &label, 16, 628, 13., FG);
    stroke(pixels, [268, 612, 76, 22], FG);
    text(pixels, font, "Perbarui", 276, 628, 12., FG);
}

pub fn paint_consent(frame: &mut Frame, consent: &Consent, tick: u64) -> Option<()> {
    paint_picker(
        frame,
        Some(Engine::Vm),
        Some(Engine::Vm),
        false,
        tick,
        None,
        None,
    )?;
    dim_all(&mut frame.pixels);
    fill(&mut frame.pixels, [24, 148, 312, 300], RAISE);
    stroke(&mut frame.pixels, [24, 148, 312, 300], FG);
    let font = font();
    text(&mut frame.pixels, font, "Unduh gambar VM", 44, 188, 20., FG);
    text(
        &mut frame.pixels,
        font,
        &format!("Versi {}", consent.version),
        44,
        216,
        13.,
        MUTED,
    );
    text(
        &mut frame.pixels,
        font,
        "Ukuran unduhan",
        44,
        248,
        13.,
        MUTED,
    );
    text(
        &mut frame.pixels,
        font,
        &vm::format_size(consent.size),
        44,
        272,
        16.,
        FG,
    );
    text(
        &mut frame.pixels,
        font,
        "Disimpan di ~/.agentfone/vm/",
        44,
        300,
        12.,
        DIM,
    );
    if !consent.note.is_empty() {
        text(&mut frame.pixels, font, consent.note, 44, 324, 12., MUTED);
    }
    stroke(&mut frame.pixels, [44, 384, 120, 36], FG);
    text(&mut frame.pixels, font, "Unduh", 78, 408, 14., FG);
    stroke(&mut frame.pixels, [180, 384, 120, 36], DIM);
    text(&mut frame.pixels, font, "Batal", 216, 408, 14., MUTED);
    frame.damage = Some([0, H]);
    Some(())
}

pub fn paint_progress(frame: &mut Frame, version: &str, pct: u64, tick: u64) -> Option<()> {
    paint_picker(
        frame,
        Some(Engine::Vm),
        Some(Engine::Vm),
        false,
        tick,
        Some(pct),
        None,
    )?;
    dim_all(&mut frame.pixels);
    fill(&mut frame.pixels, [24, 200, 312, 200], RAISE);
    stroke(&mut frame.pixels, [24, 200, 312, 200], FG);
    let font = font();
    text(&mut frame.pixels, font, "Mengunduh VM", 44, 240, 20., FG);
    text(
        &mut frame.pixels,
        font,
        &format!("{version} · {pct}%"),
        44,
        268,
        13.,
        MUTED,
    );
    fill(&mut frame.pixels, [44, 292, 272, 10], LINE);
    fill(
        &mut frame.pixels,
        [44, 292, (272 * pct.min(100) as usize) / 100, 10],
        FG,
    );
    stroke(&mut frame.pixels, [44, 328, 120, 36], DIM);
    text(&mut frame.pixels, font, "Batal", 80, 352, 14., MUTED);
    frame.damage = Some([0, H]);
    Some(())
}

fn dim_all(pixels: &mut [u32]) {
    for p in pixels.iter_mut() {
        *p = dim_px(*p, 90);
    }
}

pub fn paint_home(frame: &mut Frame, home: &Home, tick: u64) -> Option<()> {
    let font = font();
    frame.pixels.fill(BG);
    if home.wallpaper {
        wallpaper(&mut frame.pixels);
    }
    status(&mut frame.pixels, font, home);
    if home.pane == Pane::About {
        about(&mut frame.pixels, font, home);
        nav(&mut frame.pixels, font);
        crt(&mut frame.pixels, tick);
        frame.damage = Some([0, H]);
        return Some(());
    }
    if home.pane == Pane::Drawer {
        drawer(&mut frame.pixels, font, home);
        nav(&mut frame.pixels, font);
        crt(&mut frame.pixels, tick);
        frame.damage = Some([0, H]);
        return Some(());
    }
    if home.pane == Pane::Recents {
        recents(&mut frame.pixels, font, home);
        nav(&mut frame.pixels, font);
        crt(&mut frame.pixels, tick);
        frame.damage = Some([0, H]);
        return Some(());
    }
    let mut top = 52;
    if let Some(version) = home.update {
        fill(&mut frame.pixels, [12, 44, 336, 36], RAISE);
        stroke(&mut frame.pixels, [12, 44, 336, 36], LINE);
        text(
            &mut frame.pixels,
            font,
            &format!("Update tersedia v{version}"),
            22,
            68,
            12.,
            FG,
        );
        stroke(&mut frame.pixels, [262, 52, 76, 22], FG);
        text(&mut frame.pixels, font, "Perbarui", 270, 68, 12., FG);
        top = 92;
    }
    if let Some(entries) = home.browse {
        text(&mut frame.pixels, font, "Pilih APK", 16, top + 18, 18., FG);
        for (i, entry) in entries.iter().take(8).enumerate() {
            let y = top + 32 + i * 48;
            fill(&mut frame.pixels, [16, y, 328, 42], RAISE);
            let mark = if entry.dir { "/" } else { "" };
            text(
                &mut frame.pixels,
                font,
                &format!("{}{mark}", entry.name),
                28,
                y + 28,
                14.,
                FG,
            );
        }
    } else if home.apps.is_empty() {
        fill(&mut frame.pixels, [20, top + 16, 320, 220], RAISE);
        stroke(&mut frame.pixels, [20, top + 16, 320, 220], LINE);
        text(
            &mut frame.pixels,
            font,
            "Belum ada aplikasi",
            40,
            top + 56,
            20.,
            FG,
        );
        text(
            &mut frame.pixels,
            font,
            "Pasang APK ke folder yang sama",
            40,
            top + 84,
            13.,
            MUTED,
        );
        text(
            &mut frame.pixels,
            font,
            "untuk LITE dan VM.",
            40,
            top + 104,
            13.,
            MUTED,
        );
        tile_add(&mut frame.pixels, font, 132, top + 124);
    } else {
        let shown = home.apps.len().min(8);
        for (i, app) in home.apps.iter().take(shown).enumerate() {
            let col = i % 4;
            let row = i / 4;
            tile_app(
                &mut frame.pixels,
                font,
                app,
                8 + col * 88,
                top + 8 + row * 100,
            );
        }
        dock(&mut frame.pixels, font, home.apps);
        text(
            &mut frame.pixels,
            font,
            "Geser ke atas untuk semua aplikasi",
            48,
            492,
            11.,
            DIM,
        );
    }
    if !home.note.is_empty() {
        text(&mut frame.pixels, font, home.note, 16, 478, 12., MUTED);
    }
    if let Some(index) = home.menu {
        if let Some(app) = home.apps.get(index) {
            fill(&mut frame.pixels, [40, 220, 280, 120], RAISE);
            stroke(&mut frame.pixels, [40, 220, 280, 120], FG);
            text(&mut frame.pixels, font, &app.label, 56, 250, 14., FG);
            text(&mut frame.pixels, font, "Info aplikasi", 56, 282, 14., FG);
            text(
                &mut frame.pixels,
                font,
                "Copot pemasangan",
                56,
                314,
                14.,
                FG,
            );
        }
    }
    if home.pane == Pane::Shade {
        shade(&mut frame.pixels, font, home.notices);
    }
    if home.pane == Pane::Location {
        location_page(&mut frame.pixels, font, home.location);
    }
    if home.pane == Pane::Laptop {
        laptop_prompt(&mut frame.pixels, font);
    }
    if home.settings {
        paint_settings(&mut frame.pixels, font, home.updates_on, home.network);
    }
    nav(&mut frame.pixels, font);
    crt(&mut frame.pixels, tick);
    frame.damage = Some([0, H]);
    Some(())
}

fn tile_app(pixels: &mut [u32], font: Option<&Font>, app: &App, x: usize, y: usize) {
    if let Some(png) = &app.icon {
        blit_png(pixels, png, x + 20, y, 48);
    } else {
        monogram(pixels, font, &app.label, x + 20, y, 48);
    }
    let (a, b) = two_lines(&app.label, 12);
    let aw = text_width(font, &a, 11.);
    text(
        pixels,
        font,
        &a,
        x + 44usize.saturating_sub(aw / 2),
        y + 64,
        11.,
        FG,
    );
    if !b.is_empty() {
        let bw = text_width(font, &b, 11.);
        text(
            pixels,
            font,
            &b,
            x + 44usize.saturating_sub(bw / 2),
            y + 78,
            11.,
            FG,
        );
    }
}

fn two_lines(label: &str, width: usize) -> (String, String) {
    let chars: Vec<char> = label.chars().collect();
    if chars.len() <= width {
        return (label.to_owned(), String::new());
    }
    let first: String = chars.iter().take(width).collect();
    let rest: String = chars.iter().skip(width).take(width).collect();
    (first, rest)
}

fn wallpaper(pixels: &mut [u32]) {
    for y in 28..600 {
        for x in 0..W {
            let band = ((x / 18) + (y / 22)) % 7 == 0;
            if band {
                put(pixels, x as i32, y as i32, 0x141414);
            }
        }
    }
}

fn status(pixels: &mut [u32], font: Option<&Font>, home: &Home) {
    fill(pixels, [0, 0, W, 28], RAISE);
    text(pixels, font, home.clock, 10, 19, 13., FG);
    text(pixels, font, home.engine, 78, 19, 12., MUTED);
    // Signal, wifi, battery. Drawn, not font glyphs, so the bar stays sharp.
    for i in 0..4 {
        fill(pixels, [268 + i * 5, 16 - i * 3, 3, 4 + i * 3], FG);
    }
    stroke(pixels, [292, 8, 14, 10], FG);
    fill(pixels, [296, 12, 6, 3], FG);
    stroke(pixels, [314, 9, 28, 12], FG);
    fill(pixels, [342, 12, 3, 6], FG);
    fill(pixels, [317, 12, 18, 6], FG);
}

fn dock(pixels: &mut [u32], font: Option<&Font>, apps: &[App]) {
    fill(pixels, [8, 508, 344, 84], RAISE);
    stroke(pixels, [8, 508, 344, 84], LINE);
    for (i, app) in apps.iter().take(4).enumerate() {
        let x = 16 + i * 84;
        if let Some(png) = &app.icon {
            blit_png(pixels, png, x + 16, 516, 44);
        } else {
            monogram(pixels, font, &app.label, x + 16, 516, 44);
        }
        let label = clip(&app.label, 10);
        text(pixels, font, &label, x, 576, 10., MUTED);
    }
}

fn nav(pixels: &mut [u32], font: Option<&Font>) {
    fill(pixels, [0, 600, W, 40], RAISE);
    fill(pixels, [0, 600, W, 1], LINE);
    text(pixels, font, "Kembali", 28, 626, 13., FG);
    text(pixels, font, "Beranda", 148, 626, 13., FG);
    text(pixels, font, "Terkini", 268, 626, 13., FG);
}

fn drawer(pixels: &mut [u32], font: Option<&Font>, home: &Home) {
    fill(pixels, [0, 28, W, 572], BG);
    text(pixels, font, "Semua aplikasi", 16, 52, 18., FG);
    stroke(pixels, [16, 64, 328, 32], LINE);
    let q = if home.query.is_empty() {
        "Cari aplikasi"
    } else {
        home.query
    };
    text(
        pixels,
        font,
        q,
        24,
        86,
        13.,
        if home.query.is_empty() { DIM } else { FG },
    );
    for (row, app) in home
        .apps
        .iter()
        .filter(|app| {
            home.query.is_empty()
                || app
                    .label
                    .to_lowercase()
                    .contains(&home.query.to_lowercase())
        })
        .enumerate()
    {
        let y = 108 + row * 52;
        if y > 540 {
            break;
        }
        if let Some(png) = &app.icon {
            blit_png(pixels, png, 20, y, 40);
        } else {
            monogram(pixels, font, &app.label, 20, y, 40);
        }
        text(pixels, font, &app.label, 72, y + 26, 14., FG);
    }
    text(pixels, font, "Tentang HP", 16, 580, 14., FG);
    text(pixels, font, "Tambah APK", 200, 580, 14., FG);
}

fn recents(pixels: &mut [u32], font: Option<&Font>, home: &Home) {
    fill(pixels, [0, 28, W, 572], BG);
    text(pixels, font, "Aplikasi terkini", 16, 56, 18., FG);
    if home.recents.is_empty() {
        text(
            pixels,
            font,
            "Tidak ada aplikasi terbuka",
            16,
            100,
            14.,
            MUTED,
        );
    }
    for (i, name) in home.recents.iter().enumerate() {
        let y = 80 + i * 72;
        fill(pixels, [16, y, 328, 60], RAISE);
        stroke(pixels, [16, y, 328, 60], LINE);
        text(pixels, font, name, 28, y + 36, 15., FG);
        text(pixels, font, "Tutup", 280, y + 36, 13., MUTED);
    }
}

fn shade(pixels: &mut [u32], font: Option<&Font>, notices: &[String]) {
    fill(pixels, [0, 28, W, 280], RAISE);
    stroke(pixels, [0, 28, W, 280], LINE);
    text(pixels, font, "Notifikasi", 16, 56, 16., FG);
    text(
        pixels,
        font,
        if crate::radio::network_on() {
            "Jaringan: nyala"
        } else {
            "Jaringan: mati"
        },
        180,
        56,
        13.,
        FG,
    );
    if notices.is_empty() {
        text(pixels, font, "Tidak ada notifikasi", 16, 88, 13., MUTED);
    }
    for (i, note) in notices.iter().rev().take(5).enumerate() {
        text(pixels, font, note, 16, 88 + i * 28, 13., FG);
    }
}

fn about(pixels: &mut [u32], font: Option<&Font>, home: &Home) {
    fill(pixels, [0, 28, W, 572], BG);
    text(pixels, font, "Tentang HP", 16, 64, 22., FG);
    text(
        pixels,
        font,
        &format!("Agentfone {}", env!("CARGO_PKG_VERSION")),
        16,
        110,
        15.,
        FG,
    );
    text(
        pixels,
        font,
        &format!("Mesin {}", home.engine),
        16,
        140,
        15.,
        FG,
    );
    text(pixels, font, &format!("RAM {}", home.ram), 16, 170, 15., FG);
    text(
        pixels,
        font,
        if home.wallpaper {
            "Wallpaper: nyala"
        } else {
            "Wallpaper: mati"
        },
        16,
        210,
        15.,
        FG,
    );
    text(pixels, font, "Ganti mesin", 16, 250, 15., FG);
    text(
        pixels,
        font,
        if home.network {
            "Jaringan: nyala"
        } else {
            "Jaringan: mati"
        },
        16,
        280,
        15.,
        FG,
    );
    text(pixels, font, "Lokasi", 16, 310, 15., FG);
}

fn tile_add(pixels: &mut [u32], font: Option<&Font>, x: usize, y: usize) {
    stroke(pixels, [x + 22, y, 56, 56], MUTED);
    fill(pixels, [x + 48, y + 16, 4, 24], FG);
    fill(pixels, [x + 38, y + 26, 24, 4], FG);
    text(pixels, font, "Tambah APK", x + 8, y + 76, 12., FG);
}

fn monogram(pixels: &mut [u32], font: Option<&Font>, label: &str, x: usize, y: usize, side: usize) {
    fill(pixels, [x, y, side, side], 0x1c1c1c);
    stroke(pixels, [x, y, side, side], LINE);
    let mark = label
        .chars()
        .find(|c| c.is_ascii_alphanumeric())
        .unwrap_or('A')
        .to_ascii_uppercase()
        .to_string();
    text(
        pixels,
        font,
        &mark,
        x + side / 2 - 6,
        y + side / 2 + 8,
        22.,
        FG,
    );
}

fn clip(label: &str, max: usize) -> String {
    let mut out: String = label.chars().take(max).collect();
    if label.chars().count() > max {
        out.pop();
        out.push('…');
    }
    out
}

fn paint_settings(pixels: &mut [u32], font: Option<&Font>, updates_on: bool, network: bool) {
    dim_all(pixels);
    fill(pixels, [24, 120, 312, 360], RAISE);
    stroke(pixels, [24, 120, 312, 360], FG);
    text(pixels, font, "Pengaturan", 44, 160, 20., FG);
    stroke(pixels, [44, 184, 272, 40], FG);
    text(pixels, font, "Ganti mesin", 60, 210, 15., FG);
    let toggle = if updates_on {
        "Pembaruan: nyala"
    } else {
        "Pembaruan: mati"
    };
    stroke(pixels, [44, 232, 272, 40], LINE);
    text(pixels, font, toggle, 60, 258, 15., FG);
    let net = if network {
        "Jaringan: nyala"
    } else {
        "Jaringan: mati"
    };
    stroke(pixels, [44, 280, 272, 40], LINE);
    text(pixels, font, net, 60, 306, 15., FG);
    stroke(pixels, [44, 328, 272, 40], LINE);
    text(pixels, font, "Lokasi", 60, 354, 15., FG);
    stroke(pixels, [44, 376, 272, 40], DIM);
    text(pixels, font, "Tutup", 60, 402, 15., MUTED);
}

fn location_page(pixels: &mut [u32], font: Option<&Font>, location: &str) {
    fill(pixels, [0, 28, W, 572], BG);
    text(pixels, font, "Lokasi", 16, 64, 22., FG);
    text(pixels, font, location, 16, 100, 14., FG);
    fill(pixels, [16, 120, 328, 180], 0x102018);
    stroke(pixels, [16, 120, 328, 180], LINE);
    text(pixels, font, "Peta", 28, 148, 13., MUTED);
    for (i, name) in ["Jakarta", "Bandung", "Surabaya", "Laptop"]
        .iter()
        .enumerate()
    {
        let y = 320 + i * 48;
        stroke(pixels, [16, y, 328, 40], LINE);
        text(pixels, font, name, 28, y + 26, 15., FG);
    }
}

fn laptop_prompt(pixels: &mut [u32], font: Option<&Font>) {
    dim_all(pixels);
    fill(pixels, [24, 200, 312, 180], RAISE);
    stroke(pixels, [24, 200, 312, 180], FG);
    text(pixels, font, "Lokasi laptop", 44, 240, 18., FG);
    text(pixels, font, "Izinkan lokasi laptop?", 44, 276, 14., FG);
    text(pixels, font, "Bawaannya mati.", 44, 300, 13., MUTED);
    stroke(pixels, [44, 324, 120, 36], FG);
    text(pixels, font, "Izinkan", 60, 348, 14., FG);
    stroke(pixels, [180, 324, 120, 36], DIM);
    text(pixels, font, "Tolak", 210, 348, 14., MUTED);
}

#[allow(dead_code)]
pub fn paint_switch(pixels: &mut [u32]) {
    fill(pixels, [248, 4, 108, 22], RAISE);
    stroke(pixels, [248, 4, 108, 22], LINE);
    text(pixels, font(), "Ganti mesin", 256, 20, 11., FG);
}

pub fn hit_picker(x: usize, y: usize) -> Option<Engine> {
    CARDS
        .into_iter()
        .find(|card| inside(card.rect, x, y))
        .map(|c| c.engine)
}

pub fn hit_remember(x: usize, y: usize) -> bool {
    (20..180).contains(&x) && (524..552).contains(&y)
}

pub fn hit_banner(x: usize, y: usize) -> bool {
    inside([268, 612, 76, 22], x, y)
}

pub fn hit_home_banner(x: usize, y: usize) -> bool {
    inside([262, 52, 76, 22], x, y)
}

pub fn hit_consent_ok(x: usize, y: usize) -> bool {
    inside([44, 384, 120, 36], x, y)
}

pub fn hit_consent_cancel(x: usize, y: usize) -> bool {
    inside([180, 384, 120, 36], x, y) || inside([44, 328, 120, 36], x, y)
}

#[allow(dead_code)]
pub fn hit_settings(x: usize, y: usize) -> bool {
    inside([0, 548, 180, 28], x, y)
}

pub fn hit_nav(x: usize, y: usize) -> Option<u8> {
    if y < 600 {
        return None;
    }
    Some(if x < 120 {
        0
    } else if x < 240 {
        1
    } else {
        2
    })
}

pub fn hit_status(y: usize) -> bool {
    y < 28
}

pub fn hit_drawer_open(y: usize) -> bool {
    (470..508).contains(&y)
}

pub fn hit_dock(apps: usize, x: usize, y: usize) -> Option<usize> {
    if !(508..600).contains(&y) {
        return None;
    }
    let i = x.saturating_sub(16) / 84;
    (i < apps.min(4)).then_some(i)
}

pub fn hit_about_wallpaper(y: usize) -> bool {
    (196..226).contains(&y)
}

pub fn hit_about_switch(y: usize) -> bool {
    (236..266).contains(&y)
}

pub fn hit_about_network(y: usize) -> bool {
    (270..296).contains(&y)
}

pub fn hit_about_location(y: usize) -> bool {
    (300..326).contains(&y)
}

pub fn hit_menu(y: usize) -> Option<u8> {
    if (268..296).contains(&y) {
        Some(0)
    } else if (300..328).contains(&y) {
        Some(1)
    } else {
        None
    }
}

pub fn paint_chrome(pixels: &mut [u32], clock: &str, engine: &str) {
    let font = font();
    fill(pixels, [0, 0, W, 28], RAISE);
    text(pixels, font, clock, 10, 19, 13., FG);
    text(pixels, font, engine, 78, 19, 12., MUTED);
    nav(pixels, font);
}

pub fn hit_settings_switch(x: usize, y: usize) -> bool {
    inside([44, 184, 272, 40], x, y)
}

pub fn hit_settings_updates(x: usize, y: usize) -> bool {
    inside([44, 232, 272, 40], x, y)
}

pub fn hit_settings_network(x: usize, y: usize) -> bool {
    inside([44, 280, 272, 40], x, y)
}

pub fn hit_settings_location(x: usize, y: usize) -> bool {
    inside([44, 328, 272, 40], x, y)
}

pub fn hit_settings_close(x: usize, y: usize) -> bool {
    inside([44, 376, 272, 40], x, y)
}

pub fn hit_location_preset(y: usize) -> Option<u8> {
    (0..4)
        .find(|i| (320 + *i as usize * 48..360 + *i as usize * 48).contains(&y))
        .map(|i| i as u8)
}

pub fn hit_laptop_allow(x: usize, y: usize) -> bool {
    inside([44, 324, 120, 36], x, y)
}

pub fn hit_laptop_deny(x: usize, y: usize) -> bool {
    inside([180, 324, 120, 36], x, y)
}

#[allow(dead_code)]
pub fn hit_switch_app(x: usize, y: usize) -> bool {
    inside([248, 4, 108, 22], x, y)
}

pub fn hit_app(apps: usize, x: usize, y: usize, top: usize) -> Option<usize> {
    if apps == 0 {
        return inside([132, top + 124, 100, 100], x, y).then_some(0);
    }
    (0..apps.min(8)).find(|&i| {
        let col = i % 4;
        let row = i / 4;
        inside([8 + col * 88, top + 8 + row * 100, 84, 96], x, y)
    })
}

pub fn hit_drawer_row(apps: &[App], query: &str, y: usize) -> Option<usize> {
    if !(108..560).contains(&y) {
        return None;
    }
    let row = (y - 108) / 52;
    apps.iter()
        .enumerate()
        .filter(|(_, app)| {
            query.is_empty() || app.label.to_lowercase().contains(&query.to_lowercase())
        })
        .nth(row)
        .map(|(i, _)| i)
}

pub fn hit_browse(count: usize, x: usize, y: usize, top: usize) -> Option<usize> {
    (0..count.min(8)).find(|&i| inside([16, top + 32 + i * 48, 328, 42], x, y))
}

pub fn home_top(update: bool) -> usize {
    if update {
        92
    } else {
        52
    }
}

fn inside(rect: [usize; 4], x: usize, y: usize) -> bool {
    let [rx, ry, w, h] = rect;
    x >= rx && y >= ry && x < rx + w && y < ry + h
}

fn blit_png(pixels: &mut [u32], data: &[u8], x: usize, y: usize, side: usize) {
    let mut decoder = png::Decoder::new(data);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let Ok(mut reader) = decoder.read_info() else {
        monogram(pixels, font(), "A", x, y, side);
        return;
    };
    let n = reader.output_buffer_size();
    if n > 4 * 1024 * 1024 {
        return;
    }
    let mut buf = vec![0; n];
    let Ok(info) = reader.next_frame(&mut buf) else {
        return;
    };
    let channels = info.color_type.samples();
    for j in 0..side {
        for i in 0..side {
            let sx = i * info.width as usize / side;
            let sy = j * info.height as usize / side;
            let a = (sy * info.width as usize + sx) * channels;
            let Some(pix) = buf.get(a..a + channels) else {
                continue;
            };
            let rgb = if channels < 3 {
                [pix[0]; 3]
            } else {
                [pix[0], pix[1], pix[2]]
            };
            let alpha = if channels % 2 == 0 {
                pix[channels - 1] as u32
            } else {
                255
            };
            if y + j >= H || x + i >= W {
                continue;
            }
            let dest = &mut pixels[(y + j) * W + x + i];
            let mut out = 0;
            for (k, v) in [16, 8, 0].into_iter().zip(rgb) {
                out |= ((v as u32 * alpha + ((*dest >> k) & 255) * (255 - alpha)) / 255) << k;
            }
            *dest = out;
        }
    }
}

pub fn tick() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn clock() -> String {
    #[cfg(unix)]
    {
        #[repr(C)]
        struct Tm {
            sec: i32,
            min: i32,
            hour: i32,
            mday: i32,
            mon: i32,
            year: i32,
            wday: i32,
            yday: i32,
            isdst: i32,
            gmtoff: i64,
            zone: *const i8,
        }
        extern "C" {
            fn time(t: *mut i64) -> i64;
            fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
        }
        let mut now = 0i64;
        let mut tm = Tm {
            sec: 0,
            min: 0,
            hour: 0,
            mday: 0,
            mon: 0,
            year: 0,
            wday: 0,
            yday: 0,
            isdst: 0,
            gmtoff: 0,
            zone: std::ptr::null(),
        };
        // SAFETY: localtime_r writes a plain C tm and does not retain the pointers.
        unsafe {
            time(&mut now);
            if !localtime_r(&now, &mut tm).is_null() {
                return format!("{:02}:{:02}", tm.hour, tm.min);
            }
        }
    }
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime {
            year: u16,
            month: u16,
            dow: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            millis: u16,
        }
        extern "system" {
            fn GetLocalTime(out: *mut SystemTime);
        }
        let mut tm = SystemTime {
            year: 0,
            month: 0,
            dow: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            millis: 0,
        };
        // SAFETY: GetLocalTime fills the caller-owned SYSTEMTIME.
        unsafe { GetLocalTime(&mut tm) };
        return format!("{:02}:{:02}", tm.hour, tm.minute);
    }
    #[allow(unreachable_code)]
    "00:00".into()
}

pub fn shot(path: &str) -> Option<()> {
    let mut frame = Frame::new()?;
    paint_picker(&mut frame, None, None, false, 1, None, None)?;
    frame.save(path)
}

pub fn browse(dir: &std::path::Path) -> Vec<Browse> {
    let mut entries = Vec::new();
    if let Some(parent) = dir.parent() {
        entries.push(Browse {
            name: "..".into(),
            path: parent.to_path_buf(),
            dir: true,
        });
    }
    let Ok(read) = fs::read_dir(dir) else {
        return entries;
    };
    let mut rest: Vec<_> = read
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?.to_owned();
            if name.starts_with('.') {
                return None;
            }
            let dir = path.is_dir();
            let apk = path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("apk"));
            (dir || apk).then_some(Browse { name, path, dir })
        })
        .collect();
    rest.sort_by(|a, b| b.dir.cmp(&a.dir).then(a.name.cmp(&b.name)));
    entries.extend(rest);
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_hits_the_three_cards_and_the_remember_box() {
        assert_eq!(hit_picker(40, 240), Some(Engine::Lite));
        assert_eq!(hit_picker(40, 340), Some(Engine::Vm));
        assert_eq!(hit_picker(40, 440), Some(Engine::Auto));
        assert!(hit_remember(30, 536));
        assert!(!hit_remember(300, 536));
    }
}
