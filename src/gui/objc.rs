//! Binding Objective-C runtime, AppKit, dan CoreGraphics minimal lewat FFI.
//! Tanpa crate eksternal: `objc_msgSend` ditransmute ke signature yang tepat.

#![allow(non_snake_case, non_upper_case_globals, dead_code)]

use std::ffi::{c_char, c_void, CStr, CString};
use std::os::raw::{c_long, c_ulong};

pub type Id = *mut c_void;
pub type Sel = *mut c_void;
pub type CGContextRef = *mut c_void;
pub type CGImageRef = *mut c_void;
pub type CGColorSpaceRef = *mut c_void;
pub type CGDataProviderRef = *mut c_void;
pub type CGImageSourceRef = *mut c_void;
pub type CFDataRef = *mut c_void;
pub type CGPathRef = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CGPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CGSize {
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CGRect {
    pub origin: CGPoint,
    pub size: CGSize,
}

impl CGRect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        CGRect {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        }
    }
    pub fn zero() -> Self {
        Self::new(0.0, 0.0, 0.0, 0.0)
    }
}

/// Konstanta AppKit yang dipakai.
pub const NS_ACTIVATION_REGULAR: c_ulong = 0;
pub const NS_WINDOW_STYLE_TITLED: c_ulong = 1 << 0;
pub const NS_WINDOW_STYLE_CLOSABLE: c_ulong = 1 << 1;
pub const NS_WINDOW_STYLE_MINIATURIZABLE: c_ulong = 1 << 2;
pub const NS_WINDOW_STYLE_RESIZABLE: c_ulong = 1 << 3;
pub const NS_WINDOW_STYLE_FULL_SIZE_CONTENT_VIEW: c_ulong = 1 << 15;
pub const NS_WINDOW_TITLE_HIDDEN: c_long = 1;
pub const NS_BACKING_BUFFERED: c_ulong = 2;
pub const NS_MODAL_OK: c_long = 1;

pub const NS_MOD_COMMAND: c_ulong = 1 << 20;
pub const NS_MOD_SHIFT: c_ulong = 1 << 17;
pub const NS_MOD_OPTION: c_ulong = 1 << 19;
pub const NS_MOD_CONTROL: c_ulong = 1 << 18;

pub const NS_DRAG_COPY: c_ulong = 1;
pub const NS_DRAG_NONE: c_ulong = 0;

pub const NS_FONT_WEIGHT_REGULAR: f64 = 0.0;
pub const NS_FONT_WEIGHT_MEDIUM: f64 = 0.23;
pub const NS_FONT_WEIGHT_SEMIBOLD: f64 = 0.3;
pub const NS_FONT_WEIGHT_BOLD: f64 = 0.4;
pub const NS_FONT_WEIGHT_HEAVY: f64 = 0.56;

pub const NS_TEXT_ALIGN_LEFT: c_long = 0;
pub const NS_TEXT_ALIGN_CENTER: c_long = 2; // macOS: left=0, right=1, center=2

