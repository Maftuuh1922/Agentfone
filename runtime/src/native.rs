//! Host windows for Linux and Windows. macOS uses window.m.
//!
//! A backend borrows the session framebuffer while it waits for input. It
//! uploads damaged or exposed rows from that slice and keeps no second copy.
#[cfg(unix)]
mod x11;
#[cfg(unix)]
pub use x11::Window;
#[cfg(windows)]
mod win32;
#[cfg(windows)]
pub use win32::Window;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    Tap(usize, usize),
    /// Pointer moved inside the window. Used by the launcher hover state.
    Move(usize, usize),
    /// Unicode scalar, 8 for backspace, or 13 for return.
    Key(usize),
    /// Pointer position and vertical wheel delta in pixels.
    Wheel(usize, usize, i32),
    Close,
    /// No input arrived before the launcher timeout. Used while a download paints.
    Idle,
    /// Left button released. Long-press and swipe use the press and this release.
    Up(usize, usize),
}
