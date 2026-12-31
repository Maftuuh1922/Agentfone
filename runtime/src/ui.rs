//! Fixed three-widget fixture. Only host calls with platform definitions bind.
use super::{
    framework::{Framework, BUTTON, LAYOUT},
    Dex, ACT, MAIN, VIEW,
};
use std::{
    io::{self, BufRead, Write},
    path::Path,
};
const ANDROID_VIEW: &str = "Landroid/view/View;";
#[derive(Clone, Copy, PartialEq)]
enum Reg<'a> {
    Nil,
    This,
    Bundle,
    One,
    New(&'a str),
    Obj(&'a str),
    Str(&'a str),
}
#[derive(Default)]
struct Activity<'a> {
    text: Option<&'a str>,
    label: Option<&'a str>,
    stored: bool,
    listener: bool,
    vertical: bool,
    children: Vec<&'a str>,
    shown: bool,
}
fn entries(d: &Dex) -> Option<[usize; 3]> {
    let c = d.row(96, 32, 0)?;
    if d.u32(96)? != 1 || d.ty(d.u32(c)?)? != MAIN || d.ty(d.u32(c + 8)?)? != ACT {
        return None;
    }
    let mut p = d.u32(c + 24)?;
    for n in [0, 1, 1, 2] {
        if d.leb(&mut p)? != n {
            return None;
        }
    }
    if d.leb(&mut p)? != 0 {
        return None;
    }
    d.leb(&mut p)?;
    let mut result = [0; 3];
    let mut i = 0;
    for (k, (m, a)) in [
        ("<init>", ""),
        ("onClick", ANDROID_VIEW),
        ("onCreate", "Landroid/os/Bundle;"),
    ]
    .iter()
    .enumerate()
    {
        if k == 1 {
            i = 0
        }
        i += d.leb(&mut p)?;
        if d.method(i)? != (MAIN, *m, *a) || d.leb(&mut p)? & 8 != 0 {
            return None;
        }
        result[k] = d.leb(&mut p)?;
    }
    Some(result)
}
impl<'a> Activity<'a> {
    fn run(&mut self, d: &'a Dex, f: &Framework, code: usize, phase: usize) -> Option<()> {
        use Reg::*;
        let mut r = [Nil; 16];
        let n = d.u16(code)?;
        let params = d.u16(code + 2)?;
        if params != if phase == 0 { 1 } else { 2 } || n > 16 || n < params || d.u16(code + 6)? != 0
        {
            return None;
        }
        r[n - params] = This;
        if phase != 0 {
            r[n - 1] = if phase == 1 { Obj(BUTTON) } else { Bundle }
        }
        let mut pc = code + 16;
        let end = pc + 2 * d.u32(code + 12)?;
        if end > pc + 512 {
            return None;
        }
        d.0.get(pc..end)?;
        let mut parent = phase == 1;
        while pc < end {
            let w = d.u16(pc)?;
            pc += 2;
            let op = w & 255;
            let x = w >> 8;
            let a = x & 15;
            let b = x >> 4;
            if w == 14 && pc == end && parent {
                return Some(());
            }
            if a >= n {
                return None;
            }
            if op == 0x12 && b == 1 {
                r[a] = One;
                continue;
            }
            if pc >= end {
                return None;
            }
            let id = d.u16(pc)?;
            pc += 2;
            match op {
                0x1a if x < n => r[x] = Str(d.string(id)?),
                0x22 if x < n => r[x] = New(d.ty(id)?),
                0x54 | 0x5b if id == 0 && b < n && r[b] == This => {
                    let field = d.row(80, 8, id)?;
                    if d.ty(d.u16(field)?)? != MAIN
                        || d.ty(d.u16(field + 2)?)? != VIEW
                        || d.string(d.u32(field + 4)?)? != "status"
                    {
                        return None;
                    }
                    if op == 0x54 && self.stored {
                        r[a] = Obj(VIEW)
                    } else if op == 0x5b && r[a] == Obj(VIEW) {
                        self.stored = true
                    } else {
                        return None;
                    }
                }
                0x6e..=0x70 if pc < end => {
                    let pair = d.u16(pc)?;
                    pc += 2;
                    let to = pair & 15;
                    let from = (pair >> 4) & 15;
                    let (owner, m, arg) = d.method(id)?;
                    if x != if arg.is_empty() { 16 } else { 32 } || to >= n || from >= n {
                        return None;
                    }
                    f.resolve(if owner == MAIN { ACT } else { owner }, m, arg)?;
                    match (op, owner, m, arg, r[to], r[from]) {
                        (0x70, ACT, "<init>", "", This, _) if phase == 0 => parent = true,
                        (0x6f, ACT, "onCreate", "Landroid/os/Bundle;", This, Bundle)
                            if phase == 2 =>
                        {
                            parent = true
                        }
                        (
                            0x70,
                            VIEW | BUTTON | LAYOUT,
                            "<init>",
                            "Landroid/content/Context;",
                            New(t),
                            This,
                        ) if t == owner => r[to] = Obj(t),
                        (0x6e, LAYOUT, "setOrientation", "I", Obj(LAYOUT), One) => {
                            self.vertical = true
                        }
                        (0x6e, VIEW, "setText", "Ljava/lang/CharSequence;", Obj(VIEW), Str(s)) => {
                            self.text = Some(s)
                        }
                        (
                            0x6e,
                            BUTTON,
                            "setText",
                            "Ljava/lang/CharSequence;",
                            Obj(BUTTON),
                            Str(s),
                        ) => self.label = Some(s),
                        (0x6e, LAYOUT, "addView", ANDROID_VIEW, Obj(LAYOUT), Obj(t)) => {
                            self.children.push(t)
                        }
                        (
                            0x6e,
                            BUTTON,
                            "setOnClickListener",
                            "Landroid/view/View$OnClickListener;",
                            Obj(BUTTON),
                            This,
                        ) => self.listener = true,
                        (0x6e, MAIN, "setContentView", ANDROID_VIEW, This, Obj(LAYOUT))
                            if self.children == [VIEW, BUTTON] && self.vertical =>
                        {
                            self.shown = true
                        }
                        _ => return None,
                    }
                }
                _ => return None,
            }
        }
        None
    }
}
struct Session<'a> {
    app: Activity<'a>,
    dex: &'a Dex,
    framework: &'a Framework,
    click: usize,
    frame: super::screen::Frame,
}
impl Session<'_> {
    fn redraw(&mut self) -> Option<()> {
        let s = self.framework.get_text(self.app.text?)?;
        self.frame
            .draw(s, self.framework.get_text(self.app.label?)?);
        println!("{s}");
        io::stdout().flush().ok()
    }
    fn tap(&mut self, x: usize, y: usize) -> Option<()> {
        if self.frame.hit(x, y) && self.app.listener {
            self.app.run(self.dex, self.framework, self.click, 1)?;
        }
        self.redraw()
    }
    #[cfg(target_os = "macos")]
    fn window(&mut self) -> Option<()> {
        use super::screen::{H, W};
        use minifb::{MouseButton, MouseMode, Window, WindowOptions};
        let mut win = Window::new("Phone | API 37", W, H, WindowOptions::default()).ok()?;
        let mut pressed = false;
        while win.is_open() {
            let down = win.get_mouse_down(MouseButton::Left);
            if down && !pressed {
                if let Some((x, y)) = win.get_mouse_pos(MouseMode::Discard) {
                    self.tap(x as usize, y as usize)?;
                }
            }
            pressed = down;
            win.update_with_buffer(&self.frame.pixels, W, H).ok()?;
        }
        Some(())
    }
}
pub fn start(jar: &Path, apk: &Path, window: bool) -> Option<()> {
    let mut f = Framework::open(jar)?;
    let d = Dex::load(apk)?;
    let [init, click, create] = entries(&d)?;
    let mut app = Activity::default();
    app.run(&d, &f, init, 0)?;
    app.run(&d, &f, create, 2)?;
    if !(app.listener && app.shown && app.stored) {
        return None;
    }
    f.keep_text_class()?;
    let mut s = Session {
        app,
        dex: &d,
        framework: &f,
        click,
        frame: super::screen::Frame::new()?,
    };
    s.redraw()?;
    if window {
        #[cfg(target_os = "macos")]
        return s.window();
        #[cfg(not(target_os = "macos"))]
        return None;
    }
    for line in io::stdin().lock().lines() {
        let line = line.ok()?;
        match line.split_whitespace().collect::<Vec<_>>().as_slice() {
            ["click", x, y] => s.tap(x.parse().ok()?, y.parse().ok()?)?,
            ["save", path] => {
                s.frame.save(path)?;
                println!("saved");
                io::stdout().flush().ok()?;
            }
            ["quit"] => break,
            _ => return None,
        }
    }
    Some(())
}
