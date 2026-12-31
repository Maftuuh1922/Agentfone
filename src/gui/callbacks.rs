//! Callback Objective-C (`extern "C"`) dan registrasi kelas runtime:
//! `ArController` (delegasi aplikasi/jendela + target action) dan
//! `ArScreenView` (gambar, mouse/touch, keyboard).

use std::ffi::{c_void, CString};
use std::os::raw::c_ulong;
use std::sync::Once;

use super::objc::*;
use super::{app, key_action};

const TYPES_ACTION: &str = "v@:@";
const TYPES_BOOL_ACTION: &str = "c@:@";
const TYPES_BOOL: &str = "c@:";

static REGISTER: Once = Once::new();

unsafe fn new_class(name: &str, super_name: &str) -> Id {
    let c = CString::new(name).expect("nama kelas");
    objc_allocateClassPair(class(super_name), c.as_ptr(), 0)
}

unsafe fn finish_class(cls: Id) {
    objc_registerClassPair(cls);
}

fn imp(f: *const c_void) -> *const c_void {
    f
}

pub fn register_classes() {
    REGISTER.call_once(|| unsafe {
        register_controller();
        register_screen_view();
        register_toolbar_view();
    });
}

unsafe fn register_controller() {
    let cls = new_class("ArController", "NSObject");
    let methods: &[(&str, *const c_void, &str)] = &[
        (
            "showControls:",
            imp(cb_controls as *const c_void),
            TYPES_ACTION,
        ),
        (
            "showLocation:",
            imp(cb_location as *const c_void),
            TYPES_ACTION,
        ),
        (
            "fillJakarta:",
            imp(cb_example as *const c_void),
            TYPES_ACTION,
        ),
        ("sendGPS:", imp(cb_gps as *const c_void), TYPES_ACTION),
        (
            "changeQuality:",
            imp(cb_quality as *const c_void),
            TYPES_ACTION,
        ),
        ("toggleAwake:", imp(cb_awake as *const c_void), TYPES_ACTION),
        (
            "toggleBar:",
            imp(cb_toggle_bar as *const c_void),
            TYPES_ACTION,
        ),
        ("wakeDevice:", imp(cb_wake as *const c_void), TYPES_ACTION),
        (
            "windowDidResignKey:",
            imp(cb_resign as *const c_void),
            TYPES_ACTION,
        ),
        ("goHome:", imp(cb_go_home as *const c_void), TYPES_ACTION),
        ("goBack:", imp(cb_go_back as *const c_void), TYPES_ACTION),
        (
            "goRecents:",
            imp(cb_go_recents as *const c_void),
            TYPES_ACTION,
        ),
        (
            "rotateScreen:",
            imp(cb_rotate_screen as *const c_void),
            TYPES_ACTION,
        ),
        (
            "takeScreenshot:",
            imp(cb_take_screenshot as *const c_void),
            TYPES_ACTION,
        ),
        (
            "showMoreMenu:",
            imp(cb_show_more_menu as *const c_void),
            TYPES_ACTION,
        ),
        (
            "showHelp:",
            imp(cb_show_help as *const c_void),
            TYPES_ACTION,
        ),
        (
            "showAbout:",
            imp(cb_show_about as *const c_void),
            TYPES_ACTION,
        ),
        ("tick:", imp(cb_tick as *const c_void), TYPES_ACTION),
        (
            "windowDidResize:",
            imp(cb_window_did_resize as *const c_void),
            TYPES_ACTION,
        ),
        (
            "windowWillClose:",
            imp(cb_window_will_close as *const c_void),
            TYPES_ACTION,
        ),
        (
            "applicationShouldTerminateAfterLastWindowClosed:",
            imp(cb_terminate_after_last_window as *const c_void),
            TYPES_BOOL_ACTION,
        ),
        (
            "applicationSupportsSecureRestorableState:",
            imp(cb_supports_secure_restorable as *const c_void),
            TYPES_BOOL_ACTION,
        ),
        (
            "applicationWillTerminate:",
            imp(cb_application_will_terminate as *const c_void),
            TYPES_ACTION,
        ),
    ];
    for (name, function, types) in methods {
        add_method(cls, name, *function, types);
    }
    finish_class(cls);
}

