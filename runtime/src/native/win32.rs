//! Fixed-size Win32 window. GDI reads the framebuffer directly on WM_PAINT.
use super::Event;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        BeginPaint, EndPaint, InvalidateRect, SetDIBitsToDevice, UpdateWindow, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, PAINTSTRUCT,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy)]
struct Surface {
    pixels: *const u32,
    width: i32,
    height: i32,
}
// The window procedure runs on the thread that owns the window, and only
// reads the surface while next() holds the borrow.
thread_local! {
    static SURFACE: Cell<Option<Surface>> = const { Cell::new(None) };
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
}
struct Lease;
impl Drop for Lease {
    fn drop(&mut self) {
        SURFACE.set(None);
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn push(event: Event) {
    EVENTS.with_borrow_mut(|queue| queue.push_back(event));
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut paint: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut paint);
            if let Some(s) = SURFACE.get() {
                let mut info: BITMAPINFO = std::mem::zeroed();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: s.width,
                    // Negative height means the first row is the top one.
                    biHeight: -s.height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..std::mem::zeroed()
                };
                // BeginPaint clips the transfer to the invalidated rows.
                SetDIBitsToDevice(
                    dc,
                    0,
                    0,
                    s.width as u32,
                    s.height as u32,
                    0,
                    0,
                    0,
                    s.height as u32,
                    s.pixels.cast(),
                    &info,
                    DIB_RGB_COLORS,
                );
            }
            EndPaint(hwnd, &paint);
            0
        }
        // Windows also reports an unhandled touch as a left button press.
        WM_LBUTTONDOWN => {
            let (x, y) = (lp as u16 as i16, (lp >> 16) as u16 as i16);
            if let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) {
                push(Event::Tap(x, y));
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = (lp as u16 as i16, (lp >> 16) as u16 as i16);
            if let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) {
                push(Event::Up(x, y));
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = (lp as u16 as i16, (lp >> 16) as u16 as i16);
            if let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) {
                push(Event::Move(x, y));
            }
            0
        }
        WM_CHAR => {
            // Ctrl+H also arrives as 8.
            let control = GetKeyState(i32::from(VK_CONTROL)) < 0;
            if wp == 13 || (wp == 8 && !control) || (wp >= 32 && wp != 127) {
                push(Event::Key(wp));
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = (wp >> 16) as u16 as i16;
            let (x, y) = (lp as u16 as i16, (lp >> 16) as u16 as i16);
            if let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) {
                push(Event::Wheel(x, y, if delta > 0 { -48 } else { 48 }));
            }
            0
        }
        WM_CLOSE => {
            push(Event::Close);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub struct Window {
    hwnd: HWND,
    width: usize,
    height: usize,
    shown: bool,
}
impl Window {
    pub fn open(title: &str, width: usize, height: usize) -> Option<Self> {
        let (class, title) = (wide("PhoneRuntime"), wide(title));
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut frame = RECT {
            left: 0,
            top: 0,
            right: i32::try_from(width).ok()?,
            bottom: i32::try_from(height).ok()?,
        };
        EVENTS.with_borrow_mut(VecDeque::clear);
        // SAFETY: both strings are null-terminated and outlive the calls.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(null());
            let description = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            // Zero also means already registered; CreateWindowExW then works.
            RegisterClassW(&description);
            AdjustWindowRectEx(&mut frame, style, 0, 0);
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                style,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                frame.right - frame.left,
                frame.bottom - frame.top,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        (!hwnd.is_null()).then_some(Self {
            hwnd,
            width,
            height,
            shown: false,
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
        SURFACE.set(Some(Surface {
            pixels: pixels.as_ptr(),
            width: self.width as i32,
            height: self.height as i32,
        }));
        let _lease = Lease;
        // SAFETY: the surface stays borrowed until the lease drops, and the
        // window belongs to this thread.
        unsafe {
            if !self.shown {
                self.shown = true;
                ShowWindow(self.hwnd, SW_SHOWNORMAL);
            }
            if let Some([top, bottom]) = damage {
                let rows = RECT {
                    left: 0,
                    top: top as i32,
                    right: self.width as i32,
                    bottom: bottom as i32,
                };
                InvalidateRect(self.hwnd, &rows, 0);
                // Paint now: a queued WM_PAINT waits behind all input.
                UpdateWindow(self.hwnd);
            }
            loop {
                while let Some(event) = EVENTS.with_borrow_mut(VecDeque::pop_front) {
                    match event {
                        Event::Tap(x, y) if x >= self.width || y >= self.height => {}
                        event => return Some(event),
                    }
                }
                let mut msg: MSG = std::mem::zeroed();
                if let Some(ms) = timeout_ms {
                    let ready = PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE);
                    if ready == 0 {
                        let waited = MsgWaitForMultipleObjects(0, null(), 0, ms, QS_ALLINPUT);
                        if waited == 258 {
                            return Some(Event::Idle);
                        }
                        continue;
                    }
                    if msg.message == WM_QUIT {
                        return Some(Event::Close);
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    continue;
                }
                match GetMessageW(&mut msg, null_mut(), 0, 0) {
                    -1 => return None,
                    0 => return Some(Event::Close),
                    _ => {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateWindowExW on this thread.
        unsafe { DestroyWindow(self.hwnd) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};

    #[test]
    fn paints_damage_and_forwards_input() {
        let (w, h) = (360, 640);
        let mut window = Window::open("test", w, h).unwrap();
        let hwnd = window.hwnd;
        let post = |msg, wp, lp| unsafe { assert_ne!(PostMessageW(hwnd, msg, wp, lp), 0) };
        // COLORREF is 0x00BBGGRR.
        let pixel = |x, y| unsafe {
            let dc = GetDC(hwnd);
            let color = GetPixel(dc, x, y);
            ReleaseDC(hwnd, dc);
            color
        };
        let mut pixels = vec![0x112233; w * h];
        post(WM_LBUTTONDOWN, 0, 700 << 16);
        post(WM_LBUTTONDOWN, 0, 148 << 16 | 90);
        let all = Some([0, h]);
        let take = |window: &mut Window, pixels: &[u32], damage| loop {
            match window.next(pixels, damage) {
                Some(Event::Move(_, _)) => {}
                other => break other,
            }
        };
        assert_eq!(take(&mut window, &pixels, all), Some(Event::Tap(90, 148)));
        assert_eq!((pixel(0, 0), pixel(359, 639)), (0x332211, 0x332211));

        pixels.fill(0x445566);
        post(WM_CHAR, 0x68, 0);
        post(WM_CHAR, 13, 0);
        post(WM_CHAR, 8, 0);
        post(WM_CLOSE, 0, 0);
        let rows = Some([100, 200]);
        assert_eq!(take(&mut window, &pixels, rows), Some(Event::Key(0x68)));
        assert_eq!((pixel(9, 99), pixel(9, 100)), (0x332211, 0x665544));
        assert_eq!((pixel(9, 199), pixel(9, 200)), (0x665544, 0x332211));
        assert_eq!(take(&mut window, &pixels, None), Some(Event::Key(13)));
        assert_eq!(take(&mut window, &pixels, None), Some(Event::Key(8)));
        assert_eq!(take(&mut window, &pixels, None), Some(Event::Close));
    }
}
