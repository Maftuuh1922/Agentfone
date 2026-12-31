//! UI native macOS (Cocoa/AppKit lewat FFI, tanpa crate eksternal).
//! Gaya ala iPhone Mirroring: kanvas gelap, bodi ponsel membulat dengan
//! bezel tipis, layar Android berbingkai sudut membulat + Dynamic Island,
//! rel ikon lipat di kanan, dan HUD toast tipis di tengah-bawah.

mod callbacks;
mod controls;
mod objc;

use std::ffi::c_void;
use std::os::raw::{c_long, c_ulong};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use objc::*;

use crate::engine::{Engine, Frame, InputCmd, Sdk, Status};
use crate::grpc::RawFrame;

const MIN_WINDOW_W: f64 = 380.0;
const MIN_WINDOW_H: f64 = 560.0;
/// Jendela transparan tanpa kotak: hanya siluet ponsel + pil ikon melayang.
/// Tinggi 660 pas di layar 1366×768.
const DEFAULT_WINDOW_W: f64 = 430.0;
const DEFAULT_WINDOW_H: f64 = 660.0;
const TOOLBAR_W: f64 = 44.0;
const TOOLBAR_BTN: f64 = 34.0;
const TOOLBAR_GAP_RIGHT: f64 = 12.0;
const TOOLBAR_EDGE: f64 = 4.0;
const TOOLBAR_PAD: f64 = 8.0;
const TOOLBAR_BTN_GAP: f64 = 4.0;
const TOOLBAR_GROUP_EXTRA: f64 = 12.0;
const DOT_SIZE: f64 = 8.0;
const DOT_GAP: f64 = 8.0;
const TOOLS: [(&str, &str, &str); 9] = [
    ("chevron.left", "Kembali  ·  Esc", "goBack:"),
    ("house", "Beranda  ·  ⇧⌘H", "goHome:"),
    ("square.on.square", "Aplikasi terakhir", "goRecents:"),
    ("rotate.right", "Putar layar  ·  ⌘R", "rotateScreen:"),
    ("camera", "Simpan tangkapan layar  ·  ⌘S", "takeScreenshot:"),
    ("location", "Lokasi GPS  ·  ⌘L", "showLocation:"),
    ("slider.horizontal.3", "Pengaturan  ·  ⌘,", "showControls:"),
    ("ellipsis", "Menu lainnya", "showMoreMenu:"),
    ("chevron.right.2", "Lipat navigasi  ·  ⌘B", "toggleBar:"),
];
const TOOLBAR_BUTTONS: usize = TOOLS.len();
fn toolbar_size(folded: bool) -> (f64, f64) {
    if folded {
        (30., 46.)
    } else {
        (TOOLBAR_W, TOOLBAR_H)
    }
}
const TOOLBAR_H: f64 = TOOLBAR_PAD
    + DOT_SIZE
    + DOT_GAP
    + (TOOLBAR_BUTTONS as f64) * TOOLBAR_BTN
    + ((TOOLBAR_BUTTONS - 1) as f64) * TOOLBAR_BTN_GAP
    + 2.0 * TOOLBAR_GROUP_EXTRA
    + TOOLBAR_PAD;
const TOOLBAR_BG: (f64, f64, f64) = (0.075, 0.094, 0.12);

const HUD_W: f64 = 300.0;
const HUD_H: f64 = 22.0;
const HUD_BOTTOM: f64 = 20.0;
/// Ruang transparan di dalam view ponsel untuk bayangan lembut.
const SHADOW_PAD: f64 = 10.0;
const SCREEN_MARGIN: f64 = 8.0;
const FLASH_TICKS: u32 = 150;
/// Lama animasi riak sentuhan setelah jari/mouse dilepas (milidetik).
const RIPPLE_MS: u64 = 300;
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// State global UI (satu instance per proses, main thread).
static mut APP: *mut App = std::ptr::null_mut();

pub(crate) fn app() -> &'static mut App {
    unsafe { &mut *std::ptr::addr_of!(APP).read() }
}

pub struct App {
    nsapp: Id,
    controller: Id,
    window: Id,
    content: Id,
    screen_view: Id,
    toolbar: Id,
    folded: bool,
    panel: controls::Panel,
    hud_label: Id,
    spinner: Id,
    dot_state: u8,

    engine: Engine,

    current_image: CGImageRef,
    last_frame: Option<Arc<Frame>>,
    /// Frame RGBA8888 terbaru dari gRPC (menjaga buffer tetap hidup selama
    /// CGImage mengarah ke sana; tanpa decode PNG).
    current_raw: Option<Arc<RawFrame>>,
    /// Dimensi asli gambar yang ditampilkan (frame mentah/PNG), belum diputar.
    image_dims: (f64, f64),
    /// Ukuran layar logis Android saat ini (mis. 540×960 atau 960×540) dari
    /// engine; menentukan proporsi siluet dan terjemahan sentuhan.
    device_dims: (f64, f64),
    /// Rotasi tampilan host 0..3 (putar gambar CCW 90°×nilai) dari engine.
    display_rot: u8,
    last_seq: u64,
    /// Seq PNG konsol terakhir yang disimpan (untuk ⌘S & fallback, meski gRPC aktif).
    last_png_seq: u64,
    region_w: f64,
    /// Ukuran layar Android di dalam view (poin), tanpa bezel.
    canvas_size: (f64, f64),
    /// Tebal bezel ponsel (poin) di sekeliling layar.
    bezel: f64,

    last_hud: Option<String>,
    last_spinner: Option<bool>,
    flash: Option<(String, u32)>,
    last_notice: u64,
    /// Selama mouse ditahan: titik awal & terakhir (koordinat perangkat) + waktu.
    /// (x0, y0, waktu, x_terakhir, y_terakhir)
    press: Option<(f64, f64, Instant, f64, f64)>,
    /// Geser jendela lewat bezel/pil ikon: (posisi awal di window, asal frame).
    wheel: Wheel,
    window_drag: Option<(CGPoint, CGPoint)>,
    /// Riak visual: posisi ternormalisasi layar (0..1, kiri-atas) + waktu.
    ripple: Option<(f64, f64, Instant)>,
    /// Mode uji: `GAWAI_GUI_CAPTURE=path.png` menyimpan tampilan lalu keluar
    /// setelah `GAWAI_GUI_CAPTURE_TICKS` tick sejak frame Android pertama tiba.
    capture: Option<(String, u32)>,
    selftest: Option<(String, usize, u32)>,
    /// Mode uji tarik (GAWAI_SELFTEST_TOUCH="x0,y0,x1,y1" ternormalisasi):
    /// (x0, y0, x1, y1, langkah, tunggu_tick).
    selftest_touch: Option<(f64, f64, f64, f64, u32, u32)>,
}

// --- Helper AppKit ----------------------------------------------------------

fn set_frame(v: Id, r: CGRect) {
    unsafe { msg1::<(), CGRect>(v, sel("setFrame:"), r) }
}
fn set_frame_origin(v: Id, p: CGPoint) {
    unsafe { msg1::<(), CGPoint>(v, sel("setFrameOrigin:"), p) }
}
fn add_subview(parent: Id, child: Id) {
    unsafe { msg1::<(), Id>(parent, sel("addSubview:"), child) }
}
fn set_text(lbl: Id, text: &str) {
    unsafe { msg1::<(), Id>(lbl, sel("setStringValue:"), nsstring(text)) }
}
fn ns_color(r: u8, g: u8, b: u8) -> Id {
    ns_color_a(r, g, b, 1.0)
}
fn ns_color_a(r: u8, g: u8, b: u8, a: f64) -> Id {
    unsafe {
        msg4(
            class("NSColor"),
            sel("colorWithSRGBRed:green:blue:alpha:"),
            r as f64 / 255.0,
            g as f64 / 255.0,
            b as f64 / 255.0,
            a,
        )
    }
}
fn cg_color(color: Id) -> *mut c_void {
    unsafe { msg0(color, sel("CGColor")) }
}
fn system_font(size: f64, weight: f64) -> Id {
    unsafe {
        msg2(
            class("NSFont"),
            sel("systemFontOfSize:weight:"),
            size,
            weight,
        )
    }
}

unsafe fn make_label(text: &str, size: f64, weight: f64, color: Id) -> Id {
    let tf: Id = msg1(
        class("NSTextField"),
        sel("labelWithString:"),
        nsstring(text),
    );
    msg1::<(), Id>(tf, sel("setFont:"), system_font(size, weight));
    msg1::<(), Id>(tf, sel("setTextColor:"), color);
    tf
}

unsafe fn style_layer(view: Id, radius: f64, bg: Id, border: Id, border_w: f64) {
    msg1::<(), i8>(view, sel("setWantsLayer:"), 1);
    let layer: Id = msg0(view, sel("layer"));
    if layer.is_null() {
        return;
    }
    msg1::<(), f64>(layer, sel("setCornerRadius:"), radius);
    if !bg.is_null() {
        msg1::<(), *mut c_void>(layer, sel("setBackgroundColor:"), cg_color(bg));
    }
    if border_w > 0.0 {
        msg1::<(), f64>(layer, sel("setBorderWidth:"), border_w);
        msg1::<(), *mut c_void>(layer, sel("setBorderColor:"), cg_color(border));
    }
}

unsafe fn nsarray(items: &[&str]) -> Id {
    let arr: Id = msg0(class("NSMutableArray"), sel("array"));
    for item in items {
        msg1::<(), Id>(arr, sel("addObject:"), nsstring(item));
    }
    arr
}

