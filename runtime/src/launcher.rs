//! Engine picker and lite home, drawn on the same 360x640 framebuffer as the phone.
use crate::library::App;
use crate::screen::{Frame, H, W};
use fontdue::{Font, FontSettings};
use std::{
    fs,
    path::PathBuf,
    sync::OnceLock,
    time::{SystemTime, UNIX_EPOCH},
};

const BG: u32 = 0x000000;
const FG: u32 = 0xf2f2f2;
const MUTED: u32 = 0xa3a3a3;
const DIM: u32 = 0x5a5a5a;
const RAISE: u32 = 0x0c0c0c;

/// CourtCounter X11 idle Rss, median of three launch medians, 1 January 2027.
/// Method: `measure_window.py` on this release, xvfb 1280x1024x24, 10 samples
/// 200 ms apart after a 2 s settle. Launch medians were 7.484, 7.332 and 7.406 MiB.
pub const LITE_RAM: &str = "~7.406 MiB";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Lite,
    Vm,
    Auto,
}

struct Card {
    engine: Engine,
    rect: [usize; 4],
    title: &'static str,
}

const CARDS: [Card; 3] = [
    Card {
        engine: Engine::Lite,
        rect: [16, 214, 328, 84],
        title: "LITE",
    },
    Card {
        engine: Engine::Vm,
        rect: [16, 308, 328, 84],
        title: "VM",
    },
    Card {
        engine: Engine::Auto,
        rect: [16, 402, 328, 64],
        title: "AUTO",
    },
];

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
    let candidates = [
        home.as_ref()
            .map(|h| h.join("Applications/Agentfone.app/Contents/MacOS/Agentfone")),
        home.as_ref()
            .map(|h| h.join("Applications/Gawai Phone.app/Contents/MacOS/GawaiPreview")),
        Some(PathBuf::from("/usr/local/bin/agentfone-vm")),
    ];
    candidates.into_iter().flatten().find(|p| p.is_file())
}

pub fn vm_ready() -> bool {
    vm_binary().is_some()
}

pub fn framework() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("FRAMEWORK") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let path = data_dir().join("framework.jar");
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
                    scale: 26.,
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
        // CI images may lack a monospace font. Keep the labels readable as blocks.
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
            if value < 28 || metrics.width == 0 {
                continue;
            }
            let px = pen.round() as i32 + metrics.xmin + (i % metrics.width) as i32;
            let py = y as i32 - metrics.ymin - metrics.height as i32 + (i / metrics.width) as i32;
            let shade = if value > 160 { color } else { MUTED };
            put(pixels, px, py, shade);
        }
        pen += metrics.advance_width;
    }
}

fn logo(pixels: &mut [u32], left: usize, top: usize, step: usize) {
    let step = step.max(1);
    for y in (0..crate::logo::SIDE).step_by(step) {
        for x in (0..crate::logo::SIDE).step_by(step) {
            let gray = crate::logo::PIXELS[y * crate::logo::SIDE + x];
            if gray < 24 {
                continue;
            }
            let color = if gray > 180 {
                FG
            } else if gray > 80 {
                0xb0b0b0
            } else {
                0x6a6a6a
            };
            put(
                pixels,
                (left + x / step) as i32,
                (top + y / step) as i32,
                color,
            );
        }
    }
}

fn crt(pixels: &mut [u32], tick: u64) {
    let mut noise = tick.wrapping_mul(6364136223846793005).wrapping_add(1);
    for y in 0..H {
        if y % 3 == 0 {
            for x in 0..W {
                let p = &mut pixels[y * W + x];
                *p = (*p & 0xfefefe) >> 1 | (*p & 0x010101);
            }
        }
        for x in (0..W).step_by(5) {
            noise = noise.wrapping_mul(6364136223846793005).wrapping_add(1);
            if noise >> 61 == 0 {
                pixels[y * W + x] ^= 0x141414;
            }
        }
    }
}

fn card_detail(engine: Engine, vm: bool) -> String {
    match engine {
        Engine::Lite => format!("paling ringan ({LITE_RAM})"),
        Engine::Vm if vm => "Android 17 utuh".into(),
        Engine::Vm => "VM belum terpasang".into(),
        Engine::Auto => "pilih yang tersedia".into(),
    }
}

