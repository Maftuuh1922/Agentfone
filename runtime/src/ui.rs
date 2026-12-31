//! Trusted, locally built APKs. Interpret app calls, bind selected platform APIs.
use super::{
    framework::Framework,
    layout::{self, Widget},
    resources::{self, Node, Resources, Value},
    screen::{Frame, H, W},
    Dex, ACT, VIEW,
};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, BufRead, Read, Write},
    path::Path,
};
use zip::ZipArchive;
const OBJECT: &str = "Landroid/view/View;";
const BUNDLE: &str = "Landroid/os/Bundle;";
const COMPAT: &str = "Landroid/support/v7/app/AppCompatActivity;";
fn entry(apk: &mut ZipArchive<File>, name: &str) -> Option<Vec<u8>> {
    let f = apk.by_name(name).ok()?;
    let size = f.size();
    if size > 16 << 20 {
        return None;
    }
    let mut data = Vec::with_capacity(size as usize);
    f.take(size + 1).read_to_end(&mut data).ok()?;
    (data.len() == size as usize).then_some(data)
}
fn attr<'a>(n: &'a Node, k: &str) -> Option<&'a str> {
    if let Value::Text(t) = n.attrs.get(k)? {
        Some(t)
    } else {
        None
    }
}
fn launch(m: Node) -> Option<String> {
    let pkg = attr(&m, "package")?;
    let a = m
        .children
        .iter()
        .find(|e| e.name == "application")?
        .children
        .iter()
        .find(|a| {
            a.name == "activity"
                && a.children.iter().any(|f| {
                    f.name == "intent-filter"
                        && [
                            ("action", "android.intent.action.MAIN"),
                            ("category", "android.intent.category.LAUNCHER"),
                        ]
                        .iter()
                        .all(|(tag, v)| {
                            f.children
                                .iter()
                                .any(|x| x.name == *tag && attr(x, "name") == Some(*v))
                        })
                })
        })?;
    let n = attr(a, "name")?;
    let full = if n.starts_with('.') {
        format!("{pkg}{n}")
    } else if n.contains('.') {
        n.into()
    } else {
        format!("{pkg}.{n}")
    };
    Some(format!("L{};", full.replace('.', "/")))
}
#[derive(Clone)]
enum Reg {
    Nil,
    This,
    Bundle,
    Int(i32),
    View(usize),
    Text(String),
}
struct App {
    owner: String,
    parent: String,
    methods: HashMap<(String, String), usize>,
    fields: HashMap<usize, i32>,
    layout: Option<u32>,
    widgets: Vec<Widget>,
}
impl App {
    fn load(d: &Dex, owner: String) -> Option<Self> {
        let c = (0..d.u32(96)?).find_map(|i| {
            let c = d.row(96, 32, i)?;
            (d.ty(d.u32(c)?)? == owner).then_some(c)
        })?;
        let parent = d.ty(d.u32(c + 8)?)?.to_owned();
        if parent != ACT && parent != COMPAT {
            return None;
        }
        let mut p = d.u32(c + 24)?;
        let fields = d.leb(&mut p)? + d.leb(&mut p)?;
        let counts = [d.leb(&mut p)?, d.leb(&mut p)?];
        for _ in 0..fields {
            d.leb(&mut p)?;
            d.leb(&mut p)?;
        }
        let mut methods = HashMap::new();
        for count in counts {
            let mut idx = 0;
            for _ in 0..count {
                idx += d.leb(&mut p)?;
                let flags = d.leb(&mut p)?;
                let code = d.leb(&mut p)?;
                if let Some((ty, name, arg)) = d.method(idx) {
                    if ty == owner && flags & 8 == 0 && code != 0 {
                        methods.insert((name.into(), arg.into()), code);
                    }
                }
            }
        }
        Some(Self {
            owner,
            parent,
            methods,
            fields: HashMap::new(),
            layout: None,
            widgets: vec![],
        })
    }
    fn run(
        &mut self,
        d: &Dex,
        name: &str,
        arg: &str,
        input: Reg,
        depth: usize,
        fuel: &mut usize,
    ) -> Option<()> {
        if depth > 12 {
            return None;
        }
        let code = *self.methods.get(&(name.to_owned(), arg.to_owned()))?;
        let n = d.u16(code)?;
        let count = d.u16(code + 2)?;
        if n > 16 || n < count || count != 1 + usize::from(!arg.is_empty()) {
            return None;
        }
        let mut r = vec![Reg::Nil; n];
        r[n - count] = Reg::This;
        if count == 2 {
            r[n - 1] = input
        }
        let mut result = None;
        let mut p = code + 16;
        let end = p + 2 * d.u32(code + 12)?;
        d.0.get(p..end)?;
        while p < end {
            *fuel = fuel.checked_sub(1)?;
            let ins = d.u16(p)?;
            let op = ins & 255;
            let a = ins >> 8;
            let lo = a & 15;
            let hi = a >> 4;
            p += 2;
            let mut word = || {
                if p >= end {
                    return None;
                }
                let v = d.u16(p)?;
                p += 2;
                Some(v)
            };
            match op {
                0x0e => return Some(()),
                0x0c => *r.get_mut(a)? = result.take()?,
                0x12 => *r.get_mut(lo)? = Reg::Int((ins as i16 >> 12) as i32),
                0x14 => *r.get_mut(a)? = Reg::Int((word()? | (word()? << 16)) as i32),
                0x15 => *r.get_mut(a)? = Reg::Int((word()? << 16) as i32),
                0x1a => *r.get_mut(a)? = Reg::Text(d.string(word()?)?.into()),
                0x1f => {
                    let Reg::View(i) = r.get(a)? else { return None };
                    if d.ty(word()?)? != VIEW || self.widgets.get(*i)?.kind != "TextView" {
                        return None;
                    }
                }
                0x52 | 0x59 => {
                    let key = word()?;
                    let f = d.row(80, 8, key)?;
                    if d.ty(d.u16(f)?)? != self.owner
                        || d.ty(d.u16(f + 2)?)? != "I"
                        || !matches!(r.get(hi)?, Reg::This)
                    {
                        return None;
                    }
                    if op == 0x52 {
                        *r.get_mut(lo)? = Reg::Int(*self.fields.get(&key).unwrap_or(&0))
                    } else {
                        let Reg::Int(v) = r.get(lo)? else { return None };
                        self.fields.insert(key, *v);
                    }
                }
                0xd8 => {
                    let w = word()?;
                    let Reg::Int(v) = r.get(w & 255)? else {
                        return None;
                    };
                    let v = v.wrapping_add((w as i16 >> 8) as i32);
                    *r.get_mut(a)? = Reg::Int(v)
                }
                0x6e..=0x71 => {
                    let id = word()?;
                    let args = word()?;
                    let first = r.get(args & 15)?.clone();
                    let second = match hi {
                        1 => Reg::Nil,
                        2 => r.get((args >> 4) & 15)?.clone(),
                        _ => return None,
                    };
                    result = None;
                    let ret = if d.method(id).is_some() {
                        "V"
                    } else if d.signature(id, OBJECT).is_some() {
                        OBJECT
                    } else {
                        "Ljava/lang/String;"
                    };
                    let (ty, m, t) = d.signature(id, ret)?;
                    if hi != usize::from(op != 0x71) + usize::from(!t.is_empty()) {
                        return None;
                    }
                    match (op, ty, m, t, ret, first, second) {
                        (0x70, o, "<init>", "", "V", Reg::This, Reg::Nil) if o == self.parent => {}
                        (0x6f, o, "onCreate", BUNDLE, "V", Reg::This, Reg::Bundle)
                            if o == self.parent => {}
                        (0x6e, o, "setContentView", "I", "V", Reg::This, Reg::Int(id))
                            if o == self.owner && self.layout.is_none() =>
                        {
                            self.layout = Some(id as u32)
                        }
                        (0x6e, o, "findViewById", "I", OBJECT, Reg::This, Reg::Int(id))
                            if o == self.owner && id != 0 =>
                        {
                            result = Some(Reg::View(
                                self.widgets.iter().position(|w| w.id == id as u32)?,
                            ))
                        }
                        (
                            0x71,
                            "Ljava/lang/String;",
                            "valueOf",
                            "I",
                            "Ljava/lang/String;",
                            Reg::Int(v),
                            Reg::Nil,
                        ) => result = Some(Reg::Text(v.to_string())),
                        (
                            0x6e,
                            VIEW,
                            "setText",
                            "Ljava/lang/CharSequence;",
                            "V",
                            Reg::View(i),
                            Reg::Text(s),
                        ) => self.widgets.get_mut(i)?.text = s,
                        (0x6e, o, method, "I", "V", Reg::This, v @ Reg::Int(_))
                            if o == self.owner =>
                        {
                            self.run(d, method, "I", v, depth + 1, fuel)?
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
#[cfg(target_os = "macos")]
static SPARE: std::sync::Mutex<Option<Frame>> = std::sync::Mutex::new(None);
#[cfg(target_os = "macos")]
extern "C" fn recycle(token: *mut std::ffi::c_void) {
    // SAFETY: exactly one release per non-null Box transferred to phone_next.
    let frame = unsafe { Box::from_raw(token.cast::<Frame>()) };
    if let Ok(mut spare) = SPARE.lock() {
        *spare = Some(*frame);
    }
}
struct Session<'a> {
    app: App,
    dex: &'a Dex,
    getter: super::framework::TextGetter,
    displayed: Option<Vec<String>>,
    frame: Frame,
    images: HashMap<String, Vec<u8>>,
    focus: Option<usize>,
}
impl Session<'_> {
    fn redraw(&mut self) -> Option<()> {
        let texts = self
            .app
            .widgets
            .iter()
            .filter(|w| w.kind == "TextView" || (w.kind == "EditText" && !w.text.is_empty()))
            .map(|v| self.getter.run(&v.text))
            .collect::<Option<Vec<_>>>()?;
        let labels: Vec<_> = self.app.widgets.iter().map(|w| w.text.clone()).collect();
        if self.displayed.as_ref() != Some(&labels) {
            #[cfg(target_os = "macos")]
            if self.frame.pixels.is_empty() {
                let mut surface = match SPARE.lock().ok()?.take() {
                    Some(frame) => frame,
                    None => Frame::new()?,
                };
                self.frame.swap_surface(&mut surface);
            }
            self.frame.draw(&self.app.widgets, &self.images)?;
            self.displayed = Some(labels);
        }
        println!("{}", texts.join(" | "));
        io::stdout().flush().ok()
    }
    fn tap(&mut self, x: usize, y: usize) -> Option<()> {
        self.focus = None;
        if let Some(i) = layout::hit(&self.app.widgets, x, y) {
            if self.app.widgets.get(i)?.kind == "EditText" {
                self.focus = Some(i);
            }
            if let Some(method) = self.app.widgets.get(i)?.click.clone() {
                self.app
                    .run(self.dex, &method, OBJECT, Reg::View(i), 0, &mut 4096)?;
            }
        }
        self.redraw()
    }
    #[cfg(target_os = "macos")]
    fn window(&mut self) -> Option<()> {
        extern "C" {
            fn phone_next(
                token: *mut std::ffi::c_void,
                release: extern "C" fn(*mut std::ffi::c_void),
                pixels: *const u32,
                w: usize,
                h: usize,
                x: *mut usize,
                y: *mut usize,
            ) -> i32;
        }
        loop {
            let (mut x, mut y) = (0, 0);
            let (token, data) = if self.frame.pixels.is_empty() {
                (std::ptr::null_mut(), std::ptr::null())
            } else {
                if self.frame.pixels.len() != W * H {
                    return None;
                }
                let mut frame = Box::<Frame>::default();
                self.frame.swap_surface(&mut frame);
                let data = frame.pixels.as_ptr();
                (Box::into_raw(frame).cast(), data)
            };
            // SAFETY: the provider owns the immutable frame until its one
            // release callback. Output pointers live only for this call.
            match unsafe { phone_next(token, recycle, data, W, H, &mut x, &mut y) } {
                1 if x < W && y < H => self.tap(x, y)?,
                0 => return Some(()),
                _ => return None,
            }
        }
    }
}
pub fn start(jar: &Path, apk: &Path, window: bool) -> Option<()> {
    let f = Framework::open_ui(jar)?;
    f.resolve(ACT, "onCreate", BUNDLE)?;
    f.resolve(ACT, "setContentView", "I")?;
    f.resolve(VIEW, "setText", "Ljava/lang/CharSequence;")?;
    f.lookup(ACT, "findViewById", "I", OBJECT)?;

    let file = File::open(apk).ok()?;
    if file.metadata().ok()?.len() > 32 << 20 {
        return None;
    }
    let mut z = ZipArchive::new(file).ok()?;
    let d = Dex(entry(&mut z, "classes.dex")?);
    if !matches!(d.0.get(..8)?, b"dex\n035\0" | b"dex\n038\0") || d.u32(32)? != d.0.len() {
        return None;
    }
    let owner = launch(resources::xml(&entry(&mut z, "AndroidManifest.xml")?)?)?;
    let mut app = App::load(&d, owner)?;
    app.run(&d, "<init>", "", Reg::Nil, 0, &mut 4096)?;
    app.run(&d, "onCreate", BUNDLE, Reg::Bundle, 0, &mut 4096)?;
    f.inflater()?;
    let res = Resources::parse(&entry(&mut z, "resources.arsc")?)?;
    let path = res.string(app.layout?)?;
    let root = resources::xml(&entry(&mut z, path)?)?;
    app.widgets = layout::inflate(&root, &res, W, H, 1., 1.)?;
    let mut images = HashMap::new();
    for w in &app.widgets {
        if let Some(path) = &w.src {
            images.insert(path.clone(), entry(&mut z, path)?);
        }
    }
    drop((root, z, res));
    let getter = f.text_getter()?;
    drop(f);
    let mut s = Session {
        app,
        dex: &d,
        getter,
        displayed: None,
        frame: Frame::new()?,
        images,
        focus: None,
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
            ["edit", text] if text.is_ascii() && text.len() <= 128 => {
                s.app.widgets.get_mut(s.focus?)?.text = (*text).into();
                s.redraw()?;
            }
            ["bounds"] => {
                for w in &s.app.widgets {
                    println!("{} {:?} {}", w.kind, w.rect, w.text)
                }
            }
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