// --- Helper gambar CoreGraphics ---------------------------------------------

fn inset_rect(r: CGRect, d: f64) -> CGRect {
    CGRect::new(
        r.origin.x + d,
        r.origin.y + d,
        (r.size.width - 2.0 * d).max(0.0),
        (r.size.height - 2.0 * d).max(0.0),
    )
}

unsafe fn fill_rounded(
    ctx: CGContextRef,
    rect: CGRect,
    radius: f64,
    r: f64,
    g: f64,
    b: f64,
    a: f64,
) {
    let path = CGPathCreateWithRoundedRect(rect, radius, radius, std::ptr::null());
    if path.is_null() {
        return;
    }
    CGContextSetRGBFillColor(ctx, r, g, b, a);
    CGContextAddPath(ctx, path);
    CGContextFillPath(ctx);
    CGPathRelease(path);
}

#[allow(clippy::too_many_arguments)]
unsafe fn stroke_rounded(
    ctx: CGContextRef,
    rect: CGRect,
    radius: f64,
    r: f64,
    g: f64,
    b: f64,
    a: f64,
    width: f64,
) {
    let path = CGPathCreateWithRoundedRect(rect, radius, radius, std::ptr::null());
    if path.is_null() {
        return;
    }
    CGContextSetRGBStrokeColor(ctx, r, g, b, a);
    CGContextSetLineWidth(ctx, width);
    CGContextAddPath(ctx, path);
    CGContextStrokePath(ctx);
    CGPathRelease(path);
}

unsafe fn fill_ellipse(ctx: CGContextRef, rect: CGRect, r: f64, g: f64, b: f64, a: f64) {
    CGContextSetRGBFillColor(ctx, r, g, b, a);
    CGContextFillEllipseInRect(ctx, rect);
}

unsafe fn stroke_ellipse(
    ctx: CGContextRef,
    rect: CGRect,
    r: f64,
    g: f64,
    b: f64,
    a: f64,
    width: f64,
) {
    CGContextSetRGBStrokeColor(ctx, r, g, b, a);
    CGContextSetLineWidth(ctx, width);
    CGContextStrokeEllipseInRect(ctx, rect);
}

fn toolbar_button_top(index: usize) -> f64 {
    let mut top = TOOLBAR_PAD + DOT_SIZE + DOT_GAP;
    for i in 0..index {
        if i == 3 || i == 6 {
            top += TOOLBAR_GROUP_EXTRA;
        }
        top += TOOLBAR_BTN + TOOLBAR_BTN_GAP;
    }
    if index == 3 || index == 6 {
        top += TOOLBAR_GROUP_EXTRA;
    }
    top
}

extern "C" fn release_pixels(info: *mut c_void, _: *const c_void, _: usize) {
    // Core Graphics may retain the data provider beyond the current UI tick.
    unsafe {
        drop(Arc::from_raw(info.cast::<RawFrame>()));
    }
}

// --- Pemetaan tombol keyboard ----------------------------------------------

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum KeyAction {
    Key(i32),
    Text(String),
}

/// Petakan karakter keyboard macOS ke keyevent Android atau teks.
pub(crate) fn key_action(ch: char) -> Option<KeyAction> {
    match ch as u32 {
        0xF700 => return Some(KeyAction::Key(19)), // panah atas
        0xF701 => return Some(KeyAction::Key(20)), // panah bawah
        0xF702 => return Some(KeyAction::Key(21)), // panah kiri
        0xF703 => return Some(KeyAction::Key(22)), // panah kanan
        _ => {}
    }
    Some(match ch {
        '\r' | '\n' | '\u{3}' => KeyAction::Key(66), // Enter
        '\u{7f}' | '\u{8}' => KeyAction::Key(67),    // Backspace
        '\u{1b}' => KeyAction::Key(4),               // Esc = Kembali
        '\t' => KeyAction::Key(61),                  // Tab
        ' ' => KeyAction::Text(" ".into()),
        c if c.is_ascii_graphic() => KeyAction::Text(c.to_string()),
        _ => return None,
    })
}

// --- Entry point ------------------------------------------------------------

/// Jalankan aplikasi GUI macOS. Memblokir sampai jendela ditutup / Quit.
pub fn run(sdk: Sdk) -> Result<(), String> {
    unsafe {
        let pool: Id = msg0(class("NSAutoreleasePool"), sel("new"));
        let setup = run_setup(sdk);
        msg0::<()>(pool, sel("drain"));
        let nsapp = setup?;
        msg0::<()>(nsapp, sel("run"));
    }
    Ok(())
}

