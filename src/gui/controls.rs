//! Main SDK host controls. Only AppKit's main thread touches views.
use super::*;
use crate::engine::{power_ac, send_fix};
use std::sync::mpsc::{self, Receiver, TryRecvError};

const PROFILES: [u32; 3] = [480, 640, 960];
pub(super) fn profile(index: c_long) -> Option<u32> {
    PROFILES.get(index as usize).copied()
}
pub(super) unsafe fn read_pref(key: &str) -> c_long {
    let prefs: Id = msg0(class("NSUserDefaults"), sel("standardUserDefaults"));
    msg1(prefs, sel("integerForKey:"), nsstring(key))
}
unsafe fn save_pref(key: &str, value: c_long) {
    let prefs: Id = msg0(class("NSUserDefaults"), sel("standardUserDefaults"));
    msg2::<(), _, _>(prefs, sel("setInteger:forKey:"), value, nsstring(key));
}
unsafe fn button(ctrl: Id, title: &str, action: &str) -> Id {
    msg3(
        class("NSButton"),
        sel("buttonWithTitle:target:action:"),
        nsstring(title),
        ctrl,
        sel(action),
    )
}
unsafe fn place(parent: Id, v: Id, x: f64, y: f64, w: f64, h: f64) {
    set_frame(v, CGRect::new(x, y, w, h));
    add_subview(parent, v);
}
unsafe fn label(parent: Id, text: &str, x: f64, y: f64, width: f64, size: f64, bold: bool) -> Id {
    let color = if bold {
        ns_color(241, 246, 252)
    } else {
        ns_color(184, 197, 211)
    };
    let v = make_label(text, size, if bold { 0.32 } else { 0. }, color);
    place(parent, v, x, y, width, size + 7.);
    v
}
unsafe fn coordinate(parent: Id, x: f64, name: &str, hint: &str) -> Id {
    let v: Id = msg1(
        msg0(class("NSTextField"), sel("alloc")),
        sel("initWithFrame:"),
        CGRect::new(x, 114., 185., 26.),
    );
    msg1::<(), _>(v, sel("setPlaceholderString:"), nsstring(hint));
    msg1::<(), _>(v, sel("setAccessibilityLabel:"), nsstring(name));
    msg1::<(), _>(v, sel("setFont:"), system_font(14., 0.));
    add_subview(parent, v);
    msg0::<()>(v, sel("release"));
    v
}
#[derive(Default)]
pub(super) struct Panel {
    window: Id,
    lat: Id,
    lon: Id,
    status: Id,
    power: Id,
    send: Id,
    stats: Id,
    gps: Option<Receiver<Result<(), String>>>,
    ac: Option<Receiver<Result<bool, String>>>,
    last_stats: Option<Instant>,
}
impl Panel {
    unsafe fn build(&mut self, ctrl: Id, side: u32) {
        let win: Id = msg4(
            msg0(class("NSWindow"), sel("alloc")),
            sel("initWithContentRect:styleMask:backing:defer:"),
            CGRect::new(0., 0., 432., 446.),
            NS_WINDOW_STYLE_TITLED | NS_WINDOW_STYLE_CLOSABLE,
            NS_BACKING_BUFFERED,
            0i8,
        );
        self.window = win;
        msg1::<(), i8>(win, sel("setReleasedWhenClosed:"), 0);
        msg1::<(), _>(win, sel("setTitle:"), nsstring("Pengaturan Gawai"));
        let dark: Id = msg1(
            class("NSAppearance"),
            sel("appearanceNamed:"),
            nsstring("NSAppearanceNameDarkAqua"),
        );
        msg1::<(), _>(win, sel("setAppearance:"), dark);
        msg1::<(), _>(win, sel("setBackgroundColor:"), ns_color(25, 30, 38));
        let view: Id = msg0(win, sel("contentView"));
        label(view, "Performa", 24., 398., 300., 17., true);
        label(
            view,
            "Kualitas tampilan di Mac. Resolusi aplikasi tidak berubah.",
            24.,
            375.,
            392.,
            12.,
            false,
        );
        let picker: Id = msg4(
            class("NSSegmentedControl"),
            sel("segmentedControlWithLabels:trackingMode:target:action:"),
            nsarray(&["Hemat · 480", "Seimbang · 640", "Tajam · 960"]),
            0 as c_long,
            ctrl,
            sel("changeQuality:"),
        );
        let i = PROFILES
            .iter()
            .position(|&v| v == side)
            .map_or(-1, |v| v as c_long);
        msg1::<(), _>(picker, sel("setSelectedSegment:"), i);
        msg1::<(), _>(
            picker,
            sel("setAccessibilityLabel:"),
            nsstring("Batas sisi terpanjang streaming"),
        );
        place(view, picker, 21., 337., 390., 31.);
        self.stats = label(view, "Membaca layar…", 24., 310., 388., 12., false);
        for y in [292., 204.] {
            let rule: Id = msg0(class("NSBox"), sel("new"));
            msg1::<(), c_ulong>(rule, sel("setBoxType:"), 2);
            place(view, rule, 24., y, 384., 1.);
            msg0::<()>(rule, sel("release"));
        }
        label(view, "Layar Android", 24., 253., 256., 16., true);
        self.power = msg3(
            class("NSButton"),
            sel("checkboxWithTitle:target:action:"),
            nsstring("Tetap menyala saat terhubung ke AC"),
            ctrl,
            sel("toggleAwake:"),
        );
        place(view, self.power, 23., 222., 270., 24.);
        place(
            view,
            button(ctrl, "Bangunkan", "wakeDevice:"),
            294.,
            220.,
            118.,
            30.,
        );
        label(view, "Lokasi GPS", 24., 167., 360., 16., true);
        label(view, "Lintang  ·  −90 s.d. 90", 24., 143., 185., 12., false);
        label(
            view,
            "Bujur  ·  −180 s.d. 180",
            223.,
            143.,
            185.,
            12.,
            false,
        );
        self.lat = coordinate(view, 24., "Lintang", "Contoh: -6.21");
        self.lon = coordinate(view, 223., "Bujur", "Contoh: 106.82");
        msg1::<(), _>(self.lat, sel("setNextKeyView:"), self.lon);
        label(
            view,
            "Buka aplikasi yang meminta lokasi sebelum mengirim.",
            24.,
            87.,
            390.,
            12.,
            false,
        );
        self.send = button(ctrl, "Kirim lokasi", "sendGPS:");
        place(view, self.send, 293., 49., 119., 31.);
        place(
            view,
            button(ctrl, "Contoh Jakarta", "fillJakarta:"),
            19.,
            49.,
            145.,
            31.,
        );
        self.status = label(view, "", 24., 17., 391., 12., false);
        msg1::<(), _>(self.status, sel("setTextColor:"), ns_color(123, 213, 229));
        msg0::<()>(win, sel("center"));
    }
    fn change_power(&mut self, sdk: Sdk, on: Option<bool>) {
        if self.ac.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.ac = Some(rx);
        unsafe {
            msg1::<(), i8>(self.power, sel("setEnabled:"), 0);
        }
        std::thread::spawn(move || {
            let _ = tx.send(power_ac(&sdk, on));
        });
    }
    pub(super) fn poll(&mut self) {
        if let Some(res) = ready(&mut self.gps) {
            unsafe {
                msg1::<(), i8>(self.send, sel("setEnabled:"), 1);
            }
            set_text(
                self.status,
                &res.map(|_| "Terkirim ke emulator. Cek lokasi di aplikasi.".to_string())
                    .unwrap_or_else(|e| e),
            );
        }
        if let Some(res) = ready(&mut self.ac) {
            unsafe {
                match res {
                    Ok(on) => {
                        msg1::<(), c_long>(self.power, sel("setState:"), on as c_long);
                        msg1::<(), i8>(self.power, sel("setEnabled:"), 1);
                    }
                    Err(e) => {
                        msg1::<(), c_long>(self.power, sel("setState:"), -1);
                        set_text(self.status, &e);
                    }
                }
            }
        }
    }
}
fn ready<T>(slot: &mut Option<Receiver<Result<T, String>>>) -> Option<Result<T, String>> {
    let res = match slot.as_ref()?.try_recv() {
        Ok(res) => res,
        Err(TryRecvError::Empty) => return None,
        Err(_) => Err("Operasi terputus. Coba lagi.".into()),
    };
    *slot = None;
    Some(res)
}
impl App {
    pub(super) unsafe fn restore_quality(&self) {
        if std::env::var_os("GAWAI_STREAM_MAX_SIDE").is_none() {
            let stored = read_pref("StreamLimit") as u32;
            if PROFILES.contains(&stored) {
                if let Ok(mut s) = self.engine.shared.lock() {
                    s.stream_side = stored;
                }
            }
        }
    }
    pub(super) unsafe fn install_tools(&self) {
        for (i, &(symbol, title, action)) in TOOLS.iter().enumerate() {
            let b = button(self.controller, title, action);
            msg1::<(), c_long>(b, sel("setTag:"), 100 + i as c_long);
            msg1::<(), i8>(b, sel("setBordered:"), 0);
            msg1::<(), c_ulong>(b, sel("setImagePosition:"), 1);
            msg1::<(), _>(
                b,
                sel("setContentTintColor:"),
                if i == 5 {
                    ns_color(110, 213, 239)
                } else {
                    ns_color(219, 229, 240)
                },
            );
            let image: Id = msg2(
                class("NSImage"),
                sel("imageWithSystemSymbolName:accessibilityDescription:"),
                nsstring(symbol),
                nsstring(title),
            );
            msg1::<(), _>(b, sel("setImage:"), image);
            msg1::<(), _>(b, sel("setToolTip:"), nsstring(title));
            msg1::<(), _>(b, sel("setAccessibilityLabel:"), nsstring(title));
            add_subview(self.toolbar, b);
        }
        self.layout_tools();
    }
    unsafe fn layout_tools(&self) {
        for (i, &(icon, hint, _)) in TOOLS.iter().enumerate() {
            let b: Id = msg1(self.toolbar, sel("viewWithTag:"), 100 + i as c_long);
            let toggle = i + 1 == TOOLS.len();
            msg1::<(), i8>(b, sel("setHidden:"), (self.folded && !toggle) as i8);
            if toggle {
                let (symbol, title) = if self.folded {
                    ("chevron.left.2", "Buka navigasi  ·  ⌘B")
                } else {
                    (icon, hint)
                };
                let image: Id = msg2(
                    class("NSImage"),
                    sel("imageWithSystemSymbolName:accessibilityDescription:"),
                    nsstring(symbol),
                    nsstring(title),
                );
                msg1::<(), _>(b, sel("setImage:"), image);
                msg1::<(), _>(b, sel("setToolTip:"), nsstring(title));
                msg1::<(), _>(b, sel("setAccessibilityLabel:"), nsstring(title));
            }
            set_frame(
                b,
                if self.folded {
                    CGRect::new(0., 0., 30., 46.)
                } else {
                    CGRect::new(
                        4.,
                        TOOLBAR_H - toolbar_button_top(i) - TOOLBAR_BTN,
                        TOOLBAR_W - 8.,
                        TOOLBAR_BTN,
                    )
                },
            );
        }
        msg1::<(), i8>(self.toolbar, sel("setNeedsDisplay:"), 1);
    }
    pub(super) fn toggle_bar(&mut self) {
        self.cancel_input();
        self.folded = !self.folded;
        self.layout_now();
        unsafe {
            save_pref("CollapsedRail", self.folded as c_long);
            self.layout_tools();
        }
        self.focus_screen();
    }
    pub(super) fn open_settings(&mut self, gps: bool) {
        unsafe {
            self.cancel_input();
            if self.panel.window.is_null() {
                let side = self
                    .engine
                    .shared
                    .lock()
                    .map(|s| s.stream_side)
                    .unwrap_or(640);
                self.panel.build(self.controller, side);
            }
            self.panel.change_power(self.engine.sdk.clone(), None);
            self.panel.last_stats = None;
            msg1::<(), Id>(
                self.panel.window,
                sel("makeKeyAndOrderFront:"),
                std::ptr::null_mut(),
            );
            if gps {
                let _: i8 = msg1(
                    self.panel.window,
                    sel("makeFirstResponder:"),
                    self.panel.lat,
                );
            }
        }
    }
    pub(super) fn update_stats(&mut self) {
        let p = &mut self.panel;
        if p.window.is_null()
            || p.last_stats
                .is_some_and(|t| t.elapsed() < Duration::from_millis(750))
        {
            return;
        }
        p.last_stats = Some(Instant::now());
        if unsafe { msg0::<i8>(p.window, sel("isVisible")) } == 0 {
            return;
        }
        let info = self.engine.shared.lock().ok().map(|s| {
            let actual = s
                .raw_frame
                .as_ref()
                .map(|r| format!("gRPC  {} × {}", r.width, r.height))
                .unwrap_or_else(|| "PNG / menunggu".into());
            format!(
                "Android  {} × {}    ·    {actual}",
                s.logical_w, s.logical_h
            )
        });
        if let Some(text) = info {
            set_text(p.stats, &text);
        }
    }
    pub(super) fn quality(&mut self, sender: Id) {
        unsafe {
            if let Some(side) = profile(msg0(sender, sel("selectedSegment"))) {
                if let Ok(mut s) = self.engine.shared.lock() {
                    s.stream_side = side;
                }
                save_pref("StreamLimit", side as c_long);
                set_text(
                    self.panel.status,
                    &format!("Batas tampilan: {side} piksel di sisi panjang."),
                );
            }
        }
    }
    pub(super) fn set_awake(&mut self, sender: Id) {
        let on = unsafe { msg0::<c_long>(sender, sel("state")) == 1 };
        self.panel.change_power(self.engine.sdk.clone(), Some(on));
    }
    pub(super) fn example(&self) {
        set_text(self.panel.lat, "-6.21");
        set_text(self.panel.lon, "106.82");
        set_text(self.panel.status, "Koordinat contoh terisi, belum dikirim.");
    }
    pub(super) fn send_gps(&mut self) {
        let p = &mut self.panel;
        if p.gps.is_some() {
            return;
        }
        let (lat, lon) = unsafe {
            msg1::<(), i8>(p.send, sel("setEnabled:"), 0);
            (
                string_from_ns(msg0(p.lat, sel("stringValue"))),
                string_from_ns(msg0(p.lon, sel("stringValue"))),
            )
        };
        let (tx, rx) = mpsc::channel();
        p.gps = Some(rx);
        set_text(p.status, "Mengirim lokasi…");
        let sdk = self.engine.sdk.clone();
        std::thread::spawn(move || {
            let _ = tx.send(send_fix(&sdk, &lat, &lon));
        });
    }
}