unsafe fn register_screen_view() {
    let cls = new_class("ArScreenView", "NSView");
    add_method(cls, "resetCursorRects", cb_cursor as *const c_void, "v@:");
    add_method(
        cls,
        "rightMouseDown:",
        cb_go_back as *const c_void,
        TYPES_ACTION,
    );
    add_method(
        cls,
        "drawRect:",
        cb_draw_rect as *const c_void,
        "v@:{CGRect={CGPoint=dd}{CGSize=dd}}",
    );
    add_method(
        cls,
        "acceptsFirstResponder",
        cb_accepts_first_responder as *const c_void,
        TYPES_BOOL,
    );
    add_method(
        cls,
        "acceptsFirstMouse:",
        cb_accepts_first_mouse as *const c_void,
        TYPES_BOOL_ACTION,
    );
    add_method(
        cls,
        "mouseDown:",
        cb_mouse_down as *const c_void,
        TYPES_ACTION,
    );
    add_method(
        cls,
        "mouseDragged:",
        cb_mouse_dragged as *const c_void,
        TYPES_ACTION,
    );
    add_method(cls, "mouseUp:", cb_mouse_up as *const c_void, TYPES_ACTION);
    add_method(
        cls,
        "scrollWheel:",
        cb_scroll as *const c_void,
        TYPES_ACTION,
    );
    add_method(cls, "keyDown:", cb_key_down as *const c_void, TYPES_ACTION);
    finish_class(cls);
}

unsafe fn register_toolbar_view() {
    let cls = new_class("ArToolbarView", "NSView");
    add_method(
        cls,
        "drawRect:",
        cb_toolbar_draw as *const c_void,
        "v@:{CGRect={CGPoint=dd}{CGSize=dd}}",
    );
    add_method(
        cls,
        "acceptsFirstMouse:",
        cb_accepts_first_mouse as *const c_void,
        TYPES_BOOL_ACTION,
    );
    add_method(
        cls,
        "mouseDown:",
        cb_toolbar_mouse_down as *const c_void,
        TYPES_ACTION,
    );
    finish_class(cls);
}

// --- Target-action controller ----------------------------------------------

extern "C" fn cb_go_home(_: Id, _: Sel, _: Id) {
    app().go_home();
}
extern "C" fn cb_go_back(_: Id, _: Sel, _: Id) {
    app().go_back();
}
extern "C" fn cb_go_recents(_: Id, _: Sel, _: Id) {
    app().go_recents();
}
extern "C" fn cb_rotate_screen(_: Id, _: Sel, _: Id) {
    app().rotate_screen();
}
extern "C" fn cb_take_screenshot(_: Id, _: Sel, _: Id) {
    app().take_screenshot_dialog();
}
extern "C" fn cb_show_more_menu(_: Id, _: Sel, _: Id) {
    app().show_more_menu();
}
extern "C" fn cb_show_help(_: Id, _: Sel, _: Id) {
    app().show_help();
}
extern "C" fn cb_show_about(_: Id, _: Sel, _: Id) {
    app().show_about();
}
extern "C" fn cb_tick(_: Id, _: Sel, _: Id) {
    app().on_tick();
}
extern "C" fn cb_window_did_resize(_: Id, _: Sel, _: Id) {
    app().layout_now();
}
extern "C" fn cb_window_will_close(_: Id, _: Sel, _: Id) {
    unsafe {
        let none = std::ptr::null_mut::<c_void>();
        let nsapp: Id = msg0(class("NSApplication"), sel("sharedApplication"));
        msg1::<(), Id>(nsapp, sel("terminate:"), none);
    }
}
extern "C" fn cb_application_will_terminate(_: Id, _: Sel, _: Id) {
    app().shutdown_engine();
}

