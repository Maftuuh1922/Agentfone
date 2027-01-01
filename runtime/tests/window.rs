//! Operate the real X11 window with server-side input and read its pixels back.
#![cfg(all(unix, not(target_os = "macos")))]
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, xtest::ConnectionExt as _},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};
const SIZE: (u16, u16) = (360, 640);

fn spawn(mode: &str, apk: &Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_phone-runtime"))
        .arg(mode)
        .arg(std::env::var_os("FRAMEWORK").unwrap())
        .arg(apk)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}
// What the headless renderer shows after the same input.
fn reference(apk: &Path, commands: &str) -> Vec<u32> {
    let dir =
        std::env::temp_dir().join(format!("window-{}-{}", std::process::id(), commands.len()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("frame.png");
    let mut child = spawn("--ui", apk);
    let mut input = child.stdin.take().unwrap();
    writeln!(input, "{commands}save {}", path.display()).unwrap();
    drop(input);
    assert!(child.wait_with_output().unwrap().status.success());
    let file = BufReader::new(std::fs::File::open(&path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut bytes = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut bytes).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    bytes
        .as_chunks::<3>()
        .0
        .iter()
        .map(|c| u32::from_be_bytes([0, c[0], c[1], c[2]]))
        .collect()
}
struct Desktop {
    conn: RustConnection,
    root: u32,
    window: u32,
    child: Child,
    lines: BufReader<ChildStdout>,
}
impl Desktop {
    fn open(apk: &Path) -> Self {
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        let mut child = spawn("--window", apk);
        let lines = BufReader::new(child.stdout.take().unwrap());
        let limit = Instant::now() + Duration::from_secs(20);
        let window = loop {
            if let Some(id) = find(&conn, root) {
                break id;
            }
            assert!(Instant::now() < limit, "no window");
            std::thread::sleep(Duration::from_millis(20));
        };
        let time = x11rb::CURRENT_TIME;
        conn.set_input_focus(InputFocus::PARENT, window, time)
            .unwrap()
            .check()
            .unwrap();
        Self {
            conn,
            root,
            window,
            child,
            lines,
        }
    }
    fn line(&mut self) -> String {
        let mut line = String::new();
        self.lines.read_line(&mut line).unwrap();
        line.trim_end().into()
    }
    fn fake(&self, kind: u8, detail: u8, x: i16, y: i16) {
        self.conn
            .xtest_fake_input(kind, detail, 0, self.root, x, y, 0)
            .unwrap();
    }
    fn click(&mut self, x: i16, y: i16) -> String {
        let at = self
            .conn
            .translate_coordinates(self.window, self.root, x, y)
            .unwrap()
            .reply()
            .unwrap();
        self.fake(MOTION_NOTIFY_EVENT, 0, at.dst_x, at.dst_y);
        self.fake(BUTTON_PRESS_EVENT, 1, 0, 0);
        self.fake(BUTTON_RELEASE_EVENT, 1, 0, 0);
        self.conn.sync().unwrap();
        self.line()
    }
    fn press(&mut self, sym: u32) -> String {
        let setup = self.conn.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let map = self.conn.get_keyboard_mapping(first, last - first + 1);
        let map = map.unwrap().reply().unwrap();
        let n = usize::from(map.keysyms_per_keycode);
        let row = map.keysyms.chunks(n).position(|k| k[0] == sym).unwrap();
        let code = first + row as u8;
        self.fake(KEY_PRESS_EVENT, code, 0, 0);
        self.fake(KEY_RELEASE_EVENT, code, 0, 0);
        self.conn.sync().unwrap();
        self.line()
    }
    // The upload may still be in flight when stdout reports the new state.
    fn shows(&self, expected: &[u32]) {
        let limit = Instant::now() + Duration::from_secs(5);
        loop {
            let (w, h) = SIZE;
            let image = self
                .conn
                .get_image(ImageFormat::Z_PIXMAP, self.window, 0, 0, w, h, !0)
                .unwrap()
                .reply()
                .unwrap();
            let pixels = image.data.as_chunks::<4>().0.iter();
            let pixels = pixels.map(|c| u32::from_le_bytes([c[0], c[1], c[2], 0]));
            if pixels.eq(expected.iter().copied()) {
                return;
            }
            assert!(Instant::now() < limit, "window differs from framebuffer");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    fn close(mut self) {
        let atom = |name: &[u8]| {
            let cookie = self.conn.intern_atom(false, name).unwrap();
            cookie.reply().unwrap().atom
        };
        let data = [atom(b"WM_DELETE_WINDOW"), 0, 0, 0, 0];
        let event = ClientMessageEvent::new(32, self.window, atom(b"WM_PROTOCOLS"), data);
        self.conn
            .send_event(false, self.window, EventMask::NO_EVENT, event)
            .unwrap();
        self.conn.sync().unwrap();
        assert!(self.child.wait().unwrap().success());
    }
}
fn find(conn: &RustConnection, parent: u32) -> Option<u32> {
    for id in conn.query_tree(parent).ok()?.reply().ok()?.children {
        let name = conn.get_property(false, id, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 64);
        let name = name.ok().and_then(|c| c.reply().ok());
        let state = conn
            .get_window_attributes(id)
            .ok()
            .and_then(|c| c.reply().ok());
        if name.is_some_and(|n| n.value == b"Phone | API 37")
            && state.is_some_and(|s| s.map_state == MapState::VIEWABLE)
        {
            return Some(id);
        }
        if let Some(id) = find(conn, id) {
            return Some(id);
        }
    }
    None
}

// One test, because both apps would compete for focus and the pointer.
#[test]
#[ignore = "requires an X server, real API 37 framework and COURT_APK from court.sh"]
fn window_matches_framebuffer_and_forwards_input() {
    let court = std::env::var_os("COURT_APK").unwrap();
    let court = Path::new(&court);
    let mut app = Desktop::open(court);
    assert_eq!(app.line(), "Team A | 0 | Team B | 0");
    app.shows(&reference(court, ""));
    assert_eq!(app.click(32, 382), "Team A | 0 | Team B | 0");
    assert_eq!(app.click(90, 148), "Team A | 3 | Team B | 0");
    assert_eq!(app.click(270, 260), "Team A | 3 | Team B | 1");
    app.shows(&reference(court, "click 90 148\nclick 270 260\n"));
    // Hiding discards the contents, so mapping again must repaint all rows.
    app.conn.unmap_window(app.window).unwrap();
    app.conn.map_window(app.window).unwrap();
    app.conn.sync().unwrap();
    app.shows(&reference(court, "click 90 148\nclick 270 260\n"));
    app.close();

    let ui = Path::new("target/ui.apk");
    let mut app = Desktop::open(ui);
    assert_eq!(app.line(), "Ready to explore");
    assert_eq!(app.click(180, 180), "Ready to explore");
    assert_eq!(app.press(0x68), "Ready to explore | h");
    assert_eq!(app.press(0x69), "Ready to explore | hi");
    assert_eq!(app.press(0xff08), "Ready to explore | h");
    app.shows(&reference(ui, "click 180 180\nkey 104\n"));
    app.close();
}