unsafe fn run_setup(sdk: Sdk) -> Result<Id, String> {
    callbacks::register_classes();

    let nsapp: Id = msg0(class("NSApplication"), sel("sharedApplication"));
    if nsapp.is_null() {
        return Err("AppKit tidak tersedia".into());
    }
    let _: i8 = msg1(nsapp, sel("setActivationPolicy:"), NS_ACTIVATION_REGULAR);
    let dark: Id = msg1(
        class("NSAppearance"),
        sel("appearanceNamed:"),
        nsstring("NSAppearanceNameDarkAqua"),
    );
    if !dark.is_null() {
        msg1::<(), Id>(nsapp, sel("setAppearance:"), dark);
    }

    let controller: Id = msg0(msg0(class("ArController"), sel("alloc")), sel("init"));
    // Delegasi tingkat aplikasi: keluar saat jendela ditutup + matikan emulator.
    msg1::<(), Id>(nsapp, sel("setDelegate:"), controller);

    let col_text = ns_color(236, 244, 238);
    let col_hud_bg = ns_color_a(0, 0, 0, 0.78);
    let col_hud_border = ns_color_a(255, 255, 255, 0.16);

    // Ukuran awal menyesuaikan area layar yang benar-benar terlihat (tanpa
    // tertutup menu bar / Dock), lalu ponsel diskalakan proporsional oleh layout.
    let (win_w, win_h, win_x, win_y) = {
        let screen: Id = msg0(class("NSScreen"), sel("mainScreen"));
        if screen.is_null() {
            (DEFAULT_WINDOW_W, DEFAULT_WINDOW_H, f64::NAN, f64::NAN)
        } else {
            let vf = msg_rect(screen, sel("visibleFrame"));
            let w = DEFAULT_WINDOW_W.min((vf.size.width - 24.0).max(MIN_WINDOW_W));
            let h = DEFAULT_WINDOW_H.min((vf.size.height - 12.0).max(MIN_WINDOW_H));
            let x = vf.origin.x + ((vf.size.width - w) / 2.0).floor();
            let y = vf.origin.y + ((vf.size.height - h) / 2.0).floor();
            (w, h, x, y)
        }
    };

    // Jendela transparan tanpa kotak/title bar terlihat: yang tampak hanya
    // siluet ponsel (digambar sendiri) + pil ikon melayang di kanan.
    let style = NS_WINDOW_STYLE_TITLED
        | NS_WINDOW_STYLE_CLOSABLE
        | NS_WINDOW_STYLE_MINIATURIZABLE
        | NS_WINDOW_STYLE_RESIZABLE
        | NS_WINDOW_STYLE_FULL_SIZE_CONTENT_VIEW;
    let window: Id = msg4(
        msg0(class("NSWindow"), sel("alloc")),
        sel("initWithContentRect:styleMask:backing:defer:"),
        CGRect::new(0.0, 0.0, win_w, win_h),
        style,
        NS_BACKING_BUFFERED,
        0i8,
    );
    msg1::<(), i8>(window, sel("setReleasedWhenClosed:"), 0);
    if !dark.is_null() {
        msg1::<(), Id>(window, sel("setAppearance:"), dark);
    }
    msg1::<(), i8>(window, sel("setOpaque:"), 0);
    msg1::<(), Id>(
        window,
        sel("setBackgroundColor:"),
        msg0(class("NSColor"), sel("clearColor")),
    );
    msg1::<(), i8>(window, sel("setHasShadow:"), 0);
    // Jangan jadikan seluruh latar jendela pegangan geser: drag di layar Android
    // harus sampai ke emulator, bukan menggeser jendela. Jendela tetap bisa
    // dipindah lewat bezel ponsel atau bagian kosong pil ikon.
    msg1::<(), i8>(window, sel("setMovableByWindowBackground:"), 0);
    msg1::<(), i8>(window, sel("setTitlebarAppearsTransparent:"), 1);
    msg1::<(), c_long>(window, sel("setTitleVisibility:"), NS_WINDOW_TITLE_HIDDEN);
    // Sembunyikan tombol lampu lalu lintas agar tidak ada kotak/title bar.
    for kind in 0..3usize {
        let b: Id = msg1(window, sel("standardWindowButton:"), kind as c_ulong);
        if !b.is_null() {
            msg1::<(), i8>(b, sel("setHidden:"), 1);
        }
    }
    msg1::<(), Id>(window, sel("setDelegate:"), controller);
    msg1::<(), CGSize>(
        window,
        sel("setContentMinSize:"),
        CGSize {
            width: MIN_WINDOW_W,
            height: MIN_WINDOW_H,
        },
    );
    let content: Id = msg0(window, sel("contentView"));
    msg1::<(), i8>(content, sel("setWantsLayer:"), 1);
    {
        let layer: Id = msg0(content, sel("layer"));
        if !layer.is_null() {
            msg1::<(), i8>(layer, sel("setOpaque:"), 0);
        }
    }

    // Bodi ponsel + layar Android: digambar sendiri di drawRect (bezel
    // membulat, layar ter-clip sudut membulat, riak sentuhan).
    let screen_view: Id = msg1(
        msg0(class("ArScreenView"), sel("alloc")),
        sel("initWithFrame:"),
        CGRect::new(0.0, 0.0, 330.0, 580.0),
    );
    msg1::<(), i8>(screen_view, sel("setWantsLayer:"), 1);
    add_subview(content, screen_view);

    // Pil ikon putih melayang (bukan rel kotak) di sisi kanan ponsel.
    // Native buttons provide labels, tooltips and keyboard accessibility.
    let toolbar: Id = msg1(
        msg0(class("ArToolbarView"), sel("alloc")),
        sel("initWithFrame:"),
        CGRect::new(0.0, 0.0, TOOLBAR_W, TOOLBAR_H),
    );
    msg1::<(), i8>(toolbar, sel("setWantsLayer:"), 1);
    add_subview(content, toolbar);

    // Toast HUD (tersembunyi saat Android berjalan normal).
    let hud_font: Id = msg2(
        class("NSFont"),
        sel("monospacedSystemFontOfSize:weight:"),
        11.5,
        NS_FONT_WEIGHT_MEDIUM,
    );
    let hud_label = make_label("", 11.5, NS_FONT_WEIGHT_MEDIUM, col_text);
    msg1::<(), Id>(hud_label, sel("setFont:"), hud_font);
    msg1::<(), c_long>(hud_label, sel("setAlignment:"), NS_TEXT_ALIGN_CENTER);
    style_layer(hud_label, HUD_H / 2.0, col_hud_bg, col_hud_border, 1.0);
    msg1::<(), i8>(hud_label, sel("setHidden:"), 1);
    add_subview(content, hud_label);

    // Indikator tunggu saat emulator dinyalakan.
    let spinner: Id = msg1(
        msg0(class("NSProgressIndicator"), sel("alloc")),
        sel("initWithFrame:"),
        CGRect::new(0.0, 0.0, 24.0, 24.0),
    );
    msg1::<(), c_ulong>(spinner, sel("setStyle:"), 1); // spinning
    msg1::<(), i8>(spinner, sel("setIndeterminate:"), 1);
    msg1::<(), c_ulong>(spinner, sel("setControlSize:"), 0); // regular
    msg1::<(), i8>(spinner, sel("setDisplayedWhenStopped:"), 0);
    add_subview(content, spinner);

    let engine = Engine::start(sdk);
    let capture = std::env::var("GAWAI_GUI_CAPTURE").ok().map(|path| {
        let ticks = std::env::var("GAWAI_GUI_CAPTURE_TICKS")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(24);
        (path, ticks.max(1))
    });
    let boxed = Box::new(App {
        nsapp,
        controller,
        window,
        content,
        screen_view,
        toolbar,
        folded: controls::read_pref("CollapsedRail") == 1,
        panel: controls::Panel::default(),
        hud_label,
        spinner,
        dot_state: 0,
        engine,
        current_image: std::ptr::null_mut(),
        last_frame: None,
        current_raw: None,
        image_dims: (0.0, 0.0),
        device_dims: (540.0, 960.0),
        display_rot: 0,
        last_seq: 0,
        last_png_seq: 0,
        region_w: DEFAULT_WINDOW_W - TOOLBAR_W,
        canvas_size: (314.0, 558.0),
        bezel: 9.7,
        last_hud: None,
        last_spinner: None,
        flash: None,
        last_notice: 0,
        press: None,
        wheel: Wheel::default(),
        window_drag: None,
        ripple: None,
        capture,
        selftest: std::env::var("GAWAI_SELFTEST").ok().map(|s| (s, 0, 150)),
        selftest_touch: std::env::var("GAWAI_SELFTEST_TOUCH").ok().and_then(|v| {
            let n: Vec<f64> = v.split(',').filter_map(|p| p.trim().parse().ok()).collect();
            (n.len() == 4).then(|| (n[0], n[1], n[2], n[3], 0, 45))
        }),
    });
    std::ptr::addr_of_mut!(APP).write(Box::into_raw(boxed));
    let app = app();

    app.restore_quality();
    app.install_tools();
    build_menu(app);
    app.update_title();
    app.layout_now();
    app.invalidate();
    app.refresh_dynamic(&Status::Starting("Menyiapkan Android…".into()));

    // Timer 60 Hz di common modes agar tampilan tetap segar saat menu/dialog terbuka.
    let timer: Id = msg5(
        class("NSTimer"),
        sel("timerWithTimeInterval:target:selector:userInfo:repeats:"),
        1.0 / 60.0,
        app.controller,
        sel("tick:"),
        std::ptr::null_mut::<c_void>(),
        1i8,
    );
    let runloop: Id = msg0(class("NSRunLoop"), sel("mainRunLoop"));
    msg2::<(), Id, Id>(
        runloop,
        sel("addTimer:forMode:"),
        timer,
        nsstring("kCFRunLoopCommonModes"),
    );

    msg0::<()>(nsapp, sel("finishLaunching"));
    if win_x.is_finite() && win_y.is_finite() {
        msg1::<(), CGPoint>(
            window,
            sel("setFrameOrigin:"),
            CGPoint { x: win_x, y: win_y },
        );
    } else {
        msg0::<()>(window, sel("center"));
    }
    msg1::<(), Id>(
        window,
        sel("makeKeyAndOrderFront:"),
        std::ptr::null_mut::<c_void>(),
    );
    app.focus_screen();
    msg1::<(), i8>(nsapp, sel("activateIgnoringOtherApps:"), 1);
    Ok(nsapp)
}

// --- Menu bar ---------------------------------------------------------------

unsafe fn add_submenu(main_menu: Id, title: &str) -> (Id, Id) {
    let item: Id = msg0(msg0(class("NSMenuItem"), sel("alloc")), sel("init"));
    let submenu: Id = msg0(msg0(class("NSMenu"), sel("alloc")), sel("init"));
    msg1::<(), Id>(submenu, sel("setTitle:"), nsstring(title));
    msg1::<(), Id>(item, sel("setSubmenu:"), submenu);
    msg1::<(), Id>(main_menu, sel("addItem:"), item);
    (item, submenu)
}

unsafe fn add_menu_item(
    menu: Id,
    title: &str,
    action: Sel,
    key: &str,
    target: Id,
    modifiers: c_ulong,
) -> Id {
    let item: Id = msg3(
        menu,
        sel("addItemWithTitle:action:keyEquivalent:"),
        nsstring(title),
        action,
        nsstring(key),
    );
    if !target.is_null() {
        msg1::<(), Id>(item, sel("setTarget:"), target);
    }
    if !key.is_empty() {
        msg1::<(), c_ulong>(item, sel("setKeyEquivalentModifierMask:"), modifiers);
    }
    item
}

unsafe fn add_separator(menu: Id) {
    let sep: Id = msg0(class("NSMenuItem"), sel("separatorItem"));
    msg1::<(), Id>(menu, sel("addItem:"), sep);
}