extern "C" fn cb_terminate_after_last_window(_: Id, _: Sel, _: Id) -> i8 {
    1
}
extern "C" fn cb_supports_secure_restorable(_: Id, _: Sel, _: Id) -> i8 {
    1
}

// --- Screen view ------------------------------------------------------------

extern "C" fn cb_draw_rect(view: Id, _: Sel, _dirty: CGRect) {
    unsafe {
        let nsctx: Id = msg0(class("NSGraphicsContext"), sel("currentContext"));
        if nsctx.is_null() || view.is_null() {
            return;
        }
        let cg: CGContextRef = msg0(nsctx, sel("CGContext"));
        if cg.is_null() {
            return;
        }
        app().draw_screen(cg);
    }
}

extern "C" fn cb_accepts_first_responder(_: Id, _: Sel) -> i8 {
    1
}

extern "C" fn cb_accepts_first_mouse(_: Id, _: Sel, _: Id) -> i8 {
    1
}

extern "C" fn cb_scroll(view: Id, _: Sel, event: Id) {
    app().scroll(view, event);
}

extern "C" fn cb_mouse_down(view: Id, _: Sel, event: Id) {
    app().pointer_down(view, event);
}

extern "C" fn cb_mouse_dragged(view: Id, _: Sel, event: Id) {
    app().pointer_dragged(view, event);
}

extern "C" fn cb_mouse_up(view: Id, _: Sel, event: Id) {
    app().pointer_up(view, event);
}

// --- Toolbar view -----------------------------------------------------------

extern "C" fn cb_toolbar_draw(view: Id, _: Sel, _dirty: CGRect) {
    unsafe {
        let nsctx: Id = msg0(class("NSGraphicsContext"), sel("currentContext"));
        if nsctx.is_null() || view.is_null() {
            return;
        }
        let cg: CGContextRef = msg0(nsctx, sel("CGContext"));
        if cg.is_null() {
            return;
        }
        app().draw_toolbar(cg);
    }
}

extern "C" fn cb_toolbar_mouse_down(view: Id, _: Sel, event: Id) {
    app().toolbar_clicked(view, event);
}

extern "C" fn cb_key_down(_: Id, _: Sel, event: Id) {
    unsafe {
        let flags: c_ulong = msg0(event, sel("modifierFlags"));
        if flags & (NS_MOD_COMMAND | NS_MOD_CONTROL | NS_MOD_OPTION) != 0 {
            return;
        }
        let chars: Id = msg0(event, sel("characters"));
        let text = string_from_ns(chars);

        for ch in text.chars() {
            if key_action(ch).is_some() {
                app().key_down_char(ch);
            }
        }
    }
}
extern "C" fn cb_controls(_: Id, _: Sel, _: Id) {
    app().open_settings(false);
}
extern "C" fn cb_location(_: Id, _: Sel, _: Id) {
    app().open_settings(true);
}
extern "C" fn cb_example(_: Id, _: Sel, _: Id) {
    app().example();
}
extern "C" fn cb_gps(_: Id, _: Sel, _: Id) {
    app().send_gps();
}
extern "C" fn cb_quality(_: Id, _: Sel, sender: Id) {
    app().quality(sender);
}
extern "C" fn cb_awake(_: Id, _: Sel, sender: Id) {
    app().set_awake(sender);
}
extern "C" fn cb_toggle_bar(_: Id, _: Sel, _: Id) {
    app().toggle_bar();
}
extern "C" fn cb_wake(_: Id, _: Sel, _: Id) {
    app().engine.send(crate::engine::InputCmd::Key(224));
}
extern "C" fn cb_resign(_: Id, _: Sel, _: Id) {
    app().cancel_input();
}
extern "C" fn cb_cursor(view: Id, _: Sel) {
    unsafe {
        let cursor: Id = msg0(class("NSCursor"), sel("arrowCursor"));
        msg2::<(), _, _>(
            view,
            sel("addCursorRect:cursor:"),
            msg_rect(view, sel("visibleRect")),
            cursor,
        );
    }
}