#[allow(clippy::duplicated_attributes)] // beberapa #[link(kind = "framework")]
#[link(name = "objc")]
#[link(name = "AppKit", kind = "framework")]
#[link(name = "Foundation", kind = "framework")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub fn objc_getClass(name: *const c_char) -> Id;
    pub fn sel_registerName(name: *const c_char) -> Sel;
    pub fn objc_msgSend();
    #[cfg(target_arch = "x86_64")]
    pub fn objc_msgSend_stret();
    pub fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra_bytes: usize) -> Id;
    pub fn objc_registerClassPair(cls: Id);
    pub fn class_addMethod(cls: Id, name: Sel, imp: *const c_void, types: *const c_char) -> i8;
    pub fn class_getMethodImplementation(cls: Id, name: Sel) -> *const c_void;
    pub fn object_getClass(obj: Id) -> Id;

    pub fn NSBeep();

    pub fn CGColorSpaceCreateDeviceRGB() -> CGColorSpaceRef;
    pub fn CGColorSpaceRelease(space: CGColorSpaceRef);
    pub fn CGDataProviderCreateWithData(
        info: *mut c_void,
        data: *const c_void,
        size: usize,
        release: Option<extern "C" fn(*mut c_void, *const c_void, usize)>,
    ) -> CGDataProviderRef;
    pub fn CGDataProviderRelease(provider: CGDataProviderRef);
    #[allow(clippy::too_many_arguments)]
    pub fn CGImageCreate(
        width: usize,
        height: usize,
        bits_per_component: usize,
        bits_per_pixel: usize,
        bytes_per_row: usize,
        space: CGColorSpaceRef,
        bitmap_info: u32,
        provider: CGDataProviderRef,
        decode: *const f64,
        should_interpolate: bool,
        intent: u32,
    ) -> CGImageRef;
    pub fn CGImageRelease(image: CGImageRef);
    pub fn CGContextSetInterpolationQuality(ctx: CGContextRef, quality: i32);
    pub fn CGContextDrawImage(ctx: CGContextRef, rect: CGRect, image: CGImageRef);
    pub fn CGContextSaveGState(ctx: CGContextRef);
    pub fn CGContextRestoreGState(ctx: CGContextRef);
    pub fn CGContextTranslateCTM(ctx: CGContextRef, tx: f64, ty: f64);
    pub fn CGContextRotateCTM(ctx: CGContextRef, angle: f64);
    pub fn CGContextScaleCTM(ctx: CGContextRef, sx: f64, sy: f64);
    pub fn CGPathCreateWithRoundedRect(
        rect: CGRect,
        corner_width: f64,
        corner_height: f64,
        transform: *const c_void,
    ) -> CGPathRef;
    pub fn CGPathRelease(path: CGPathRef);
    pub fn CGContextAddPath(ctx: CGContextRef, path: CGPathRef);
    pub fn CGContextClip(ctx: CGContextRef);
    pub fn CGContextFillPath(ctx: CGContextRef);
    pub fn CGContextStrokePath(ctx: CGContextRef);
    pub fn CGContextSetRGBFillColor(ctx: CGContextRef, r: f64, g: f64, b: f64, a: f64);
    pub fn CGContextSetRGBStrokeColor(ctx: CGContextRef, r: f64, g: f64, b: f64, a: f64);
    pub fn CGContextSetLineWidth(ctx: CGContextRef, width: f64);
    pub fn CGContextFillRect(ctx: CGContextRef, rect: CGRect);
    pub fn CGContextFillEllipseInRect(ctx: CGContextRef, rect: CGRect);
    pub fn CGContextStrokeEllipseInRect(ctx: CGContextRef, rect: CGRect);
    pub fn CGContextMoveToPoint(ctx: CGContextRef, x: f64, y: f64);
    pub fn CGContextAddLineToPoint(ctx: CGContextRef, x: f64, y: f64);
    #[allow(clippy::too_many_arguments)]
    pub fn CGContextAddArc(
        ctx: CGContextRef,
        x: f64,
        y: f64,
        radius: f64,
        start_angle: f64,
        end_angle: f64,
        clockwise: i32,
    );
    pub fn CGContextSetLineCap(ctx: CGContextRef, cap: i32);
    pub fn CGContextSetLineJoin(ctx: CGContextRef, join: i32);
}

// ImageIO + CoreFoundation: dekode PNG frame Android menjadi `CGImage`.
#[allow(clippy::duplicated_attributes)]
#[link(name = "CoreFoundation", kind = "framework")]
#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    pub fn CFDataCreate(allocator: *const c_void, bytes: *const u8, length: isize) -> CFDataRef;
    pub fn CFRelease(cf: *const c_void);
    pub fn CGImageSourceCreateWithData(data: CFDataRef, options: *const c_void)
        -> CGImageSourceRef;
    pub fn CGImageSourceCreateImageAtIndex(
        source: CGImageSourceRef,
        index: usize,
        options: *const c_void,
    ) -> CGImageRef;
    pub fn CGImageGetWidth(image: CGImageRef) -> usize;
    pub fn CGImageGetHeight(image: CGImageRef) -> usize;
}

fn cstring(s: &str) -> CString {
    CString::new(s).unwrap_or_else(|_| CString::new("?").unwrap_or_default())
}

/// `sel_registerName` untuk nama selector.
#[inline]
pub fn sel(name: &str) -> Sel {
    let c = cstring(name);
    unsafe { sel_registerName(c.as_ptr()) }
}