unsafe fn build_menu(app: &App) {
    let nsapp = app.nsapp;
    let ctrl = app.controller;
    let none = std::ptr::null_mut::<c_void>();
    let main_menu: Id = msg0(msg0(class("NSMenu"), sel("alloc")), sel("init"));

    let (_, app_menu) = add_submenu(main_menu, "Gawai");
    add_menu_item(
        app_menu,
        "Pengaturan…",
        sel("showControls:"),
        ",",
        ctrl,
        NS_MOD_COMMAND,
    );
    add_menu_item(
        app_menu,
        "Tentang Gawai",
        sel("showAbout:"),
        "",
        ctrl,
        NS_MOD_COMMAND,
    );
    add_separator(app_menu);
    add_menu_item(
        app_menu,
        "Sembunyikan Gawai",
        sel("hide:"),
        "h",
        none,
        NS_MOD_COMMAND,
    );
    add_menu_item(
        app_menu,
        "Sembunyikan Lainnya",
        sel("hideOtherApplications:"),
        "h",
        none,
        NS_MOD_COMMAND | NS_MOD_OPTION,
    );
    add_menu_item(
        app_menu,
        "Tampilkan Semua",
        sel("unhideAllApplications:"),
        "",
        none,
        NS_MOD_COMMAND,
    );
    add_separator(app_menu);
    add_menu_item(
        app_menu,
        "Keluar Gawai",
        sel("terminate:"),
        "q",
        none,
        NS_MOD_COMMAND,
    );

    let (_, edit) = add_submenu(main_menu, "Edit");
    for (name, action, key) in [
        ("Potong", "cut:", "x"),
        ("Salin", "copy:", "c"),
        ("Tempel", "paste:", "v"),
        ("Pilih Semua", "selectAll:", "a"),
    ] {
        add_menu_item(edit, name, sel(action), key, none, NS_MOD_COMMAND);
    }
    let (_, dev_menu) = add_submenu(main_menu, "Perangkat");
    add_menu_item(
        dev_menu,
        "Lokasi GPS…",
        sel("showLocation:"),
        "l",
        ctrl,
        NS_MOD_COMMAND,
    );
    add_menu_item(
        dev_menu,
        "Buka / lipat navigasi",
        sel("toggleBar:"),
        "b",
        ctrl,
        NS_MOD_COMMAND,
    );
    add_menu_item(dev_menu, "Bangunkan layar", sel("wakeDevice:"), "", ctrl, 0);
    add_separator(dev_menu);
    add_menu_item(
        dev_menu,
        "Home",
        sel("goHome:"),
        "h",
        ctrl,
        NS_MOD_COMMAND | NS_MOD_SHIFT,
    );
    add_menu_item(
        dev_menu,
        "Kembali",
        sel("goBack:"),
        "[",
        ctrl,
        NS_MOD_COMMAND,
    );
    add_menu_item(
        dev_menu,
        "Aplikasi Terakhir",
        sel("goRecents:"),
        "",
        ctrl,
        NS_MOD_COMMAND,
    );
    add_separator(dev_menu);
    add_menu_item(
        dev_menu,
        "Putar Layar",
        sel("rotateScreen:"),
        "r",
        ctrl,
        NS_MOD_COMMAND,
    );

    let (_, file_menu) = add_submenu(main_menu, "Berkas");
    add_menu_item(
        file_menu,
        "Simpan Screenshot PNG…",
        sel("takeScreenshot:"),
        "s",
        ctrl,
        NS_MOD_COMMAND,
    );

    let (_, win_menu) = add_submenu(main_menu, "Jendela");
    add_menu_item(
        win_menu,
        "Kecilkan",
        sel("performMiniaturize:"),
        "m",
        none,
        NS_MOD_COMMAND,
    );
    add_menu_item(
        win_menu,
        "Perbesar",
        sel("performZoom:"),
        "",
        none,
        NS_MOD_COMMAND,
    );
    add_separator(win_menu);
    add_menu_item(
        win_menu,
        "Bawa Semua ke Depan",
        sel("arrangeInFront:"),
        "",
        none,
        NS_MOD_COMMAND,
    );

    let (_, help_menu) = add_submenu(main_menu, "Bantuan");
    add_menu_item(
        help_menu,
        "Kontrol Keyboard…",
        sel("showHelp:"),
        "/",
        ctrl,
        NS_MOD_COMMAND,
    );
    add_menu_item(
        help_menu,
        "Tentang Gawai",
        sel("showAbout:"),
        "",
        ctrl,
        NS_MOD_COMMAND,
    );

    msg1::<(), Id>(nsapp, sel("setMainMenu:"), main_menu);
    msg1::<(), Id>(nsapp, sel("setWindowsMenu:"), win_menu);
    msg1::<(), Id>(nsapp, sel("setHelpMenu:"), help_menu);
}

// --- Implementasi App -------------------------------------------------------

#[derive(Default)]
struct Wheel {
    pending: f64,
    active: Option<(i32, i32, Instant)>,
}

impl Wheel {
    fn end(&mut self) -> Option<InputCmd> {
        self.pending = 0.0;
        self.active.take().map(|(x, y, _)| InputCmd::TouchUp(x, y))
    }

    fn push(&mut self, delta: f64, precise: bool, x: i32, h: i32) -> Vec<InputCmd> {
        let mut out = Vec::new();
        self.pending += delta * if precise { 1.0 } else { 48.0 };
        // Filter tiny trackpad jitter before starting a real touch.
        let threshold = if self.active.is_some() { 1.0 } else { 16.0 };
        if self.pending.abs() < threshold || h < 100 {
            return out;
        }
        let dy = self.pending.round().clamp(-0.5 * h as f64, 0.5 * h as f64) as i32;
        self.pending = 0.0;
        let now = Instant::now();
        if self
            .active
            .is_some_and(|(_, y, _)| !(h / 12..h - h / 12).contains(&(y + dy)))
        {
            out.extend(self.end());
        }
        let (x, y, _) = self.active.unwrap_or_else(|| {
            let y = if dy < 0 { h * 3 / 4 } else { h / 4 };
            out.push(InputCmd::TouchDown(x, y));
            (x, y, now)
        });
        self.active = Some((x, y + dy, now));
        out.push(InputCmd::TouchMove(x, y + dy));
        out
    }
}

impl App {
    fn finish_scroll(&mut self) {
        if let Some(cmd) = self.wheel.end() {
            self.engine.send(cmd);
        }
    }

    pub(crate) fn scroll(&mut self, view: Id, event: Id) {
        if self.press.is_some() || self.window_drag.is_some() {
            return;
        }
        let Some((x, _, _, _)) = self.device_point(view, event) else {
            return;
        };
        let dy = unsafe { msg0::<f64>(event, sel("scrollingDeltaY")) };
        let precise = unsafe { msg0::<i8>(event, sel("hasPreciseScrollingDeltas")) != 0 };
        let scale = self.device_dims.1 / self.canvas_size.1.max(1.0);
        for cmd in self
            .wheel
            .push(dy * scale, precise, x as i32, self.device_dims.1 as i32)
        {
            self.engine.send(cmd);
        }
    }

    pub(crate) fn update_title(&self) {
        let title = format!("Gawai — {}", self.engine.sdk.avd);
        unsafe {
            msg1::<(), Id>(self.window, sel("setTitle:"), nsstring(&title));
        }
    }

    pub(crate) fn focus_screen(&self) {
        unsafe {
            let _: i8 = msg1(self.window, sel("makeFirstResponder:"), self.screen_view);
        }
    }

    pub(crate) fn invalidate(&mut self) {
        unsafe {
            msg1::<(), i8>(self.screen_view, sel("setNeedsDisplay:"), 1);
        }
    }

    /// Tata letak manual: layar Android di tengah area kiri (rasio tetap,
    /// ikut ukuran frame: portrait 9:16 atau landscape 16:9), rel ikon di kanan.
    pub(crate) fn layout_now(&mut self) {
        unsafe {
            let bounds = msg_rect(self.content, sel("bounds"));
            let w = bounds.size.width;
            let h = bounds.size.height;

            // Pil ikon melayang di kanan, tinggi tetap, berada di tengah vertikal.
            let (tw, th) = toolbar_size(self.folded);
            let toolbar_x = (w - tw - if self.folded { 4. } else { TOOLBAR_GAP_RIGHT }).max(0.);
            let toolbar_y = ((h - th) / 2.0).floor().max(8.0);
            set_frame(self.toolbar, CGRect::new(toolbar_x, toolbar_y, tw, th));
            let region_w = (toolbar_x - TOOLBAR_EDGE).max(0.0);
            self.region_w = region_w;

            // Ponsel: siluet + bezel + bayangan, tanpa latar kotak. Proporsi
            // mengikuti ukuran layar logis Android (potret 540×960 / lanskap
            // 960×540) supaya ponsel selalu utuh dan tidak pernah terpotong.
            let (iw, ih) = if self.device_dims.0 > 0.0 && self.device_dims.1 > 0.0 {
                self.device_dims
            } else {
                (540.0, 960.0)
            };
            let avail_w = (region_w - 2.0 * SCREEN_MARGIN - 2.0 * SHADOW_PAD).max(40.0);
            let avail_h = (h - 2.0 * SCREEN_MARGIN - 2.0 * SHADOW_PAD).max(40.0);
            let bz = (avail_w * 0.030).clamp(9.0, 16.0);
            let inner_w = (avail_w - 2.0 * bz).max(20.0);
            let inner_h = (avail_h - 2.0 * bz).max(20.0);
            let scale = (inner_w / iw).min(inner_h / ih);
            let sw = (iw * scale).floor().max(1.0);
            let sh = (ih * scale).floor().max(1.0);
            let dw = sw + 2.0 * bz;
            let dh = sh + 2.0 * bz;
            let vw = dw + 2.0 * SHADOW_PAD;
            let vh = dh + 2.0 * SHADOW_PAD;
            let dx = ((region_w - vw) / 2.0).floor().max(0.0);
            let dy = ((h - vh) / 2.0).floor().max(0.0);
            set_frame(self.screen_view, CGRect::new(dx, dy, vw, vh));
            self.canvas_size = (sw, sh);
            self.bezel = bz;

            // Spinner di tengah layar ponsel.
            let cx = dx + SHADOW_PAD + bz + sw / 2.0;
            let cy = dy + SHADOW_PAD + bz + sh / 2.0;
            set_frame(
                self.spinner,
                CGRect::new((cx - 12.0).floor(), (cy - 12.0).floor(), 24.0, 24.0),
            );

            // Toast HUD di tengah-bawah area ponsel.
            let hud_w = HUD_W.min((region_w - 24.0).max(80.0));
            let hud_x = ((region_w - hud_w) / 2.0).floor().max(0.0);
            set_frame(self.hud_label, CGRect::new(hud_x, HUD_BOTTOM, hud_w, HUD_H));
            msg1::<(), i8>(self.screen_view, sel("setNeedsDisplay:"), 1);
        }
    }

