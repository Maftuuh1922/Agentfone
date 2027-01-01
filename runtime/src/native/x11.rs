//! Fixed-size X11 window over the plain socket protocol, without libX11.
use super::Event;
use x11rb::{
    connection::Connection,
    properties::WmSizeHints,
    protocol::{xproto::*, Event as Message},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

pub struct Window {
    conn: RustConnection,
    id: u32,
    gc: u32,
    depth: u8,
    width: usize,
    height: usize,
    band: usize,
    protocols: Atom,
    delete: Atom,
    keys: Option<GetKeyboardMappingReply>,
    exposed: bool,
}
impl Window {
    pub fn open(title: &str, width: usize, height: usize) -> Option<Self> {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let setup = conn.setup();
        let screen = &setup.roots[screen];
        let depth = screen.root_depth;
        let visual = screen
            .allowed_depths
            .iter()
            .flat_map(|d| &d.visuals)
            .find(|v| v.visual_id == screen.root_visual)?;
        // The framebuffer is native-endian 0x00RRGGBB. Reject servers that
        // would need a converted copy of it.
        if (visual.red_mask, visual.green_mask, visual.blue_mask) != (0xff0000, 0xff00, 0xff)
            || !setup
                .pixmap_formats
                .iter()
                .any(|f| f.depth == depth && f.bits_per_pixel == 32)
            || (setup.image_byte_order == ImageOrder::LSB_FIRST) != cfg!(target_endian = "little")
        {
            eprintln!("X11 server has no 32-bit RGB visual");
            return None;
        }
        let (w, h) = (u16::try_from(width).ok()?, u16::try_from(height).ok()?);
        // PutImage has a 24-byte header; the limit is counted in words.
        let band = (usize::from(setup.maximum_request_length) * 4 - 24) / (width * 4);
        let (root, black) = (screen.root, screen.black_pixel);
        let (id, gc) = (conn.generate_id().ok()?, conn.generate_id().ok()?);
        conn.create_window(
            depth,
            id,
            root,
            0,
            0,
            w,
            h,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().background_pixel(black).event_mask(
                EventMask::EXPOSURE
                    | EventMask::BUTTON_PRESS
                    | EventMask::POINTER_MOTION
                    | EventMask::KEY_PRESS
                    | EventMask::STRUCTURE_NOTIFY,
            ),
        )
        .ok()?;
        conn.create_gc(gc, id, &CreateGCAux::new().graphics_exposures(0))
            .ok()?;
        let atom = |name: &[u8]| conn.intern_atom(false, name).ok()?.reply().ok();
        let protocols = atom(b"WM_PROTOCOLS")?.atom;
        let delete = atom(b"WM_DELETE_WINDOW")?.atom;
        let replace = PropMode::REPLACE;
        conn.change_property32(replace, id, protocols, AtomEnum::ATOM, &[delete])
            .ok()?;
        for (key, value) in [
            (AtomEnum::WM_NAME, title),
            (AtomEnum::WM_CLASS, "phone-runtime\0phone-runtime\0"),
        ] {
            conn.change_property8(replace, id, key, AtomEnum::STRING, value.as_bytes())
                .ok()?;
        }
        let size = (i32::from(w), i32::from(h));
        WmSizeHints {
            min_size: Some(size),
            max_size: Some(size),
            ..Default::default()
        }
        .set_normal_hints(&conn, id)
        .ok()?;
        conn.map_window(id).ok()?;
        conn.flush().ok()?;
        Some(Self {
            conn,
            id,
            gc,
            depth,
            width,
            height,
            band: band.max(1),
            protocols,
            delete,
            keys: None,
            exposed: false,
        })
    }
    /// Show changed rows, then block until the next input event.
    pub fn next(&mut self, pixels: &[u32], damage: Option<[usize; 2]>) -> Option<Event> {
        self.next_wait(pixels, damage, None)
    }

    /// Like `next`, but returns `Idle` when `timeout_ms` passes with no input.
    pub fn next_wait(
        &mut self,
        pixels: &[u32],
        damage: Option<[usize; 2]>,
        timeout_ms: Option<u32>,
    ) -> Option<Event> {
        if pixels.len() != self.width * self.height {
            return None;
        }
        // Until the first Expose the server would discard the upload.
        if let (true, Some(rows)) = (self.exposed, damage) {
            self.upload(pixels, rows)?;
        }
        let mut stale = [self.height, 0];
        let started = std::time::Instant::now();
        loop {
            if let Some(ms) = timeout_ms {
                if started.elapsed().as_millis() as u32 >= ms {
                    return Some(Event::Idle);
                }
            }
            let message = if timeout_ms.is_some() {
                match self.conn.poll_for_event().ok()? {
                    Some(message) => message,
                    None => {
                        self.wait_fd(40)?;
                        continue;
                    }
                }
            } else {
                self.conn.wait_for_event().ok()?
            };
            match message {
                Message::Expose(e) => {
                    stale[0] = stale[0].min(e.y.into());
                    stale[1] = stale[1].max(usize::from(e.y) + usize::from(e.height));
                    if e.count == 0 {
                        self.exposed = true;
                        self.upload(pixels, stale)?;
                        stale = [self.height, 0];
                    }
                }
                // The server also reports an unclaimed touch as button 1.
                Message::ButtonPress(e) if e.detail == 4 || e.detail == 5 => {
                    let (x, y) = (usize::try_from(e.event_x), usize::try_from(e.event_y));
                    if let (Ok(x), Ok(y)) = (x, y) {
                        if x < self.width && y < self.height {
                            let dy = if e.detail == 4 { -48 } else { 48 };
                            return Some(Event::Wheel(x, y, dy));
                        }
                    }
                }
                Message::MotionNotify(e) => {
                    let (x, y) = (usize::try_from(e.event_x), usize::try_from(e.event_y));
                    if let (Ok(x), Ok(y)) = (x, y) {
                        if x < self.width && y < self.height {
                            return Some(Event::Move(x, y));
                        }
                    }
                }
                Message::ButtonPress(e) if e.detail == 1 => {
                    let (x, y) = (usize::try_from(e.event_x), usize::try_from(e.event_y));
                    if let (Ok(x), Ok(y)) = (x, y) {
                        if x < self.width && y < self.height {
                            return Some(Event::Tap(x, y));
                        }
                    }
                }
                Message::ButtonRelease(e) if e.detail == 1 => {
                    let (x, y) = (usize::try_from(e.event_x), usize::try_from(e.event_y));
                    if let (Ok(x), Ok(y)) = (x, y) {
                        return Some(Event::Up(x.min(self.width - 1), y.min(self.height - 1)));
                    }
                }
                Message::KeyPress(e) => {
                    if let Some(key) = self.key(e.detail, e.state.into()) {
                        return Some(Event::Key(key));
                    }
                }
                Message::MappingNotify(_) => self.keys = None,
                Message::ClientMessage(e)
                    if e.type_ == self.protocols && e.data.as_data32()[0] == self.delete =>
                {
                    return Some(Event::Close)
                }
                Message::DestroyNotify(_) => return Some(Event::Close),
                Message::Error(e) => {
                    eprintln!("X11 error: {:?}", e.error_kind);
                    return None;
                }
                _ => {}
            }
        }
    }
    fn wait_fd(&self, ms: i32) -> Option<()> {
        use std::os::unix::io::AsRawFd;
        #[repr(C)]
        struct PollFd {
            fd: i32,
            events: i16,
            revents: i16,
        }
        extern "C" {
            fn poll(fds: *mut PollFd, n: usize, timeout: i32) -> i32;
        }
        let mut fd = PollFd {
            fd: self.conn.stream().as_raw_fd(),
            events: 1,
            revents: 0,
        };
        // SAFETY: poll reads one pollfd owned by this stack frame.
        let rc = unsafe { poll(&mut fd, 1, ms) };
        (rc >= 0).then_some(())
    }
    fn upload(&self, pixels: &[u32], [top, bottom]: [usize; 2]) -> Option<()> {
        // SAFETY: u32 has no padding and u8 has no alignment requirement.
        let bytes =
            unsafe { std::slice::from_raw_parts(pixels.as_ptr().cast::<u8>(), pixels.len() * 4) };
        let bottom = bottom.min(self.height);
        for y in (top..bottom).step_by(self.band) {
            let end = (y + self.band).min(bottom);
            self.conn
                .put_image(
                    ImageFormat::Z_PIXMAP,
                    self.id,
                    self.gc,
                    self.width as u16,
                    (end - y) as u16,
                    0,
                    y as i16,
                    0,
                    self.depth,
                    &bytes[y * self.width * 4..end * self.width * 4],
                )
                .ok()?;
        }
        self.conn.flush().ok()
    }
    fn key(&mut self, code: u8, state: u16) -> Option<usize> {
        let first = self.conn.setup().min_keycode;
        if self.keys.is_none() {
            let count = self.conn.setup().max_keycode - first + 1;
            let reply = self.conn.get_keyboard_mapping(first, count).ok()?;
            self.keys = Some(reply.reply().ok()?);
        }
        let map = self.keys.as_ref()?;
        let n = usize::from(map.keysyms_per_keycode);
        let start = usize::from(code.checked_sub(first)?) * n;
        translate(map.keysyms.get(start..start + n)?, state)
    }
}

fn translate(syms: &[u32], state: u16) -> Option<usize> {
    let held = |mask: KeyButMask| state & u16::from(mask) != 0;
    if held(KeyButMask::CONTROL) || held(KeyButMask::MOD1) || held(KeyButMask::MOD4) {
        return None;
    }
    // XKB servers list the AltGr levels after the two levels of both groups.
    let base = if held(KeyButMask::MOD5) { 4 } else { 0 };
    let level = |i: usize| syms.get(base + i).copied().unwrap_or(0);
    let keypad = (0xff80..=0xffbd).contains(&level(1)) && held(KeyButMask::MOD2);
    let mut sym = match (held(KeyButMask::SHIFT) != keypad, level(1)) {
        (true, upper) if upper != 0 => upper,
        _ => level(0),
    };
    let letter = u8::try_from(sym).is_ok_and(|c| c.is_ascii_alphabetic());
    if letter && held(KeyButMask::LOCK) {
        sym ^= 0x20;
    }
    match sym {
        0x20..=0x7e => Some(sym as usize),
        0xa0..=0xff => Some(sym as usize),
        0xff08 => Some(8),
        0xff0d => Some(13),
        0x01000000..=0x0110ffff => Some((sym - 0x01000000) as usize),
        // Keypad symbols are ASCII plus a fixed offset.
        0xffaa..=0xffb9 => Some(sym as usize - 0xff80),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_follow_modifiers() {
        let bits = |m: KeyButMask| u16::from(m);
        let (shift, lock) = (bits(KeyButMask::SHIFT), bits(KeyButMask::LOCK));
        let a = [0x61, 0x41];
        assert_eq!(translate(&a, 0), Some(0x61));
        assert_eq!(translate(&a, shift), Some(0x41));
        assert_eq!(translate(&a, lock), Some(0x41));
        assert_eq!(translate(&a, shift | lock), Some(0x61));
        assert_eq!(translate(&a, bits(KeyButMask::CONTROL)), None);
        assert_eq!(translate(&[0x31, 0x21], lock), Some(0x31));
        assert_eq!(translate(&[0xff08, 0xff08], 0), Some(8));
        // Keypad 7 is Home without Num Lock.
        let seven = [0xff95, 0xffb7];
        assert_eq!(translate(&seven, 0), None);
        assert_eq!(translate(&seven, bits(KeyButMask::MOD2)), Some(0x37));
        let q = [0x71, 0x51, 0x71, 0x51, 0x40];
        assert_eq!(translate(&q, bits(KeyButMask::MOD5)), Some(0x40));
        assert_eq!(translate(&[0xffe1], 0), None);
    }
}