/// Kelas Objective-C berdasarkan nama (mis. `"NSWindow"`).
#[inline]
pub fn class(name: &str) -> Id {
    let c = cstring(name);
    unsafe { objc_getClass(c.as_ptr()) }
}

/// String `*const c_char` (boleh null) menjadi `String` Rust.
pub fn from_cstr(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() }
}

/// `NSString` dari `&str` (autoreleased).
pub fn nsstring(s: &str) -> Id {
    let c = cstring(s);
    unsafe { msg1::<Id, _>(class("NSString"), sel("stringWithUTF8String:"), c.as_ptr()) }
}

/// Isi `NSString` sebagai `String` Rust.
pub fn string_from_ns(ns: Id) -> String {
    if ns.is_null() {
        return String::new();
    }
    unsafe {
        let p: *const c_char = msg0(ns, sel("UTF8String"));
        from_cstr(p)
    }
}

// --- objc_msgSend bertipe ---------------------------------------------------

#[inline]
pub unsafe fn msg0<T>(o: Id, s: Sel) -> T {
    let f: extern "C" fn(Id, Sel) -> T = std::mem::transmute(objc_msgSend as *const c_void);
    f(o, s)
}

#[inline]
pub unsafe fn msg1<T, A>(o: Id, s: Sel, a: A) -> T {
    let f: extern "C" fn(Id, Sel, A) -> T = std::mem::transmute(objc_msgSend as *const c_void);
    f(o, s, a)
}

#[inline]
pub unsafe fn msg2<T, A, B>(o: Id, s: Sel, a: A, b: B) -> T {
    let f: extern "C" fn(Id, Sel, A, B) -> T = std::mem::transmute(objc_msgSend as *const c_void);
    f(o, s, a, b)
}

#[inline]
pub unsafe fn msg3<T, A, B, C>(o: Id, s: Sel, a: A, b: B, c: C) -> T {
    let f: extern "C" fn(Id, Sel, A, B, C) -> T =
        std::mem::transmute(objc_msgSend as *const c_void);
    f(o, s, a, b, c)
}

#[inline]
pub unsafe fn msg4<T, A, B, C, D>(o: Id, s: Sel, a: A, b: B, c: C, d: D) -> T {
    let f: extern "C" fn(Id, Sel, A, B, C, D) -> T =
        std::mem::transmute(objc_msgSend as *const c_void);
    f(o, s, a, b, c, d)
}

#[inline]
pub unsafe fn msg5<T, A, B, C, D, E>(o: Id, s: Sel, a: A, b: B, c: C, d: D, e: E) -> T {
    let f: extern "C" fn(Id, Sel, A, B, C, D, E) -> T =
        std::mem::transmute(objc_msgSend as *const c_void);
    f(o, s, a, b, c, d, e)
}

/// Panggil `objc_msgSend_stret` (x86_64) untuk method yang mengembalikan struct
/// besar seperti `NSRect`/`CGRect` (mis. `-[NSView bounds]`).
#[cfg(target_arch = "x86_64")]
pub unsafe fn msg_rect(o: Id, s: Sel) -> CGRect {
    let mut r = CGRect::zero();
    let f: extern "C" fn(*mut CGRect, Id, Sel) =
        std::mem::transmute(objc_msgSend_stret as *const c_void);
    f(&mut r, o, s);
    r
}

/// Di arm64, struct besar dikembalikan lewat `objc_msgSend` biasa.
#[cfg(not(target_arch = "x86_64"))]
pub unsafe fn msg_rect(o: Id, s: Sel) -> CGRect {
    msg0(o, s)
}

/// Daftarkan method pada kelas yang dibuat lewat `objc_allocateClassPair`.
///
/// # Safety
/// `imp` harus menunjuk fungsi dengan signature yang cocok dengan `types`.
pub unsafe fn add_method(cls: Id, name: &str, imp: *const c_void, types: &str) {
    let n = cstring(name);
    let t = cstring(types);
    class_addMethod(cls, sel_registerName(n.as_ptr()), imp, t.as_ptr());
}

/// Ambil IMP superclass untuk selector tertentu (dipakai memanggil `super`).
pub unsafe fn super_imp(cls_name: &str, selector: &str) -> *const c_void {
    class_getMethodImplementation(class(cls_name), sel(selector))
}