    pub(crate) fn draw_toolbar(&mut self, ctx: CGContextRef) {
        unsafe {
            let b = msg_rect(self.toolbar, sel("bounds"));
            let w = b.size.width;
            let h = b.size.height;
            let pill = CGRect::new(1.0, 1.0, w - 2.0, h - 2.0);
            let radius = (w - 2.0) / 2.0;

            // Bayangan tipis di bawah pil (masih di dalam batas view).
            fill_rounded(
                ctx,
                CGRect::new(1.5, 0.0, w - 3.0, h - 2.0),
                radius,
                0.0,
                0.0,
                0.0,
                0.10,
            );
            fill_rounded(
                ctx,
                pill,
                radius,
                TOOLBAR_BG.0,
                TOOLBAR_BG.1,
                TOOLBAR_BG.2,
                0.98,
            );
            stroke_rounded(
                ctx,
                inset_rect(pill, 0.5),
                (radius - 0.5).max(1.0),
                0.24,
                0.29,
                0.35,
                0.9,
                1.0,
            );

            if self.folded {
                return;
            }
            for idx in [3, 6] {
                let y = h - toolbar_button_top(idx) + 8.;
                fill_rounded(
                    ctx,
                    CGRect::new(11., y, w - 22., 1.),
                    0.5,
                    0.25,
                    0.3,
                    0.35,
                    1.,
                );
            }
            // Lampu status: kuning = menyiapkan, hijau = aktif, merah = galat.
            let (dr, dg, db) = match self.dot_state {
                1 => (0.84, 0.65, 0.27),
                3 => (0.78, 0.28, 0.24),
                _ => (0.08, 0.59, 0.35),
            };
            let dot = CGRect::new(
                (w - DOT_SIZE) / 2.0,
                h - TOOLBAR_PAD - DOT_SIZE,
                DOT_SIZE,
                DOT_SIZE,
            );
            fill_ellipse(ctx, dot, dr, dg, db, 1.0);
        }
    }
    pub(crate) fn toolbar_clicked(&mut self, _view: Id, event: Id) {
        if self.folded {
            self.toggle_bar()
        } else {
            self.begin_window_drag(event)
        }
    }

