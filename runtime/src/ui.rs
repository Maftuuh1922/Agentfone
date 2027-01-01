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
const FAB: &str = "Landroid/support/design/widget/FloatingActionButton;";
#[path = "recycler.rs"]
mod recycler;
const LINEAR: &str = "Landroid/support/v7/widget/LinearLayoutManager;";
const RECYCLER: &str = "Landroid/support/v7/widget/RecyclerView;";
const BAR: &str = "Landroid/support/v7/widget/Toolbar;";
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
    Class(String),
    Intent(Intent),
    Returned(i32, i32, Intent),
    Int(i32),
    View(usize),
    New(String),
    StringBuilder(std::rc::Rc<std::cell::RefCell<String>>),
    Collection(std::rc::Rc<crate::boot::Instance>),
    Context,
    Toast(String),
    Adapter(std::rc::Rc<recycler::Adapter>),
    Linear,
    Listener,
    Builder,
    Pending(u32),
    Text(String),
}

#[derive(Clone, Default)]
struct Intent {
    target: Option<String>,
    extras: HashMap<String, String>,
}
const RESULT: &str = "IILandroid/content/Intent;";
// Decode encoded_array_item entries in static field order, not field-id order.
fn static_values(d: &Dex, offset: usize, ids: &[usize]) -> Option<HashMap<usize, Reg>> {
    let mut p = offset;
    let count = if offset == 0 { 0 } else { d.leb(&mut p)? };
    if count > ids.len() {
        return None;
    }
    let mut out = HashMap::new();
    for (i, &id) in ids.iter().enumerate() {
        let field = d.row(80, 8, id)?;
        let ty = d.ty(d.u16(field + 2)?)?;
        let value = if i >= count {
            if ty.starts_with(['L', '[']) {
                Reg::Nil
            } else {
                Reg::Int(0)
            }
        } else {
            let tag = *d.0.get(p)?;
            p += 1;
            let n = tag >> 5;
            match tag & 31 {
                30 if n == 0 => Reg::Nil,
                31 if n <= 1 => Reg::Int(n.into()),
                kind @ (0 | 2 | 3 | 4 | 23) if n <= 3 => {
                    let mut v = 0u32;
                    for k in 0..=n {
                        v |= u32::from(*d.0.get(p)?) << (8 * k);
                        p += 1;
                    }
                    if kind == 23 {
                        Reg::Text(d.string(v as usize)?.into())
                    } else if kind == 3 {
                        Reg::Int(v as i32)
                    } else {
                        let s = 8 * (3 - n);
                        Reg::Int(((v << s) as i32) >> s)
                    }
                }
                _ => return None,
            }
        };
        out.insert(id, value);
    }
    Some(out)
}
fn call_descriptor(d: &Dex, id: usize) -> Option<String> {
    let m = d.row(88, 8, id)?;
    let proto = d.row(72, 12, d.u16(m + 2)?)?;
    let list = d.u32(proto + 8)?;
    let mut s = format!("{}(", d.string(d.u32(m + 4)?)?);
    if list != 0 {
        let n = d.u32(list)?;
        if n > 4 {
            return None;
        }
        for i in 0..n {
            s.push_str(d.ty(d.u16(list + 4 + i * 2)?)?)
        }
    }
    s.push(')');
    s.push_str(d.ty(d.u32(proto + 4)?)?);
    Some(s)
}
struct App {
    recycler: Option<u32>,
    adapter: Option<std::rc::Rc<recycler::Adapter>>,
    linear: bool,
    objects: HashMap<usize, Reg>,
    bar: Option<u32>,
    fab: Option<u32>,
    statics: HashMap<usize, Reg>,
    incoming: Intent,
    launch: Option<(Intent, i32)>,
    reply: Option<(Intent, i32)>,
    finished: bool,
    deferred: HashMap<u32, String>,
    hidden: HashMap<usize, Widget>,
    owner: String,
    parent: String,
    methods: Vec<(usize, usize)>,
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
        let c = d.definition(&owner)?;
        let parent = d.ty(d.u32(c + 8)?)?.to_owned();
        if parent != ACT && parent != COMPAT {
            return None;
        }
        let mut p = d.u32(c + 24)?;
        let static_count = d.leb(&mut p)?;
        let fields = static_count + d.leb(&mut p)?;
        let counts = [d.leb(&mut p)?, d.leb(&mut p)?];
        let mut ids = vec![];
        let mut field = 0;
        for i in 0..fields {
            let delta = d.leb(&mut p)?;
            if i < static_count {
                field += delta;
                ids.push(field);
            }
            d.leb(&mut p)?;
        }
        let mut methods = Vec::new();
        for count in counts {
            let mut idx = 0;
            for _ in 0..count {
                idx += d.leb(&mut p)?;
                let flags = d.leb(&mut p)?;
                let code = d.leb(&mut p)?;
                if let Some((ty, name, _)) = d.method(idx) {
                    if ty == owner && (flags & 8 == 0 || name == "<clinit>") && code != 0 {
                        methods.push((idx, code));
                    }
                }
            }
        }
        let mut app = Self {
            recycler: None,
            adapter: None,
            linear: false,
            objects: HashMap::new(),
            bar: None,
            fab: None,
            statics: static_values(d, d.u32(c + 28)?, &ids)?,
            incoming: Intent::default(),
            launch: None,
            reply: None,
            finished: false,
            deferred: HashMap::new(),
            hidden: HashMap::new(),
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
        };
        if app.code_for(d, "<clinit>", "").is_some() {
            app.run(d, "<clinit>", "", Reg::Nil, (0, &mut 4096), None)?;
        }
        Some(app)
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
    // Keep DEX indices, not owned copies of names and prototypes.
    fn code_for(&self, d: &Dex, name: &str, arg: &str) -> Option<usize> {
        self.methods.iter().rev().find_map(|&(id, code)| {
            let (_, n, a) = d.method(id)?;
            (n == name && a == arg).then_some(code)
        })
    }
    fn run(
        &mut self,
        d: &Dex,
        name: &str,
        arg: &str,
        input: Reg,
        (depth, fuel): (usize, &mut usize),
        mut apk: Option<&mut ZipArchive<File>>,
    ) -> Option<()> {
        if depth > 12 {
            return None;
        }
        let code = self.code_for(d, name, arg)?;
        let n = d.u16(code)?;
        let count = d.u16(code + 2)?;
        let expected = match (name, arg) {
            ("<clinit>", "") => 0,
            ("onActivityResult", RESULT) => 4,
            (_, "") => 1,
            _ => 2,
        };
        if n > 16 || n < count || count != expected {
            return None;
        }
        let mut r = vec![Reg::Nil; n];
        if count > 0 {
            r[n - count] = Reg::This;
        }
        if count == 2 {
            r[n - 1] = input
        } else if count == 4 {
            let Reg::Returned(req, status, intent) = input else {
                return None;
            };
            r[n - 3] = Reg::Int(req);
            r[n - 2] = Reg::Int(status);
            r[n - 1] = Reg::Intent(intent);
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
                0x13 => *r.get_mut(a)? = Reg::Int(word()? as i16 as i32),
                0x28 => {
                    let delta = a as i8;
                    if delta == 0 {
                        return None;
                    }
                    p = (p - 2).checked_add_signed(isize::from(delta) * 2)?;
                    if p < code + 16 || p >= end {
                        return None;
                    }
                }
                0x14 => *r.get_mut(a)? = Reg::Int((word()? | (word()? << 16)) as i32),
                0x15 => *r.get_mut(a)? = Reg::Int((word()? << 16) as i32),
                0x1a => *r.get_mut(a)? = Reg::Text(d.string(word()?)?.into()),
                0x1c => *r.get_mut(a)? = Reg::Class(d.ty(word()?)?.into()),
                0x60 | 0x62..=0x66 => {
                    let id = word()?;
                    let v = self.statics.get(&id)?;
                    if (op == 0x62) != matches!(v, Reg::Text(_) | Reg::Nil) {
                        return None;
                    }
                    *r.get_mut(a)? = v.clone();
                }
                0x67 | 0x69..=0x6d if name == "<clinit>" => {
                    *self.statics.get_mut(&word()?)? = r.get(a)?.clone();
                }
                0x33 | 0x35 => {
                    let delta = word()? as i16;
                    let (Reg::Int(x), Reg::Int(y)) = (r.get(lo)?, r.get(hi)?) else {
                        return None;
                    };
                    let taken = if op == 0x35 { x >= y } else { x != y };
                    if taken {
                        if delta < 2 {
                            return None;
                        }
                        p += 2 * (delta as usize - 2);
                    }
                }
                0x54 if matches!(r.get(hi)?, Reg::This) => {
                    let key = word()?;
                    if let Some(list) = self.collections.get(&key) {
                        *r.get_mut(lo)? = Reg::Collection(list.clone());
                        continue;
                    }
                    if let Some(obj) = self.objects.get(&key) {
                        *r.get_mut(lo)? = obj.clone();
                        continue;
                    }
                    let (id, ty) = self.refs.get(&key)?;
                    if ty == RECYCLER && self.recycler == Some(*id) {
                        *r.get_mut(lo)? = Reg::Pending(*id);
                        continue;
                    }
                    let idx = self.widgets.iter().position(|w| w.id == *id)?;
                    *r.get_mut(lo)? = Reg::View(idx);
                }
                0x22 => *r.get_mut(a)? = Reg::New(d.ty(word()?)?.into()),
                0x5b => {
                    let key = word()?;
                    let field = d.row(80, 8, key)?;
                    if d.ty(d.u16(field)?)? != self.owner || !matches!(r.get(hi)?, Reg::This) {
                        return None;
                    }
                    if let Reg::Adapter(obj) = r.get(lo)? {
                        if obj.ty != d.ty(d.u16(field + 2)?)? {
                            return None;
                        }
                        self.objects.insert(key, r.get(lo)?.clone());
                        continue;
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
                    match d.ty(word()?)? {
                        RECYCLER => {
                            let Reg::Pending(id) = r.get(a)? else {
                                return None;
                            };
                            self.recycler = Some(*id);
                            // onCreate runs before inflation. Require an exact XML match.
                            let z = apk.as_deref_mut()?;
                            let res = Resources::parse(&entry(z, "resources.arsc")?)?;
                            let root = resources::xml(&entry(z, res.string(self.layout?)?)?)?;
                            let inner = included_content(&root, &res, z)?;
                            let mut matches = inner
                                .children
                                .iter()
                                .filter(|n| n.attrs.get("id") == Some(&Value::Ref(*id)));
                            if matches.next()?.name != "android.support.v7.widget.RecyclerView"
                                || matches.next().is_some()
                            {
                                return None;
                            }
                        }
                        VIEW | "Landroid/widget/EditText;" | BAR | FAB => (),
                        _ => return None,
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
                        2..=4 => r.get((args >> 4) & 15)?.clone(),
                        _ => return None,
                    };
                    result = None;
                    let owner = d.ty(d.u16(d.row(88, 8, id)?)?)?;
                    let sig = call_descriptor(d, id)?;
                    let third = if hi >= 3 {
                        r.get((args >> 8) & 15)?.clone()
                    } else {
                        Reg::Nil
                    };
                    match (op,owner,sig.as_str(),hi,&first,&second,&third){
                    (0x70,o,"<init>(Landroid/content/Context;Ljava/util/LinkedList;)V",3,Reg::New(t),Reg::This,Reg::Collection(list)) if o==t=>{r[args&15]=Reg::Adapter(std::rc::Rc::new(recycler::Adapter::bind(d,o,list.clone())?));continue;}
                    (0x6e,RECYCLER,"setAdapter(Landroid/support/v7/widget/RecyclerView$Adapter;)V",2,Reg::Pending(id),Reg::Adapter(adapter),_) if self.recycler==Some(*id)=>{self.adapter=Some(adapter.clone());continue;}
                    (0x70,LINEAR,"<init>(Landroid/content/Context;)V",2,Reg::New(t),Reg::This,_) if t==LINEAR=>{r[args&15]=Reg::Linear;continue;}
                    (0x6e,RECYCLER,"setLayoutManager(Landroid/support/v7/widget/RecyclerView$LayoutManager;)V",2,Reg::Pending(id),Reg::Linear,_) if self.recycler==Some(*id)=>{self.linear=true;continue;}
                    _=>()}
                    const SB: &str = "Ljava/lang/StringBuilder;";
                    match (op, owner, sig.as_str(), hi, &first, &second) {
                        (
                            0x70,
                            SB,
                            "<init>(Ljava/lang/String;)V",
                            2,
                            Reg::New(ty),
                            Reg::Text(text),
                        ) if ty == SB => {
                            r[args & 15] = Reg::StringBuilder(std::rc::Rc::new(
                                std::cell::RefCell::new(text.clone()),
                            ));
                            continue;
                        }
                        (
                            0x6e,
                            SB,
                            "append(I)Ljava/lang/StringBuilder;",
                            2,
                            Reg::StringBuilder(s),
                            Reg::Int(n),
                        ) => {
                            let mut text = s.try_borrow_mut().ok()?;
                            if text.len() > 4096 {
                                return None;
                            }
                            text.push_str(&n.to_string());
                            result = Some(first.clone());
                            continue;
                        }
                        (0x6e, SB, "toString()Ljava/lang/String;", 1, Reg::StringBuilder(s), _) => {
                            result = Some(Reg::Text(s.try_borrow().ok()?.clone()));
                            continue;
                        }
                        (
                            0x6e,
                            "Ljava/util/LinkedList;",
                            "addLast(Ljava/lang/Object;)V",
                            2,
                            Reg::Collection(list),
                            Reg::Text(value),
                        ) if list.ty == owner => {
                            let mut items = list.strings.try_borrow_mut().ok()?;
                            if items.len() >= 1024 || value.len() > 4096 {
                                return None;
                            }
                            items.push(value.clone());
                            if std::env::var_os("PHONE_TRACE").is_some() {
                                eprintln!("LinkedList size={}", items.len());
                            }
                            continue;
                        }
                        _ => {}
                    }
                    const INTENT: &str = "Landroid/content/Intent;";
                    match (op,owner,sig.as_str(),hi,&first,&second,third){
                     (0x6e,o,"setSupportActionBar(Landroid/support/v7/widget/Toolbar;)V",2,Reg::This,Reg::Pending(id),_) if o==self.owner=>{self.bar=Some(*id);continue},
                     (0x6e,FAB,"setOnClickListener(Landroid/view/View$OnClickListener;)V",2,Reg::Pending(id),Reg::Listener,_)=>{self.fab=Some(*id);continue},
                     (0x6e,o,"getString(I)Ljava/lang/String;",2,Reg::This,Reg::Int(id),_) if o==self.owner=>{result=Some(Reg::Text(self.strings.as_ref()?.string(*id as u32)?.into()));continue},
                     (0x6e,o,"getApplicationContext()Landroid/content/Context;",1,Reg::This,_,_) if o==self.owner=>{result=Some(Reg::Context);continue},
                     (0x71,"Landroid/widget/Toast;","makeText(Landroid/content/Context;Ljava/lang/CharSequence;I)Landroid/widget/Toast;",3,Reg::Context,Reg::Text(text),Reg::Int(_))=>{result=Some(Reg::Toast(text.clone()));continue},
                     (0x6e,"Landroid/widget/Toast;","show()V",1,Reg::Toast(text),_,_)=>{
                        if self.widgets.last()?.kind=="Toast" {self.widgets.pop();}
                        self.widgets.push(Widget{kind:"Toast".into(),rect:[16,H-74,W-32,48],text:text.clone(),size:14.,color:0xffffffff,background:Some(0xff303030),id:0,src:None,click:None});continue},
                     (0x6e,o,_,2,Reg::This,Reg::Text(s),_) if o==self.owner && matches!(d.method(id)?,(_,_,"Ljava/lang/String;"))=>{self.run(d,d.method(id)?.1,"Ljava/lang/String;",Reg::Text(s.clone()),(depth+1,fuel),apk.as_deref_mut())?;continue},
                     (0x71,"Landroid/util/Log;","d(Ljava/lang/String;Ljava/lang/String;)I",2,Reg::Text(_),Reg::Text(_),_)=>continue,
                     (0x70,INTENT,"<init>(Landroid/content/Context;Ljava/lang/Class;)V",3,Reg::New(t),Reg::This,Reg::Class(target)) if t==INTENT=>{r[args&15]=Reg::Intent(Intent{target:Some(target),..Default::default()});continue},
                     (0x70,INTENT,"<init>()V",1,Reg::New(t),_,_) if t==INTENT=>{r[args&15]=Reg::Intent(Intent::default());continue},
                     (0x6e,INTENT,"putExtra(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",3,Reg::Intent(v),Reg::Text(k),Reg::Text(s))=>{let mut v=v.clone();v.extras.insert(k.clone(),s);r[args&15]=Reg::Intent(v.clone());result=Some(Reg::Intent(v));continue},
                     (0x6e,INTENT,"getStringExtra(Ljava/lang/String;)Ljava/lang/String;",2,Reg::Intent(v),Reg::Text(k),_)=>{result=Some(Reg::Text(v.extras.get(k)?.clone()));continue},
                     (0x6e,o,"getIntent()Landroid/content/Intent;",1,Reg::This,_,_) if o==self.owner=>{result=Some(Reg::Intent(self.incoming.clone()));continue},
                     (0x6e,o,"startActivityForResult(Landroid/content/Intent;I)V",3,Reg::This,Reg::Intent(v),Reg::Int(req)) if o==self.owner=>{self.launch=Some((v.clone(),req));continue},
                     (0x6e,o,"setResult(ILandroid/content/Intent;)V",3,Reg::This,Reg::Int(status),Reg::Intent(v)) if o==self.owner=>{self.reply=Some((v,*status));continue},
                     (0x6e,o,"finish()V",1,Reg::This,_,_) if o==self.owner=>{self.finished=true;continue},
                     (0x6f,o,"onActivityResult(IILandroid/content/Intent;)V",4,Reg::This,Reg::Int(_),Reg::Int(_)) if o==self.parent && matches!(r.get(args>>12)?,Reg::Intent(_))=>continue,
                     (0x6e,"Landroid/widget/EditText;","getText()Landroid/text/Editable;",1,Reg::View(i),_,_)=>{result=Some(Reg::Text(self.widgets.get(*i)?.text.clone()));continue},
                     (0x6e,"Ljava/lang/Object;","toString()Ljava/lang/String;",1,Reg::Text(_),_,_)=>{result=Some(first);continue},
                     (0x6e,VIEW,"setText(Ljava/lang/CharSequence;)V",2,Reg::Pending(id),Reg::Text(text),_)=>{self.deferred.insert(*id,text.clone());continue},
                     (0x6e,VIEW,"setVisibility(I)V",2,Reg::View(i),Reg::Int(0),_)=>{if let Some(v)=self.hidden.remove(i){self.widgets[*i]=v;}continue},
                     _=>{}
                    }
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
                        ) => {
                            if let Some(v) = self.hidden.get_mut(&i) {
                                v.text = s;
                            } else {
                                self.widgets.get_mut(i)?.text = s;
                            }
                        }
                        (0x6e, o, method, "I", "V", Reg::This, v @ Reg::Int(_))
                            if o == self.owner =>
                        {
                            self.run(d, method, "I", v, (depth + 1, fuel), apk.as_deref_mut())?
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
    archive: ZipArchive<File>,
    caller: Option<(App, Images, i32)>,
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
            .filter(|w| {
                matches!(w.kind.as_str(), "TextView" | "Toast")
                    || (w.kind == "EditText" && !w.text.is_empty())
            })
            .map(|v| self.getter.run(&v.text))
            .collect::<Option<Vec<_>>>()?;
        if !self
            .displayed
            .as_ref()
            .is_some_and(|labels| labels.iter().eq(self.app.widgets.iter().map(|w| &w.text)))
        {
            #[cfg(target_os = "macos")]
            if self.frame.pixels.is_empty() {
                let mut surface = match SPARE.lock().ok()?.take() {
                    Some(frame) => frame,
                    None => Frame::new()?,
                };
                self.frame.swap_surface(&mut surface);
            }
            self.frame.draw(&self.app.widgets, &self.images)?;
            self.displayed = Some(self.app.widgets.iter().map(|w| w.text.clone()).collect());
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
                self.app.run(
                    self.dex,
                    &method,
                    OBJECT,
                    Reg::View(i),
                    (0, &mut 4096),
                    None,
                )?;
            }
        }
        if let Some((intent, req)) = self.app.launch.take() {
            if self.caller.is_some() {
                return None;
            }
            let target = intent.target.clone()?;
            let (app, images) = create(self.dex, target, intent, &mut self.archive)?;
            self.caller = Some((
                std::mem::replace(&mut self.app, app),
                std::mem::replace(&mut self.images, images),
                req,
            ));
            self.displayed = None;
        } else if self.app.finished {
            let (reply, status) = self.app.reply.take()?;
            let (mut caller, images, req) = self.caller.take()?;
            caller.run(
                self.dex,
                "onActivityResult",
                RESULT,
                Reg::Returned(req, status, reply),
                (0, &mut 4096),
                None,
            )?;
            self.app = caller;
            self.images = images;
            self.displayed = None;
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
type Images = HashMap<String, Vec<u8>>;
fn included_content(root: &Node, res: &Resources, z: &mut ZipArchive<File>) -> Option<Node> {
    let include = root.children.iter().find(|n| n.name == "include")?;
    let Value::Ref(id) = include.attrs.get("layout")? else {
        return None;
    };
    resources::xml(&entry(z, res.string(*id)?)?)
}
fn coordinator(
    root: &Node,
    res: &Resources,
    z: &mut ZipArchive<File>,
    bar: u32,
    fab: u32,
    adapter: Option<&recycler::Adapter>,
) -> Option<Vec<Widget>> {
    let find = |name: &str| root.children.iter().find(|n| n.name == name);
    let toolbar = find("android.support.design.widget.AppBarLayout")?
        .children
        .iter()
        .find(|n| n.name == "android.support.v7.widget.Toolbar")?;
    if toolbar.attrs.get("id") != Some(&Value::Ref(bar))
        || find("android.support.design.widget.FloatingActionButton")?
            .attrs
            .get("id")
            != Some(&Value::Ref(fab))
    {
        return None;
    }
    let mut widgets = if let Some(a) = adapter {
        a.rows(res, z)?
    } else {
        let inner = included_content(root, res, z)?;
        layout::inflate(&inner, res, W, H - 56, 1., 1.)?
    };
    for v in &mut widgets {
        v.rect[1] += 56;
        if v.kind == "TextView" && v.rect[2] > 0 && v.text.len() > v.rect[2] / 8 {
            v.rect[3] = 54;
            v.rect[1] = v.rect[1].saturating_sub(20);
        }
    }
    widgets.push(Widget {
        kind: "Toolbar".into(),
        rect: [0, 0, W, 56],
        id: bar,
        size: 18.,
        color: 0xffffffff,
        background: Some(0xff3949ab),
        text: {
            let manifest = resources::xml(&entry(z, "AndroidManifest.xml")?)?;
            let application = manifest.children.iter().find(|n| n.name == "application")?;
            match application.attrs.get("label") {
                Some(Value::Ref(id)) => res.string(*id)?.into(),
                Some(Value::Text(s)) => s.clone(),
                _ => String::new(),
            }
        },
        click: None,
        src: None,
    });
    Some(widgets)
}
fn create(
    d: &Dex,
    owner: String,
    incoming: Intent,
    z: &mut ZipArchive<File>,
) -> Option<(App, Images)> {
    let mut app = App::load(d, owner)?;
    app.incoming = incoming;
    app.run(d, "<init>", "", Reg::Nil, (0, &mut 4096), None)?;
    app.run(d, "onCreate", BUNDLE, Reg::Bundle, (0, &mut 4096), Some(z))?;

    let res = Resources::parse(&entry(z, "resources.arsc")?)?;
    let path = res.string(app.layout?)?;
    let root = resources::xml(&entry(z, path)?)?;
    app.widgets = if root.name == "android.support.design.widget.CoordinatorLayout" {
        let adapter = if app.recycler.is_some() {
            if !app.linear {
                return None;
            }
            Some(app.adapter.as_deref()?)
        } else {
            None
        };
        coordinator(&root, &res, z, app.bar?, app.fab?, adapter)?
    } else {
        layout::inflate(&root, &res, W, H, 1., 1.)?
    };
    let mut images = HashMap::new();
    for w in &app.widgets {
        if let Some(path) = &w.src {
            images.insert(path.clone(), entry(z, path)?);
        }
    }
    for (id, ty) in app.refs.values() {
        if ty == RECYCLER && app.recycler == Some(*id) && app.linear && app.adapter.is_some() {
            continue;
        }
        let view = app.widgets.iter().find(|v| v.id == *id)?;
        if *ty != format!("Landroid/widget/{};", view.kind) {
            return None;
        }
    }
    if app.bar.is_some() || d.0.windows(BUILDER.len()).any(|s| s == BUILDER.as_bytes()) {
        app.strings = Some(res)
    } else {
        drop(res)
    }
    for (i, (v, node)) in app.widgets.iter_mut().zip(&root.children).enumerate() {
        if let Some(text) = app.deferred.remove(&v.id) {
            v.text = text;
        }
        if root.name.ends_with("ConstraintLayout")
            && matches!(
                node.attrs.get("visibility"),
                Some(Value::Int(1 | 2 | 4 | 8))
            )
        {
            app.hidden.insert(i, v.clone());
            v.rect = [0; 4];
            v.text.clear();
        }
    }
    if !app.deferred.is_empty() {
        return None;
    }
    Some((app, images))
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
    let d = Dex(super::Storage::Heap(entry(&mut z, "classes.dex")?));
    if !matches!(d.0.get(..8)?, b"dex\n035\0" | b"dex\n038\0") || d.u32(32)? != d.0.len() {
        return None;
    }
    let owner = launch(resources::xml(&entry(&mut z, "AndroidManifest.xml")?)?)?;
    f.inflater()?;
    let (app, images) = create(&d, owner, Intent::default(), &mut z)?;
    let getter = f.text_getter()?;
    drop(f);
    let mut s = Session {
        archive: z,
        caller: None,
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
#[test]
#[ignore = "requires RecyclerView APK from compat.sh"]
fn compact_activity_index() {
    let file = File::open(std::env::var_os("RECYCLER_APK").unwrap()).unwrap();
    let mut z = ZipArchive::new(file).unwrap();
    let bytes = entry(&mut z, "classes.dex").unwrap();
    assert_eq!(bytes.capacity(), bytes.len());
    let d = Dex(super::Storage::Heap(bytes));
    let owner =
        launch(resources::xml(&entry(&mut z, "AndroidManifest.xml").unwrap()).unwrap()).unwrap();
    let app = App::load(&d, owner).unwrap();
    assert!(!app.methods.is_empty());
    fn pair_size<A, B>(_: &A, _: &B) -> usize {
        std::mem::size_of::<(A, B)>()
    }
    let (a, b) = app.methods.first().unwrap();
    assert!(pair_size(a, b) <= 2 * std::mem::size_of::<usize>());
}
