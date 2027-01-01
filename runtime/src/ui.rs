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
const BUILDER: &str = "Landroid/support/v7/app/AlertDialog$Builder;";
const ALERT: &str = "Landroid/support/v7/app/AlertDialog;";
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
    New(String),
    Collection(std::rc::Rc<crate::boot::Instance>),
    Listener,
    Builder,
    Pending(u32),
    Text(String),
}
struct App {
    owner: String,
    parent: String,
    methods: HashMap<(String, String), usize>,
    fields: HashMap<usize, i32>,
    layout: Option<u32>,
    widgets: Vec<Widget>,
    collections: HashMap<usize, std::rc::Rc<crate::boot::Instance>>,
    refs: HashMap<usize, (u32, String)>,
    strings: Option<Resources>,
    modal: Option<usize>,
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
            collections: HashMap::new(),
            refs: HashMap::new(),
            strings: None,
            modal: None,
        })
    }
    // Host alert binding. Listeners are opaque; dismiss without running them.
    fn show_dialog(&mut self, ids: [u32; 4]) -> Option<()> {
        let strings = self.strings.as_ref()?;
        let labels = ids
            .iter()
            .map(|id| strings.string(*id))
            .collect::<Option<Vec<_>>>()?;
        self.modal = Some(self.widgets.len());
        for (kind, rect, text, bg) in [
            ("View", [0, 0, W, H], "", Some(0xffb0b0b0)),
            ("View", [10, 236, 340, 168], "", Some(0xffffffff)),
            ("TextView", [16, 246, 328, 36], labels[0], None),
            ("TextView", [16, 282, 328, 54], labels[1], None),
            ("Button", [70, 344, 100, 44], labels[3], None),
            ("Button", [190, 344, 100, 44], labels[2], None),
        ] {
            self.widgets.push(Widget {
                kind: kind.into(),
                rect,
                text: text.into(),
                id: 0,
                size: 14.,
                color: 0xff111111,
                background: bg,
                src: None,
                click: None,
            });
        }
        Some(())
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
        let mut dialog = [0; 4];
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
            if std::env::var_os("PHONE_TRACE").is_some() {
                eprintln!("{name} pc={:04x} op={op:02x}", (p - code - 18) / 2);
            }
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
                0x22 => *r.get_mut(a)? = Reg::New(d.ty(word()?)?.into()),
                0x5b => {
                    let key = word()?;
                    let field = d.row(80, 8, key)?;
                    if d.ty(d.u16(field)?)? != self.owner || !matches!(r.get(hi)?, Reg::This) {
                        return None;
                    }
                    if let Reg::Collection(obj) = r.get(lo)? {
                        if obj.ty != d.ty(d.u16(field + 2)?)? {
                            return None;
                        }
                        self.collections.insert(key, obj.clone());
                        continue;
                    }
                    let Reg::Pending(id) = r.get(lo)? else {
                        return None;
                    };
                    self.refs
                        .insert(key, (*id, d.ty(d.u16(field + 2)?)?.into()));
                }
                0x1f if matches!(r.get(a)?, Reg::Pending(_)) => {
                    if !matches!(d.ty(word()?)?, VIEW | "Landroid/widget/EditText;") {
                        return None;
                    }
                }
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
                        2 | 3 => r.get((args >> 4) & 15)?.clone(),
                        _ => return None,
                    };
                    result = None;
                    if hi == 3 {
                        if op != 0x6e {
                            return None;
                        }
                        let (BUILDER, m, "ILandroid/content/DialogInterface$OnClickListener;") =
                            d.signature(id, BUILDER)?
                        else {
                            return None;
                        };
                        let (Reg::Builder, Reg::Int(label), Reg::Listener) =
                            (first, second, r.get((args >> 8) & 15)?)
                        else {
                            return None;
                        };
                        dialog[match m {
                            "setPositiveButton" => 2,
                            "setNegativeButton" => 3,
                            _ => return None,
                        }] = label as u32;
                        result = Some(Reg::Builder);
                        continue;
                    }
                    let ret = if d.signature(id, BUILDER).is_some() {
                        BUILDER
                    } else if d.signature(id, ALERT).is_some() {
                        ALERT
                    } else if d.method(id).is_some() {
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
                        (0x70, o, "<init>", "", "V", Reg::New(ty), Reg::Nil)
                            if ty == o && o.starts_with("Ljava/util/") =>
                        {
                            *r.get_mut(args & 15)? =
                                Reg::Collection(std::rc::Rc::new(crate::boot::construct(o)?));
                        }
                        (
                            0x70,
                            BUILDER,
                            "<init>",
                            "Landroid/content/Context;",
                            "V",
                            Reg::New(ty),
                            Reg::This,
                        ) if ty == BUILDER => {
                            *r.get_mut(args & 15)? = Reg::Builder;
                            dialog = [0; 4];
                        }
                        (0x70, o, "<init>", t, "V", Reg::New(ty), Reg::This)
                            if ty == o
                                && t == self.owner
                                && o.starts_with(&format!(
                                    "{}$",
                                    self.owner.strip_suffix(';')?
                                )) =>
                        {
                            *r.get_mut(args & 15)? = Reg::Listener;
                        }
                        (0x6e, BUILDER, m, "I", BUILDER, Reg::Builder, Reg::Int(id)) => {
                            dialog[match m {
                                "setTitle" => 0,
                                "setMessage" => 1,
                                _ => return None,
                            }] = id as u32;
                            result = Some(Reg::Builder);
                        }
                        (0x6e, BUILDER, "show", "", ALERT, Reg::Builder, Reg::Nil) => {
                            self.show_dialog(dialog)?
                        }
                        (0x6e, o, "findViewById", "I", OBJECT, Reg::This, Reg::Int(id))
                            if o == self.owner
                                && self.layout.is_some()
                                && self.widgets.is_empty()
                                && id != 0 =>
                        {
                            result = Some(Reg::Pending(id as u32))
                        }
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
    fn key(&mut self, key: usize) -> Option<()> {
        if let Some(i) = self.focus {
            let text = &mut self.app.widgets.get_mut(i)?.text;
            match key {
                8 | 127 => {
                    text.pop();
                }
                32..=126 if text.len() < 128 => text.push(key as u8 as char),
                _ => {}
            }
        }
        self.redraw()
    }
    fn tap(&mut self, x: usize, y: usize) -> Option<()> {
        self.focus = None;
        if let Some(base) = self.app.modal {
            if layout::hit(self.app.widgets.get(base..)?, x, y).is_some() {
                self.app.widgets.truncate(base);
                self.app.modal = None;
            }
            return self.redraw();
        }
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
                2 => self.key(x)?,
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
    for (id, ty) in app.refs.values() {
        let view = app.widgets.iter().find(|v| v.id == *id)?;
        if *ty != format!("Landroid/widget/{};", view.kind) {
            return None;
        }
    }
    if d.0.windows(BUILDER.len()).any(|s| s == BUILDER.as_bytes()) {
        app.strings = Some(res)
    } else {
        drop(res)
    }
    drop((root, z));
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
            ["key", code] => s.key(code.parse().ok()?)?,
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