    /// Gambar bodi ponsel ala iPhone (bezel membulat, layar ter-clip sudut
    /// membulat, Dynamic Island, home indicator, riak sentuhan) beserta
    /// frame Android (CGImage hasil dekode ImageIO).
    pub(crate) fn draw_screen(&mut self, ctx: CGContextRef) {
        unsafe {
            let bz = self.bezel;
            let (sw, sh) = self.canvas_size;
            let dw = sw + 2.0 * bz;
            let dh = sh + 2.0 * bz;
            let outer_r = bz + 9.0;
            let inner_r = (outer_r - bz * 0.9).max(8.0);
            let ox = SHADOW_PAD;
            let oy = SHADOW_PAD;

            CGContextSaveGState(ctx);

            // 1. Bayangan lembut di belakang bodi ponsel (di dalam ruang transparan).
            for (i, a) in [(8.0, 0.045), (5.0, 0.06), (2.5, 0.075), (1.0, 0.09)] {
                let r = CGRect::new(
                    ox - i + 0.5,
                    oy - i - 1.5,
                    (dw + 2.0 * i - 1.0).max(1.0),
                    (dh + 2.0 * i).max(1.0),
                );
                fill_rounded(ctx, r, outer_r + i * 0.6, 0.0, 0.0, 0.0, a);
            }

            // 2. Bodi bezel gelap dengan kilau tepi tipis.
            let body = CGRect::new(ox, oy, dw, dh);
            fill_rounded(ctx, body, outer_r, 0.075, 0.082, 0.098, 1.0);
            stroke_rounded(
                ctx,
                inset_rect(body, 0.8),
                (outer_r - 0.6).max(1.0),
                0.66,
                0.70,
                0.78,
                0.42,
                1.2,
            );
            stroke_rounded(
                ctx,
                inset_rect(body, 2.2),
                (outer_r - 2.0).max(1.0),
                1.0,
                1.0,
                1.0,
                0.05,
                1.0,
            );

            // 3. Tombol samping: volume (kiri) dan power (kanan).
            let btn = (0.18, 0.19, 0.215, 1.0);
            fill_rounded(
                ctx,
                CGRect::new(ox + 0.2, oy + dh * 0.74, 2.2, 13.0),
                1.1,
                btn.0,
                btn.1,
                btn.2,
                btn.3,
            );
            fill_rounded(
                ctx,
                CGRect::new(ox + 0.2, oy + dh * 0.74 - 20.0, 2.2, 32.0),
                1.1,
                btn.0,
                btn.1,
                btn.2,
                btn.3,
            );
            fill_rounded(
                ctx,
                CGRect::new(ox + 0.2, oy + dh * 0.74 - 58.0, 2.2, 32.0),
                1.1,
                btn.0,
                btn.1,
                btn.2,
                btn.3,
            );
            fill_rounded(
                ctx,
                CGRect::new(ox + dw - 2.4, oy + dh - 0.30 * dh, 2.2, 46.0),
                1.1,
                btn.0,
                btn.1,
                btn.2,
                btn.3,
            );

            // 4. Layar Android, dipotong dengan sudut membulat.
            let screen = CGRect::new(ox + bz, oy + bz, sw, sh);
            let clip = CGPathCreateWithRoundedRect(screen, inner_r, inner_r, std::ptr::null());
            CGContextSaveGState(ctx);
            if !clip.is_null() {
                CGContextAddPath(ctx, clip);
                CGContextClip(ctx);
            }
            CGContextSetRGBFillColor(ctx, 0.015, 0.017, 0.022, 1.0);
            CGContextFillRect(ctx, screen);
            if !self.current_image.is_null() {
                CGContextSetInterpolationQuality(ctx, 3); // medium: halus, tetap ringan
                let rot = self.display_rot & 3;
                if rot == 0 {
                    CGContextDrawImage(ctx, screen, self.current_image);
                } else {
                    // Putar frame mentah 90°×rot berlawanan arah jarum jam
                    // (ruang CG y-up: sudut positif = CCW) agar tampil tegak.
                    let angle = rot as f64 * std::f64::consts::FRAC_PI_2;
                    let cx = screen.origin.x + screen.size.width / 2.0;
                    let cy = screen.origin.y + screen.size.height / 2.0;
                    let (dw, dh) = if rot % 2 == 1 {
                        (screen.size.height, screen.size.width)
                    } else {
                        (screen.size.width, screen.size.height)
                    };
                    CGContextSaveGState(ctx);
                    CGContextTranslateCTM(ctx, cx, cy);
                    CGContextRotateCTM(ctx, angle);
                    CGContextDrawImage(
                        ctx,
                        CGRect::new(-dw / 2.0, -dh / 2.0, dw, dh),
                        self.current_image,
                    );
                    CGContextRestoreGState(ctx);
                }
            }

            if let Some((nx, ny, t0)) = self.ripple {
                let age = t0.elapsed().as_secs_f64();
                let held = self.press.is_some();
                let (radius, fill_a, stroke_a) = if held {
                    let p = (age / 0.45).min(1.0);
                    (13.0 + 5.0 * p, 0.16, 0.55)
                } else {
                    let p = (age / (RIPPLE_MS as f64 / 1000.0)).min(1.0);
                    (17.0 + 24.0 * p, 0.16 * (1.0 - p), 0.5 * (1.0 - p))
                };
                if fill_a > 0.001 || stroke_a > 0.001 {
                    let cx = ox + bz + nx.clamp(0.0, 1.0) * sw;
                    let cy = oy + bz + (1.0 - ny.clamp(0.0, 1.0)) * sh;
                    let circle = CGRect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0);
                    if fill_a > 0.001 {
                        fill_ellipse(ctx, circle, 1.0, 1.0, 1.0, fill_a);
                    }
                    if stroke_a > 0.001 {
                        stroke_ellipse(ctx, circle, 1.0, 1.0, 1.0, stroke_a, 1.6);
                    }
                }
            }

            CGContextRestoreGState(ctx);
            if !clip.is_null() {
                CGPathRelease(clip);
            }
            CGContextRestoreGState(ctx);
        }
    }

    fn apply_frame(&mut self, frame: &Arc<Frame>) {
        let image = unsafe {
            let data = CFDataCreate(
                std::ptr::null(),
                frame.png.as_ptr(),
                frame.png.len() as isize,
            );
            if data.is_null() {
                return;
            }
            let src = CGImageSourceCreateWithData(data, std::ptr::null());
            let image = if src.is_null() {
                std::ptr::null_mut()
            } else {
                CGImageSourceCreateImageAtIndex(src, 0, std::ptr::null())
            };
            if !src.is_null() {
                CFRelease(src as *const c_void);
            }
            CFRelease(data as *const c_void);
            image
        };
        if image.is_null() {
            return;
        }
        unsafe {
            if !self.current_image.is_null() {
                CGImageRelease(self.current_image);
            }
        }
        self.current_image = image;
        self.image_dims = (frame.width as f64, frame.height as f64);
        self.last_frame = Some(frame.clone());
        self.last_png_seq = frame.seq;
        self.last_seq = frame.seq;
        self.invalidate();
    }

    /// Terapkan frame RGBA8888 langsung dari gRPC ke CGImage — tanpa encode/
    /// decode PNG, tanpa ImageIO. Byte emulator: B,G,R,A dari atas ke bawah,
    /// cocok dengan `kCGBitmapByteOrder32Little | kCGImageAlphaNoneSkipFirst`.
    fn apply_raw_frame(&mut self, raw: &Arc<RawFrame>) {
        const BGRA_BITMAP: u32 = (2 << 12) | 6;
        let image = unsafe {
            let space = CGColorSpaceCreateDeviceRGB();
            let owner = Arc::into_raw(Arc::clone(raw)) as *mut c_void;
            let provider = CGDataProviderCreateWithData(
                owner,
                raw.bgra.as_ptr() as *const c_void,
                raw.bgra.len(),
                Some(release_pixels),
            );
            if provider.is_null() {
                release_pixels(owner, std::ptr::null(), 0);
            }
            let image = if space.is_null() || provider.is_null() {
                std::ptr::null_mut()
            } else {
                CGImageCreate(
                    raw.width as usize,
                    raw.height as usize,
                    8,
                    32,
                    (raw.width as usize) * 4,
                    space,
                    BGRA_BITMAP,
                    provider,
                    std::ptr::null(),
                    true,
                    0,
                )
            };
            if !provider.is_null() {
                CGDataProviderRelease(provider);
            }
            if !space.is_null() {
                CGColorSpaceRelease(space);
            }
            image
        };
        if image.is_null() {
            return;
        }
        unsafe {
            if !self.current_image.is_null() {
                CGImageRelease(self.current_image);
            }
        }
        self.current_image = image;
        // CGImage lama sudah dilepas, jadi aman membuang buffer lama.
        self.current_raw = Some(raw.clone());
        self.image_dims = (raw.width as f64, raw.height as f64);
        self.last_seq = raw.seq.max(1);
        self.invalidate();
    }

    /// Satu tick timer 60 Hz: ambil frame terbaru dari engine, dekode bila
    /// berubah, dan perbarui HUD/spinner.
    pub(crate) fn on_tick(&mut self) {
        self.panel.poll();
        self.update_stats();
        if self
            .wheel
            .active
            .is_some_and(|(_, _, t)| t.elapsed() >= Duration::from_millis(85))
        {
            self.finish_scroll();
        }
        let (status, frame, raw, grpc_active, notice, display_rot, logical) = {
            let s = self.engine.shared.lock().unwrap_or_else(|e| e.into_inner());
            (
                s.status.clone(),
                s.frame.clone(),
                s.raw_frame.clone(),
                s.grpc_active,
                s.notice.clone(),
                s.display_rot,
                (s.logical_w as f64, s.logical_h as f64),
            )
        };
        if let Some((seq, msg)) = notice {
            if seq != self.last_notice {
                self.last_notice = seq;
                self.set_flash(msg);
            }
        }
        // Orientasi/ukuran logis berubah (putar layar atau aplikasi memaksa
        // lanskap): sesuaikan rotasi gambar & proporsi siluet ponsel.
        let logical = if logical.0 > 0.0 && logical.1 > 0.0 {
            logical
        } else {
            (540.0, 960.0)
        };
        if logical != self.device_dims || display_rot != self.display_rot {
            self.device_dims = logical;
            self.display_rot = display_rot & 3;
            self.layout_now();
            self.invalidate();
        }
        // PNG konsol tetap disimpan untuk ⌘S / MCP walau tampilan memakai gRPC.
        // Sepanjang gRPC aktif, PNG tidak dipakai menggambar (kecuali raw belum ada).
        let use_png = !grpc_active || raw.is_none();
        if let Some(f) = frame {
            if f.seq != self.last_png_seq {
                self.last_frame = Some(f.clone());
                self.last_png_seq = f.seq;
                if use_png {
                    self.apply_frame(&f);
                }
            }
        }
        if grpc_active {
            if let Some(r) = raw {
                let fresh = self
                    .current_raw
                    .as_ref()
                    .map(|c| !Arc::ptr_eq(c, &r))
                    .unwrap_or(true);
                if fresh {
                    self.apply_raw_frame(&r);
                }
            }
        }
        // AppKit delivers mouseUp outside the view. Resigning key cancels
        // the gesture. Global button state is unreliable for posted events.
        if self.window_drag.is_some() {
            let buttons = unsafe { msg0::<c_ulong>(class("NSEvent"), sel("pressedMouseButtons")) };
            if buttons & 1 == 0 {
                self.window_drag = None;
            }
        }
        let selftest_step = if let Some((text, idx, wait)) = self.selftest.as_mut() {
            if self.last_seq > 0 && matches!(status, Status::Running) {
                if *wait > 0 {
                    *wait -= 1;
                    None
                } else if let Some(ch) = text[*idx..].chars().next() {
                    *idx += ch.len_utf8();
                    *wait = 1;
                    Some(Some(ch))
                } else {
                    Some(None)
                }
            } else {
                None
            }
        } else {
            None
        };
        match selftest_step {
            Some(Some(ch)) => {
                self.key_down_char(ch);
            }
            Some(None) => {
                self.selftest = None;
                crate::engine::dbg("selftest selesai");
            }
            None => {}
        }
        // Mode uji tarik: sentuh → 16 langkah MOVE → lepas (koordinat layar logis).
        let (iw, ih) = self.device_dims;
        let mut touch_cmds: Vec<InputCmd> = Vec::new();
        let mut touch_done = false;
        if let Some((x0, y0, x1, y1, step, wait)) = self.selftest_touch.as_mut() {
            if self.last_seq > 0 && matches!(status, Status::Running) && iw > 0.0 && ih > 0.0 {
                if *wait > 0 {
                    *wait -= 1;
                } else {
                    let steps = 16u32;
                    if *step == 0 {
                        touch_cmds.push(InputCmd::TouchDown(
                            (*x0 * iw).round() as i32,
                            (*y0 * ih).round() as i32,
                        ));
                        *step = 1;
                        *wait = 2;
                    } else if *step <= steps {
                        let t = *step as f64 / steps as f64;
                        let x = *x0 + (*x1 - *x0) * t;
                        let y = *y0 + (*y1 - *y0) * t;
                        touch_cmds.push(InputCmd::TouchMove(
                            (x * iw).round() as i32,
                            (y * ih).round() as i32,
                        ));
                        *step += 1;
                        *wait = 1;
                    } else if *step == steps + 1 {
                        touch_cmds.push(InputCmd::TouchUp(
                            (*x1 * iw).round() as i32,
                            (*y1 * ih).round() as i32,
                        ));
                        *step += 1;
                        *wait = 1;
                    } else {
                        touch_done = true;
                    }
                }
            }
        }
        if touch_done {
            self.selftest_touch = None;
            crate::engine::dbg("selftest touch selesai");
        }
        for cmd in touch_cmds {
            crate::engine::dbg(&format!("selftest touch {cmd:?}"));
            self.engine.send(cmd);
        }
        if let Some((_, ttl)) = self.flash.as_mut() {
            *ttl = ttl.saturating_sub(1);
            if *ttl == 0 {
                self.flash = None;
            }
        }

        // Animasi riak sentuhan & indikator tekan.
        let mut redraw = false;
        if let Some((_, _, t0)) = self.ripple {
            if t0.elapsed() < Duration::from_millis(RIPPLE_MS) {
                redraw = true;
            } else {
                self.ripple = None;
                redraw = true;
            }
        }
        if redraw {
            self.invalidate();
        }

        // Mode uji tangkapan GUI (tunggu frame Android pertama).
        if let Some((_, left)) = self.capture.as_mut() {
            if self.last_seq > 0 {
                *left = left.saturating_sub(1);
                if *left == 0 {
                    let path = self.capture.take().map(|(p, _)| p).unwrap_or_default();
                    let ok = unsafe { capture_view_to_png(self.content, &path) };
                    if !ok {
                        eprintln!("gawai: gagal menulis tangkapan GUI ke '{path}'");
                    }
                    unsafe {
                        let nsapp: Id = msg0(class("NSApplication"), sel("sharedApplication"));
                        msg1::<(), Id>(nsapp, sel("terminate:"), std::ptr::null_mut::<c_void>());
                    }
                    return;
                }
            }
        }

        self.refresh_dynamic(&status);
    }

    pub(crate) fn refresh_dynamic(&mut self, status: &Status) {
        // Lampu status di pil ikon: kuning = menyiapkan, hijau = aktif, merah = galat.
        let dot_state: u8 = match status {
            Status::Starting(_) => 1,
            Status::Running => 2,
            Status::Error(_) => 3,
        };
        if self.dot_state != dot_state {
            self.dot_state = dot_state;
            unsafe {
                msg1::<(), i8>(self.toolbar, sel("setNeedsDisplay:"), 1);
            }
        }

        let spinning = match status {
            Status::Starting(_) => true,
            Status::Running => self.current_image.is_null(),
            Status::Error(_) => false,
        };
        if self.last_spinner != Some(spinning) {
            self.last_spinner = Some(spinning);
            unsafe {
                if spinning {
                    msg1::<(), Id>(
                        self.spinner,
                        sel("startAnimation:"),
                        std::ptr::null_mut::<c_void>(),
                    );
                } else {
                    msg1::<(), Id>(
                        self.spinner,
                        sel("stopAnimation:"),
                        std::ptr::null_mut::<c_void>(),
                    );
                }
            }
        }

        let hud = if let Some((msg, _)) = &self.flash {
            Some(msg.clone())
        } else {
            match status {
                Status::Starting(msg) => Some(msg.clone()),
                Status::Error(msg) => Some(msg.clone()),
                Status::Running => {
                    if self.current_image.is_null() {
                        Some("Menyambung ke layar…".to_string())
                    } else {
                        None
                    }
                }
            }
        };
        if hud != self.last_hud {
            unsafe {
                if let Some(text) = &hud {
                    set_text(self.hud_label, text);
                }
                msg1::<(), i8>(self.hud_label, sel("setHidden:"), hud.is_none() as i8);
            }
            self.last_hud = hud;
        }
    }

    pub(crate) fn set_flash(&mut self, msg: String) {
        self.flash = Some((msg, FLASH_TICKS));
        let status = {
            let s = self.engine.shared.lock().unwrap_or_else(|e| e.into_inner());
            s.status.clone()
        };
        self.refresh_dynamic(&status);
    }

    // --- Input pointer & keyboard ------------------------------------------

    /// Petakan event mouse (koordinat window) ke layar Android di dalam
    /// bodi ponsel. Klik yang jatuh di bezel (di luar layar) diabaikan.
    /// Hasil: (x, y, nx, ny) — x/y dalam piksel perangkat, nx/ny ternormalisasi.
    fn device_point(&self, view: Id, event: Id) -> Option<(f64, f64, f64, f64)> {
        let (iw, ih) = self.image_dims;
        if iw <= 0.0 || ih <= 0.0 {
            return None;
        }
        unsafe {
            let loc: CGPoint = msg0(event, sel("locationInWindow"));
            let p: CGPoint = msg2(
                view,
                sel("convertPoint:fromView:"),
                loc,
                std::ptr::null_mut::<c_void>(),
            );
            let b = msg_rect(view, sel("bounds"));
            let pad = SHADOW_PAD + self.bezel;
            let sw = b.size.width - 2.0 * pad;
            let sh = b.size.height - 2.0 * pad;
            if sw <= 0.0 || sh <= 0.0 {
                return None;
            }
            let sx = p.x - b.origin.x - pad;
            let sy = (b.size.height - (p.y - b.origin.y)) - pad;
            // Toleransi 2 pt agar klik tepat di tepi layar tetap terhitung.
            if sx < -2.0 || sy < -2.0 || sx > sw + 2.0 || sy > sh + 2.0 {
                return None;
            }
            let fx = (sx / sw).clamp(0.0, 1.0);
            let fy = (sy / sh).clamp(0.0, 1.0);
            // Tampilan selalu tegak = layar logis Android, jadi koordinat
            // ternormalisasi langsung dikalikan ukuran layar logis saat ini.
            let (dw, dh) = self.device_dims;
            Some(((fx * dw).min(dw - 1.0), (fy * dh).min(dh - 1.0), fx, fy))
        }
    }

    pub(crate) fn pointer_down(&mut self, view: Id, event: Id) {
        self.cancel_input();
        // Klik pada layar selalu mengembalikan fokus keyboard ke ponsel.
        self.focus_screen();
        if self.current_image.is_null() {
            return;
        }
        if let Some((x, y, nx, ny)) = self.device_point(view, event) {
            let now = Instant::now();
            self.press = Some((x, y, now, x, y));
            self.ripple = Some((nx, ny, now));
            self.invalidate();
            // Streaming langsung: jari "menyentuh" Android saat tombol ditekan.
            self.engine
                .send(InputCmd::TouchDown(x.round() as i32, y.round() as i32));
        } else {
            // Klik di bezel/shadow: geser jendela (bukan sentuh Android).
            self.begin_window_drag(event);
        }
    }

    /// Mulai memindah jendela saat mouse ditekan di bezel atau pil ikon.
    fn begin_window_drag(&mut self, _event: Id) {
        unsafe {
            let loc: CGPoint = msg0(class("NSEvent"), sel("mouseLocation"));
            let frame = msg_rect(self.window, sel("frame"));
            self.window_drag = Some((loc, frame.origin));
        }
    }

    pub(crate) fn pointer_dragged(&mut self, view: Id, event: Id) {
        if let Some((start, origin)) = self.window_drag {
            let loc: CGPoint = unsafe { msg0(class("NSEvent"), sel("mouseLocation")) };
            set_frame_origin(
                self.window,
                CGPoint {
                    x: origin.x + (loc.x - start.x),
                    y: origin.y + (loc.y - start.y),
                },
            );
            return;
        }
        let Some((x0, y0, t0, lx, ly)) = self.press else {
            return;
        };
        if let Some((x, y, nx, ny)) = self.device_point(view, event) {
            let ix = x.round() as i32;
            let iy = y.round() as i32;
            let moved = (x - lx).abs() >= 0.5 || (y - ly).abs() >= 0.5;
            self.press = Some((x0, y0, t0, x, y));
            if let Some((rx, ry, _)) = self.ripple.as_mut() {
                *rx = nx;
                *ry = ny;
            }
            if moved {
                // Gerakan jari diteruskan seketika agar layar mengikuti kursor.
                self.engine.send(InputCmd::TouchMove(ix, iy));
            }
            self.invalidate();
        }
    }

    pub(crate) fn pointer_up(&mut self, view: Id, event: Id) {
        self.window_drag = None;
        let Some((_, _, _, lx, ly)) = self.press else {
            return;
        };
        // Bila dilepas di luar layar, lepas di posisi terakhir yang diketahui
        // supaya Android tidak tertinggal dalam keadaan jari menahan.
        let (ex, ey, nx, ny, in_screen) = match self.device_point(view, event) {
            Some((x, y, nx, ny)) => (x, y, nx, ny, true),
            None => (lx, ly, 0.0, 0.0, false),
        };
        self.release_press(ex, ey, if in_screen { Some((nx, ny)) } else { None });
    }

    /// Akhiri sentuh yang sedang ditahan (dari mouseUp atau saat jendela kehilangan fokus).
    fn release_press(&mut self, ex: f64, ey: f64, ripple_at: Option<(f64, f64)>) {
        let Some((_, _, _, _, _)) = self.press.take() else {
            return;
        };
        self.ripple = ripple_at.map(|(nx, ny)| (nx, ny, Instant::now()));
        self.invalidate();
        self.engine
            .send(InputCmd::TouchUp(ex.round() as i32, ey.round() as i32));
    }

    pub(crate) fn key_down_char(&mut self, ch: char) {
        match key_action(ch) {
            Some(KeyAction::Key(code)) => self.engine.send(InputCmd::Key(code)),
            Some(KeyAction::Text(text)) => self.engine.send(InputCmd::Text(text)),
            None => {}
        }
    }

    // --- Aksi tombol/menu ---------------------------------------------------

    pub(crate) fn go_home(&mut self) {
        self.engine.send(InputCmd::Key(3));
        self.focus_screen();
    }

    pub(crate) fn go_back(&mut self) {
        self.engine.send(InputCmd::Key(4));
        self.focus_screen();
    }

    pub(crate) fn go_recents(&mut self) {
        self.engine.send(InputCmd::Key(187));
        self.focus_screen();
    }

    /// Minta Android memutar layar 90° (potret ↔ lanskap). Engine yang
    /// mengatur `user_rotation` (auto-rotate tetap mati), lalu UI mengikuti
    /// orientasi logis Android; framebuffer emulator tidak pernah diputar.
    pub(crate) fn rotate_screen(&mut self) {
        self.engine.request_rotate();
        self.set_flash("Memutar layar…".to_string());
        self.focus_screen();
    }

    pub(crate) fn cancel_input(&mut self) {
        self.finish_scroll();
        if let Some((_, _, _, x, y)) = self.press {
            self.release_press(x, y, None);
        }
        self.window_drag = None;
    }

    pub(crate) fn alert(&mut self, title: &str, info: &str) {
        unsafe {
            let a: Id = msg0(msg0(class("NSAlert"), sel("alloc")), sel("init"));
            msg1::<(), Id>(a, sel("setMessageText:"), nsstring(title));
            msg1::<(), Id>(a, sel("setInformativeText:"), nsstring(info));
            msg1::<(), Id>(a, sel("addButtonWithTitle:"), nsstring("OK"));
            let _: c_long = msg0(a, sel("runModal"));
        }
        self.focus_screen();
    }

    pub(crate) fn take_screenshot_dialog(&mut self) {
        let default_name = "gawai.png";
        let target: Option<String> = unsafe {
            let panel: Id = msg0(class("NSSavePanel"), sel("savePanel"));
            msg1::<(), Id>(
                panel,
                sel("setNameFieldStringValue:"),
                nsstring(default_name),
            );
            msg1::<(), Id>(panel, sel("setAllowedFileTypes:"), nsarray(&["png"]));
            msg1::<(), i8>(panel, sel("setCanCreateDirectories:"), 1);
            msg1::<(), Id>(
                panel,
                sel("setMessage:"),
                nsstring("Simpan screenshot layar Android (PNG)"),
            );
            let resp: c_long = msg0(panel, sel("runModal"));
            if resp == NS_MODAL_OK {
                panel_path(panel)
            } else {
                None
            }
        };
        if let Some(mut path) = target {
            if !path.to_ascii_lowercase().ends_with(".png") {
                path.push_str(".png");
            }
            // Utamakan screenshot logis Android (tegak, ukuran sesuai
            // orientasi); PNG konsol hanya fallback bila adb screencap gagal.
            let png = match crate::engine::screencap_png(&self.engine.sdk) {
                Ok((png, _, _)) => png,
                Err(_) => match self.last_frame.clone() {
                    Some(frame) => frame.png.clone(),
                    None => {
                        self.alert("Belum ada layar", "Layar Android belum siap.");
                        return;
                    }
                },
            };
            match std::fs::write(&path, &png) {
                Ok(()) => {
                    let name = Path::new(&path)
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.clone());
                    self.set_flash(format!("Tersimpan: {name}"));
                }
                Err(e) => self.alert("Gagal menyimpan PNG", &format!("{path}\n\n{e}")),
            }
        }
        self.focus_screen();
    }

    pub(crate) fn show_more_menu(&mut self) {
        unsafe {
            let menu: Id = msg0(msg0(class("NSMenu"), sel("alloc")), sel("init"));
            add_menu_item(
                menu,
                "Pengaturan…",
                sel("showControls:"),
                "",
                self.controller,
                0,
            );
            add_menu_item(
                menu,
                "Lokasi GPS…",
                sel("showLocation:"),
                "",
                self.controller,
                0,
            );
            add_separator(menu);
            add_menu_item(menu, "Home", sel("goHome:"), "", self.controller, 0);
            add_menu_item(menu, "Kembali", sel("goBack:"), "", self.controller, 0);
            add_menu_item(
                menu,
                "Aplikasi Terakhir",
                sel("goRecents:"),
                "",
                self.controller,
                0,
            );
            add_menu_item(
                menu,
                "Putar Layar",
                sel("rotateScreen:"),
                "",
                self.controller,
                0,
            );
            add_separator(menu);
            add_menu_item(
                menu,
                "Simpan Screenshot PNG…",
                sel("takeScreenshot:"),
                "",
                self.controller,
                0,
            );
            add_menu_item(
                menu,
                "Kontrol Keyboard…",
                sel("showHelp:"),
                "",
                self.controller,
                0,
            );
            add_menu_item(
                menu,
                "Tentang Gawai",
                sel("showAbout:"),
                "",
                self.controller,
                0,
            );
            add_separator(menu);
            add_menu_item(
                menu,
                "Tutup Gawai",
                sel("terminate:"),
                "",
                std::ptr::null_mut::<c_void>(),
                0,
            );
            let bounds = msg_rect(self.toolbar, sel("bounds"));
            let at = CGPoint {
                x: 0.0,
                y: bounds.size.height - 70.0,
            };
            let _: i8 = msg3(
                menu,
                sel("popUpMenuPositioningItem:atLocation:inView:"),
                std::ptr::null_mut::<c_void>(),
                at,
                self.toolbar,
            );
        }
        self.focus_screen();
    }

    pub(crate) fn show_help(&mut self) {
        let text = "Gawai — Android ringan di Mac Anda\n\nKontrol Gawai:

Klik layar      : ketuk
Seret di layar  : geser (swipe)
Tekan lama      : tekan & tahan
Keyboard        : ketik teks ke aplikasi
Backspace       : hapus
Enter           : baris baru / OK
Esc             : Kembali
Tab             : pindah fokus
Tombol panah    : D-pad atas/bawah/kiri/kanan

⌘R : Putar layar (potret ↔ lanskap)
⌘S : Simpan screenshot PNG
⌘[ : Kembali · ⌘⇧H : Home
⌘B : Buka / lipat navigasi · ⌘, : Pengaturan
⌘L : Lokasi GPS · Klik kanan : Kembali
⌘Q : Tutup Gawai

MCP (untuk asisten AI / otomasi):
  gawai --mcp [--avd NAMA]  (protokol stdio JSON-RPC)

Android dijalankan oleh Android Emulator resmi (headless) dari Android SDK;
Gawai adalah host native Rust-nya.
Log emulator: ~/Library/Logs/gawai.log";
        self.alert("Kontrol Keyboard Gawai", text);
    }

    pub(crate) fn show_about(&mut self) {
        let (base_w, base_h) = crate::engine::display_size(&self.engine.sdk).unwrap_or((540, 960));
        let logical = if self.device_dims.0 > 0.0 && self.device_dims.1 > 0.0 {
            self.device_dims
        } else {
            (base_w as f64, base_h as f64)
        };
        let info = format!(
            "Gawai {VERSION} — Android ringan di Mac Anda.\nProduk Muhammad Maftuh © 2026.\n\nGawai adalah host native macOS berbasis Rust (tanpa crate eksternal): menampilkan layar Android dalam bodi ponsel bergaya iPhone Mirroring, meneruskan sentuhan dan keyboard dengan jalur cepat evdev, serta menyediakan server MCP bawaan (`gawai --mcp`).

Perangkat: AVD '{}' · layar dasar {}×{} piksel (9:16) · tampilan saat ini {:.0}×{:.0} piksel.

Mesin Android: Android Emulator resmi (QEMU) + system image AVD '{}' dalam mode headless. Android + ART tetap milik Android Open Source Project.

Arsitektur: {}",
            self.engine.sdk.avd, base_w, base_h, logical.0, logical.1,
            self.engine.sdk.avd,
            std::env::consts::ARCH
        );
        self.alert("Tentang Gawai", &info);
    }

    pub(crate) fn shutdown_engine(&mut self) {
        self.engine.shutdown();
    }
}