pub fn paint_picker(
    frame: &mut Frame,
    hover: Option<Engine>,
    remember: bool,
    tick: u64,
) -> Option<()> {
    let font = font();
    let vm = vm_ready();
    frame.pixels.fill(BG);
    logo(&mut frame.pixels, (W - crate::logo::SIDE) / 2, 8, 1);
    text(&mut frame.pixels, font, "AGENTFONE", 108, 176, 18., FG);
    text(&mut frame.pixels, font, "pilih mesin", 124, 196, 12., MUTED);
    for card in CARDS {
        let dim = card.engine == Engine::Vm && !vm;
        let hot = hover == Some(card.engine) && !dim;
        let edge = if hot {
            FG
        } else if dim {
            DIM
        } else {
            MUTED
        };
        let [x, y, w, h] = card.rect;
        fill(&mut frame.pixels, card.rect, RAISE);
        fill(&mut frame.pixels, [x, y, w, 1], edge);
        fill(&mut frame.pixels, [x, y + h - 1, w, 1], edge);
        fill(&mut frame.pixels, [x, y, 1, h], edge);
        fill(&mut frame.pixels, [x + w - 1, y, 1, h], edge);
        if hot {
            text(
                &mut frame.pixels,
                font,
                card.title,
                x + 18,
                y + 32,
                22.,
                0xff4040,
            );
            text(
                &mut frame.pixels,
                font,
                card.title,
                x + 16,
                y + 32,
                22.,
                0x40ffff,
            );
        }
        text(
            &mut frame.pixels,
            font,
            card.title,
            x + 17,
            y + 36,
            22.,
            if dim { DIM } else { FG },
        );
        text(
            &mut frame.pixels,
            font,
            &card_detail(card.engine, vm),
            x + 17,
            y + 58,
            13.,
            if dim { DIM } else { MUTED },
        );
    }
    fill(
        &mut frame.pixels,
        [24, 486, 14, 14],
        if remember { FG } else { BG },
    );
    fill(&mut frame.pixels, [24, 486, 14, 1], FG);
    fill(&mut frame.pixels, [24, 499, 14, 1], FG);
    fill(&mut frame.pixels, [24, 486, 1, 14], FG);
    fill(&mut frame.pixels, [37, 486, 1, 14], FG);
    text(&mut frame.pixels, font, "ingat pilihan", 48, 498, 13., FG);
    crt(&mut frame.pixels, tick);
    frame.damage = Some([0, H]);
    Some(())
}

pub fn paint_home(frame: &mut Frame, apps: &[App], note: &str, tick: u64) -> Option<()> {
    let font = font();
    frame.pixels.fill(BG);
    logo(&mut frame.pixels, 12, 10, 2);
    text(&mut frame.pixels, font, "AGENTFONE", 96, 36, 16., FG);
    text(&mut frame.pixels, font, "LITE", 96, 58, 12., MUTED);
    // Host control on the phone window, above the app list.
    fill(&mut frame.pixels, [214, 16, 130, 28], RAISE);
    fill(&mut frame.pixels, [214, 16, 130, 1], FG);
    fill(&mut frame.pixels, [214, 43, 130, 1], FG);
    fill(&mut frame.pixels, [214, 16, 1, 28], FG);
    fill(&mut frame.pixels, [343, 16, 1, 28], FG);
    text(&mut frame.pixels, font, "Ganti mesin", 226, 36, 12., FG);
    if apps.is_empty() {
        text(
            &mut frame.pixels,
            font,
            "belum ada APK",
            24,
            140,
            14.,
            MUTED,
        );
        text(
            &mut frame.pixels,
            font,
            "agentfone install app.apk",
            24,
            164,
            12.,
            DIM,
        );
    }
    for (i, app) in apps.iter().take(7).enumerate() {
        let y = 96 + i * 68;
        fill(&mut frame.pixels, [16, y, 328, 60], RAISE);
        if let Some(png) = &app.icon {
            blit_png(&mut frame.pixels, png, 28, y + 6, 48);
        } else {
            fill(&mut frame.pixels, [28, y + 6, 48, 48], 0x1a1a1a);
            let mark = app.label.chars().next().unwrap_or('?').to_string();
            text(&mut frame.pixels, font, &mark, 44, y + 38, 20., FG);
        }
        text(&mut frame.pixels, font, &app.label, 88, y + 28, 14., FG);
        text(
            &mut frame.pixels,
            font,
            &app.package,
            88,
            y + 48,
            11.,
            MUTED,
        );
    }
    if !note.is_empty() {
        text(&mut frame.pixels, font, note, 16, 620, 12., MUTED);
    }
    crt(&mut frame.pixels, tick);
    frame.damage = Some([0, H]);
    Some(())
}

pub fn paint_switch(pixels: &mut [u32]) {
    fill(pixels, [248, 4, 108, 20], RAISE);
    text(pixels, font(), "Ganti mesin", 254, 19, 11., FG);
}

pub fn hit_picker(x: usize, y: usize) -> Option<Engine> {
    CARDS
        .into_iter()
        .find(|card| inside(card.rect, x, y))
        .map(|c| c.engine)
}

pub fn hit_remember(x: usize, y: usize) -> bool {
    (24..170).contains(&x) && (482..506).contains(&y)
}

pub fn hit_switch(x: usize, y: usize) -> bool {
    inside([214, 16, 130, 28], x, y)
}

pub fn hit_switch_app(x: usize, y: usize) -> bool {
    inside([248, 4, 108, 20], x, y)
}

pub fn hit_app(apps: usize, x: usize, y: usize) -> Option<usize> {
    (0..apps.min(7)).find(|&i| inside([16, 96 + i * 68, 328, 60], x, y))
}

fn inside(rect: [usize; 4], x: usize, y: usize) -> bool {
    let [rx, ry, w, h] = rect;
    x >= rx && y >= ry && x < rx + w && y < ry + h
}

fn blit_png(pixels: &mut [u32], data: &[u8], x: usize, y: usize, side: usize) {
    let mut decoder = png::Decoder::new(data);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let Ok(mut reader) = decoder.read_info() else {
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

pub fn shot(path: &str) -> Option<()> {
    let mut frame = Frame::new()?;
    paint_picker(&mut frame, None, false, 1)?;
    frame.save(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_hits_the_three_cards_and_the_remember_box() {
        assert_eq!(hit_picker(40, 240), Some(Engine::Lite));
        assert_eq!(hit_picker(40, 330), Some(Engine::Vm));
        assert_eq!(hit_picker(40, 420), Some(Engine::Auto));
        assert!(hit_remember(30, 492));
        assert!(!hit_remember(300, 492));
    }
}