unsafe fn capture_view_to_png(view: Id, path: &str) -> bool {
    let bounds = msg_rect(view, sel("bounds"));
    let rep: Id = msg1(view, sel("bitmapImageRepForCachingDisplayInRect:"), bounds);
    if rep.is_null() {
        return false;
    }
    msg2::<(), CGRect, Id>(
        view,
        sel("cacheDisplayInRect:toBitmapImageRep:"),
        bounds,
        rep,
    );
    let props: Id = msg0(class("NSDictionary"), sel("dictionary"));
    // NSBitmapImageFileTypePNG = 4
    let data: Id = msg2(
        rep,
        sel("representationUsingType:properties:"),
        4 as c_ulong,
        props,
    );
    if data.is_null() {
        return false;
    }
    let ok: i8 = msg2(data, sel("writeToFile:atomically:"), nsstring(path), 1i8);
    ok != 0
}

/// Ambil path dari `[panel URL]` setelah panel modal sukses.
unsafe fn panel_path(panel: Id) -> Option<String> {
    let url: Id = msg0(panel, sel("URL"));
    if url.is_null() {
        return None;
    }
    let p: Id = msg0(url, sel("path"));
    let s = string_from_ns(p);
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_does_not_tap_or_overflow() {
        let mut wheel = Wheel::default();
        assert!(wheel.push(0.2, true, 270, 960).is_empty());
        assert!(wheel.end().is_none());
        let cmds = wheel.push(-1.0, false, 270, 960);
        assert!(
            matches!(cmds.as_slice(), [InputCmd::TouchDown(270, y), InputCmd::TouchMove(270, z)] if z < y)
        );
        assert!(matches!(wheel.end(), Some(InputCmd::TouchUp(270, _))));
        assert!(wheel.end().is_none());
    }

    #[test]
    fn pil_ikon_muat_semua_tombol() {
        let last_top = toolbar_button_top(TOOLBAR_BUTTONS - 1);
        assert!(
            last_top + TOOLBAR_BTN <= TOOLBAR_H,
            "tombol terakhir terpotong"
        );
        assert!(
            last_top + TOOLBAR_BTN <= MIN_WINDOW_H,
            "pil lebih tinggi dari jendela minimum"
        );
        let mut prev = 0.0;
        for i in 1..TOOLBAR_BUTTONS {
            let top = toolbar_button_top(i);
            assert!(top - prev >= TOOLBAR_BTN, "tombol {i} bertumpuk");
            prev = top;
        }
    }

    #[test]
    fn pemetaan_tombol_keyboard() {
        assert_eq!(key_action('\r'), Some(KeyAction::Key(66)));
        assert_eq!(key_action('\u{7f}'), Some(KeyAction::Key(67)));
        assert_eq!(key_action('\u{1b}'), Some(KeyAction::Key(4)));
        assert_eq!(key_action('\t'), Some(KeyAction::Key(61)));
        assert_eq!(key_action('\u{F700}'), Some(KeyAction::Key(19)));
        assert_eq!(key_action('\u{F701}'), Some(KeyAction::Key(20)));
        assert_eq!(key_action('\u{F702}'), Some(KeyAction::Key(21)));
        assert_eq!(key_action('\u{F703}'), Some(KeyAction::Key(22)));
        assert_eq!(key_action('a'), Some(KeyAction::Text("a".into())));
        assert_eq!(key_action(' '), Some(KeyAction::Text(" ".into())));
        assert_eq!(key_action('é'), None);
    }
}

#[cfg(test)]
mod panel_tests {
    use super::*;
    #[test]
    fn toolbar_can_reopen_after_collapse() {
        assert_eq!(toolbar_size(true), (30., 46.));
        assert_eq!(toolbar_size(false), (TOOLBAR_W, TOOLBAR_H));
        assert_eq!(TOOLS.last().unwrap().2, "toggleBar:");
        for action in [
            "showControls:",
            "showLocation:",
            "goHome:",
            "goBack:",
            "goRecents:",
        ] {
            assert!(TOOLS.iter().any(|t| t.2 == action));
        }
    }
    #[test]
    fn profiles_are_bounded() {
        assert_eq!(controls::profile(0), Some(480));
        assert_eq!(controls::profile(1), Some(640));
        assert_eq!(controls::profile(2), Some(960));
        assert_eq!(controls::profile(-1), None);
    }
    #[test]
    fn provider_keeps_pixels_alive_until_release() {
        let frame = Arc::new(RawFrame {
            width: 1,
            height: 1,
            bgra: vec![0; 4],
            timestamp_us: 0,
            seq: 1,
        });
        let weak = Arc::downgrade(&frame);
        let ptr = Arc::into_raw(frame) as *mut c_void;
        assert!(weak.upgrade().is_some());
        release_pixels(ptr, std::ptr::null(), 4);
        assert!(weak.upgrade().is_none());
    }
}
