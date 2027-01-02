//! Trusted, locally built APKs. Interpret app calls, bind selected platform APIs.
use super::{
    framework::{Framework, TextGetter},
    layout::{self, Branch, Screen, Scroll, Shape, Widget},
    resources::{self, Node, Resources, Value},
    screen::{Frame, H, W},
    Dex, ACT, VIEW,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs::File,
    io::{self, BufRead, Read, Write},
    path::Path,
    rc::Rc,
};
use zip::ZipArchive;
mod device;
mod watch;
const FAB: &str = "Landroid/support/design/widget/FloatingActionButton;";
#[path = "recycler.rs"]
mod recycler;
const LINEAR: &str = "Landroid/support/v7/widget/LinearLayoutManager;";
const BUTTON: &str = "Landroid/widget/Button;";
const LINEAR_LAYOUT: &str = "Landroid/widget/LinearLayout;";
const DESTROY: &str = "destroyItem(Landroid/view/ViewGroup;ILjava/lang/Object;)V";
const INSTANTIATE: &str = "instantiateItem(Landroid/view/ViewGroup;I)Ljava/lang/Object;";
const INFLATER: &str = "Landroid/view/LayoutInflater;";
const PAGER: &str = "Landroidx/viewpager/widget/ViewPager;";
const PAGER_ADAPTER: &str = "Landroidx/viewpager/widget/PagerAdapter;";
const DATA_SET_OBSERVABLE: &str = "Landroid/database/DataSetObservable;";
// A superclass in another DEX can have the same field index as this$0.
// Reserve a slot outside the u16 field operand space, resolved by descriptor.
const PAGER_OBSERVABLE: usize = 1 << 16;
const PAGER_INITIALIZED: usize = PAGER_OBSERVABLE + 1;
const SCROLL: &str = "Landroid/widget/ScrollView;";
const RECYCLER: &str = "Landroid/support/v7/widget/RecyclerView;";
const BAR: &str = "Landroid/support/v7/widget/Toolbar;";
const BUILDER: &str = "Landroid/support/v7/app/AlertDialog$Builder;";
const ALERT: &str = "Landroid/support/v7/app/AlertDialog;";
const OBJECT: &str = "Landroid/view/View;";
/// Most characters one text field holds.
const FIELD: usize = 128;
const BUNDLE: &str = "Landroid/os/Bundle;";
const COMPAT: &str = "Landroid/support/v7/app/AppCompatActivity;";
const ANDROIDX: &str = "Landroidx/appcompat/app/AppCompatActivity;";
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
fn launcher(m: &Node) -> Option<&Node> {
    m.children
        .iter()
        .find(|e| e.name == "application")?
        .children
        .iter()
        .find(|a| {
            (a.name == "activity" || a.name == "activity-alias")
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
        })
}
fn manifest_theme(m: &Node, owner: &str) -> Option<u32> {
    let app = m.children.iter().find(|n| n.name == "application")?;
    let theme = |node: &Node| match node.attrs.get("theme") {
        Some(Value::Ref(id)) if *id != 0 => Some(*id),
        _ => None,
    };
    let class = owner
        .strip_prefix('L')?
        .strip_suffix(';')?
        .replace('/', ".");
    let relative = attr(m, "package").and_then(|pkg| class.strip_prefix(pkg));
    app.children
        .iter()
        .find(|n| {
            n.name == "activity"
                && attr(n, "name").is_some_and(|name| {
                    if name.starts_with('.') {
                        relative == Some(name)
                    } else if name.contains('.') {
                        class == name
                    } else {
                        relative.and_then(|s| s.strip_prefix('.')) == Some(name)
                    }
                })
        })
        .and_then(theme)
        .or_else(|| theme(app))
}
fn launch(m: Node) -> Option<String> {
    let pkg = attr(&m, "package")?;
    let found = launcher(&m)?;
    let n = if found.name == "activity-alias" {
        attr(found, "targetActivity")?
    } else {
        attr(found, "name")?
    };
    let full = if n.starts_with('.') {
        format!("{pkg}{n}")
    } else if n.contains('.') {
        n.into()
    } else {
        format!("{pkg}.{n}")
    };
    Some(format!("L{};", full.replace('.', "/")))
}
// One namespace per interpreter session, shared by its activities. Only boolean
// entries are supported; neither commit nor apply writes to the host filesystem.
type BoolStore = Rc<RefCell<HashMap<String, bool>>>;
type NamedPreferences = Rc<RefCell<HashMap<String, BoolStore>>>;
struct PreferenceEditor {
    store: BoolStore,
    pending: RefCell<HashMap<String, bool>>,
}

const TEXT_VIEW_ARRAY: &str = "[Landroid/widget/TextView;";
#[derive(Clone, Copy, Debug, PartialEq)]
enum TextSlot {
    Painted(usize),
    Dynamic(usize),
}
type TextViewSlots = RefCell<Vec<Option<TextSlot>>>;

#[derive(Clone, Default)]
struct DynamicText {
    attrs: HashMap<String, Value>,
    painted: Option<usize>,
}

// Only unstyled numeric character references, never strip unsupported markup.
fn numeric_entity(s: &str) -> Option<String> {
    let digits = s.strip_prefix("&#")?.strip_suffix(';')?;
    let (digits, radix) = digits
        .strip_prefix(['x', 'X'])
        .map_or((digits, 10), |s| (s, 16));
    if digits.starts_with('+') {
        return None;
    }
    let c = char::from_u32(u32::from_str_radix(digits, radix).ok()?)?;
    (!c.is_control()).then(|| c.to_string())
}

#[derive(Clone)]
enum Reg {
    Inflater,
    Page(Rc<Node>),
    DynamicText(usize),
    TextViewArray(Rc<TextViewSlots>),
    IntArray(Rc<RefCell<Vec<i32>>>),
    Preferences(BoolStore),
    Editor(Rc<PreferenceEditor>),
    Nil,
    This,
    Bundle,
    Class(String),
    Intent(Intent),
    Returned(i32, i32, Option<Intent>),
    Int(i32),
    View(usize),
    Window,
    Decor,
    New(String),
    StringBuilder(std::rc::Rc<std::cell::RefCell<String>>),
    Collection(std::rc::Rc<crate::boot::Instance>),
    Context,
    Toast(String),
    Adapter(std::rc::Rc<recycler::Adapter>),
    Linear,
    Builder,
    Pending(u32),
    Text(String),
    /// IEEE bits. MotionEvent coordinates arrive as floats.
    Float(u32),
    /// A long or double result. The interpreter keeps it in one slot.
    Wide(i64),
    Object(std::rc::Rc<std::cell::RefCell<Object>>),
    Motion(Motion),
}
#[derive(Clone)]
struct Object {
    class: String,
    fields: HashMap<usize, Reg>,
}
#[derive(Clone, Copy)]
struct Motion {
    action: i32,
    x: f32,
    y: f32,
    raw_x: f32,
    raw_y: f32,
}
#[derive(Clone, Default)]
struct Hold {
    click: Option<Reg>,
    long: Option<Reg>,
    touch: Option<Reg>,
}

#[derive(Clone, Default)]
struct Intent {
    action: Option<String>,
    target: Option<String>,
    extras: HashMap<String, String>,
}
impl Intent {
    fn launcher() -> Self {
        Self {
            action: Some("android.intent.action.MAIN".into()),
            ..Self::default()
        }
    }
}
const RESULT: &str = "IILandroid/content/Intent;";
fn parent_of(dexes: &[Dex], class: &str) -> Option<String> {
    let slot = dexes.iter().position(|d| d.definition(class).is_some())?;
    let d = dexes.get(slot)?;
    let c = d.definition(class)?;
    Some(d.ty(d.u32(c + 8)?)?.to_owned())
}
fn activity_chain(dexes: &[Dex], parent: &str) -> bool {
    let mut class = parent.to_owned();
    for _ in 0..8 {
        if class == ACT || class == COMPAT || class == ANDROIDX {
            return true;
        }
        let Some(next) = parent_of(dexes, &class) else {
            return false;
        };
        class = next;
    }
    false
}
fn in_package(owner: &str, class: &str) -> bool {
    owner == class
        || owner
            .rsplit_once('/')
            .is_some_and(|(pkg, _)| class.strip_prefix(pkg).is_some_and(|s| s.starts_with('/')))
}
/// Index only methods eligible for the guest call path, not bundled libraries.
type Index = (HashMap<(String, String), usize>, HashMap<String, usize>);
fn index(dexes: &[Dex], owner: &str) -> Option<Index> {
    let mut code = HashMap::new();
    let mut homes = HashMap::new();
    for (slot, d) in dexes.iter().enumerate() {
        for i in 0..d.u32(96)? {
            let c = d.row(96, 32, i)?;
            let class = d.ty(d.u32(c)?)?;
            if !in_package(owner, class) {
                continue;
            }
            homes.insert(class.to_owned(), slot);
            let data = d.u32(c + 24)?;
            if data == 0 {
                continue;
            }
            let mut p = data;
            let fields = d.leb(&mut p)? + d.leb(&mut p)?;
            let counts = [d.leb(&mut p)?, d.leb(&mut p)?];
            for _ in 0..fields {
                d.leb(&mut p)?;
                d.leb(&mut p)?;
            }
            for count in counts {
                let mut idx = 0;
                for _ in 0..count {
                    idx += d.leb(&mut p)?;
                    d.leb(&mut p)?;
                    let at = d.leb(&mut p)?;
                    if at != 0 {
                        let Some(m) = d.row(88, 8, idx) else {
                            continue;
                        };
                        let Some(class_of) = d.ty(d.u16(m).unwrap_or(0)) else {
                            continue;
                        };
                        // A method the descriptor reader cannot name is simply not indexed.
                        if class_of == class {
                            if let Some(desc) = call_descriptor(d, idx) {
                                code.insert((class.to_owned(), desc), at);
                            }
                        }
                    }
                }
            }
        }
    }
    Some((code, homes))
}
// DEX field indices are local; references across DEX files share this identity.
#[derive(Clone, Eq, Hash, PartialEq)]
struct StaticField {
    owner: String,
    name: String,
    ty: String,
}

fn static_field(d: &Dex, id: usize) -> Option<StaticField> {
    let field = d.row(80, 8, id)?;
    Some(StaticField {
        owner: d.ty(d.u16(field)?)?.into(),
        name: d.string(d.u32(field + 4)?)?.into(),
        ty: d.ty(d.u16(field + 2)?)?.into(),
    })
}

// Outside <clinit>, only write a mutable reference declared by the executing class.
fn mutable_static_reference(d: &Dex, class: &str, id: usize) -> Option<StaticField> {
    let field = static_field(d, id)?;
    if field.owner != class || !field.ty.starts_with(['L', '[']) {
        return None;
    }
    let mut p = d.u32(d.definition(class)? + 24)?;
    if p == 0 {
        return None;
    }
    let count = d.leb(&mut p)?;
    for _ in 0..3 {
        d.leb(&mut p)?;
    }
    let mut index = 0usize;
    for _ in 0..count {
        index = index.checked_add(d.leb(&mut p)?)?;
        let flags = d.leb(&mut p)?;
        if index >= id {
            return (index == id && flags & 0x18 == 0x08).then_some(field);
        }
    }
    None
}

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
            match ty {
                "J" | "D" => Reg::Wide(0),
                "F" => Reg::Float(0),
                _ if ty.starts_with(['L', '[']) => Reg::Nil,
                _ => Reg::Int(0),
            }
        } else {
            let tag = *d.0.get(p)?;
            p += 1;
            let n = tag >> 5;
            match tag & 31 {
                30 if n == 0 => Reg::Nil,
                31 if n <= 1 => Reg::Int(n.into()),
                kind @ (0 | 2 | 3 | 4 | 6 | 16 | 17 | 23 | 24) => {
                    let max_arg = match kind {
                        0 => 0,
                        2 | 3 => 1,
                        6 if ty == "J" => 7,
                        17 if ty == "D" => 7,
                        16 if ty == "F" => 3,
                        24 if ty.starts_with('L') => 3,
                        4 | 23 => 3,
                        _ => return None,
                    };
                    if n > max_arg {
                        return None;
                    }
                    let mut v = 0u64;
                    for k in 0..=n {
                        v |= u64::from(*d.0.get(p)?) << (8 * k);
                        p += 1;
                    }
                    // DEX omits low zero bytes for floats, high sign bytes for signed integers.
                    let shift = 8 * (7 - n);
                    match kind {
                        3 => Reg::Int(v as i32),
                        6 => Reg::Wide(((v << shift) as i64) >> shift),
                        16 => Reg::Float((v as u32) << (8 * (3 - n))),
                        17 => Reg::Wide((v << shift) as i64),
                        23 => Reg::Text(d.string(v as usize)?.into()),
                        24 => Reg::Class(d.ty(v as usize)?.into()),
                        _ => Reg::Int((((v << shift) as i64) >> shift) as i32),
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
        if n > 16 {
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
// Recognize an API outline by its definition, without indexing or executing library code.
fn status_bridge(dexes: &[Dex], caller: &Dex, id: usize, owner: &str) -> Option<()> {
    fn window_int_void(d: &Dex, m: usize) -> Option<bool> {
        let proto = d.row(72, 12, d.u16(m + 2)?)?;
        let list = d.u32(proto + 8)?;
        Some(
            d.ty(d.u32(proto + 4)?)? == "V"
                && list != 0
                && d.u32(list)? == 2
                && d.ty(d.u16(list + 4)?)? == "Landroid/view/Window;"
                && d.ty(d.u16(list + 6)?)? == "I",
        )
    }
    let reference = caller.row(88, 8, id)?;
    let name = caller.string(caller.u32(reference + 4)?)?;
    let class = owner.strip_prefix('L')?.strip_suffix(';')?;
    if class
        .split('/')
        .any(|part| part.is_empty() || part.contains([';', '[', '.']))
        || name.is_empty()
        || name.starts_with('<')
        || !window_int_void(caller, reference)?
    {
        return None;
    }
    let mut definition = None;
    for d in dexes {
        for i in 0..d.u32(96)? {
            let c = d.row(96, 32, i)?;
            if d.ty(d.u32(c)?)? == owner && definition.replace((d, c)).is_some() {
                return None;
            }
        }
    }
    let (d, c) = definition?;
    // No inherited initialization, interfaces, encoded values, fields or virtual methods.
    let mut p = d.u32(c + 24)?;
    if d.u32(c + 4)? != 0x1011
        || d.ty(d.u32(c + 8)?)? != "Ljava/lang/Object;"
        || d.u32(c + 12)? != 0
        || d.u32(c + 28)? != 0
        || p == 0
        || d.leb(&mut p)? != 0
        || d.leb(&mut p)? != 0
    {
        return None;
    }
    let direct = d.leb(&mut p)?;
    if d.leb(&mut p)? != 0 || direct > d.u32(88)? {
        return None;
    }
    let mut code = None;
    let mut idx = 0usize;
    for _ in 0..direct {
        idx = idx.checked_add(d.leb(&mut p)?)?;
        let flags = d.leb(&mut p)?;
        let at = d.leb(&mut p)?;
        let m = d.row(88, 8, idx)?;
        let candidate = d.string(d.u32(m + 4)?)?;
        if d.ty(d.u16(m)?)? != owner || candidate == "<clinit>" {
            return None;
        }
        if candidate == name
            && window_int_void(d, m)?
            && (flags != 0x1049 || at == 0 || code.replace(at).is_some())
        {
            return None;
        }
    }
    let at = code?;
    // Two inputs only; no catches. Exactly invoke-virtual {v0,v1}; return-void.
    (d.u16(at)? == 2
        && d.u16(at + 2)? == 2
        && d.u16(at + 4)? == 2
        && d.u16(at + 6)? == 0
        && d.u32(at + 12)? == 4
        && d.u16(at + 16)? == 0x206e
        && d.method(d.u16(at + 18)?)? == ("Landroid/view/Window;", "setStatusBarColor", "I")
        && d.u16(at + 20)? == 0x10
        && d.u16(at + 22)? == 0xe)
        .then_some(())
}
#[derive(Clone)]
struct PagerBinding {
    id: u32,
    adapter: Reg,
    count: usize,
    page_listeners: Vec<Reg>,
    current: i32,
    // Pre-measurement XML: dynamic children are kept separately by slot.
    root: Option<Node>,
}

#[derive(Clone)]
struct App {
    preferences: NamedPreferences,
    pager: Option<PagerBinding>,
    recycler: Option<u32>,
    adapter: Option<std::rc::Rc<recycler::Adapter>>,
    linear: bool,
    objects: HashMap<usize, Reg>,
    wide_fields: HashMap<usize, i64>,
    instance_ids: Vec<usize>,
    bar: Option<u32>,
    fab: Option<u32>,
    statics: HashMap<StaticField, Reg>,
    incoming: Intent,
    launch: Option<(Intent, i32)>,
    reply: Option<(Intent, i32)>,
    finished: bool,
    pending_root: Option<Node>,
    dynamic_text: Vec<DynamicText>,
    attachments: Vec<(u32, usize)>,
    deferred: HashMap<u32, String>,
    hidden: HashMap<usize, Widget>,
    owner: String,
    parent: String,
    /// Which APK dex holds each app class. Method offsets are local to that file.
    homes: HashMap<String, usize>,
    methods: Vec<(usize, usize)>,
    /// App-package methods with code, keyed by class and `name(args)ret`.
    code: HashMap<(String, String), usize>,
    fields: HashMap<usize, i32>,
    holds: HashMap<u32, Hold>,
    back_super: bool,
    layout: Option<u32>,
    decor_visibility: i32,
    window_flags: i32,
    theme: Option<u32>,
    status_bar_color: Option<i32>,
    widgets: Vec<Widget>,
    // Views from the layout. Dialogs and toasts exist only as widgets.
    tree: Vec<Branch>,
    scrolls: Vec<Scroll>,
    collections: HashMap<usize, std::rc::Rc<crate::boot::Instance>>,
    refs: HashMap<usize, (u32, String)>,
    strings: Option<Resources>,
    modal: Option<usize>,
    dialog_yes: Option<Reg>,
    dialog_no: Option<Reg>,
    /// Holder objects for the visible list rows, keyed by widget index.
    holders: HashMap<usize, Reg>,
    watch: watch::Watch,
    internet: bool,
    location: bool,
    fault: bool,
    listeners: Vec<Reg>,
}
impl App {
    fn dex<'a>(dexes: &'a [Dex], class: &str, homes: &HashMap<String, usize>) -> Option<&'a Dex> {
        dexes.get(*homes.get(class)?)
    }
    fn load(dexes: &[Dex], owner: String) -> Option<Self> {
        let slot = dexes.iter().position(|d| d.definition(&owner).is_some())?;
        let d = dexes.get(slot)?;
        let c = d.definition(&owner)?;
        let parent = d.ty(d.u32(c + 8)?)?.to_owned();
        if !activity_chain(dexes, &parent) {
            return None;
        }
        let mut p = d.u32(c + 24)?;
        let static_count = d.leb(&mut p)?;
        let fields = static_count + d.leb(&mut p)?;
        let counts = [d.leb(&mut p)?, d.leb(&mut p)?];
        let mut ids = vec![];
        let mut field = 0;
        let mut instance_ids = Vec::new();
        for i in 0..fields {
            if i == static_count {
                field = 0;
            }
            field += d.leb(&mut p)?;
            let flags = d.leb(&mut p)?;
            if i < static_count {
                ids.push(field);
            } else if flags & 8 == 0 {
                instance_ids.push(field);
            }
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
        let indexed = index(dexes, &owner);
        let (code, mut homes) = indexed?;
        homes.entry(owner.clone()).or_insert(slot);
        let app = Self {
            preferences: NamedPreferences::default(),
            pager: None,
            recycler: None,
            adapter: None,
            linear: false,
            objects: HashMap::new(),
            wide_fields: HashMap::new(),
            instance_ids,
            bar: None,
            fab: None,
            statics: static_values(d, d.u32(c + 28)?, &ids)?
                .into_iter()
                .map(|(id, value)| Some((static_field(d, id)?, value)))
                .collect::<Option<_>>()?,
            incoming: Intent::default(),
            launch: None,
            reply: None,
            finished: false,
            pending_root: None,
            dynamic_text: Vec::new(),
            attachments: Vec::new(),
            deferred: HashMap::new(),
            hidden: HashMap::new(),
            owner,
            parent,
            homes,
            methods,
            code,
            fields: HashMap::new(),
            holds: HashMap::new(),
            back_super: false,
            layout: None,
            decor_visibility: 0,
            window_flags: 0,
            theme: None,
            status_bar_color: None,
            widgets: vec![],
            tree: vec![],
            scrolls: vec![],
            collections: HashMap::new(),
            refs: HashMap::new(),
            strings: None,
            modal: None,
            dialog_yes: None,
            dialog_no: None,
            holders: HashMap::new(),
            watch: watch::Watch::off(),
            internet: false,
            location: false,
            fault: false,
            listeners: Vec::new(),
        };
        Some(app)
    }
    fn reveal(&self, value: Reg) -> Reg {
        match value {
            Reg::Pending(id) => self
                .widgets
                .iter()
                .position(|w| w.id == id)
                .map(Reg::View)
                .unwrap_or(Reg::Pending(id)),
            other => other,
        }
    }
    fn first_page(&mut self, dexes: &[Dex], apk: &mut ZipArchive<File>) -> Option<()> {
        self.instantiate_page(dexes, apk, &mut 4096)
    }
    fn instantiate_page(
        &mut self,
        dexes: &[Dex],
        apk: &mut ZipArchive<File>,
        fuel: &mut usize,
    ) -> Option<()> {
        let binding = self.pager.as_ref()?;
        let id = binding.id;
        let Reg::Object(adapter) = &binding.adapter else {
            return None;
        };
        let class = adapter.try_borrow().ok()?.class.clone();
        let d = Self::dex(dexes, &class, &self.homes)?;
        let code = pager_method(d, &class, INSTANTIATE)?;
        if binding.current as usize >= binding.count
            || !self.tree.is_empty()
            || !unique_container(self.pending_root.as_ref()?, id, PAGER)
            || self.code.get(&(class.clone(), INSTANTIATE.into())) != Some(&code)
        {
            return None;
        }
        let args = [
            binding.adapter.clone(),
            Reg::Pending(id),
            Reg::Int(binding.current),
        ];
        let Reg::Page(page) = self.exec(dexes, &class, INSTANTIATE, &args, 0, fuel, Some(apk))?
        else {
            return None;
        };
        if self.finished || self.launch.is_some() || self.fault {
            return None;
        }
        let root = self.pending_root.as_mut()?;
        let parent = pending_container(root, id, PAGER)?;
        if !parent.children.is_empty() {
            return None;
        }
        require_absent_id(&page, id)?;
        parent.children.push(Rc::try_unwrap(page).ok()?);
        Some(())
    }
    fn change_page(
        &mut self,
        dexes: &[Dex],
        apk: &mut ZipArchive<File>,
        next: i32,
        fuel: &mut usize,
    ) -> Option<()> {
        let binding = self.pager.as_mut()?;
        if binding.current < 0
            || next != binding.current.checked_add(1)?
            || next as usize >= binding.count
            || self.tree.is_empty()
            || self.modal.is_some()
            || self.recycler.is_some()
        {
            return None;
        }
        let mut root = binding.root.take()?;
        let parent = pending_container(&mut root, binding.id, PAGER)?;
        if parent.children.len() != 1 {
            return None;
        }
        let old = Rc::new(parent.children.pop()?);
        let Reg::Object(adapter) = &binding.adapter else {
            return None;
        };
        let class = adapter.try_borrow().ok()?.class.clone();
        let d = Self::dex(dexes, &class, &self.homes)?;
        if pager_method(d, &class, DESTROY)? != *self.code.get(&(class.clone(), DESTROY.into()))? {
            return None;
        }
        let args = [
            binding.adapter.clone(),
            Reg::Pending(binding.id),
            Reg::Int(binding.current),
            Reg::Page(old),
        ];
        let listeners = binding.page_listeners.clone();
        self.exec(dexes, &class, DESTROY, &args, 0, fuel, None)?;
        self.pager.as_mut()?.current = next;
        self.pending_root = Some(root);
        self.tree.clear();
        self.widgets.clear();
        self.scrolls.clear();
        self.hidden.clear();
        for child in &mut self.dynamic_text {
            child.painted = None;
        }
        self.instantiate_page(dexes, apk, fuel)?;
        for listener in listeners {
            let Reg::Object(obj) = &listener else {
                return None;
            };
            let class = obj.try_borrow().ok()?.class.clone();
            self.exec(
                dexes,
                &class,
                "onPageSelected(I)V",
                &[listener, Reg::Int(next)],
                0,
                fuel,
                Some(apk),
            )?;
            if self.finished || self.launch.is_some() || self.fault {
                return None;
            }
        }
        install_layout(self, dexes, apk)
    }
    fn pending_linear(&mut self, id: u32, apk: Option<&mut ZipArchive<File>>) -> Option<&mut Node> {
        if !self.tree.is_empty() {
            return None;
        }
        if self.pending_root.is_none() {
            self.pending_root = Some(read_layout(apk?, self.layout?)?.1);
        }
        pending_container(self.pending_root.as_mut()?, id, LINEAR_LAYOUT)
    }
    fn view_id(&self, view: &Reg) -> Option<u32> {
        match view {
            Reg::Pending(id) => Some(*id),
            Reg::View(i) => Some(self.widgets.get(*i)?.id),
            _ => None,
        }
    }
    /// Calls that the older bindings do not cover: listeners, app methods and
    /// MotionEvent. `None` inside means the call was handled and returned nothing.
    #[allow(clippy::too_many_arguments)]
    fn guest(
        &mut self,
        dexes: &[Dex],
        op: usize,
        owner: &str,
        sig: &str,
        hi: usize,
        first: &Reg,
        second: &Reg,
        _third: &Reg,
        regs: usize,
        r: &mut [Reg],
        depth: usize,
        fuel: &mut usize,
        mut apk: Option<&mut ZipArchive<File>>,
    ) -> Option<Option<Option<Reg>>> {
        let handled = |value: Option<Reg>| Some(Some(value));
        if let Some(done) = self.radio_call(
            op,
            owner,
            sig,
            hi,
            first,
            second,
            _third,
            regs,
            r,
            dexes,
            fuel,
            apk.as_deref_mut(),
        ) {
            for line in crate::radio::take_logs() {
                self.watch.log(line);
            }
            return Some(done);
        }
        if self.fault {
            return None;
        }
        let slot = |i: usize| r.get((regs >> (4 * i)) & 15).cloned();
        match (op, owner, sig, hi, first, second) {
            (0x70, "Ljava/lang/StringBuilder;", "<init>()V", 1, Reg::New(ty), _)
                if ty == "Ljava/lang/StringBuilder;" =>
            {
                r[regs & 15] =
                    Reg::StringBuilder(std::rc::Rc::new(std::cell::RefCell::new(String::new())));
                return handled(None);
            }
            (0x70, "Ljava/lang/Object;", "<init>()V", 1, Reg::Object(_), _) => {
                return handled(None);
            }
            (0x70, "Ljava/util/Random;", "<init>()V" | "<init>(J)V", 1 | 2, Reg::New(ty), _)
                if self.watch.deterministic && ty == "Ljava/util/Random;" =>
            {
                r[regs & 15] = Reg::Object(std::rc::Rc::new(std::cell::RefCell::new(Object {
                    class: "Ljava/util/Random;".into(),
                    fields: HashMap::new(),
                })));
                return handled(None);
            }
            (
                0x6e,
                "Ljava/util/Random;" | "Ljava/security/SecureRandom;",
                "nextInt()I",
                1,
                Reg::Object(_),
                _,
            ) if self.watch.deterministic => {
                return handled(Some(Reg::Int(self.watch.next_int(None))));
            }
            (0x6e, "Ljava/util/Random;", "nextInt(I)I", 2, Reg::Object(_), Reg::Int(bound))
                if self.watch.deterministic =>
            {
                return handled(Some(Reg::Int(self.watch.next_int(Some(*bound)))));
            }
            (0x71, "Ljava/util/UUID;", "randomUUID()Ljava/util/UUID;", 0, _, _)
                if self.watch.deterministic =>
            {
                return handled(Some(Reg::Text(self.watch.uuid())));
            }
            (
                0x71,
                "Ljava/util/regex/Pattern;",
                "compile(Ljava/lang/String;)Ljava/util/regex/Pattern;",
                1,
                Reg::Text(_),
                _,
            )
            | (
                0x71,
                "Ljava/util/regex/Pattern;",
                "compile(Ljava/lang/String;I)Ljava/util/regex/Pattern;",
                2,
                Reg::Text(_),
                Reg::Int(_),
            ) => {
                return handled(Some(Reg::Object(std::rc::Rc::new(
                    std::cell::RefCell::new(Object {
                        class: "Ljava/util/regex/Pattern;".into(),
                        fields: HashMap::new(),
                    }),
                ))));
            }
            (0x71, "Ljava/lang/Long;", "toString(J)Ljava/lang/String;", 1, Reg::Wide(n), _) => {
                return handled(Some(Reg::Text(n.to_string())));
            }
            (0x6e, "Ljava/util/UUID;", "toString()Ljava/lang/String;", 1, Reg::Text(id), _) => {
                return handled(Some(Reg::Text(id.clone())));
            }
            (
                0x6e,
                "Landroid/view/View;",
                "setOnClickListener(Landroid/view/View$OnClickListener;)V"
                | "setOnLongClickListener(Landroid/view/View$OnLongClickListener;)V"
                | "setOnTouchListener(Landroid/view/View$OnTouchListener;)V",
                2,
                view,
                listener,
            ) if matches!(listener, Reg::Object(_) | Reg::This) => {
                let id = self.view_id(view)?;
                let hold = self.holds.entry(id).or_default();
                if sig.starts_with("setOnClick") {
                    hold.click = Some(listener.clone());
                } else if sig.starts_with("setOnLong") {
                    hold.long = Some(listener.clone());
                } else {
                    hold.touch = Some(listener.clone());
                }
                return handled(None);
            }
            (
                0x6e,
                "Landroid/view/MotionEvent;",
                "getActionMasked()I" | "getAction()I",
                1,
                Reg::Motion(e),
                _,
            ) => return handled(Some(Reg::Int(e.action))),
            (0x6e, "Landroid/view/MotionEvent;", "getX()F", 1, Reg::Motion(e), _) => {
                return handled(Some(Reg::Float(e.x.to_bits())));
            }
            (0x6e, "Landroid/view/MotionEvent;", "getY()F", 1, Reg::Motion(e), _) => {
                return handled(Some(Reg::Float(e.y.to_bits())));
            }
            (0x6e, "Landroid/view/MotionEvent;", "getRawX()F", 1, Reg::Motion(e), _) => {
                return handled(Some(Reg::Float(e.raw_x.to_bits())));
            }
            (0x6e, "Landroid/view/MotionEvent;", "getRawY()F", 1, Reg::Motion(e), _) => {
                return handled(Some(Reg::Float(e.raw_y.to_bits())));
            }
            (0x6f, _, "onBackPressed()V", 1, Reg::This, _) => {
                self.back_super = true;
                return handled(None);
            }
            _ => {}
        }
        // Only classes from the app package. Library bytecode in the APK stays closed.
        let target = match (op, first) {
            (0x70, Reg::New(ty)) if ty == owner => ty.clone(),
            (0x70, Reg::Object(obj)) if obj.try_borrow().ok()?.class == owner => owner.to_owned(),
            (0x70, Reg::This) if owner == self.owner || in_package(&self.owner, owner) => {
                owner.to_owned()
            }
            (0x70, _) => return Some(None),
            (0x6f, _) => return Some(None),
            (0x71, _) => owner.to_owned(),
            (_, Reg::This) if owner == self.owner => self.owner.clone(),
            (_, Reg::Object(obj)) => obj.try_borrow().ok()?.class.clone(),
            _ => return Some(None),
        };
        if !self.app_class(&target) || !self.code.contains_key(&(target.clone(), sig.to_owned())) {
            return Some(None);
        }
        let pager_ctor = sig.starts_with("<init>(")
            && parent_of(dexes, &target).as_deref() == Some(PAGER_ADAPTER);
        if pager_ctor && (op != 0x70 || !matches!(first, Reg::New(_))) {
            return None;
        }
        let mut args = Vec::new();
        for i in 0..hi {
            args.push(slot(i)?);
        }
        if op == 0x70 && !matches!(first, Reg::This) {
            let obj = std::rc::Rc::new(std::cell::RefCell::new(Object {
                class: target.clone(),
                fields: HashMap::new(),
            }));
            args[0] = Reg::Object(obj.clone());
            r[regs & 15] = Reg::Object(obj);
        }
        let value = self.exec(dexes, &target, sig, &args, depth + 1, fuel, apk)?;
        if pager_ctor {
            let Reg::Object(receiver) = args.first()? else {
                return None;
            };
            if !matches!(value, Reg::Nil)
                || !receiver
                    .try_borrow()
                    .ok()?
                    .fields
                    .contains_key(&PAGER_OBSERVABLE)
            {
                return None;
            }
        }
        handled((!matches!(value, Reg::Nil)).then_some(value))
    }
    fn validate_listener(
        &self,
        dexes: &[Dex],
        class: &str,
        interface: &str,
        callbacks: &[(&str, usize)],
    ) -> Option<()> {
        if !self.app_class(class) {
            return None;
        }
        let d = Self::dex(dexes, class, &self.homes)?;
        let def = d.definition(class)?;
        let interfaces = d.u32(def + 12)?;
        // Only concrete app objects directly implementing the observed interface.
        if d.u32(def + 4)? & 0x600 != 0
            || interfaces == 0
            || d.u32(interfaces)? != 1
            || d.ty(d.u16(interfaces + 4)?)? != interface
        {
            return None;
        }
        for &(desc, inputs) in callbacks {
            let code = pager_method(d, class, desc)?;
            if self.code.get(&(class.into(), desc.into())) != Some(&code)
                || d.u16(code + 2)? != inputs
                || d.u16(code)? < inputs
                || d.u32(code + 12)? == 0
            {
                return None;
            }
            d.0.get(code + 16..code + 16 + 2 * d.u32(code + 12)?)?;
        }
        Some(())
    }

    fn app_class(&self, class: &str) -> bool {
        in_package(&self.owner, class)
    }
    fn enabled(&self, widget: usize) -> bool {
        self.tree
            .iter()
            .find(|b| matches!(b.view, Shape::Painted(i) if i == widget))
            .is_none_or(|b| b.enabled)
    }
    fn sync_rows(&mut self) {
        let Some(adapter) = self.adapter.clone() else {
            return;
        };
        let Ok(items) = adapter.items().strings.try_borrow() else {
            return;
        };
        let mut rows: Vec<usize> = self
            .widgets
            .iter()
            .enumerate()
            .filter(|(_, w)| w.click.as_deref() == Some("row"))
            .map(|(i, _)| i)
            .collect();
        for (n, &i) in rows.iter().enumerate() {
            if let Some(text) = items.get(n) {
                self.widgets[i].text = text.clone();
            }
        }
        while rows.len() < items.len() {
            let n = rows.len();
            let sample = rows.first().and_then(|&i| self.widgets.get(i)).cloned();
            let Some(mut row) = sample else {
                break;
            };
            row.text = items[n].clone();
            row.rect[1] = n * 48;
            row.background = Some(if n % 2 == 0 { 0xfff0f4fa } else { 0xffffffff });
            let at = rows.last().map(|i| i + 1).unwrap_or(self.widgets.len());
            self.widgets.insert(at, row);
            for branch in &mut self.tree {
                if let Shape::Painted(i) = &mut branch.view {
                    if *i >= at {
                        *i += 1;
                    }
                }
            }
            let parent = self.tree.iter().position(
                |b| matches!(b.view, Shape::Container(ref v) if v.kind == "RecyclerView"),
            );
            self.tree.push(Branch {
                parent,
                enabled: true,
                view: Shape::Painted(at),
            });
            if let Some(scroll) = self.scrolls.iter_mut().find(|s| s.axis == 1) {
                if scroll.widgets.end >= at {
                    scroll.widgets.end += 1;
                }
                scroll.branches.end = self.tree.len();
                let content = (n + 1) * 48;
                scroll.max = content.saturating_sub(scroll.view[3]);
            }
            rows.push(at);
        }
        self.holders.clear();
        for (n, &i) in rows.iter().enumerate() {
            let mut fields = HashMap::new();
            fields.insert(usize::MAX, Reg::Int(n as i32));
            fields.insert(usize::MAX - 1, Reg::Adapter(adapter.clone()));
            self.holders.insert(
                i,
                Reg::Object(std::rc::Rc::new(std::cell::RefCell::new(Object {
                    class: adapter.holder.clone(),
                    fields,
                }))),
            );
        }
    }
    fn reveal_row(&mut self, pos: i32) {
        let Some(scroll) = self.scrolls.iter_mut().find(|s| s.axis == 1 && s.max > 0) else {
            return;
        };
        let top = pos.max(0) as usize * 48;
        if top < scroll.at {
            scroll.at = top;
        } else if top + 48 > scroll.at + scroll.view[3] {
            scroll.at = (top + 48).saturating_sub(scroll.view[3]).min(scroll.max);
        }
    }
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
                vector: None,
                click: None,
            });
        }
        Some(())
    }
    // Keep DEX indices, not owned copies of names and prototypes.
    fn code_for(&self, dexes: &[Dex], name: &str, arg: &str) -> Option<usize> {
        let desc = format!("{name}({arg})V");
        let class = self.method_owner(dexes, &desc)?;
        let d = Self::dex(dexes, &class, &self.homes)?;
        self.code.get(&(class, desc)).copied().or_else(|| {
            self.methods.iter().rev().find_map(|&(id, code)| {
                let (_, n, a) = d.method(id)?;
                (n == name && a == arg).then_some(code)
            })
        })
    }
    fn method_owner(&self, dexes: &[Dex], desc: &str) -> Option<String> {
        let mut class = self.owner.clone();
        for _ in 0..8 {
            if self.code.contains_key(&(class.clone(), desc.to_owned())) {
                return Some(class);
            }
            class = parent_of(dexes, &class)?;
            if class == ACT || class == COMPAT || class == ANDROIDX || class == "Ljava/lang/Object;"
            {
                return None;
            }
        }
        None
    }
    fn run(
        &mut self,
        dexes: &[Dex],
        name: &str,
        arg: &str,
        input: Reg,
        (depth, fuel): (usize, &mut usize),
        apk: Option<&mut ZipArchive<File>>,
    ) -> Option<()> {
        let mut args = Vec::new();
        if name != "<clinit>" {
            args.push(Reg::This);
        }
        if name == "onActivityResult" && arg == RESULT {
            let Reg::Returned(req, status, intent) = input else {
                return None;
            };
            args.push(Reg::Int(req));
            args.push(Reg::Int(status));
            args.push(intent.map_or(Reg::Nil, Reg::Intent));
        } else if !arg.is_empty() {
            args.push(input);
        } else if name != "<clinit>" && name != "<init>" && !matches!(input, Reg::Nil) {
            return None;
        }
        let desc = format!("{name}({arg})V");
        let class = self
            .method_owner(dexes, &desc)
            .unwrap_or_else(|| self.owner.clone());
        self.exec(dexes, &class, &desc, &args, depth, fuel, apk)?;
        Some(())
    }
    #[allow(clippy::too_many_arguments)]
    fn exec(
        &mut self,
        dexes: &[Dex],
        class: &str,
        desc: &str,
        args: &[Reg],
        depth: usize,
        fuel: &mut usize,
        mut apk: Option<&mut ZipArchive<File>>,
    ) -> Option<Reg> {
        if depth > 12 {
            return None;
        }
        let d = Self::dex(dexes, class, &self.homes)?;
        let code = *self.code.get(&(class.to_owned(), desc.to_owned()))?;
        let n = d.u16(code)?;
        let count = d.u16(code + 2)?;
        if n > 16 || n < count || count != args.len() {
            return None;
        }
        let mut r = vec![Reg::Nil; n];
        for (slot, arg) in args.iter().enumerate() {
            r[n - count + slot] = arg.clone();
        }
        let name = desc.split('(').next().unwrap_or(desc);
        if self.watch.on {
            self.watch.method(class, desc);
        }
        // Only the top-level adapter callback owns this detached tree. Commit it
        // to the pending XML only after addView and return-object agree.
        let page_id = if desc == INSTANTIATE {
            let [Reg::Object(receiver), Reg::Pending(id), Reg::Int(position)] = args else {
                return None;
            };
            let binding = self.pager.as_ref()?;
            let Reg::Object(adapter) = &binding.adapter else {
                return None;
            };
            if depth != 0
                || *id != binding.id
                || *position != binding.current
                || !Rc::ptr_eq(adapter, receiver)
            {
                return None;
            }
            Some(*id)
        } else {
            None
        };
        let destroying = if desc == DESTROY {
            let [Reg::Object(receiver), Reg::Pending(id), Reg::Int(index), Reg::Page(page)] = args
            else {
                return None;
            };
            let binding = self.pager.as_ref()?;
            let Reg::Object(adapter) = &binding.adapter else {
                return None;
            };
            if depth != 0
                || !Rc::ptr_eq(receiver, adapter)
                || *id != binding.id
                || *index != binding.current
            {
                return None;
            }
            Some((*id, page))
        } else {
            None
        };
        let mut removed = false;
        let mut changed = false;
        let mut inflated = None;
        let mut added = false;
        let mut dialog = [0; 4];
        let mut result = None;
        let mut p = code + 16;
        let end = p + 2 * d.u32(code + 12)?;
        d.0.get(p..end)?;
        let mut thrown = None;
        while p < end {
            *fuel = fuel.checked_sub(1)?;
            let insn = p;
            let ins = d.u16(p)?;
            let op = ins & 255;
            // A pager replacement invalidates old widget indices. Only a tail
            // goto/return may follow in the click frame.
            if changed && !matches!(op, 0x28 | 0x0e) {
                return None;
            }
            if (destroying.is_some() || changed || desc == "onPageSelected(I)V")
                && matches!(op, 0x0f..=0x11)
            {
                return None;
            }
            // Typed object results require an immediate move-result-object.
            if op != 0x0c
                && matches!(
                    result,
                    Some(Reg::IntArray(_) | Reg::TextViewArray(_) | Reg::Inflater | Reg::Page(_))
                )
            {
                result = None;
            }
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
                0x00 => {}
                0x16..=0x19 => {
                    if a + 1 >= n {
                        return None;
                    }
                    let value = match op {
                        0x16 => word()? as i16 as i64,
                        0x17 => (word()? | (word()? << 16)) as i32 as i64,
                        0x18 => {
                            word()? as i64
                                | ((word()? as i64) << 16)
                                | ((word()? as i64) << 32)
                                | ((word()? as i64) << 48)
                        }
                        0x19 => (word()? as i64) << 48,
                        _ => unreachable!(),
                    };
                    *r.get_mut(a)? = Reg::Wide(value);
                }
                0x0d => {
                    *r.get_mut(a)? = thrown.take().unwrap_or(Reg::Nil);
                }
                0x0e => {
                    if destroying.is_some() && !removed {
                        return None;
                    }
                    if name == "<init>" {
                        if let Some(Reg::Object(receiver)) = args.first() {
                            let mut obj = receiver.try_borrow_mut().ok()?;
                            if obj.class == class && obj.fields.contains_key(&PAGER_OBSERVABLE) {
                                obj.fields.insert(PAGER_INITIALIZED, Reg::Int(1));
                            }
                        }
                    }
                    return Some(Reg::Nil);
                }
                0x0f..=0x11 if page_id.is_some() => {
                    let Reg::Page(page) = r.get(a)? else {
                        return None;
                    };
                    return (op == 0x11 && added && Rc::ptr_eq(page, inflated.as_ref()?))
                        .then(|| Reg::Page(page.clone()));
                }
                0x10 | 0x11 if desc == "getCount()I" => return None,
                0x0f..=0x11 => return Some(r.get(a)?.clone()),
                0x0a..=0x0c => *r.get_mut(a)? = result.take()?,
                0x01 | 0x04 | 0x07 => *r.get_mut(lo)? = r.get(hi)?.clone(),
                0x8e => {
                    let Reg::Int(v) = r.get(hi)? else {
                        return None;
                    };
                    *r.get_mut(lo)? = Reg::Int(*v & 0xffff);
                }
                0x87 => {
                    let Reg::Float(bits) = r.get(hi)? else {
                        return None;
                    };
                    *r.get_mut(lo)? = Reg::Int(f32::from_bits(*bits) as i32);
                }
                0xb0 => {
                    let (Reg::Int(x), Reg::Int(y)) = (r.get(lo)?, r.get(hi)?) else {
                        return None;
                    };
                    *r.get_mut(lo)? = Reg::Int(x.wrapping_add(*y));
                }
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
                0x60..=0x66 => {
                    let field = static_field(d, word()?)?;
                    let v = self
                        .statics
                        .get(&field)
                        .cloned()
                        .or_else(|| framework_static(&field.owner, &field.name))
                        .unwrap_or(if op == 0x62 { Reg::Nil } else { Reg::Int(0) });
                    if (op == 0x62)
                        != matches!(
                            v,
                            Reg::Text(_) | Reg::Nil | Reg::Object(_) | Reg::Class(_) | Reg::This
                        )
                        || (op == 0x61) != matches!(v, Reg::Wide(_))
                        || (op == 0x61 && a + 1 >= n)
                    {
                        return None;
                    }
                    *r.get_mut(a)? = v;
                }
                0x67 | 0x69..=0x6d if name == "<clinit>" => {
                    *self.statics.get_mut(&static_field(d, word()?)?)? = r.get(a)?.clone();
                }
                0x69 => {
                    let field = mutable_static_reference(d, class, word()?)?;
                    let value = match r.get(a)? {
                        Reg::Int(0) | Reg::Nil => Reg::Nil,
                        v @ (Reg::Object(_) | Reg::This | Reg::Class(_) | Reg::Text(_)) => {
                            v.clone()
                        }
                        _ => return None,
                    };
                    self.statics.insert(field, value);
                }
                0x32..=0x37 => {
                    let delta = word()? as i16;
                    let (Reg::Int(x), Reg::Int(y)) = (r.get(lo)?, r.get(hi)?) else {
                        return None;
                    };
                    let taken = match op {
                        0x32 => x == y,
                        0x33 => x != y,
                        0x34 => x < y,
                        0x35 => x >= y,
                        0x36 => x > y,
                        _ => x <= y,
                    };
                    if taken {
                        if delta == 0 {
                            return None;
                        }
                        p = (p - 4).checked_add_signed(isize::from(delta) * 2)?;
                        if p < code + 16 || p >= end {
                            return None;
                        }
                    }
                }
                0x38..=0x3d => {
                    let delta = word()? as i16;
                    let x = match r.get(a)? {
                        Reg::Int(x) => *x,
                        Reg::Nil if op == 0x38 || op == 0x39 => 0,
                        _ if op == 0x38 || op == 0x39 => 1,
                        _ => return None,
                    };
                    let taken = match op {
                        0x38 => x == 0,
                        0x39 => x != 0,
                        0x3a => x < 0,
                        0x3b => x >= 0,
                        0x3c => x > 0,
                        _ => x <= 0,
                    };
                    if taken {
                        if delta == 0 {
                            return None;
                        }
                        p = (p - 4).checked_add_signed(isize::from(delta) * 2)?;
                        if p < code + 16 || p >= end {
                            return None;
                        }
                    }
                }
                0x54 => {
                    let key = word()?;
                    if let Reg::Adapter(adapter) = r.get(hi)? {
                        *r.get_mut(lo)? = Reg::Collection(adapter.items().clone());
                        continue;
                    }
                    if let Reg::Object(obj) = r.get(hi)?.clone() {
                        let value = {
                            let obj = obj.try_borrow().ok()?;
                            let key = if obj.fields.contains_key(&PAGER_OBSERVABLE)
                                && pager_observable_field(d, key).is_some()
                            {
                                PAGER_OBSERVABLE
                            } else {
                                key
                            };
                            obj.fields.get(&key).cloned().or_else(|| {
                                obj.fields
                                    .contains_key(&usize::MAX)
                                    .then(|| obj.fields.get(&(usize::MAX - 1)).cloned())
                                    .flatten()
                            })
                        };
                        *r.get_mut(lo)? = self.reveal(value.unwrap_or(Reg::Nil));
                        continue;
                    }
                    if !matches!(r.get(hi)?, Reg::This) {
                        return None;
                    }
                    if let Some(list) = self.collections.get(&key) {
                        *r.get_mut(lo)? = Reg::Collection(list.clone());
                        continue;
                    }
                    if let Some(obj) = self.objects.get(&key) {
                        *r.get_mut(lo)? = obj.clone();
                        continue;
                    }
                    let Some((id, _)) = self.refs.get(&key) else {
                        // Only declared instance references in this Activity default to null.
                        let field = d.row(80, 8, key)?;
                        if class != self.owner
                            || d.ty(d.u16(field)?)? != self.owner
                            || !d.ty(d.u16(field + 2)?)?.starts_with(['L', '['])
                        {
                            return None;
                        }
                        self.instance_ids.binary_search(&key).ok()?;
                        *r.get_mut(lo)? = Reg::Nil;
                        continue;
                    };
                    *r.get_mut(lo)? =
                        if let Some(idx) = self.widgets.iter().position(|w| w.id == *id) {
                            Reg::View(idx)
                        } else {
                            Reg::Pending(*id)
                        };
                }
                0x21 => {
                    let len = match r.get(hi)? {
                        Reg::IntArray(array) => array.try_borrow().ok()?.len(),
                        Reg::TextViewArray(array) => array.try_borrow().ok()?.len(),
                        _ => return None,
                    };
                    *r.get_mut(lo)? = Reg::Int(len as i32);
                }
                0x23 => {
                    let Reg::Int(size) = r.get(hi)? else {
                        return None;
                    };
                    let len = usize::try_from(*size).ok()?;
                    if len > 4096 {
                        return None;
                    }
                    // Charge one extra step per cache line of bulk work.
                    *r.get_mut(lo)? = match d.ty(word()?)? {
                        "[I" => {
                            *fuel = fuel.checked_sub(len.div_ceil(16))?;
                            Reg::IntArray(Rc::new(RefCell::new(vec![0; len])))
                        }
                        TEXT_VIEW_ARRAY => {
                            *fuel = fuel
                                .checked_sub((len * size_of::<Option<TextSlot>>()).div_ceil(64))?;
                            Reg::TextViewArray(Rc::new(RefCell::new(vec![None; len])))
                        }
                        _ => return None,
                    };
                }
                0x46 | 0x4d => {
                    let pair = word()?;
                    let Reg::TextViewArray(array) = r.get(pair & 255)? else {
                        return None;
                    };
                    let Reg::Int(index) = r.get(pair >> 8)? else {
                        return None;
                    };
                    let index = usize::try_from(*index).ok()?;
                    if op == 0x46 {
                        let slot = *array.try_borrow().ok()?.get(index)?;
                        *r.get_mut(a)? = match slot {
                            Some(TextSlot::Painted(i)) => Reg::View(i),
                            Some(TextSlot::Dynamic(i)) => Reg::DynamicText(i),
                            None => Reg::Nil,
                        };
                    } else {
                        let slot = match r.get(a)? {
                            Reg::Nil | Reg::Int(0) => None,
                            Reg::View(i) if self.widgets.get(*i)?.kind == "TextView" => {
                                Some(TextSlot::Painted(*i))
                            }
                            Reg::DynamicText(i) if *i < self.dynamic_text.len() => {
                                Some(TextSlot::Dynamic(*i))
                            }
                            _ => return None,
                        };
                        *array.try_borrow_mut().ok()?.get_mut(index)? = slot;
                    }
                }
                0x26 => {
                    let Reg::IntArray(array) = r.get(a)? else {
                        return None;
                    };
                    let delta = (word()? | (word()? << 16)) as i32;
                    let at = insn.checked_add_signed((delta as isize).checked_mul(2)?)?;
                    if at < code + 16
                        || at % 4 != 0
                        || at.checked_add(8)? > end
                        || d.u16(at)? != 0x0300
                        || d.u16(at + 2)? != 4
                    {
                        return None;
                    }
                    let count = d.u32(at + 4)?;
                    let mut values = array.try_borrow_mut().ok()?;
                    let prefix = values.get_mut(..count)?;
                    if count > (end - at - 8) / 4 {
                        return None;
                    }
                    *fuel = fuel.checked_sub(count.div_ceil(16))?;
                    for (i, value) in prefix.iter_mut().enumerate() {
                        *value = d.u32(at + 8 + i * 4)? as i32;
                    }
                }
                0x24 | 0x25 => {
                    if d.ty(word()?)? != "[I" {
                        return None;
                    }
                    let packed = word()?;
                    let count = if op == 0x24 { hi } else { a };
                    if (op == 0x24 && count > 5) || (op == 0x25 && packed + count > n) {
                        return None;
                    }
                    let mut values = Vec::with_capacity(count);
                    for i in 0..count {
                        let src = if op == 0x25 {
                            packed + i
                        } else if i == 4 {
                            lo
                        } else {
                            (packed >> (4 * i)) & 15
                        };
                        let Reg::Int(value) = r.get(src)? else {
                            return None;
                        };
                        values.push(*value);
                    }
                    result = Some(Reg::IntArray(Rc::new(RefCell::new(values))));
                }
                0x44 => {
                    let pair = word()?;
                    let Reg::IntArray(array) = r.get(pair & 255)? else {
                        return None;
                    };
                    let Reg::Int(index) = r.get(pair >> 8)? else {
                        return None;
                    };
                    let value = *array
                        .try_borrow()
                        .ok()?
                        .get(usize::try_from(*index).ok()?)?;
                    *r.get_mut(a)? = Reg::Int(value);
                }
                0x22 => *r.get_mut(a)? = Reg::New(d.ty(word()?)?.into()),
                0x5b => {
                    let key = word()?;
                    if let value @ (Reg::IntArray(_) | Reg::TextViewArray(_) | Reg::Inflater) =
                        r.get(lo)?
                    {
                        let field = d.row(80, 8, key)?;
                        let owner = d.ty(d.u16(field)?)?;
                        let expected = if matches!(value, Reg::Inflater) {
                            if page_id.is_none()
                                || !matches!((r.get(hi)?, args.first()?), (Reg::Object(a), Reg::Object(b)) if Rc::ptr_eq(a, b))
                            {
                                return None;
                            }
                            INFLATER
                        } else if matches!(value, Reg::IntArray(_)) {
                            "[I"
                        } else {
                            TEXT_VIEW_ARRAY
                        };
                        if d.ty(d.u16(field + 2)?)? != expected {
                            return None;
                        }
                        match r.get(hi)? {
                            Reg::This if owner == self.owner => {
                                self.instance_ids.binary_search(&key).ok()?;
                                self.objects.insert(key, value.clone());
                            }
                            Reg::Object(obj) => {
                                let mut obj = obj.try_borrow_mut().ok()?;
                                if obj.class != owner {
                                    return None;
                                }
                                declared_instance(d, owner, key)?;
                                obj.fields.insert(key, value.clone());
                            }
                            _ => return None,
                        }
                        continue;
                    }
                    // const/4 zero denotes null in a reference context only.
                    if let Reg::Int(value) = r.get(lo)? {
                        let field = d.row(80, 8, key)?;
                        let owner = d.ty(d.u16(field)?)?;
                        if *value != 0 || !d.ty(d.u16(field + 2)?)?.starts_with(['L', '[']) {
                            return None;
                        }
                        match r.get(hi)? {
                            Reg::This if class == self.owner && owner == self.owner => {
                                self.instance_ids.binary_search(&key).ok()?;
                                self.collections.remove(&key);
                                self.objects.remove(&key);
                                self.refs.remove(&key);
                            }
                            Reg::Object(obj) => {
                                let mut obj = obj.try_borrow_mut().ok()?;
                                if obj.class != owner {
                                    return None;
                                }
                                declared_instance(d, owner, key)?;
                                obj.fields.insert(key, Reg::Nil);
                            }
                            _ => return None,
                        }
                        continue;
                    }
                    if let Reg::Object(obj) = r.get(hi)? {
                        obj.try_borrow_mut()
                            .ok()?
                            .fields
                            .insert(key, r.get(lo)?.clone());
                        continue;
                    }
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
                        let want = d.ty(d.u16(field + 2)?)?;
                        if obj.ty != want
                            && !matches!(
                                want,
                                "Ljava/util/Map;"
                                    | "Ljava/util/List;"
                                    | "Ljava/util/Collection;"
                                    | "Ljava/util/Set;"
                                    | "Ljava/lang/Object;"
                            )
                        {
                            return None;
                        }
                        self.collections.insert(key, obj.clone());
                        continue;
                    }
                    match r.get(lo)? {
                        Reg::Pending(id) => {
                            self.refs
                                .insert(key, (*id, d.ty(d.u16(field + 2)?)?.into()));
                        }
                        Reg::View(i) => {
                            let id = self.widgets.get(*i)?.id;
                            self.refs.insert(key, (id, d.ty(d.u16(field + 2)?)?.into()));
                        }
                        value @ (Reg::Text(_)
                        | Reg::Nil
                        | Reg::Object(_)
                        | Reg::Class(_)
                        | Reg::Intent(_)
                        | Reg::Preferences(_)
                        | Reg::Editor(_)
                        | Reg::StringBuilder(_)) => {
                            self.objects.insert(key, value.clone());
                        }
                        _ => return None,
                    }
                }
                0x1f if matches!(r.get(a)?, Reg::Pending(_)) => {
                    match d.ty(word()?)? {
                        ty if deferred_kind(ty).is_some() => {
                            let Reg::Pending(id) = r.get(a)? else {
                                return None;
                            };
                            let (_, root) = read_layout(apk.as_deref_mut()?, self.layout?)?;
                            if !unique_container(&root, *id, ty) {
                                return None;
                            }
                        }
                        RECYCLER => {
                            let Reg::Pending(id) = r.get(a)? else {
                                return None;
                            };
                            self.recycler = Some(*id);
                            // onCreate runs before inflation. Require an exact XML match.
                            let z = apk.as_deref_mut()?;
                            let (res, root) = read_layout(z, self.layout?)?;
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
                    let want = d.ty(word()?)?;
                    match r.get(a)? {
                        Reg::Nil if want.starts_with(['L', '[']) => {}
                        Reg::Inflater if want == INFLATER => {}
                        Reg::Page(_) if destroying.is_some() && want == "Landroid/view/View;" => {}
                        Reg::Text(_) if want == "Ljava/lang/String;" => {}
                        Reg::Object(obj)
                            if obj.try_borrow().ok().is_some_and(|obj| {
                                obj.class == want
                                    || want == "Ljava/lang/Object;"
                                    || want == "Ljava/net/URLConnection;"
                                    || want == "Ljava/io/InputStream;"
                                    || want == "Ljava/net/Socket;"
                            }) => {}
                        Reg::View(i)
                            if want == VIEW
                                || want.starts_with("Landroid/widget/")
                                || want.starts_with("Landroid/view/")
                                || (want == "Landroid/widget/TextView;"
                                    && self.widgets.get(*i)?.kind == "TextView") =>
                        {
                            let _ = i;
                        }
                        _ => return None,
                    }
                }
                0x53 | 0x5a => {
                    let key = word()?;
                    let field = d.row(80, 8, key)?;
                    if lo + 1 >= n
                        || !matches!(r.get(hi)?, Reg::This)
                        || class != self.owner
                        || d.ty(d.u16(field)?)? != self.owner
                        || !matches!(d.ty(d.u16(field + 2)?)?, "J" | "D")
                    {
                        return None;
                    }
                    self.instance_ids.binary_search(&key).ok()?;
                    if op == 0x53 {
                        *r.get_mut(lo)? = Reg::Wide(*self.wide_fields.get(&key).unwrap_or(&0));
                    } else {
                        let Reg::Wide(bits) = r.get(lo)? else {
                            return None;
                        };
                        self.wide_fields.insert(key, *bits);
                    }
                }
                0x52 | 0x55 | 0x59 | 0x5c => {
                    let key = word()?;
                    let f = d.row(80, 8, key)?;
                    let kind = d.ty(d.u16(f + 2)?)?;
                    if kind == "F" && matches!(op, 0x52 | 0x59) {
                        if !matches!(r.get(hi)?, Reg::This)
                            || class != self.owner
                            || d.ty(d.u16(f)?)? != self.owner
                        {
                            return None;
                        }
                        self.instance_ids.binary_search(&key).ok()?;
                        if op == 0x52 {
                            *r.get_mut(lo)? =
                                Reg::Float(*self.fields.get(&key).unwrap_or(&0) as u32);
                        } else {
                            let bits = match r.get(lo)? {
                                Reg::Int(i) => *i,
                                Reg::Float(f) => *f as i32,
                                _ => return None,
                            };
                            self.fields.insert(key, bits);
                        }
                        continue;
                    }
                    if kind == "I" && op == 0x59 {
                        if let Reg::Object(obj) = r.get(hi)? {
                            let Reg::Int(v) = r.get(lo)? else { return None };
                            let mut obj = obj.try_borrow_mut().ok()?;
                            if obj.class != d.ty(d.u16(f)?)? {
                                return None;
                            }
                            declared_instance(d, &obj.class, key)?;
                            obj.fields.insert(key, Reg::Int(*v));
                            continue;
                        }
                    }
                    if matches!(kind, "I" | "Z") {
                        if let Reg::Object(obj) = r.get(hi)? {
                            let value = obj
                                .try_borrow()
                                .ok()?
                                .fields
                                .get(&key)
                                .cloned()
                                .unwrap_or(Reg::Int(0));
                            if op == 0x52 || op == 0x55 {
                                *r.get_mut(lo)? = value;
                                continue;
                            }
                        }
                    }
                    if !matches!(kind, "I" | "Z") || !matches!(r.get(hi)?, Reg::This) {
                        return None;
                    }
                    if d.ty(d.u16(f)?)? != self.owner {
                        return None;
                    }
                    if op == 0x52 || op == 0x55 {
                        *r.get_mut(lo)? = Reg::Int(*self.fields.get(&key).unwrap_or(&0))
                    } else {
                        let Reg::Int(v) = r.get(lo)? else { return None };
                        self.fields.insert(key, *v);
                    }
                }
                0xdd => {
                    let w = word()?;
                    let Reg::Int(v) = r.get(w & 255)? else {
                        return None;
                    };
                    *r.get_mut(a)? = Reg::Int(v & (w as i16 >> 8) as i32);
                }
                0xd8 => {
                    let w = word()?;
                    let Reg::Int(v) = r.get(w & 255)? else {
                        return None;
                    };
                    let v = v.wrapping_add((w as i16 >> 8) as i32);
                    *r.get_mut(a)? = Reg::Int(v)
                }
                0x6e..=0x72 | 0x74..=0x78 => {
                    let id = word()?;
                    let packed = word()?;
                    let range = op >= 0x74;
                    let count = if range { a } else { hi };
                    let base = packed;
                    let reg = |i: usize| -> Option<Reg> {
                        let slot = if range {
                            base + i
                        } else {
                            (packed >> (4 * i)) & 15
                        };
                        r.get(slot).cloned()
                    };
                    let first = if count == 0 { Reg::Nil } else { reg(0)? };
                    let second = if count < 2 { Reg::Nil } else { reg(1)? };
                    result = None;
                    let owner = d.ty(d.u16(d.row(88, 8, id)?)?)?;
                    let sig = call_descriptor(d, id)?;
                    let third = if count >= 3 { reg(2)? } else { Reg::Nil };
                    if desc == "onPageSelected(I)V" && owner == BUTTON {
                        let Reg::Pending(id) = first else { return None };
                        if op != 0x6e || count != 2 || !self.tree.is_empty() {
                            return None;
                        }
                        let button = pending_container(self.pending_root.as_mut()?, id, BUTTON)?;
                        match (sig.as_str(), second) {
                            ("setText(Ljava/lang/CharSequence;)V", Reg::Text(text)) => {
                                button.attrs.insert("text".into(), Value::Text(text));
                            }
                            ("setVisibility(I)V", Reg::Int(0)) => {
                                button.attrs.remove("visibility");
                            }
                            ("setVisibility(I)V", Reg::Int(8)) => {
                                button.attrs.insert("visibility".into(), Value::Int(8));
                            }
                            _ => return None,
                        }
                        continue;
                    }
                    if let Some((id, expected)) = destroying {
                        let (Reg::Pending(parent), Reg::Page(page)) = (&first, &second) else {
                            return None;
                        };
                        if op != 0x6e
                            || owner != "Landroid/view/ViewGroup;"
                            || sig != "removeView(Landroid/view/View;)V"
                            || count != 2
                            || removed
                            || *parent != id
                            || !Rc::ptr_eq(page, expected)
                        {
                            return None;
                        }
                        removed = true;
                        continue;
                    }
                    if owner == PAGER
                        && matches!(sig.as_str(), "getCurrentItem()I" | "setCurrentItem(I)V")
                    {
                        let binding = self.pager.as_ref()?;
                        if op != 0x6e || !matches!(first, Reg::Pending(id) if id == binding.id) {
                            return None;
                        }
                        match (sig.as_str(), count, second) {
                            ("getCurrentItem()I", 1, _) => result = Some(Reg::Int(binding.current)),
                            ("setCurrentItem(I)V", 2, Reg::Int(next))
                                if depth == 0 && desc == "onClick(Landroid/view/View;)V" =>
                            {
                                self.change_page(dexes, apk.as_deref_mut()?, next, fuel)?;
                                changed = true;
                            }
                            _ => return None,
                        }
                        continue;
                    }
                    if let Some(id) = page_id {
                        match (op, owner, sig.as_str(), count, &first, &second, &third) {
                            (
                                0x6e,
                                o,
                                "getSystemService(Ljava/lang/String;)Ljava/lang/Object;",
                                2,
                                Reg::This,
                                Reg::Text(service),
                                _,
                            ) if o == self.owner
                                && service == "layout_inflater"
                                && !self.code.contains_key(&(o.into(), sig.clone())) =>
                            {
                                result = Some(Reg::Inflater);
                                continue;
                            }
                            (
                                0x6e,
                                o,
                                "findViewById(I)Landroid/view/View;",
                                2,
                                Reg::This,
                                Reg::Int(want),
                                _,
                            ) if o == self.owner && added => {
                                // Pending views cannot be operated on as live widgets. Only
                                // resolve a proven miss in the combined activity/page tree.
                                if self.code.contains_key(&(o.into(), sig.clone())) {
                                    return None;
                                }
                                require_absent_id(self.pending_root.as_ref()?, *want as u32)?;
                                require_absent_id(inflated.as_deref()?, *want as u32)?;
                                result = Some(Reg::Nil);
                                continue;
                            }
                            (
                                0x6e,
                                INFLATER,
                                "inflate(ILandroid/view/ViewGroup;Z)Landroid/view/View;",
                                4,
                                Reg::Inflater,
                                Reg::Int(layout),
                                Reg::Pending(parent),
                            ) => {
                                if *parent != id
                                    || !matches!(reg(3)?, Reg::Int(0))
                                    || inflated.is_some()
                                {
                                    return None;
                                }
                                let (_, node) = read_layout(apk.as_deref_mut()?, *layout as u32)?;
                                let page = Rc::new(node);
                                inflated = Some(page.clone());
                                result = Some(Reg::Page(page));
                                continue;
                            }
                            (
                                0x6e,
                                "Landroid/view/ViewGroup;",
                                "addView(Landroid/view/View;)V",
                                2,
                                Reg::Pending(parent),
                                Reg::Page(page),
                                _,
                            ) => {
                                if *parent != id || added || !Rc::ptr_eq(page, inflated.as_ref()?) {
                                    return None;
                                }
                                added = true;
                                continue;
                            }
                            _ => {}
                        }
                    }
                    if owner == BUTTON
                        && sig == "setOnClickListener(Landroid/view/View$OnClickListener;)V"
                    {
                        let (Reg::Pending(id), Reg::Object(listener)) = (&first, &second) else {
                            return None;
                        };
                        if op != 0x6e || count != 2 || !self.tree.is_empty() {
                            return None;
                        }
                        let layout = self.layout?;
                        let class = listener.try_borrow().ok()?.class.clone();
                        self.validate_listener(
                            dexes,
                            &class,
                            "Landroid/view/View$OnClickListener;",
                            &[("onClick(Landroid/view/View;)V", 2)],
                        )?;
                        if self.pending_root.is_none() {
                            self.pending_root = Some(read_layout(apk.as_deref_mut()?, layout)?.1);
                        }
                        if !unique_container(self.pending_root.as_ref()?, *id, BUTTON) {
                            return None;
                        }
                        self.holds.entry(*id).or_default().click = Some(second);
                        continue;
                    }
                    if owner == PAGER
                        && sig == "addOnPageChangeListener(Landroidx/viewpager/widget/ViewPager$OnPageChangeListener;)V"
                    {
                        let (Reg::Pending(id), Reg::Object(listener)) = (&first, &second) else {
                            return None;
                        };
                        if op != 0x6e || count != 2 || self.layout.is_none() || self.pager.as_ref()?.id != *id
                            || !unique_container(self.pending_root.as_ref()?, *id, PAGER)
                        {
                            return None;
                        }
                        let class = listener.try_borrow().ok()?.class.clone();
                        self.validate_listener(
                            dexes,
                            &class,
                            "Landroidx/viewpager/widget/ViewPager$OnPageChangeListener;",
                            &[
                                ("onPageScrolled(IFI)V", 4),
                                ("onPageSelected(I)V", 2),
                                ("onPageScrollStateChanged(I)V", 2),
                            ],
                        )?;
                        // Registration only: keep insertion order and repeated references.
                        self.pager.as_mut()?.page_listeners.push(second);
                        continue;
                    }
                    if owner == PAGER
                        && sig == "setAdapter(Landroidx/viewpager/widget/PagerAdapter;)V"
                    {
                        let (Reg::Pending(id), Reg::Object(adapter)) = (&first, &second) else {
                            return None;
                        };
                        // Only the first pre-inflation binding. No replacement lifecycle yet.
                        if op != 0x6e || count != 2 || self.pager.is_some() {
                            return None;
                        }
                        let layout = self.layout?;
                        if self.pending_root.is_none() {
                            self.pending_root = Some(read_layout(apk.as_deref_mut()?, layout)?.1);
                        }
                        if !unique_container(self.pending_root.as_ref()?, *id, PAGER) {
                            return None;
                        }
                        let target = {
                            let obj = adapter.try_borrow().ok()?;
                            let Reg::Object(obs) = obj.fields.get(&PAGER_OBSERVABLE)? else {
                                return None;
                            };
                            if !obj.fields.contains_key(&PAGER_INITIALIZED)
                                || obs.try_borrow().ok()?.class != DATA_SET_OBSERVABLE
                                || !self.app_class(&obj.class)
                                || parent_of(dexes, &obj.class).as_deref() != Some(PAGER_ADAPTER)
                            {
                                return None;
                            }
                            obj.class.clone()
                        };
                        let source = Self::dex(dexes, &target, &self.homes)?;
                        let key = (target.clone(), "getCount()I".to_owned());
                        if pager_method(source, &target, &key.1)? != *self.code.get(&key)? {
                            return None;
                        }
                        let Reg::Int(n @ 0..=4096) = self.exec(
                            dexes,
                            &target,
                            "getCount()I",
                            std::slice::from_ref(&second),
                            depth + 1,
                            fuel,
                            apk.as_deref_mut(),
                        )?
                        else {
                            return None;
                        };
                        if self.pager.is_some() {
                            return None;
                        }
                        let binding = PagerBinding {
                            id: *id,
                            adapter: second,
                            count: n as usize,
                            page_listeners: Vec::new(),
                            current: 0,
                            root: None,
                        };
                        if std::env::var_os("PHONE_TRACE").is_some() {
                            eprintln!(
                                "ViewPager id={:#x} adapter={target} count={}",
                                binding.id, binding.count
                            );
                        }
                        self.pager = Some(binding);
                        continue;
                    }
                    if owner == PAGER_ADAPTER && sig.starts_with("<init>(") {
                        let (Reg::Object(receiver), Some(Reg::Object(this))) =
                            (&first, args.first())
                        else {
                            return None;
                        };
                        if op != 0x70
                            || count != 1
                            || sig != "<init>()V"
                            || name != "<init>"
                            || !desc.ends_with(")V")
                            || !std::rc::Rc::ptr_eq(receiver, this)
                            || pager_method(d, class, desc)? != code
                            || class == PAGER_ADAPTER
                            || d.u32(d.definition(class)? + 4)? & 0x600 != 0
                            || d.ty(d.u32(d.definition(class)? + 8)?)? != PAGER_ADAPTER
                        {
                            return None;
                        }
                        let mut obj = receiver.try_borrow_mut().ok()?;
                        if obj.class != class || obj.fields.contains_key(&PAGER_OBSERVABLE) {
                            return None;
                        }
                        pager_constructor(dexes)?;
                        obj.fields.insert(
                            PAGER_OBSERVABLE,
                            radio_object(DATA_SET_OBSERVABLE, HashMap::new()),
                        );
                        continue;
                    }
                    let args = packed;
                    let hi = count;
                    match (op, owner, sig.as_str(), hi, &first, &second, &third) {
                        (
                            0x70,
                            VIEW,
                            "<init>(Landroid/content/Context;)V",
                            2,
                            Reg::New(t),
                            Reg::This,
                            _,
                        ) if t == VIEW
                            && self.tree.is_empty()
                            && self.dynamic_text.len() < 4096 =>
                        {
                            r[args & 15] = Reg::DynamicText(self.dynamic_text.len());
                            self.dynamic_text.push(DynamicText::default());
                            continue;
                        }
                        (
                            0x71,
                            "Landroid/text/Html;",
                            "fromHtml(Ljava/lang/String;)Landroid/text/Spanned;",
                            1,
                            Reg::Text(s),
                            _,
                            _,
                        ) => {
                            result = Some(Reg::Text(numeric_entity(s)?));
                            continue;
                        }
                        (0x6e, VIEW, signature, 2, Reg::DynamicText(i), arg, _) => {
                            let child = self.dynamic_text.get_mut(*i)?;
                            let (name, value) = match (signature, arg) {
                                ("setText(Ljava/lang/CharSequence;)V", Reg::Text(s)) => {
                                    ("text", Value::Text(s.clone()))
                                }
                                ("setTextColor(I)V", Reg::Int(c)) => {
                                    ("textColor", Value::Color(*c as u32))
                                }
                                ("setTextSize(F)V", Reg::Int(_) | Reg::Float(_)) => {
                                    let size = f32::from_bits(match arg {
                                        Reg::Float(b) => *b,
                                        Reg::Int(b) => *b as u32,
                                        _ => return None,
                                    });
                                    if !size.is_finite() || size < 0. {
                                        return None;
                                    }
                                    ("textSize", Value::Dim(size, 2))
                                }
                                _ => return None,
                            };
                            if let Some(index) = child.painted {
                                let w = self.widgets.get_mut(index)?;
                                match &value {
                                    Value::Text(s) => w.text = s.clone(),
                                    Value::Color(c) => w.color = *c,
                                    Value::Dim(size, 2) => w.size = *size,
                                    _ => return None,
                                }
                            }
                            child.attrs.insert(name.into(), value);
                            continue;
                        }
                        (
                            0x6e,
                            LINEAR_LAYOUT,
                            "addView(Landroid/view/View;)V",
                            2,
                            Reg::Pending(id),
                            Reg::DynamicText(i),
                            _,
                        ) => {
                            self.pending_linear(*id, apk.as_deref_mut())?;
                            if self.attachments.iter().any(|(_, child)| child == i) {
                                return None;
                            }
                            self.attachments.push((*id, *i));
                            continue;
                        }
                        (0x6e, LINEAR_LAYOUT, "removeAllViews()V", 1, Reg::Pending(id), _, _) => {
                            let root = self.pending_linear(*id, apk.as_deref_mut())?;
                            let mut removed = std::collections::HashSet::new();
                            let mut nodes = vec![&*root];
                            while let Some(node) = nodes.pop() {
                                if let Some(Value::Ref(key)) = node.attrs.get("id") {
                                    removed.insert(*key);
                                }
                                nodes.extend(&node.children);
                            }
                            root.children.clear();
                            self.attachments
                                .retain(|(parent, _)| !removed.contains(parent));
                            continue;
                        }
                        _ => {}
                    }
                    match (op,owner,sig.as_str(),hi,&first,&second,&third){
                    (0x70,o,"<init>(Landroid/content/Context;Ljava/util/LinkedList;)V"|"<init>(Landroid/content/Context;Ljava/util/ArrayList;)V",3,Reg::New(t),Reg::This,Reg::Collection(list)) if o==t && sig.contains(list.ty.as_str())=>{r[args&15]=Reg::Adapter(std::rc::Rc::new(recycler::Adapter::bind(d,o,list.clone())?));continue;}
                    (0x6e,RECYCLER,"setAdapter(Landroid/support/v7/widget/RecyclerView$Adapter;)V",2,Reg::Pending(id),Reg::Adapter(adapter),_) if self.recycler==Some(*id)=>{self.adapter=Some(adapter.clone());continue;}
                    (0x70,LINEAR,"<init>(Landroid/content/Context;)V",2,Reg::New(t),Reg::This,_) if t==LINEAR=>{r[args&15]=Reg::Linear;continue;}
                    (0x6e,RECYCLER,"setLayoutManager(Landroid/support/v7/widget/RecyclerView$LayoutManager;)V",2,Reg::Pending(id),Reg::Linear,_) if self.recycler==Some(*id)=>{self.linear=true;continue;}
                    _=>()}
                    const PREFS: &str = "Landroid/content/SharedPreferences;";
                    const EDITOR: &str = "Landroid/content/SharedPreferences$Editor;";
                    match (op, owner, sig.as_str(), hi, &first, &second, &third) {
                        (0x6e, "Landroid/content/Context;",
                         "getSharedPreferences(Ljava/lang/String;I)Landroid/content/SharedPreferences;",
                         3, Reg::This | Reg::Context, Reg::Text(name), Reg::Int(0)) => {
                            if name.is_empty() || name.len() > 255 || name.contains(['/', '\0']) {
                                return None;
                            }
                            let mut stores = self.preferences.try_borrow_mut().ok()?;
                            let store = stores.entry(name.clone()).or_default().clone();
                            result = Some(Reg::Preferences(store));
                            continue;
                        }
                        (0x72, PREFS, "edit()Landroid/content/SharedPreferences$Editor;", 1,
                         Reg::Preferences(store), _, _) => {
                            result = Some(Reg::Editor(Rc::new(PreferenceEditor {
                                store: store.clone(),
                                pending: RefCell::default(),
                            })));
                            continue;
                        }
                        (0x72, PREFS, "getBoolean(Ljava/lang/String;Z)Z", 3,
                         Reg::Preferences(store), Reg::Text(key), Reg::Int(default @ (0 | 1))) => {
                            let values = store.try_borrow().ok()?;
                            result = Some(Reg::Int(values.get(key).copied().map_or(*default, i32::from)));
                            continue;
                        }
                        (0x72, EDITOR, "putBoolean(Ljava/lang/String;Z)Landroid/content/SharedPreferences$Editor;",
                         3, Reg::Editor(editor), Reg::Text(key), Reg::Int(value @ (0 | 1))) => {
                            editor.pending.try_borrow_mut().ok()?.insert(key.clone(), *value != 0);
                            result = Some(first);
                            continue;
                        }
                        (0x72, EDITOR, "commit()Z" | "apply()V", 1, Reg::Editor(editor), _, _) => {
                            let mut values = editor.store.try_borrow_mut().ok()?;
                            values.extend(editor.pending.try_borrow_mut().ok()?.drain());
                            result = (sig == "commit()Z").then_some(Reg::Int(1));
                            continue;
                        }
                        // The legacy default-preferences reader uses a framework Object.
                        (0x72, PREFS, _, _, Reg::Object(obj), _, _)
                            if obj.try_borrow().ok()?.class == PREFS => {}
                        (_, PREFS | EDITOR, _, _, _, _, _) => return None,
                        (_, _, _, _, Reg::Preferences(_) | Reg::Editor(_), _, _) if op != 0x71 => return None,
                        _ => {}
                    }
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
                            "append(Ljava/lang/String;)Ljava/lang/StringBuilder;",
                            2,
                            Reg::StringBuilder(s),
                            Reg::Text(part),
                        ) => {
                            let mut text = s.try_borrow_mut().ok()?;
                            if text.len() + part.len() > 4096 {
                                return None;
                            }
                            text.push_str(part);
                            result = Some(first.clone());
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
                        (0x6e, SB, "length()I", 1, Reg::StringBuilder(s), _) => {
                            result = Some(Reg::Int(s.try_borrow().ok()?.len() as i32));
                            continue;
                        }
                        (
                            0x6e,
                            SB,
                            "append(Ljava/lang/Object;)Ljava/lang/StringBuilder;"
                            | "append(Ljava/lang/CharSequence;)Ljava/lang/StringBuilder;",
                            2,
                            Reg::StringBuilder(s),
                            Reg::Text(_) | Reg::StringBuilder(_),
                        ) => {
                            let piece = match second {
                                Reg::Text(text) => text.clone(),
                                Reg::StringBuilder(other) => other.try_borrow().ok()?.clone(),
                                _ => return None,
                            };
                            let mut text = s.try_borrow_mut().ok()?;
                            if text.len() + piece.len() > 4096 {
                                return None;
                            }
                            text.push_str(&piece);
                            result = Some(first.clone());
                            continue;
                        }
                        (
                            0x6e,
                            SB,
                            "append(C)Ljava/lang/StringBuilder;",
                            2,
                            Reg::StringBuilder(s),
                            Reg::Int(ch),
                        ) => {
                            let mut text = s.try_borrow_mut().ok()?;
                            if let Some(ch) = char::from_u32(*ch as u32) {
                                text.push(ch);
                            }
                            result = Some(first.clone());
                            continue;
                        }
                        (
                            0x6e,
                            SB,
                            "append(D)Ljava/lang/StringBuilder;",
                            2 | 3,
                            Reg::StringBuilder(s),
                            Reg::Wide(bits),
                        ) => {
                            let mut text = s.try_borrow_mut().ok()?;
                            text.push_str(&f64::from_bits(*bits as u64).to_string());
                            result = Some(first.clone());
                            continue;
                        }
                        (
                            0x6e,
                            "Ljava/util/LinkedList;" | "Ljava/util/ArrayList;",
                            "addLast(Ljava/lang/Object;)V" | "add(Ljava/lang/Object;)Z",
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
                            if sig.ends_with("Z") {
                                result = Some(Reg::Int(1));
                            }
                            continue;
                        }
                        (
                            0x6e,
                            "Ljava/util/LinkedList;" | "Ljava/util/ArrayList;",
                            "size()I",
                            1,
                            Reg::Collection(list),
                            _,
                        ) if list.ty == owner => {
                            result = Some(Reg::Int(list.strings.try_borrow().ok()?.len() as i32));
                            continue;
                        }
                        (
                            0x6e,
                            "Ljava/util/LinkedList;" | "Ljava/util/ArrayList;",
                            "get(I)Ljava/lang/Object;",
                            2,
                            Reg::Collection(list),
                            Reg::Int(index),
                        ) if list.ty == owner => {
                            let items = list.strings.try_borrow().ok()?;
                            result = Some(Reg::Text(items.get(*index as usize)?.clone()));
                            continue;
                        }
                        _ => {}
                    }
                    match self.guest(
                        dexes,
                        op,
                        owner,
                        &sig,
                        hi,
                        &first,
                        &second,
                        &third,
                        args,
                        &mut r,
                        depth,
                        fuel,
                        apk.as_deref_mut(),
                    ) {
                        None => {
                            if self.fault {
                                self.fault = false;
                                if let Some(target) = catch_target(d, code, insn) {
                                    thrown =
                                        Some(radio_object("Ljava/lang/Exception;", HashMap::new()));
                                    p = target;
                                    continue;
                                }
                            }
                            return None;
                        }
                        Some(None) => {}
                        Some(Some(done)) => {
                            result = done;
                            continue;
                        }
                    }
                    const DRAWS_SYSTEM_BAR_BACKGROUNDS: i32 = i32::MIN;
                    match (op, owner, sig.as_str(), count, &first, &second) {
                        (0x6e, o, "getWindow()Landroid/view/Window;", 1, Reg::This, _)
                            if o == self.owner || o == ACT =>
                        {
                            result = Some(Reg::Window);
                            continue;
                        }
                        (
                            0x6e,
                            "Landroid/view/Window;",
                            "addFlags(I)V",
                            2,
                            Reg::Window,
                            Reg::Int(DRAWS_SYSTEM_BAR_BACKGROUNDS),
                        ) => {
                            self.window_flags |= DRAWS_SYSTEM_BAR_BACKGROUNDS;
                            continue;
                        }
                        (
                            0x6e,
                            "Landroid/view/Window;",
                            "setStatusBarColor(I)V",
                            2,
                            Reg::Window,
                            Reg::Int(color),
                        )
                        | (0x71, _, _, 2, Reg::Window, Reg::Int(color)) => {
                            if op == 0x71 {
                                status_bridge(dexes, d, id, owner)?;
                            }
                            // The full viewport has no separate status bar surface to tint.
                            if *color != 0 || self.window_flags != DRAWS_SYSTEM_BAR_BACKGROUNDS {
                                return None;
                            }
                            self.status_bar_color = Some(*color);
                            continue;
                        }
                        (
                            0x6e,
                            "Landroid/view/Window;",
                            "getStatusBarColor()I",
                            1,
                            Reg::Window,
                            _,
                        ) => {
                            result = Some(Reg::Int(self.status_bar_color?));
                            continue;
                        }
                        (
                            0x6e,
                            "Landroid/view/Window;",
                            "getDecorView()Landroid/view/View;",
                            1,
                            Reg::Window,
                            _,
                        ) => {
                            result = Some(Reg::Decor);
                            continue;
                        }
                        (
                            0x6e,
                            OBJECT,
                            "setSystemUiVisibility(I)V",
                            2,
                            Reg::Decor,
                            Reg::Int(flags),
                        ) => {
                            // The app viewport already spans the frame with no system bar insets.
                            const LAYOUT_STABLE: i32 = 0x100;
                            const LAYOUT_FULLSCREEN: i32 = 0x400;
                            if flags & !(LAYOUT_STABLE | LAYOUT_FULLSCREEN) != 0 {
                                return None;
                            }
                            self.decor_visibility = *flags;
                            continue;
                        }
                        (0x6e, OBJECT, "getSystemUiVisibility()I", 1, Reg::Decor, _) => {
                            result = Some(Reg::Int(self.decor_visibility));
                            continue;
                        }
                        _ => {}
                    }
                    const INTENT: &str = "Landroid/content/Intent;";
                    match (op,owner,sig.as_str(),hi,&first,&second,third){
                     (0x6e,o,"setSupportActionBar(Landroid/support/v7/widget/Toolbar;)V",2,Reg::This,Reg::Pending(id),_) if o==self.owner=>{self.bar=Some(*id);continue},
                     (0x6e,"Ljava/util/LinkedList;"|"Ljava/util/ArrayList;","set(ILjava/lang/Object;)Ljava/lang/Object;",3,Reg::Collection(list),Reg::Int(index),Reg::Text(value)) if list.ty==owner=>{
                        let mut items=list.strings.try_borrow_mut().ok()?;
                        let slot=items.get_mut(*index as usize)?;
                        let previous=std::mem::replace(slot, value.clone());
                        result=Some(Reg::Text(previous));
                        continue
                     },
                     (0x6e,"Landroid/support/v7/widget/RecyclerView$ViewHolder;","getLayoutPosition()I",1,Reg::Object(holder),_,_)=>{
                        result=Some(holder.try_borrow().ok()?.fields.get(&usize::MAX).cloned().unwrap_or(Reg::Int(-1)));
                        continue
                     },
                     (0x6e,o,"getLayoutPosition()I",1,Reg::Object(holder),_,_) if o==holder.try_borrow().ok()?.class=>{
                        result=Some(holder.try_borrow().ok()?.fields.get(&usize::MAX).cloned().unwrap_or(Reg::Int(-1)));
                        continue
                     },
                     (0x6e,_,"notifyDataSetChanged()V"|"notifyItemInserted(I)V",1|2,Reg::Adapter(_),_,_)=>{
                        self.sync_rows();
                        continue
                     },
                     (0x6e,RECYCLER,"getAdapter()Landroid/support/v7/widget/RecyclerView$Adapter;",1,Reg::Pending(_)|Reg::View(_),_,_)=>{
                        result=Some(Reg::Adapter(self.adapter.clone()?));
                        continue
                     },
                     (0x6e,RECYCLER,"smoothScrollToPosition(I)V",2,Reg::Pending(_)|Reg::View(_),Reg::Int(pos),_)=>{
                        self.reveal_row(*pos);
                        continue
                     },
                     (0x6e,FAB,"setOnClickListener(Landroid/view/View$OnClickListener;)V",2,Reg::Pending(id),Reg::Object(_),_)=>{self.fab=Some(*id);self.holds.entry(*id).or_default().click=Some(second.clone());continue},
                     (0x6e,o,"getString(I)Ljava/lang/String;",2,Reg::This,Reg::Int(id),_) if o==self.owner=>{result=Some(Reg::Text(self.strings.as_ref()?.string(*id as u32)?.into()));continue},
                     (0x6e,o,"getApplicationContext()Landroid/content/Context;",1,Reg::This,_,_) if o==self.owner=>{result=Some(Reg::Context);continue},
                     (0x71,"Landroid/widget/Toast;","makeText(Landroid/content/Context;Ljava/lang/CharSequence;I)Landroid/widget/Toast;",3,Reg::Context,Reg::Text(text),Reg::Int(_))=>{result=Some(Reg::Toast(text.clone()));continue},
                     (0x71,"Landroid/widget/Toast;","makeText(Landroid/content/Context;II)Landroid/widget/Toast;",3,Reg::Context,Reg::Int(id),Reg::Int(_))=>{result=Some(Reg::Toast(self.strings.as_ref()?.string(*id as u32)?.into()));continue},
                     (0x6e,"Landroid/widget/Toast;","show()V",1,Reg::Toast(text),_,_)=>{
                        if self.widgets.last()?.kind=="Toast" {self.widgets.pop();}
                        self.widgets.push(Widget{kind:"Toast".into(),rect:[16,H-74,W-32,48],text:text.clone(),size:14.,color:0xffffffff,background:Some(0xff303030),id:0,src:None,vector:None,click:None});continue},
                     (0x6e,o,_,2,Reg::This,Reg::Text(s),_) if o==self.owner && matches!(d.method(id)?,(_,_,"Ljava/lang/String;"))=>{self.run(dexes,d.method(id)?.1,"Ljava/lang/String;",Reg::Text(s.clone()),(depth+1,fuel),apk.as_deref_mut())?;continue},
                     (0x71,"Landroid/util/Log;","d(Ljava/lang/String;Ljava/lang/String;)I"|"i(Ljava/lang/String;Ljava/lang/String;)I"|"w(Ljava/lang/String;Ljava/lang/String;)I"|"e(Ljava/lang/String;Ljava/lang/String;)I",2,Reg::Text(tag),Reg::Text(text),_)=>{self.watch.log(format!("{tag}: {text}"));continue},
                     (0x71,"Ljava/lang/System;","currentTimeMillis()J",0,_,_,_)=>{result=Some(Reg::Wide(self.watch.now_ms() as i64));continue},
                     (0x71,"Landroid/os/SystemClock;","uptimeMillis()J"|"elapsedRealtime()J",0,_,_,_)=>{result=Some(Reg::Wide(self.watch.now_ms() as i64));continue},
                     (0x71,"Ljava/lang/System;","nanoTime()J",0,_,_,_)=>{result=Some(Reg::Wide((self.watch.now_ms() as i64).saturating_mul(1_000_000)));continue},
                     (0x70,INTENT,"<init>(Landroid/content/Context;Ljava/lang/Class;)V",3,Reg::New(t),Reg::This,Reg::Class(target)) if t==INTENT=>{r[args&15]=Reg::Intent(Intent{target:Some(target),..Default::default()});continue},
                     (0x70,INTENT,"<init>()V",1,Reg::New(t),_,_) if t==INTENT=>{r[args&15]=Reg::Intent(Intent::default());continue},
                     (0x6e,INTENT,"putExtra(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",3,Reg::Intent(v),Reg::Text(k),Reg::Text(s))=>{let mut v=v.clone();v.extras.insert(k.clone(),s);r[args&15]=Reg::Intent(v.clone());result=Some(Reg::Intent(v));continue},
                     (0x6e,INTENT,"getAction()Ljava/lang/String;",1,Reg::Intent(v),_,_)=>{
                        result=Some(v.action.clone().map_or(Reg::Nil,Reg::Text));continue
                     },
                     (0x6e,"Ljava/lang/String;","equals(Ljava/lang/Object;)Z",2,Reg::Text(text),Reg::Text(_)|Reg::Nil|Reg::Int(0),_)=>{
                        result=Some(Reg::Int(i32::from(matches!(&second, Reg::Text(other) if text==other))));continue
                     },
                     (0x6e,INTENT,"getStringExtra(Ljava/lang/String;)Ljava/lang/String;",2,Reg::Intent(v),Reg::Text(k),_)=>{result=Some(Reg::Text(v.extras.get(k)?.clone()));continue},
                     (0x6e,o,"getIntent()Landroid/content/Intent;",1,Reg::This,_,_) if o==self.owner=>{result=Some(Reg::Intent(self.incoming.clone()));continue},
                     (0x6e,o,"startActivityForResult(Landroid/content/Intent;I)V",3,Reg::This,Reg::Intent(v),Reg::Int(req)) if o==self.owner=>{self.launch=Some((v.clone(),req));continue},
                     (0x6e,o,"startActivity(Landroid/content/Intent;)V",2,Reg::This,Reg::Intent(v),_) if o==self.owner=>{self.launch=Some((v.clone(),i32::MIN));continue},
                     (0x6e,o,"setResult(ILandroid/content/Intent;)V",3,Reg::This,Reg::Int(status),Reg::Intent(v)) if o==self.owner=>{self.reply=Some((v,*status));continue},
                     (0x6e,o,"finish()V",1,Reg::This,_,_) if o==self.owner=>{self.finished=true;continue},
                     (0x6f,o,"onActivityResult(IILandroid/content/Intent;)V",4,Reg::This,Reg::Int(_),Reg::Int(_)) if o==self.parent && matches!(r.get(args>>12)?,Reg::Intent(_)|Reg::Nil)=>continue,
                     (0x6e,"Landroid/widget/EditText;","getText()Landroid/text/Editable;",1,Reg::View(i),_,_)=>{result=Some(Reg::Text(self.widgets.get(*i)?.text.clone()));continue},
                     (0x6e,"Ljava/lang/String;","isEmpty()Z",1,Reg::Text(text),_,_)=>{
                         result=Some(Reg::Int(i32::from(text.is_empty())));
                         continue
                     },
                     (0x6e,"Ljava/lang/Object;","toString()Ljava/lang/String;",1,Reg::Text(_),_,_)=>{result=Some(first);continue},
                     (0x71,"Landroid/preference/PreferenceManager;","getDefaultSharedPreferences(Landroid/content/Context;)Landroid/content/SharedPreferences;",1,Reg::This,_,_)=>{result=Some(Reg::Object(std::rc::Rc::new(std::cell::RefCell::new(Object{class:"Landroid/content/SharedPreferences;".into(),fields:HashMap::new()}))));continue},
                     (0x72,"Landroid/content/SharedPreferences;","getBoolean(Ljava/lang/String;Z)Z",3,Reg::Object(_),Reg::Text(_),Reg::Int(default))=>{result=Some(Reg::Int(default));continue},
                     (0x72,"Landroid/content/SharedPreferences;","getInt(Ljava/lang/String;I)I",3,Reg::Object(_),Reg::Text(_),Reg::Int(default))=>{result=Some(Reg::Int(default));continue},
                     (0x72,"Landroid/content/SharedPreferences;","getLong(Ljava/lang/String;J)J",4,Reg::Object(prefs),Reg::Text(_),Reg::Wide(default))
                        if prefs.try_borrow().ok()?.class == owner && args >> 12 == ((args >> 8) & 15) + 1 && args >> 12 < n => {
                            result = Some(Reg::Wide(default));
                            continue
                        },
                     (0x72,"Landroid/content/SharedPreferences;","getString(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",3,Reg::Object(_),Reg::Text(_),Reg::Text(default))=>{result=Some(Reg::Text(default.clone()));continue},
                     (0x72,"Landroid/content/SharedPreferences;","getString(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",3,Reg::Object(_),Reg::Text(_),Reg::Nil)=>{result=Some(Reg::Nil);continue},
                     (0x6e,o,"setTheme(I)V",2,Reg::This,Reg::Int(id),_) if o==self.owner||o==self.parent||o==ACT||o==COMPAT||o==ANDROIDX=>{
                        self.theme = (*id != 0).then_some(*id as u32);
                        continue
                    },
                     (0x72,"Landroid/content/SharedPreferences;","getStringSet(Ljava/lang/String;Ljava/util/Set;)Ljava/util/Set;",3,Reg::Object(_),Reg::Text(_),_)=>{result=Some(Reg::Nil);continue},
                     (0x71,"Ljava/lang/Integer;","parseInt(Ljava/lang/String;)I",1,Reg::Text(text),_,_)=>{result=Some(Reg::Int(text.parse().ok()?));continue},
                     (0x6e,o,"getResources()Landroid/content/res/Resources;",1,Reg::This,_,_) if o==self.owner||o==self.parent||o==ACT||o==COMPAT||o==ANDROIDX=>{result=Some(Reg::Object(std::rc::Rc::new(std::cell::RefCell::new(Object{class:"Landroid/content/res/Resources;".into(),fields:HashMap::new()}))));continue},
                     (0x6e,"Landroid/content/res/Resources;","getIntArray(I)[I",2,Reg::Object(receiver),Reg::Int(id),_) if receiver.try_borrow().ok()?.class == owner => {
                         // onCreate can read arrays before the layout has been inflated.
                         if self.strings.is_none() {
                             self.strings = Some(Resources::parse(&entry(apk.as_deref_mut()?, "resources.arsc")?)?);
                         }
                         let values = self.strings.as_ref()?.int_array(*id as u32, fuel)?;
                         result = Some(Reg::IntArray(Rc::new(RefCell::new(values))));
                         continue
                     },
                     (0x6e,"Landroid/content/res/Resources;","getConfiguration()Landroid/content/res/Configuration;",1,Reg::Object(_),_,_)=>{let fields=HashMap::new();result=Some(Reg::Object(std::rc::Rc::new(std::cell::RefCell::new(Object{class:"Landroid/content/res/Configuration;".into(),fields}))));continue},
                     (0x6e,"Landroid/content/res/Resources;","getIdentifier(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",4,Reg::Object(_),Reg::Text(_),Reg::Text(_))=>{result=Some(Reg::Int(0));continue},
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
                        let listener = r.get((args >> 8) & 15)?;
                        let (Reg::Builder, Reg::Int(label), true) =
                            (first, second, matches!(listener, Reg::Object(_)))
                        else {
                            return None;
                        };
                        let slot = match m {
                            "setPositiveButton" => 2,
                            "setNegativeButton" => 3,
                            _ => return None,
                        };
                        dialog[slot] = label as u32;
                        if slot == 2 {
                            self.dialog_yes = Some(listener.clone());
                        } else {
                            self.dialog_no = Some(listener.clone());
                        }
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
                        (0x70, o, "<init>", "", "V", Reg::This, Reg::Nil)
                            if o == self.parent || o == ACT || o == COMPAT || o == ANDROIDX => {}
                        (0x6f, o, "onCreate", BUNDLE, "V", Reg::This, Reg::Bundle)
                            if o == self.parent || o == ACT || o == COMPAT || o == ANDROIDX => {}
                        (0x6e, o, "setContentView", "I", "V", Reg::This, Reg::Int(id))
                            if o == self.owner && self.layout.is_none() =>
                        {
                            self.layout = Some(id as u32)
                        }
                        (0x6e, o, "findViewById", "I", OBJECT, Reg::This, Reg::Int(0))
                            if o == self.owner =>
                        {
                            // A failed resource lookup returns zero, not a widget ID.
                            result = Some(Reg::Nil)
                        }
                        (0x6e, o, "findViewById", "I", OBJECT, Reg::This, Reg::Int(id))
                            if o == self.owner =>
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
                            self.run(dexes, method, "I", v, (depth + 1, fuel), apk.as_deref_mut())?
                        }
                        _ => {
                            if self.fault {
                                self.fault = false;
                                if let Some(target) = catch_target(d, code, insn) {
                                    thrown =
                                        Some(radio_object("Ljava/lang/Exception;", HashMap::new()));
                                    p = target;
                                    continue;
                                }
                            }
                            return None;
                        }
                    }
                }
                _ => return None,
            }
        }
        None
    }
}

fn sleb(d: &Dex, p: &mut usize) -> Option<i32> {
    let mut n = 0i32;
    let mut shift = 0;
    loop {
        let b = *d.0.get(*p)?;
        *p += 1;
        n |= ((b & 127) as i32) << shift;
        shift += 7;
        if b < 128 {
            if shift < 32 && b & 0x40 != 0 {
                n |= !0 << shift;
            }
            return Some(n);
        }
        if shift >= 32 {
            return None;
        }
    }
}
fn catch_target(d: &Dex, code: usize, pc: usize) -> Option<usize> {
    let tries = d.u16(code + 6)?;
    if tries == 0 {
        return None;
    }
    let insns = d.u32(code + 12)?;
    let mut at = code + 16 + insns * 2;
    if insns % 2 == 1 {
        at += 2;
    }
    let handlers = at + tries * 8;
    let units = (pc - (code + 16)) / 2;
    for i in 0..tries {
        let item = at + i * 8;
        let start = d.u32(item)?;
        let count = d.u16(item + 4)?;
        let off = d.u16(item + 6)?;
        if units >= start && units < start + count {
            let mut p = handlers + off;
            let size = sleb(d, &mut p)?;
            let typed = size.unsigned_abs() as usize;
            let mut addr = None;
            for _ in 0..typed {
                let _ty = d.leb(&mut p)?;
                addr = Some(d.leb(&mut p)?);
            }
            if size <= 0 {
                addr = Some(d.leb(&mut p)?);
            }
            return Some(code + 16 + addr? * 2);
        }
    }
    None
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
struct Session {
    archive: ZipArchive<File>,
    caller: Option<(App, Images, i32)>,
    app: App,
    dexes: Vec<Dex>,
    getter: Rc<TextGetter>,
    displayed: Option<Vec<String>>,
    frame: Frame,
    images: HashMap<String, Vec<u8>>,
    focus: Option<usize>,
    // Virtual clock for MotionEvent times. Gestures do not wait in real time.
    clock: u32,
    // Off when stdout carries protocol messages.
    echo: bool,
}
fn pager_click(
    app: &mut App,
    caller: &mut Option<(App, Images, i32)>,
    dexes: &[Dex],
    archive: &mut ZipArchive<File>,
    index: usize,
) -> Option<Option<Images>> {
    // Execute against detached state so bad DEX, layout, or image entries
    // cannot leave a half-removed page or mutate an earlier snapshot.
    let before = app.pager.as_ref()?.current;
    let (mut trial, parent) = device::clone_activities(app, caller);
    let id = trial.widgets.get(index)?.id;
    let listener = trial.holds.get(&id)?.click.clone()?;
    let Reg::Object(obj) = &listener else {
        return None;
    };
    let class = obj.try_borrow().ok()?.class.clone();
    trial.exec(
        dexes,
        &class,
        "onClick(Landroid/view/View;)V",
        &[listener, Reg::View(index)],
        0,
        &mut 4096,
        Some(archive),
    )?;
    let images = if trial.pager.as_ref()?.current != before {
        Some(load_images(&trial, archive)?)
    } else {
        None
    };
    *app = trial;
    *caller = parent;
    Some(images)
}
impl Session {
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
            || !self.app.scrolls.is_empty()
        {
            #[cfg(target_os = "macos")]
            if self.frame.pixels.is_empty() {
                let mut surface = match SPARE.lock().ok()?.take() {
                    Some(frame) => frame,
                    None => Frame::new()?,
                };
                self.frame.swap_surface(&mut surface);
            }
            self.frame
                .draw(&self.app.widgets, &self.app.scrolls, &self.images)?;
            self.displayed = Some(self.app.widgets.iter().map(|w| w.text.clone()).collect());
        }
        if !self.echo {
            return Some(());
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
                10 | 13 if text.chars().count() < FIELD => text.push('\n'),
                _ => {
                    if let Some(typed) = char::from_u32(key as u32) {
                        if !typed.is_control() && text.chars().count() < FIELD {
                            text.push(typed);
                        }
                    }
                }
            }
        }
        self.redraw()
    }
    fn tap(&mut self, x: usize, y: usize) -> Option<()> {
        if self.app.modal.is_some() {
            return self.dismiss(x, y);
        }
        self.stroke([x, y], [x, y], 0, false)?;
        Some(())
    }
    fn dismiss(&mut self, x: usize, y: usize) -> Option<()> {
        self.focus = None;
        if let Some(base) = self.app.modal {
            if let Some(hit) = layout::hit(self.app.widgets.get(base..)?, &[], x, y) {
                let listener = if hit == 5 {
                    self.app.dialog_yes.clone()
                } else if hit == 4 {
                    self.app.dialog_no.clone()
                } else {
                    None
                };
                if let Some(listener) = listener {
                    let which = if hit == 5 { -1 } else { -2 };
                    self.invoke_listener(
                        &listener,
                        "onClick(Landroid/content/DialogInterface;I)V",
                        &[Reg::Nil, Reg::Int(which)],
                    )?;
                }
                self.close_dialog();
            }
        }
        self.redraw()
    }
    fn close_dialog(&mut self) {
        if let Some(base) = self.app.modal.take() {
            let rest = self
                .app
                .widgets
                .split_off((base + 6).min(self.app.widgets.len()));
            self.app.widgets.truncate(base);
            self.app.widgets.extend(rest);
            self.app.dialog_yes = None;
            self.app.dialog_no = None;
        }
    }
    /// One finger from `from` to `to`. `long` asks for a long press once the
    /// pointer has been down for 400 ms. Returns whether a long click ran and
    /// consumed the gesture.
    fn stroke(&mut self, from: [usize; 2], to: [usize; 2], ms: u32, long: bool) -> Option<bool> {
        self.focus = None;
        let target = self.touch_target(from[0], from[1]);
        let down = self.clock;
        self.clock = self.clock.saturating_add(ms);
        self.app.watch.advance(ms);
        let mut consumed = self.deliver(0, from[0], from[1], down, down, target)?;
        let mut scrolling = None;
        let mut last = from;
        let mut long_handled = false;
        let mut long_attempted = false;
        let steps = (ms / 16).max(u32::from(from != to));
        for step in 1..=steps {
            let t = down + ms * step / steps.max(1);
            let at = [
                lerp(from[0], to[0], step, steps),
                lerp(from[1], to[1], step, steps),
            ];
            if long && !long_attempted && t.saturating_sub(down) >= 400 && near(from, at) {
                long_attempted = true;
                long_handled = self.long_click(target)?;
                if long_handled {
                    break;
                }
            }
            if at == last {
                continue;
            }
            if scrolling.is_none() && !near(from, at) {
                scrolling = self.scroll_under(from[0], from[1], axis(from, at));
                if scrolling.is_some() {
                    self.deliver(3, last[0], last[1], down, t, target)?;
                }
            }
            if let Some(i) = scrolling {
                self.drag(i, last, at);
            } else if consumed || target.is_some() {
                consumed = self.deliver(2, at[0], at[1], down, t, target)? || consumed;
            }
            last = at;
        }
        if long && !long_attempted && ms >= 400 && near(from, last) {
            long_handled = self.long_click(target)?;
        }
        if scrolling.is_none() {
            let _ = self.deliver(1, to[0], to[1], down, down + ms, target)?;
            if !long_handled && near(from, to) {
                self.click(target)?;
            }
        }
        self.settle()?;
        self.redraw()?;
        Some(long_handled)
    }
    fn touch_target(&self, x: usize, y: usize) -> Option<usize> {
        let widgets = &self.app.widgets;
        let scrolls = &self.app.scrolls;
        layout::under(widgets, scrolls, x, y).or_else(|| layout::hit(widgets, scrolls, x, y))
    }
    fn deliver(
        &mut self,
        action: i32,
        x: usize,
        y: usize,
        down: u32,
        time: u32,
        target: Option<usize>,
    ) -> Option<bool> {
        let _ = (down, time);
        let Some(i) = target else {
            return Some(false);
        };
        let id = self.app.widgets.get(i)?.id;
        let Some(listener) = self.app.holds.get(&id).and_then(|h| h.touch.clone()) else {
            return Some(false);
        };
        let (lx, ly) = self.local(i, x, y)?;
        let event = Reg::Motion(Motion {
            action,
            x: lx,
            y: ly,
            raw_x: x as f32,
            raw_y: y as f32,
        });
        let value = self.invoke_listener(
            &listener,
            "onTouch(Landroid/view/View;Landroid/view/MotionEvent;)Z",
            &[Reg::View(i), event],
        )?;
        Some(matches!(value, Reg::Int(n) if n != 0))
    }
    fn local(&self, index: usize, x: usize, y: usize) -> Option<(f32, f32)> {
        let rect = self.app.widgets.get(index)?.rect;
        let port = layout::Port::new(
            self.app
                .scrolls
                .iter()
                .filter(|s| s.widgets.contains(&index)),
        );
        Some((
            x as f32 - (rect[0] as f32 - port.shift[0] as f32),
            y as f32 - (rect[1] as f32 - port.shift[1] as f32),
        ))
    }
    fn long_click(&mut self, target: Option<usize>) -> Option<bool> {
        let Some(i) = target.filter(|i| self.app.enabled(*i)) else {
            return Some(false);
        };
        let id = self.app.widgets.get(i)?.id;
        let Some(listener) = self.app.holds.get(&id).and_then(|h| h.long.clone()) else {
            return Some(false);
        };
        let value = self.invoke_listener(
            &listener,
            "onLongClick(Landroid/view/View;)Z",
            &[Reg::View(i)],
        )?;
        Some(matches!(value, Reg::Int(n) if n != 0))
    }
    fn click(&mut self, target: Option<usize>) -> Option<()> {
        let Some(i) = target.filter(|i| self.app.enabled(*i)) else {
            return Some(());
        };
        if self.app.widgets.get(i)?.kind == "EditText" {
            self.focus = Some(i);
        }
        if self.app.widgets.get(i)?.click.as_deref() == Some("row") {
            let holder = self.app.holders.get(&i)?.clone();
            self.invoke_listener(&holder, "onClick(Landroid/view/View;)V", &[Reg::View(i)])?;
            self.app.sync_rows();
            return Some(());
        }
        let id = self.app.widgets.get(i)?.id;
        if let Some(listener) = self.app.holds.get(&id).and_then(|h| h.click.clone()) {
            if self.app.pager.is_some()
                && self.app.widgets[i].kind == "Button"
                && matches!(listener, Reg::Object(_))
            {
                if let Some(images) = pager_click(
                    &mut self.app,
                    &mut self.caller,
                    &self.dexes,
                    &mut self.archive,
                    i,
                )? {
                    self.images = images;
                    self.focus = None;
                    self.displayed = None;
                }
            } else {
                self.invoke_listener(&listener, "onClick(Landroid/view/View;)V", &[Reg::View(i)])?;
            }
        } else if let Some(method) = self.app.widgets.get(i)?.click.clone() {
            self.app.run(
                &self.dexes,
                &method,
                OBJECT,
                Reg::View(i),
                (0, &mut 4096),
                None,
            )?;
        }
        Some(())
    }
    fn invoke_listener(&mut self, listener: &Reg, desc: &str, args: &[Reg]) -> Option<Reg> {
        let class = match listener {
            Reg::This => self.app.owner.clone(),
            Reg::Object(obj) => obj.try_borrow().ok()?.class.clone(),
            _ => return None,
        };
        let mut all = vec![listener.clone()];
        all.extend(args.iter().cloned());
        self.app
            .exec(&self.dexes, &class, desc, &all, 0, &mut 4096, None)
    }
    fn wheel(&mut self, x: usize, y: usize, dy: i32) -> Option<()> {
        if self.app.modal.is_some() || dy == 0 {
            return Some(());
        }
        let Some(index) = self.scroll_under(x, y, 1) else {
            return Some(());
        };
        let scroll = self.app.scrolls.get_mut(index)?;
        let next = scroll.at as i32 + dy;
        scroll.at = next.clamp(0, scroll.max as i32) as usize;
        self.redraw()
    }
    fn scroll_under(&self, x: usize, y: usize, axis: usize) -> Option<usize> {
        self.app
            .scrolls
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, s)| {
                let port = layout::Port::new(
                    self.app.scrolls[..i]
                        .iter()
                        .filter(|o| o.branches.contains(&s.branch)),
                );
                let view = port.show(s.view)?;
                (s.axis == axis
                    && s.max > 0
                    && x >= view[0]
                    && y >= view[1]
                    && x - view[0] < view[2]
                    && y - view[1] < view[3])
                    .then_some(i)
            })
    }
    fn drag(&mut self, index: usize, from: [usize; 2], to: [usize; 2]) {
        let axis = self.app.scrolls[index].axis;
        let delta = from[axis] as i32 - to[axis] as i32;
        let scroll = &mut self.app.scrolls[index];
        let next = scroll.at as i32 + delta;
        scroll.at = next.clamp(0, scroll.max as i32) as usize;
    }
    fn settle(&mut self) -> Option<()> {
        if let Some((intent, req)) = self.app.launch.take() {
            if self.caller.is_some() {
                return None;
            }
            let target = intent.target.clone()?;
            let watch = self.app.watch.clone();
            let (app, images) = create(
                &self.dexes,
                target,
                intent,
                &mut self.archive,
                watch,
                self.app.preferences.clone(),
                req == i32::MIN,
            )?;
            self.caller = Some((
                std::mem::replace(&mut self.app, app),
                std::mem::replace(&mut self.images, images),
                req,
            ));
            self.displayed = None;
        } else if self.app.finished {
            self.finish()?;
        }
        Some(())
    }
    /// Return to the calling Activity. Without setResult it gets
    /// RESULT_CANCELED (0) and no Intent.
    fn finish(&mut self) -> Option<()> {
        let (mut caller, images, req) = self.caller.take()?;
        let (reply, status) = self
            .app
            .reply
            .take()
            .map_or((None, 0), |(i, s)| (Some(i), s));
        if req != i32::MIN
            && caller
                .code_for(&self.dexes, "onActivityResult", RESULT)
                .is_some()
        {
            caller.run(
                &self.dexes,
                "onActivityResult",
                RESULT,
                Reg::Returned(req, status, reply),
                (0, &mut 4096),
                None,
            )?;
        }
        self.app = caller;
        self.images = images;
        self.displayed = None;
        Some(())
    }
    /// Close the dialog or the current Activity. `Home` means the root screen
    /// stays loaded behind the home screen. `Gone` means the app finished itself.
    fn back(&mut self) -> Option<Back> {
        if self.app.modal.is_some() {
            self.close_dialog();
            self.focus = None;
            self.redraw()?;
            return Some(Back::Handled);
        }
        let own = self
            .app
            .code_for(&self.dexes, "onBackPressed", "")
            .is_some();
        if own {
            self.app.back_super = false;
            self.app.run(
                &self.dexes,
                "onBackPressed",
                "",
                Reg::Nil,
                (0, &mut 4096),
                None,
            )?;
            if self.app.finished {
                if self.caller.is_some() {
                    self.finish()?;
                    self.focus = None;
                    self.redraw()?;
                    return Some(Back::Handled);
                }
                return Some(Back::Gone);
            }
            if !self.app.back_super {
                self.redraw()?;
                return Some(Back::Handled);
            }
        }
        if self.caller.is_some() {
            self.finish()?;
            self.focus = None;
            self.redraw()?;
            return Some(Back::Handled);
        }
        Some(Back::Home)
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
                3 => {}
                5 => self.wheel(W / 2, H / 2, x as i32)?,
                0 => return Some(()),
                _ => return None,
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    fn window(&mut self) -> Option<()> {
        use crate::native::{Event, Window};
        let mut window = Window::open("Agentfone", W, H)?;
        loop {
            match window.next(&self.frame.pixels, self.frame.damage.take())? {
                Event::Tap(x, y) => self.tap(x, y)?,
                Event::Move(_, _) | Event::Idle | Event::Up(_, _) => {}
                Event::Key(key) => self.key(key)?,
                Event::Wheel(x, y, dy) => self.wheel(x, y, dy)?,
                Event::Close => return Some(()),
            }
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Back {
    Handled,
    Home,
    Gone,
}
fn near(a: [usize; 2], b: [usize; 2]) -> bool {
    a[0].abs_diff(b[0]) <= 8 && a[1].abs_diff(b[1]) <= 8
}
fn axis(a: [usize; 2], b: [usize; 2]) -> usize {
    usize::from(a[1].abs_diff(b[1]) >= a[0].abs_diff(b[0]))
}
fn lerp(a: usize, b: usize, step: u32, steps: u32) -> usize {
    let a = a as i32;
    let b = b as i32;
    (a + (b - a) * step as i32 / steps.max(1) as i32) as usize
}
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Commands,
    Window,
    Mcp,
}
type Images = HashMap<String, Vec<u8>>;
fn read_layout(z: &mut ZipArchive<File>, id: u32) -> Option<(Resources, Node)> {
    let res = Resources::parse(&entry(z, "resources.arsc")?)?;
    let root = resources::xml(&entry(z, res.string(id)?)?)?;
    Some((res, root))
}
fn deferred_kind(ty: &str) -> Option<&'static str> {
    match ty {
        SCROLL => Some("ScrollView"),
        PAGER => Some("ViewPager"),
        LINEAR_LAYOUT => Some("LinearLayout"),
        BUTTON => Some("Button"),
        _ => None,
    }
}
fn require_absent_id(root: &Node, id: u32) -> Option<()> {
    let mut nodes = vec![root];
    while let Some(node) = nodes.pop() {
        if node.name == "include" {
            return None;
        }
        match node.attrs.get("id") {
            None => {}
            Some(Value::Ref(found)) if *found != id => {}
            _ => return None,
        }
        nodes.extend(&node.children);
    }
    Some(())
}

fn pending_container<'a>(root: &'a mut Node, id: u32, ty: &str) -> Option<&'a mut Node> {
    if !unique_container(root, id, ty) {
        return None;
    }
    let mut nodes = vec![root];
    while let Some(node) = nodes.pop() {
        if node.attrs.get("id") == Some(&Value::Ref(id)) {
            return Some(node);
        }
        nodes.extend(&mut node.children);
    }
    None
}
fn unique_container(root: &Node, id: u32, ty: &str) -> bool {
    let mut nodes = vec![root];
    let mut found = false;
    while let Some(node) = nodes.pop() {
        if node.attrs.get("id") == Some(&Value::Ref(id)) {
            // Inflation normalizes aliases such as RadioGroup and ImageButton.
            // Validate the original tag before trusting the inflated kind.
            let exact = match ty {
                PAGER => node.name == layout::PAGER_TAG,
                _ => deferred_kind(ty).is_some_and(|kind| {
                    node.name == kind || node.name.strip_prefix("android.widget.") == Some(kind)
                }),
            };
            if found || id == 0 || !exact {
                return false;
            }
            found = true;
        }
        nodes.extend(&node.children);
    }
    found
}
fn included_content(root: &Node, res: &Resources, z: &mut ZipArchive<File>) -> Option<Node> {
    let include = root.children.iter().find(|n| n.name == "include")?;
    let Value::Ref(id) = include.attrs.get("layout")? else {
        return None;
    };
    resources::xml(&entry(z, res.string(*id)?)?)
}
// Projection drops siblings, so validate both source trees before projecting.
fn coordinator_sources_ready(root: &Node, inner: &Node) -> bool {
    let mut nodes = vec![root, inner];
    let mut includes = 0;
    while let Some(node) = nodes.pop() {
        if node.name == layout::PAGER_TAG {
            return false;
        }
        if node.name == "include" {
            includes += 1;
        }
        nodes.extend(&node.children);
    }
    // Only the first direct include was resolved by included_content.
    includes == 1
}
fn coordinator(
    root: &Node,
    res: &Resources,
    z: &mut ZipArchive<File>,
    bar: u32,
    fab: u32,
    adapter: Option<&recycler::Adapter>,
) -> Option<Screen> {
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
    let inner = included_content(root, res, z)?;
    if !coordinator_sources_ready(root, &inner) {
        return None;
    }
    let mut screen = if let Some(a) = adapter {
        let mut screen = Screen::default();
        let parent = screen.contain(
            None,
            true,
            Widget {
                kind: "RecyclerView".into(),
                id: match inner
                    .children
                    .iter()
                    .find(|c| c.name == "android.support.v7.widget.RecyclerView")?
                    .attrs
                    .get("id")?
                {
                    Value::Ref(id) => *id,
                    _ => return None,
                },
                rect: [0, 0, W, H - 56],
                size: 0.,
                color: 0,
                background: None,
                text: String::new(),
                click: None,
                src: None,
                vector: None,
            },
        );
        for row in a.rows(res, z)? {
            screen.paint(parent, true, row);
        }
        screen
    } else {
        layout::inflate(&inner, res, W, H - 56, 1., 1., &|_| None)?
    };
    let rows: Vec<usize> = screen
        .widgets
        .iter()
        .enumerate()
        .filter(|(_, w)| w.click.as_deref() == Some("row"))
        .map(|(i, _)| i)
        .collect();
    if let (Some(&first), Some(&last)) = (rows.first(), rows.last()) {
        let view = [0, 0, W, H - 56];
        let content = rows.len() * 48;
        let branch = screen
            .tree
            .iter()
            .position(|b| matches!(b.view, Shape::Container(ref v) if v.kind == "RecyclerView"))?;
        screen.scrolls.push(Scroll {
            branch,
            branches: 0..screen.tree.len(),
            widgets: first..last + 1,
            axis: 1,
            view,
            at: 0,
            max: content.saturating_sub(view[3]),
        });
    }
    for v in &mut screen.widgets {
        v.rect[1] += 56;
        if v.kind == "TextView" && v.rect[2] > 0 && v.text.len() > v.rect[2] / 8 {
            v.rect[3] = 54;
            v.rect[1] = v.rect[1].saturating_sub(20);
        }
    }
    for branch in &mut screen.tree {
        if let Shape::Container(v) = &mut branch.view {
            v.rect[1] += 56;
        }
    }
    for scroll in &mut screen.scrolls {
        scroll.view[1] += 56;
    }
    let group = |kind: &str, height| Widget {
        kind: kind.into(),
        rect: [0, 0, W, height],
        id: 0,
        size: 0.,
        color: 0,
        background: None,
        text: String::new(),
        click: None,
        src: None,
        vector: None,
    };
    // The included layout was inflated as a root of its own.
    let inner = screen.tree.iter().position(|b| b.parent.is_none())?;
    let outer = screen.contain(None, true, group("CoordinatorLayout", H));
    screen.tree[inner].parent = outer;
    let bars = screen.contain(outer, true, group("AppBarLayout", 56));
    let toolbar = Widget {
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
        vector: None,
    };
    screen.paint(bars, true, toolbar);
    screen.paint(
        outer,
        true,
        Widget {
            kind: "FloatingActionButton".into(),
            rect: [W - 72, H - 72, 56, 56],
            id: fab,
            size: 22.,
            color: 0xffffffff,
            background: Some(0xffff4081),
            text: "+".into(),
            click: None,
            src: None,
            vector: None,
        },
    );
    Some(screen)
}
fn load_dexes(z: &mut ZipArchive<File>) -> Option<Vec<Dex>> {
    let mut dexes = Vec::new();
    for n in 1..=16 {
        let name = if n == 1 {
            "classes.dex".to_owned()
        } else {
            format!("classes{n}.dex")
        };
        if z.by_name(&name).is_err() {
            break;
        }
        let d = Dex(super::Storage::Heap(entry(z, &name)?));
        if !matches!(
            d.0.get(..8)?,
            b"dex\n035\0" | b"dex\n037\0" | b"dex\n038\0" | b"dex\n039\0"
        ) || d.u32(32)? != d.0.len()
        {
            return None;
        }
        dexes.push(d);
    }
    (!dexes.is_empty()).then_some(dexes)
}
#[test]
fn android_12_version_fields() {
    let owner = "Landroid/os/Build$VERSION;";
    assert!(matches!(
        framework_static(owner, "SDK_INT"),
        Some(Reg::Int(31))
    ));
    assert!(matches!(framework_static(owner, "RELEASE"), Some(Reg::Text(s)) if s.as_str() == "12"));
    assert!(framework_static("Lfixture/Build;", "SDK_INT").is_none());
}
fn framework_static(class: &str, name: &str) -> Option<Reg> {
    let text = match (class, name) {
        ("Landroid/os/Build$VERSION;", "SDK_INT") => return Some(Reg::Int(31)),
        ("Landroid/os/Build$VERSION;", "RELEASE") => "12",
        ("Landroid/location/LocationManager;", "GPS_PROVIDER") => "gps",
        ("Landroid/location/LocationManager;", "NETWORK_PROVIDER") => "network",
        ("Landroid/location/LocationManager;", "PASSIVE_PROVIDER") => "passive",
        ("Landroid/content/Context;", "LOCATION_SERVICE") => "location",
        ("Landroid/content/Context;", "CONNECTIVITY_SERVICE") => "connectivity",
        _ => return None,
    };
    Some(Reg::Text(text.into()))
}
// Field indices are local to the defining DEX. Do not infer an instance
// declaration from the field_id table (which includes static references).
fn pager_observable_field(d: &Dex, key: usize) -> Option<()> {
    let field = static_field(d, key)?;
    (field.owner == PAGER_ADAPTER && field.name == "mObservable" && field.ty == DATA_SET_OBSERVABLE)
        .then_some(())
}

fn pager_method(d: &Dex, owner: &str, desc: &str) -> Option<usize> {
    let class = d.definition(owner)?;
    let mut p = d.u32(class + 24)?;
    let fields = d.leb(&mut p)? + d.leb(&mut p)?;
    let counts = [d.leb(&mut p)?, d.leb(&mut p)?];
    for _ in 0..fields {
        d.leb(&mut p)?;
        d.leb(&mut p)?;
    }
    // The general code index does not distinguish virtual and direct methods.
    let mut found = None;
    for (kind, count) in counts.into_iter().enumerate() {
        let mut id = 0usize;
        for _ in 0..count {
            id = id.checked_add(d.leb(&mut p)?)?;
            let flags = d.leb(&mut p)?;
            let code = d.leb(&mut p)?;
            if call_descriptor(d, id).as_deref() != Some(desc) {
                continue;
            }
            let valid = match desc {
                // Public instance method, not native, abstract or a constructor.
                "getCount()I"
                | INSTANTIATE
                | DESTROY
                | "onClick(Landroid/view/View;)V"
                | "onPageScrolled(IFI)V"
                | "onPageSelected(I)V"
                | "onPageScrollStateChanged(I)V" => {
                    kind == 1 && flags & (0x10000 | 0x400 | 0x100 | 0xf) == 1
                }
                _ => kind == 0 && flags & 0x10008 == 0x10000,
            };
            if !valid
                || code == 0
                || d.ty(d.u16(d.row(88, 8, id)?)?)? != owner
                || found.replace(code).is_some()
            {
                return None;
            }
        }
    }
    found
}

// Bind only the bundled Object.<init>, new DataSetObservable(), iput sequence.
// Do not open general library dispatch or skip unknown constructor side effects.
fn pager_constructor(dexes: &[Dex]) -> Option<()> {
    let (d, class) = dexes
        .iter()
        .find_map(|d| Some((d, d.definition(PAGER_ADAPTER)?)))?;
    if d.ty(d.u32(class + 8)?)? != "Ljava/lang/Object;" {
        return None;
    }
    let code = pager_method(d, PAGER_ADAPTER, "<init>()V")?;
    if d.u16(code)? != 2 || d.u16(code + 2)? != 1 || d.u32(code + 12)? != 11 {
        return None;
    }
    let mut words = [0; 11];
    for (i, word) in words.iter_mut().enumerate() {
        *word = d.u16(code + 16 + i * 2)?;
    }
    let [0x1070, base, 1, 0x22, ty, 0x1070, init, 0, 0x105b, field, 0xe] = words else {
        return None;
    };
    if d.ty(ty)? != DATA_SET_OBSERVABLE {
        return None;
    }
    for (method, owner) in [(base, "Ljava/lang/Object;"), (init, DATA_SET_OBSERVABLE)] {
        if d.ty(d.u16(d.row(88, 8, method)?)?)? != owner
            || call_descriptor(d, method)? != "<init>()V"
        {
            return None;
        }
    }
    pager_observable_field(d, field)?;
    declared_instance(d, PAGER_ADAPTER, field)
}

fn declared_instance(d: &Dex, owner: &str, key: usize) -> Option<()> {
    let mut p = d.u32(d.definition(owner)? + 24)?;
    if p == 0 {
        return None;
    }
    let statics = d.leb(&mut p)?;
    let instances = d.leb(&mut p)?;
    d.leb(&mut p)?;
    d.leb(&mut p)?;
    for _ in 0..statics {
        d.leb(&mut p)?;
        d.leb(&mut p)?;
    }
    let mut id = 0usize;
    for _ in 0..instances {
        id = id.checked_add(d.leb(&mut p)?)?;
        let flags = d.leb(&mut p)?;
        if id >= key {
            return (id == key && flags & 8 == 0).then_some(());
        }
    }
    None
}

fn radio_object(class: &str, fields: HashMap<usize, Reg>) -> Reg {
    Reg::Object(std::rc::Rc::new(std::cell::RefCell::new(Object {
        class: class.into(),
        fields,
    })))
}
fn field_text(value: &Reg, key: usize) -> Option<String> {
    let Reg::Object(obj) = value else {
        return None;
    };
    match obj.try_borrow().ok()?.fields.get(&key)? {
        Reg::Text(text) => Some(text.clone()),
        _ => None,
    }
}
impl App {
    #[allow(clippy::too_many_arguments)]
    fn radio_call(
        &mut self,
        op: usize,
        owner: &str,
        sig: &str,
        hi: usize,
        first: &Reg,
        second: &Reg,
        third: &Reg,
        regs: usize,
        r: &mut [Reg],
        dexes: &[Dex],
        fuel: &mut usize,
        apk: Option<&mut ZipArchive<File>>,
    ) -> Option<Option<Option<Reg>>> {
        let handled = |value: Option<Reg>| Some(Some(value));
        let range = op >= 0x74;
        let slot = |i: usize| {
            let index = if range {
                regs + i
            } else {
                (regs >> (4 * i)) & 15
            };
            r.get(index).cloned()
        };
        match (op, owner, sig, hi, first, second) {
            (
                0x6e,
                class,
                "getSystemService(Ljava/lang/String;)Ljava/lang/Object;",
                2,
                Reg::This | Reg::Context,
                Reg::Text(name),
            ) if class == self.owner
                || class == self.parent
                || class == ACT
                || class == "Landroid/content/Context;" =>
            {
                let service = match name.as_str() {
                    "location" => "Landroid/location/LocationManager;",
                    "connectivity" => "Landroid/net/ConnectivityManager;",
                    _ => return None,
                };
                return handled(Some(radio_object(service, HashMap::new())));
            }
            (
                0x70,
                "Ljava/net/URL;",
                "<init>(Ljava/lang/String;)V",
                2,
                Reg::New(ty),
                Reg::Text(url),
            ) if ty == "Ljava/net/URL;" => {
                let mut fields = HashMap::new();
                fields.insert(1, Reg::Text(url.clone()));
                r[regs & 15] = radio_object("Ljava/net/URL;", fields);
                return handled(None);
            }
            (0x6e, "Ljava/net/URL;", "openConnection()Ljava/net/URLConnection;", 1, url, _) => {
                let text = field_text(url, 1)?;
                let mut fields = HashMap::new();
                fields.insert(1, Reg::Text(text));
                fields.insert(2, Reg::Text("GET".into()));
                return handled(Some(radio_object("Ljava/net/HttpURLConnection;", fields)));
            }
            (0x6e, "Ljava/net/URL;", "toString()Ljava/lang/String;", 1, url, _) => {
                return handled(Some(Reg::Text(field_text(url, 1)?)));
            }
            (
                0x6e,
                "Ljava/net/HttpURLConnection;" | "Ljava/net/URLConnection;",
                "setRequestMethod(Ljava/lang/String;)V",
                2,
                conn,
                Reg::Text(method),
            ) => {
                if let Reg::Object(obj) = conn {
                    obj.try_borrow_mut()
                        .ok()?
                        .fields
                        .insert(2, Reg::Text(method.clone()));
                }
                return handled(None);
            }
            (
                0x6e,
                "Ljava/net/HttpURLConnection;" | "Ljava/net/URLConnection;",
                "getResponseCode()I" | "connect()V",
                1,
                conn,
                _,
            ) => {
                let status = self.fetch_conn(conn)?;
                if sig.starts_with("connect") {
                    return handled(None);
                }
                return handled(Some(Reg::Int(status)));
            }
            (
                0x6e,
                "Ljava/net/HttpURLConnection;" | "Ljava/net/URLConnection;",
                "getInputStream()Ljava/io/InputStream;",
                1,
                conn,
                _,
            ) => {
                self.fetch_conn(conn)?;
                let body = field_text(conn, 4).unwrap_or_default();
                let mut fields = HashMap::new();
                fields.insert(1, Reg::Text(body));
                fields.insert(2, Reg::Int(0));
                return handled(Some(radio_object("Ljava/io/InputStream;", fields)));
            }
            (0x6e, "Ljava/net/HttpURLConnection;", "disconnect()V", 1, _, _) => {
                return handled(None);
            }
            (0x6e, "Ljava/io/InputStream;", "read()I", 1, stream, _) => {
                let Reg::Object(obj) = stream else {
                    return None;
                };
                let mut obj = obj.try_borrow_mut().ok()?;
                let body = match obj.fields.get(&1) {
                    Some(Reg::Text(text)) => text.clone(),
                    _ => return None,
                };
                let at = match obj.fields.get(&2) {
                    Some(Reg::Int(at)) => *at as usize,
                    _ => 0,
                };
                let bytes = body.as_bytes();
                if at >= bytes.len() {
                    return handled(Some(Reg::Int(-1)));
                }
                obj.fields.insert(2, Reg::Int((at + 1) as i32));
                return handled(Some(Reg::Int(bytes[at] as i32)));
            }
            (0x6e, "Ljava/io/InputStream;", "close()V", 1, _, _) => return handled(None),
            (
                0x71,
                "Ljava/net/InetAddress;",
                "getByName(Ljava/lang/String;)Ljava/net/InetAddress;",
                1,
                Reg::Text(host),
                _,
            ) => {
                let Ok(ip) = crate::radio::resolve(host, self.internet) else {
                    self.fault = true;
                    return None;
                };
                let mut fields = HashMap::new();
                fields.insert(1, Reg::Text(host.clone()));
                fields.insert(2, Reg::Text(ip));
                return handled(Some(radio_object("Ljava/net/InetAddress;", fields)));
            }
            (0x6e, "Ljava/net/InetAddress;", "getHostAddress()Ljava/lang/String;", 1, addr, _) => {
                return handled(Some(Reg::Text(field_text(addr, 2)?)));
            }
            (
                0x6e,
                "Landroid/net/ConnectivityManager;",
                "getActiveNetworkInfo()Landroid/net/NetworkInfo;",
                1,
                _,
                _,
            ) => {
                if !crate::radio::network_on() {
                    return handled(Some(Reg::Nil));
                }
                return handled(Some(radio_object(
                    "Landroid/net/NetworkInfo;",
                    HashMap::new(),
                )));
            }
            (0x6e, "Landroid/net/NetworkInfo;", "isConnected()Z" | "isAvailable()Z", 1, _, _) => {
                return handled(Some(Reg::Int(i32::from(crate::radio::network_on()))));
            }
            (
                0x70,
                "Ljava/net/Socket;",
                "<init>(Ljava/lang/String;I)V",
                3,
                Reg::New(ty),
                Reg::Text(host),
            ) if ty == "Ljava/net/Socket;" => {
                let Reg::Int(port) = third else {
                    return None;
                };
                let Ok(body) = crate::radio::connect(host, *port as u16, self.internet, false)
                else {
                    self.fault = true;
                    return None;
                };
                let mut fields = HashMap::new();
                fields.insert(1, Reg::Text(String::from_utf8_lossy(&body).into_owned()));
                r[regs & 15] = radio_object("Ljava/net/Socket;", fields);
                return handled(None);
            }
            (
                0x6e,
                "Ljava/net/Socket;" | "Ljavax/net/ssl/SSLSocket;",
                "getInputStream()Ljava/io/InputStream;",
                1,
                socket,
                _,
            ) => {
                let body = field_text(socket, 1).unwrap_or_default();
                let mut fields = HashMap::new();
                fields.insert(1, Reg::Text(body));
                fields.insert(2, Reg::Int(0));
                return handled(Some(radio_object("Ljava/io/InputStream;", fields)));
            }
            (
                0x71,
                "Ljavax/net/ssl/SSLSocketFactory;",
                "getDefault()Ljavax/net/SocketFactory;",
                0,
                _,
                _,
            ) => {
                return handled(Some(radio_object(
                    "Ljavax/net/ssl/SSLSocketFactory;",
                    HashMap::new(),
                )));
            }
            (
                0x6e,
                "Ljavax/net/ssl/SSLSocketFactory;" | "Ljavax/net/SocketFactory;",
                "createSocket(Ljava/lang/String;I)Ljava/net/Socket;",
                3,
                _,
                Reg::Text(host),
            ) => {
                let Reg::Int(port) = third else {
                    return None;
                };
                let Ok(body) = crate::radio::connect(host, *port as u16, self.internet, true)
                else {
                    self.fault = true;
                    return None;
                };
                let mut fields = HashMap::new();
                fields.insert(1, Reg::Text(String::from_utf8_lossy(&body).into_owned()));
                return handled(Some(radio_object("Ljavax/net/ssl/SSLSocket;", fields)));
            }
            (
                0x6e,
                "Landroid/location/LocationManager;",
                "getLastKnownLocation(Ljava/lang/String;)Landroid/location/Location;",
                2,
                _,
                _,
            ) => {
                if !self.location || crate::radio::peek_location().is_none() {
                    return handled(Some(Reg::Nil));
                }
                return handled(Some(peek_reg()));
            }
            (
                0x6e,
                "Landroid/location/LocationManager;",
                "isProviderEnabled(Ljava/lang/String;)Z",
                2,
                _,
                _,
            ) => return handled(Some(Reg::Int(1))),
            (
                0x6e | 0x74,
                "Landroid/location/LocationManager;",
                "requestLocationUpdates(Ljava/lang/String;JFLandroid/location/LocationListener;)V",
                5 | 6,
                _,
                _,
            ) => {
                let listener = slot(if hi >= 6 { 5 } else { 4 })?;
                if self.location {
                    self.listeners.push(listener);
                    if crate::radio::peek_location().is_some() {
                        let fix = location_reg();
                        self.fire_location(dexes, fuel, apk, &fix)?;
                    }
                }
                return handled(None);
            }
            (0x6e, "Landroid/location/Location;", "getLatitude()D", 1, loc, _) => {
                return handled(Some(wide_field(loc, 1)?));
            }
            (0x6e, "Landroid/location/Location;", "getLongitude()D", 1, loc, _) => {
                return handled(Some(wide_field(loc, 2)?));
            }
            (0x6e, "Landroid/location/Location;", "getAccuracy()F", 1, loc, _) => {
                return handled(Some(float_field(loc, 3)?));
            }
            (
                0x6e,
                "Landroid/location/Location;",
                "isFromMockProvider()Z" | "isMock()Z",
                1,
                _,
                _,
            ) => {
                return handled(Some(Reg::Int(0)));
            }
            (0x6e, "Landroid/location/Location;", "getProvider()Ljava/lang/String;", 1, _, _) => {
                return handled(Some(Reg::Text("gps".into())));
            }
            _ => {}
        }
        None
    }
    fn fetch_conn(&mut self, conn: &Reg) -> Option<i32> {
        if let Some(Reg::Int(status)) = object_field(conn, 3) {
            return Some(status);
        }
        let url = field_text(conn, 1)?;
        let method = field_text(conn, 2).unwrap_or_else(|| "GET".into());
        let Ok((status, body)) = crate::radio::request(&method, &url, self.internet) else {
            self.fault = true;
            return None;
        };
        if let Reg::Object(obj) = conn {
            let mut obj = obj.try_borrow_mut().ok()?;
            obj.fields.insert(3, Reg::Int(status as i32));
            obj.fields
                .insert(4, Reg::Text(String::from_utf8_lossy(&body).into_owned()));
        }
        Some(status as i32)
    }
    fn fire_location(
        &mut self,
        dexes: &[Dex],
        fuel: &mut usize,
        mut apk: Option<&mut ZipArchive<File>>,
        fix: &Reg,
    ) -> Option<()> {
        let desc = "onLocationChanged(Landroid/location/Location;)V";
        let listeners = self.listeners.clone();
        for listener in listeners {
            let class = match &listener {
                Reg::Object(obj) => obj.try_borrow().ok()?.class.clone(),
                Reg::This => self.owner.clone(),
                _ => continue,
            };
            if !self.code.contains_key(&(class.clone(), desc.to_owned())) {
                continue;
            }
            let args = [listener, fix.clone()];
            self.exec(dexes, &class, desc, &args, 1, fuel, apk.as_deref_mut())?;
        }
        for widget in &mut self.widgets {
            if widget.id != 0 {
                if let Some(text) = self.deferred.remove(&widget.id) {
                    widget.text = text;
                }
            }
        }
        Some(())
    }
    fn note_location(&mut self, dexes: &[Dex], apk: &mut ZipArchive<File>) -> Option<()> {
        if !self.location || self.listeners.is_empty() {
            return Some(());
        }
        let Some(_) = crate::radio::peek_location() else {
            return Some(());
        };
        let fix = location_reg();
        let mut fuel = 4096;
        self.fire_location(dexes, &mut fuel, Some(apk), &fix)
    }
}
fn object_field(value: &Reg, key: usize) -> Option<Reg> {
    let Reg::Object(obj) = value else {
        return None;
    };
    obj.try_borrow().ok()?.fields.get(&key).cloned()
}
fn wide_field(value: &Reg, key: usize) -> Option<Reg> {
    object_field(value, key)
}
fn float_field(value: &Reg, key: usize) -> Option<Reg> {
    object_field(value, key)
}
fn peek_reg() -> Reg {
    fix_reg(crate::radio::peek_location())
}
fn location_reg() -> Reg {
    fix_reg(crate::radio::location())
}
fn fix_reg(fix: Option<crate::radio::Fix>) -> Reg {
    let mut fields = HashMap::new();
    if let Some(fix) = fix {
        fields.insert(1, Reg::Wide(fix.lat.to_bits() as i64));
        fields.insert(2, Reg::Wide(fix.lon.to_bits() as i64));
        fields.insert(3, Reg::Float(fix.accuracy.to_bits()));
    }
    radio_object("Landroid/location/Location;", fields)
}
fn create(
    dexes: &[Dex],
    owner: String,
    incoming: Intent,
    z: &mut ZipArchive<File>,
    watch: watch::Watch,
    preferences: NamedPreferences,
    allow_redirect: bool,
) -> Option<(App, Images)> {
    let mut app = App::load(dexes, owner)?;
    app.preferences = preferences;
    app.watch = watch;
    app.incoming = incoming;
    let manifest = resources::xml(&entry(z, "AndroidManifest.xml")?);
    if let Some(manifest) = &manifest {
        app.internet = manifest.children.iter().any(|node| {
            node.name == "uses-permission"
                && attr(node, "name") == Some("android.permission.INTERNET")
        });
        app.location = manifest.children.iter().any(|node| {
            node.name == "uses-permission"
                && matches!(
                    attr(node, "name"),
                    Some("android.permission.ACCESS_FINE_LOCATION")
                        | Some("android.permission.ACCESS_COARSE_LOCATION")
                )
        });
    }
    // A finished layoutless Activity has no frame to keep on the back stack.
    // Bound even acyclic chains; each hop gets fresh interpreter fuel.
    const MAX_REDIRECTS: usize = 8;
    let mut redirects = 0;
    loop {
        let initialized = app.code_for(dexes, "<clinit>", "").is_none()
            || app
                .run(dexes, "<clinit>", "", Reg::Nil, (0, &mut 4096), None)
                .is_some();
        app.run(dexes, "<init>", "", Reg::Nil, (0, &mut 4096), None)?;
        let created = app.run(
            dexes,
            "onCreate",
            BUNDLE,
            Reg::Bundle,
            (0, &mut 4096),
            Some(z),
        );
        // Preserve partial inflation for ordinary screens only, never for a redirect.
        if redirects == 0
            && app.layout.is_some()
            && app.pending_root.is_none()
            && app.dynamic_text.is_empty()
        {
            break;
        }
        created?;
        if !initialized {
            return None;
        }
        if app.layout.is_some() {
            if app.finished || app.launch.is_some() {
                return None;
            }
            break;
        }
        if !allow_redirect || !app.finished || redirects == MAX_REDIRECTS {
            return None;
        }
        let (intent, i32::MIN) = app.launch.take()? else {
            return None;
        };
        let mut next = App::load(dexes, intent.target.clone()?)?;
        next.incoming = intent;
        next.preferences = app.preferences;
        next.watch = app.watch;
        next.internet = app.internet;
        next.location = app.location;
        app = next;
        redirects += 1;
    }

    if app.pager.is_some() {
        app.first_page(dexes, z)?;
    }
    app.theme = app
        .theme
        .or_else(|| manifest_theme(manifest.as_ref()?, &app.owner));
    install_layout(&mut app, dexes, z)?;
    let images = load_images(&app, z)?;
    Some((app, images))
}
fn install_layout(app: &mut App, dexes: &[Dex], z: &mut ZipArchive<File>) -> Option<()> {
    if let Some(pager) = &mut app.pager {
        pager.root = Some(app.pending_root.as_ref()?.clone());
    }
    let cached = app.strings.is_some();
    let res = match app.strings.take() {
        Some(res) => res,
        None => Resources::parse(&entry(z, "resources.arsc")?)?,
    };
    let path = res.string(app.layout?)?;
    // Append after onCreate so setters through array aliases affect measurement.
    let mut positions = Vec::new();
    let attachments = if app.pager.is_some() {
        app.attachments.clone()
    } else {
        std::mem::take(&mut app.attachments)
    };
    for (id, i) in attachments {
        let attrs = &mut app.dynamic_text.get_mut(i)?.attrs;
        let attrs = if app.pager.is_some() {
            attrs.clone()
        } else {
            std::mem::take(attrs)
        };
        let parent = app.pending_linear(id, None)?;
        positions.push((id, parent.children.len(), i));
        parent.children.push(Node {
            name: "TextView".into(),
            attrs,
            children: Vec::new(),
        });
    }
    let mut root = match app.pending_root.take() {
        Some(root) => root,
        None => resources::xml(&entry(z, path)?)?,
    };
    // Resolve after redirects and page attachment, against the final Activity.
    if let Some(theme) = app.theme {
        res.apply_theme(&mut root, theme);
    }
    let screen = if root.name == "android.support.design.widget.CoordinatorLayout" {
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
        // Parse before measurement so wrap_content uses intrinsic dimensions.
        let archive = RefCell::new(z);
        let remaining = std::cell::Cell::new(32usize);
        let vector = |path: &str| {
            remaining.set(remaining.get().checked_sub(1)?);
            let mut archive = archive.borrow_mut();
            if archive.by_name(path).ok()?.size() > 64 * 1024 {
                return None;
            }
            let mut node = resources::xml(&entry(&mut archive, path)?)?;
            if let Some(theme) = app.theme {
                res.apply_theme(&mut node, theme);
            }
            crate::screen::vector::Vector::parse(&node, 1.).map(std::sync::Arc::new)
        };
        layout::inflate(&root, &res, W, H, 1., 1., &vector)?
    };
    // XML siblings can be unpainted containers. Resolve by direct branch ordinal,
    // not by assuming the new children occupy the tail of the widget list.
    for (id, ordinal, i) in positions {
        let parent = screen.tree.iter().position(|branch| match &branch.view {
            Shape::Container(w) => w.id == id,
            Shape::Painted(j) => screen.widgets[*j].id == id,
        })?;
        let branch = screen
            .tree
            .iter()
            .filter(|b| b.parent == Some(parent))
            .nth(ordinal)?;
        let Shape::Painted(index) = branch.view else {
            return None;
        };
        if screen.widgets.get(index)?.kind != "TextView" {
            return None;
        }
        app.dynamic_text.get_mut(i)?.painted = Some(index);
    }
    let ready = match &app.pager {
        Some(binding) => screen.pages_ready_for(binding.id),
        None => layout::pages_ready(&screen.tree, &screen.widgets),
    };
    if !ready {
        return None;
    }
    app.widgets = screen.widgets;
    app.tree = screen.tree;
    app.scrolls = screen.scrolls;
    for (id, ty) in app.refs.values() {
        if ty == RECYCLER && app.recycler == Some(*id) && app.linear && app.adapter.is_some() {
            continue;
        }
        if let Some(kind) = deferred_kind(ty) {
            if !unique_container(&root, *id, ty)
                || !layout::container_field(&app.tree, &app.widgets, *id, kind)
            {
                return None;
            }
            continue;
        }
        let view = app.widgets.iter().find(|v| v.id == *id)?;
        if *ty != format!("Landroid/widget/{};", view.kind)
            && *ty != FAB
            && *ty != BAR
            && *ty != VIEW
            && !ty.starts_with("Landroid/widget/")
            && !ty.starts_with("Landroid/view/")
            && view.kind != "FloatingActionButton"
            && view.kind != "Toolbar"
        {
            return None;
        }
    }
    if cached
        || app.pager.is_some()
        || app.bar.is_some()
        || dexes
            .iter()
            .any(|d| d.0.windows(BUILDER.len()).any(|s| s == BUILDER.as_bytes()))
    {
        app.strings = Some(res)
    } else {
        drop(res)
    }
    for v in &mut app.widgets {
        if v.id != 0 {
            if let Some(text) = app.deferred.remove(&v.id) {
                v.text = text;
            }
        }
    }
    for (i, (v, node)) in app.widgets.iter_mut().zip(&root.children).enumerate() {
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
    app.sync_rows();
    Some(())
}
fn load_images(app: &App, z: &mut ZipArchive<File>) -> Option<Images> {
    let mut images = HashMap::new();
    for w in &app.widgets {
        if let Some(path) = &w.src {
            images.insert(path.clone(), entry(z, path)?);
        }
    }
    Some(images)
}
// The launcher binary opens an app through these. The lite binary does not.
#[allow(dead_code)]
pub(crate) fn getter(jar: &Path) -> Option<std::rc::Rc<TextGetter>> {
    Some(std::rc::Rc::new(platform(jar)?))
}

#[allow(dead_code)]
pub(crate) struct Phone(Session);
#[allow(dead_code)]
impl Phone {
    pub(crate) fn pixels(&self) -> &[u32] {
        &self.0.frame.pixels
    }
    pub(crate) fn tap(&mut self, x: usize, y: usize) -> Option<()> {
        self.0.tap(x, y)
    }
    pub(crate) fn key(&mut self, key: usize) -> Option<()> {
        self.0.key(key)
    }
    /// Android back. `true` means the activity is gone and the shell should show home.
    pub(crate) fn back(&mut self) -> Option<bool> {
        Some(matches!(self.0.back()?, Back::Home | Back::Gone))
    }
    pub(crate) fn toast(&self) -> Option<String> {
        self.0
            .app
            .widgets
            .iter()
            .rev()
            .find(|w| w.kind == "Toast")
            .map(|w| w.text.clone())
    }
}
#[allow(dead_code)]
pub(crate) fn open_phone(getter: std::rc::Rc<TextGetter>, apk: &Path) -> Option<Phone> {
    Some(Phone(open(getter, apk, false)?))
}

#[cfg(target_os = "macos")]
#[allow(dead_code)]
pub(crate) fn pump(frame: &Frame) -> Option<(i32, usize, usize)> {
    pump_wait(frame, -1)
}

#[cfg(target_os = "macos")]
#[allow(dead_code)]
pub(crate) fn pump_wait(frame: &Frame, timeout_ms: i32) -> Option<(i32, usize, usize)> {
    extern "C" {
        fn phone_wait(
            token: *mut std::ffi::c_void,
            release: extern "C" fn(*mut std::ffi::c_void),
            pixels: *const u32,
            w: usize,
            h: usize,
            x: *mut usize,
            y: *mut usize,
            timeout_ms: i32,
        ) -> i32;
    }
    if frame.pixels.len() != W * H {
        return None;
    }
    let mut owned = Box::new(Frame::new()?);
    owned.pixels.copy_from_slice(&frame.pixels);
    let data = owned.pixels.as_ptr();
    let token = Box::into_raw(owned).cast();
    let (mut x, mut y) = (0, 0);
    // SAFETY: the provider owns the copied frame until its one release callback.
    let code = unsafe { phone_wait(token, recycle, data, W, H, &mut x, &mut y, timeout_ms) };
    Some((code, x, y))
}

fn platform(jar: &Path) -> Option<TextGetter> {
    let f = Framework::open_ui(jar)?;
    #[cfg(feature = "heap-profile")]
    crate::heap_phase("platform-mapped");
    f.resolve(ACT, "onCreate", BUNDLE)?;
    f.resolve(ACT, "setContentView", "I")?;
    f.resolve(VIEW, "setText", "Ljava/lang/CharSequence;")?;
    f.lookup(ACT, "findViewById", "I", OBJECT)?;
    f.inflater()?;
    f.text_getter()
}
fn package(path: &Path) -> Option<ZipArchive<File>> {
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() > 32 << 20 {
        return None;
    }
    ZipArchive::new(file).ok()
}
fn open(getter: Rc<TextGetter>, apk: &Path, echo: bool) -> Option<Session> {
    open_with(getter, apk, echo, watch::Watch::off())
}
fn open_with(
    getter: Rc<TextGetter>,
    apk: &Path,
    echo: bool,
    mut watch: watch::Watch,
) -> Option<Session> {
    if watch.on {
        watch.begin(&HashMap::new());
    }
    let mut z = package(apk)?;
    let dexes = load_dexes(&mut z)?;
    #[cfg(feature = "heap-profile")]
    crate::heap_phase("apk-dex");
    let owner = launch(resources::xml(&entry(&mut z, "AndroidManifest.xml")?)?)?;
    let (app, images) = create(
        &dexes,
        owner,
        Intent::launcher(),
        &mut z,
        watch,
        NamedPreferences::default(),
        true,
    )?;
    let mut s = Session {
        archive: z,
        caller: None,
        app,
        dexes,
        getter,
        displayed: None,
        frame: Frame::new()?,
        images,
        focus: None,
        clock: 0,
        echo,
    };
    s.redraw()?;
    #[cfg(feature = "heap-profile")]
    crate::heap_phase("first-frame");
    Some(s)
}
pub fn watch_for(trace: bool, deterministic: bool, seed: u64) -> watch::Watch {
    crate::radio::set_deterministic(deterministic);
    watch::Watch::start(trace, deterministic, seed)
}
pub fn start_with(jar: &Path, apk: &Path, mode: Mode, watch: watch::Watch) -> Option<()> {
    let getter = Rc::new(platform(jar)?);
    #[cfg(feature = "heap-profile")]
    crate::heap_phase("platform-dropped");
    if mode == Mode::Mcp {
        return device::serve(getter, apk, watch);
    }
    let mut s = open(getter, apk, true)?;
    if mode == Mode::Window {
        return s.window();
    }
    for line in io::stdin().lock().lines() {
        let line = line.ok()?;
        match line.split_whitespace().collect::<Vec<_>>().as_slice() {
            ["key", code] => s.key(code.parse().ok()?)?,
            ["edit", text] if text.chars().count() <= FIELD => {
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
    let dexes = load_dexes(&mut z).unwrap();
    assert_eq!(dexes[0].0.len(), dexes[0].0.len());
    let owner =
        launch(resources::xml(&entry(&mut z, "AndroidManifest.xml").unwrap()).unwrap()).unwrap();
    let app = App::load(&dexes, owner).unwrap();
    assert!(!app.methods.is_empty());
    assert!(app.code.keys().all(|(class, _)| app.app_class(class)));
    fn pair_size<A, B>(_: &A, _: &B) -> usize {
        std::mem::size_of::<(A, B)>()
    }
    let (a, b) = app.methods.first().unwrap();
    assert!(pair_size(a, b) <= 2 * std::mem::size_of::<usize>());
}

#[cfg(test)]
mod trampoline_tests {
    use super::*;

    const ENTRY: &str = "Ltest/Entry;";
    const PAGE: &str = "Ltest/Page;";
    fn put(b: &mut [u8], i: usize, v: u32) {
        b[i..i + 4].copy_from_slice(&v.to_le_bytes());
    }
    // DEX with a captured activity, its adapter and the bundled AndroidX constructor.
    fn pager_ctor_dex() -> Vec<u8> {
        let strings = [
            ACT,
            "Landroid/database/DataSetObservable;",
            "Landroidx/viewpager/widget/PagerAdapter;",
            "Ljava/lang/Object;",
            ENTRY,
            PAGE,
            "V",
            "<init>",
            "this$0",
            "mObservable",
        ];
        let mut b = vec![0; 520];
        for (at, v) in [
            (56, 10),
            (60, 112),
            (64, 7),
            (68, 152),
            (72, 2),
            (76, 180),
            (80, 2),
            (84, 212),
            (88, 4),
            (92, 228),
            (96, 3),
            (100, 260),
            (184, 6),
            (196, 6),
            (200, 204),
            (204, 1),
            (208, 4),
            (212, 5 | (4 << 16)),
            (216, 8),
            (220, 2 | (1 << 16)),
            (224, 9),
        ] {
            put(&mut b, at, v);
        }
        for (i, s) in strings.iter().enumerate() {
            let pos = b.len() as u32;
            put(&mut b, 112 + 4 * i, pos);
            if i < 7 {
                put(&mut b, 152 + 4 * i, i as u32);
            }
            b.push(s.len() as u8);
            b.extend(s.bytes());
            b.push(0);
        }
        for (i, method) in [5 | (1 << 16), 2, 3, 1].into_iter().enumerate() {
            put(&mut b, 228 + 8 * i, method);
            put(&mut b, 232 + 8 * i, 7);
        }
        for (i, (ty, parent)) in [(4, 0), (5, 2), (2, 3)].into_iter().enumerate() {
            put(&mut b, 260 + 32 * i, ty);
            put(&mut b, 268 + 32 * i, parent);
            put(&mut b, 284 + 32 * i, 356 + 16 * i as u32);
        }
        let child = [0x015b, 0, 0x1070, 1, 0, 0xe];
        let parent = [0x1070, 2, 1, 0x22, 1, 0x1070, 3, 0, 0x105b, 1, 0xe];
        for (i, words) in [child.as_slice(), parent.as_slice()]
            .into_iter()
            .enumerate()
        {
            let at = 404 + i * 40;
            let id = i as u8;
            let data = 372 + 16 * i;
            b[data..data + 12].copy_from_slice(&[
                0,
                1,
                1,
                0,
                id,
                0x12,
                id,
                0x81,
                0x80,
                4,
                at as u8 | 128,
                (at >> 7) as u8,
            ]);
            put(&mut b, at, if i == 0 { 0x20002 } else { 0x10002 });
            put(&mut b, at + 4, 1);
            put(&mut b, at + 12, words.len() as u32);
            for (j, w) in words.iter().enumerate() {
                b[at + 16 + 2 * j..at + 18 + 2 * j].copy_from_slice(&u16::to_le_bytes(*w));
            }
        }
        b
    }

    // Extend the constructor fixture with a virtual count and a static array accessor.
    fn pager_first_dex() -> Vec<u8> {
        let mut b = pager_bind_dex();
        b.resize(2200, 0);
        for (header, old, len, new, count) in [
            (56, 800, 68, 1400, 29),
            (64, 872, 40, 1520, 16),
            (72, 912, 60, 1600, 10),
            (80, 1040, 24, 1720, 4),
            (88, 980, 56, 1760, 12),
        ] {
            b.copy_within(old..old + len, new);
            put(&mut b, header, count);
            put(&mut b, header + 4, new as u32);
        }
        for (i, s) in [
            "Landroid/view/LayoutInflater;",
            "Landroid/view/ViewGroup;",
            OBJECT,
            "Ljava/lang/String;",
            "Z",
            "Landroid/widget/CheckBox;",
            "instantiateItem",
            "getSystemService",
            "inflate",
            "addView",
            "layout_inflater",
            "findViewById",
        ]
        .into_iter()
        .enumerate()
        {
            let at = b.len() as u32;
            put(&mut b, 1468 + 4 * i, at);
            if i < 6 {
                put(&mut b, 1560 + 4 * i, 17 + i as u32);
            }
            b.push(s.len() as u8);
            b.extend(s.bytes());
            b.push(0);
        }
        // Keep descriptor lookup for the original class definitions intact.
        put(&mut b, 1552, 21); // Z
        put(&mut b, 1576, 11); // I
        put(&mut b, 1640, 14); // getCount()I
        for (i, (owner, name, ret, params)) in [
            (5, 23, 3, &[11u16, 14][..]),
            (4, 24, 3, &[13]),
            (10, 25, 12, &[14, 11, 8]),
            (11, 26, 6, &[12]),
            (4, 28, 12, &[14]),
        ]
        .into_iter()
        .enumerate()
        {
            let list = 1860 + 12 * i;
            put(&mut b, 1664 + 12 * i, ret);
            put(&mut b, 1668 + 12 * i, list as u32);
            put(&mut b, list, params.len() as u32);
            for (j, v) in params.iter().enumerate() {
                b[list + 4 + j * 2..list + 6 + j * 2].copy_from_slice(&v.to_le_bytes());
            }
            put(&mut b, 1816 + i * 8, owner | ((5 + i as u32) << 16));
            put(&mut b, 1820 + i * 8, name);
        }
        put(&mut b, 1744, 5 | (10 << 16));
        put(&mut b, 1748, 27);
        put(&mut b, 316, 1920);
        b.copy_within(372..388, 1920);
        b.copy_within(1926..1936, 1928);
        b[1921] = 2;
        b[1923] = 2;
        b[1926..1928].copy_from_slice(&[3, 2]);
        b[1938..1942].copy_from_slice(&[2, 1, 0xd0, 15]); // method 7, code at 2000
        let words: [u16; 29] = [
            0x2054, 0, 0x11a, 27, 0x206e, 8, 0x10, 0xc, 0x1f, 10, 0x205b, 3, 0x2154, 0, 0x1071, 6,
            1, 0x10c, 0x444, 0x401, 0x112, 0x406e, 9, 0x1340, 0x40c, 0x206e, 10, 0x43, 0x411,
        ];
        put(&mut b, 2000, 0x30005);
        put(&mut b, 2004, 4);
        put(&mut b, 2012, words.len() as u32);
        for (i, w) in words.iter().enumerate() {
            b[2016 + 2 * i..2018 + 2 * i].copy_from_slice(&w.to_le_bytes());
        }
        b
    }

    fn next_dex() -> Vec<u8> {
        let mut b = pager_first_dex();
        b.resize(3200, 0);
        for (header, old, len, new, count) in [
            (56, 1400, 116, 2400, 39),
            (72, 1600, 120, 2560, 15),
            (88, 1760, 96, 2760, 18),
        ] {
            b.copy_within(old..old + len, new);
            put(&mut b, header, count);
            put(&mut b, header + 4, new as u32);
        }
        for (i, s) in [
            "destroyItem",
            "removeView",
            "getCurrentItem",
            "setCurrentItem",
            "onPageSelected",
            BUTTON,
            "Ljava/lang/CharSequence;",
            "setText",
            "setVisibility",
            "Selected",
        ]
        .iter()
        .enumerate()
        {
            let at = b.len() as u32;
            put(&mut b, 2516 + 4 * i, at);
            b.push(s.len() as u8);
            b.extend(s.bytes());
            b.push(0);
        }
        for (i, (owner, ret, params)) in [
            (5, 6, &[11u16, 14, 3][..]),
            (11, 6, &[12]),
            (7, 14, &[]),
            (7, 6, &[14]),
        ]
        .into_iter()
        .enumerate()
        {
            let list = 2912 + 12 * i;
            put(&mut b, 2684 + 12 * i, ret);
            if !params.is_empty() {
                put(&mut b, 2688 + 12 * i, list as u32);
            }
            put(&mut b, list, params.len() as u32);
            for (j, v) in params.iter().enumerate() {
                b[list + 4 + j * 2..list + 6 + j * 2].copy_from_slice(&v.to_le_bytes());
            }
            put(&mut b, 2856 + 8 * i, owner | ((10 + i as u32) << 16));
            put(&mut b, 2860 + 8 * i, 29 + i as u32);
        }
        for (at, val) in [
            (64, 17),
            (1584, 34),
            (1580, 35),
            (2732, 6),
            (2736, 2980),
            (2980, 1),
            (2984, 15),
            (2888, 16 | (14 << 16)),
            (2892, 36),
            (2896, 16 | (13 << 16)),
            (2900, 37),
        ] {
            put(&mut b, at, val);
        }
        b[1923] = 3;
        b[1942..1946].copy_from_slice(&[5, 1, 0xb8, 23]); // method 12 at 3000
        for (at, regs, words) in [
            (3000, 0x40004, &[0x31fu16, 12, 0x206e, 13, 0x31, 0xe][..]),
            (
                3056,
                0x20003,
                &[
                    0x1254, 0, 0x106e, 14, 2, 0xa, 0xd8, 0x100, 0x206e, 15, 2, 0xe,
                ],
            ),
            (
                3120,
                0x20004,
                &[
                    0x2054, 0, 0x11a, 38, 0x206e, 16, 0x10, 0x112, 0x206e, 17, 0x10, 0xe,
                ],
            ),
        ] {
            put(&mut b, at, regs);
            put(&mut b, at + 4, 2);
            put(&mut b, at + 12, words.len() as u32);
            for (j, w) in words.iter().enumerate() {
                b[at + 16 + 2 * j..at + 18 + 2 * j].copy_from_slice(&w.to_le_bytes());
            }
        }
        b
    }

    fn next_fixture(bytes: Vec<u8>) -> (App, [Dex; 1], ZipArchive<File>) {
        let (mut app, dexes, mut z) = first_fixture(bytes);
        app.first_page(&dexes, &mut z).unwrap();
        let Reg::IntArray(ids) = &app.objects[&2] else {
            panic!()
        };
        ids.borrow_mut()[1] = 0x7f030000;
        app.layout = Some(0x7f010000);
        let pager = app.pending_root.take().unwrap();
        let xml_view = |name: &str, id, children| Node {
            name: name.into(),
            attrs: HashMap::from([("id".into(), Value::Ref(id))]),
            children,
        };
        app.pending_root = Some(xml_view(
            "FrameLayout",
            9,
            vec![pager, xml_view("Button", 8, vec![])],
        ));
        let callback = radio_object(ENTRY, HashMap::from([(0, Reg::Pending(8))]));
        app.pager.as_mut().unwrap().page_listeners.push(callback);
        app.code
            .insert((ENTRY.into(), "onPageSelected(I)V".into()), 3120);
        install_layout(&mut app, &dexes, &mut z).unwrap();
        let click = "onClick(Landroid/view/View;)V";
        app.code.insert((ENTRY.into(), click.into()), 3056);
        app.holds.entry(8).or_default().click =
            Some(radio_object(ENTRY, HashMap::from([(0, Reg::Pending(7))])));
        (app, dexes, z)
    }
    #[test]
    fn pager_next_click_reinflates_selected_xml() {
        let (saved, dexes, mut z) = next_fixture(next_dex());
        let (mut app, mut caller) = device::clone_activities(&saved, &None);
        pager_click(&mut app, &mut caller, &dexes, &mut z, 1)
            .expect("DEX get, set, destroy, instantiate")
            .expect("new image set");
        assert_eq!(saved.pager.as_ref().unwrap().current, 0);
        assert_ne!(saved.widgets[1].text, "Selected");
        assert_eq!(app.pager.as_ref().unwrap().current, 1);
        assert_eq!(saved.widgets[0].text, "Destination");
        assert_eq!(app.widgets[0].text, "Second XML");
        assert_eq!(app.widgets[1].text, "Selected");
    }

    #[test]
    fn pager_next_click_advances_again_from_snapshot_and_rolls_back_on_error() {
        let mut bytes = next_dex();
        // onPageSelected: hide the button only when position == 2.
        let tail = [0x2112u16, 0x1333, 7, 0x0113, 8, 0x206e, 17, 0x10, 0xe];
        put(&mut bytes, 3132, 7 + tail.len() as u32);
        for (slot, word) in bytes[3150..].chunks_exact_mut(2).zip(tail) {
            slot.copy_from_slice(&word.to_le_bytes());
        }
        let (mut saved, dexes, mut z) = next_fixture(bytes);
        pager_click(&mut saved, &mut None, &dexes, &mut z, 1)
            .unwrap()
            .unwrap();
        let (mut app, mut caller) = device::clone_activities(&saved, &None);
        // Unresolved third layout: even after destroyItem the old page is intact.
        assert!(pager_click(&mut app, &mut caller, &dexes, &mut z, 1).is_none());
        assert_eq!(app.pager.as_ref().unwrap().current, 1);
        assert_eq!(app.widgets[0].text, "Second XML");
        let Reg::IntArray(ids) = &app.objects[&2] else {
            panic!()
        };
        ids.borrow_mut()[2] = 0x7f010000;
        pager_click(&mut app, &mut caller, &dexes, &mut z, 1)
            .expect("second DEX transition")
            .expect("reinflated image set");
        assert_eq!(app.pager.as_ref().unwrap().current, 2);
        assert_eq!(app.widgets[0].text, "Destination");
        assert!(layout::shown(&app.scrolls, 1, app.widgets[1].rect).is_none());
        assert_eq!(saved.pager.as_ref().unwrap().current, 1);
        assert_eq!(saved.widgets[0].text, "Second XML");
        assert!(layout::shown(&saved.scrolls, 1, saved.widgets[1].rect).is_some());
        assert!(pager_click(&mut app, &mut caller, &dexes, &mut z, 1).is_none());
        assert_eq!(app.pager.as_ref().unwrap().current, 2);
    }

    #[test]
    fn pager_next_click_gone_survives_reinflation_without_a_hit_target() {
        let mut bytes = next_dex();
        // Replace const/4 v1, 0 with const/16 v1, 8 in onPageSelected.
        bytes.copy_within(3152..3160, 3154);
        put(&mut bytes, 3132, 13);
        put(&mut bytes, 3150, 0x0008_0113);
        let (mut app, dexes, mut z) = next_fixture(bytes);
        let [x, y, ..] = app.widgets[1].rect;
        assert_eq!(layout::hit(&app.widgets, &app.scrolls, x, y), Some(1));
        pager_click(&mut app, &mut None, &dexes, &mut z, 1)
            .expect("GONE callback")
            .expect("new page");
        assert_eq!(app.widgets[0].text, "Second XML");
        let assert_gone = |app: &App| {
            assert_eq!(app.widgets[1].id, 8);
            assert!(layout::shown(&app.scrolls, 1, app.widgets[1].rect).is_none());
            assert_eq!(layout::hit(&app.widgets, &app.scrolls, x, y), None);
        };
        assert_gone(&app);
        app.pending_root = app.pager.as_ref().unwrap().root.clone();
        install_layout(&mut app, &dexes, &mut z).unwrap();
        assert_gone(&app);
    }

    #[test]
    fn pager_next_click_rejects_invalid_transitions_atomically() {
        for (offset, word) in [
            (3016, 0xeu16), // destroy returns without removeView
            (3024, 0x21),   // remove position instead of the attached page
            (3086, 0x200),  // not the first adjacent position
            (3150, 0x1112), // unsupported visibility after the text change
            (3094, 0xff),   // click fails after callback and reinflation
        ] {
            let mut bytes = next_dex();
            bytes[offset..offset + 2].copy_from_slice(&word.to_le_bytes());
            let (mut app, dexes, mut z) = next_fixture(bytes);
            assert!(
                pager_click(&mut app, &mut None, &dexes, &mut z, 1).is_none(),
                "{offset}"
            );
            assert_eq!(app.pager.as_ref().unwrap().current, 0);
            assert_ne!(app.widgets[1].text, "Selected");
            assert!(app.pager.as_ref().unwrap().root.is_some());
        }
    }

    #[test]
    fn pager_next_click_missing_resource_keeps_original_and_can_retry() {
        let (mut app, dexes, mut z) = next_fixture(next_dex());
        let Reg::IntArray(ids) = app.objects[&2].clone() else {
            panic!()
        };
        ids.borrow_mut()[1] = 0x7f030001;
        assert!(pager_click(&mut app, &mut None, &dexes, &mut z, 1).is_none());
        assert_eq!(app.widgets[0].text, "Destination");
        assert_eq!(app.pager.as_ref().unwrap().current, 0);
        ids.borrow_mut()[1] = 0x7f030000;
        pager_click(&mut app, &mut None, &dexes, &mut z, 1)
            .unwrap()
            .unwrap();
        let (mut restored, _) = device::clone_activities(&app, &None);
        assert_eq!(restored.widgets[0].text, "Second XML");
        assert!(pager_click(&mut restored, &mut None, &dexes, &mut z, 1).is_none());
        assert_eq!(restored.pager.as_ref().unwrap().current, 1);
        restored.widgets[0].src = Some("missing.png".into());
        assert!(load_images(&restored, &mut z).is_none());
    }

    fn first_fixture(bytes: Vec<u8>) -> (App, [Dex; 1], ZipArchive<File>) {
        let (mut app, dexes, adapter) = pager_fixture(bytes);
        app.exec(
            &dexes,
            ENTRY,
            "bind()V",
            &[Reg::Pending(7), adapter],
            0,
            &mut 64,
            None,
        )
        .unwrap();
        let Reg::IntArray(ids) = &app.objects[&2] else {
            panic!()
        };
        ids.borrow_mut()[0] = 0x7f010000;
        let path = archive_pages(&dexes[0], &[], None, true);
        let z = ZipArchive::new(File::open(&path).unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        (app, dexes, z)
    }

    #[test]
    fn pager_first_executes_adapter_and_attaches_xml() {
        let (mut app, dexes, mut z) = first_fixture(pager_first_dex());
        let pager = app.pending_root.take().unwrap();
        app.pending_root = Some(Node {
            name: "FrameLayout".into(),
            attrs: HashMap::new(),
            children: vec![pager],
        });
        app.first_page(&dexes, &mut z).expect("instantiateItem");
        let root = app.pending_root.as_ref().unwrap();
        assert_eq!(root.children.len(), 1);
        let children = &root.children[0].children;
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].name, "TextView");
        assert_eq!(children[0].attrs["text"], Value::Text("Destination".into()));
    }

    #[test]
    fn pager_first_checks_activity_lookup_after_add() {
        // Optional check box: the adapter must take its null branch only if
        // neither the activity nor the attached page contains the requested ID.
        for id in [99, 7] {
            let mut b = pager_first_dex();
            let tail: [u16; 14] = [
                0x2354, 0, 0x13, id, 0x206e, 11, 3, 0x30c, 0x31f, 15, 0x338, 3, 0xff, 0x411,
            ];
            put(&mut b, 2012, 28 + tail.len() as u32);
            for (i, w) in tail.iter().enumerate() {
                b[2072 + 2 * i..2074 + 2 * i].copy_from_slice(&w.to_le_bytes());
            }
            let (mut app, dexes, mut z) = first_fixture(b);
            assert_eq!(app.first_page(&dexes, &mut z).is_some(), id == 99);
        }
    }

    #[test]
    fn pager_first_rejects_invalid_page_contracts() {
        for (pc, word) in [
            (3, 26),      // wrong service
            (9, 11),      // invalid cast
            (11, 0),      // mismatched inflater field
            (20, 0x1112), // attachToRoot=true
            (23, 0x1240), // wrong inflate parent
            (25, 0x411),  // no addView
            (27, 0x42),   // wrong addView receiver
            (27, 0x23),   // not the page
            (28, 0x311),  // returns container
            (28, 0x40f),  // wrong return opcode
            (28, 0xff),   // unsupported after addView
        ] {
            let mut b = pager_first_dex();
            b[2016 + 2 * pc..2018 + 2 * pc].copy_from_slice(&u16::to_le_bytes(word));
            let (mut app, dexes, mut z) = first_fixture(b);
            assert!(app.first_page(&dexes, &mut z).is_none(), "pc={pc}");
            assert!(app.pending_root.unwrap().children.is_empty());
        }
    }

    #[test]
    fn pager_first_requires_resolved_method_layout_and_unique_target() {
        for case in 0..5 {
            let mut b = pager_first_dex();
            if case == 0 {
                b[1939] = 9;
            } // static instantiateItem
            let (mut app, dexes, mut z) = first_fixture(b);
            let root = app.pending_root.as_mut().unwrap();
            match case {
                1 => app.pager.as_mut().unwrap().count = 0,
                2 => root.name = "custom.ViewPager".into(),
                3 => {
                    *root = Node {
                        name: "FrameLayout".into(),
                        attrs: HashMap::new(),
                        children: vec![root.clone(), root.clone()],
                    }
                }
                4 => {
                    let Reg::IntArray(ids) = &app.objects[&2] else {
                        panic!()
                    };
                    ids.borrow_mut()[0] = 123;
                }
                _ => {}
            }
            assert!(app.first_page(&dexes, &mut z).is_none(), "case={case}");
        }
    }

    fn pager_bind_dex() -> Vec<u8> {
        let mut b = pager_ctor_dex();
        b.resize(1200, 0);
        for (header, old, len, new, count) in [
            (56, 112, 40, 800, 17),
            (64, 152, 28, 872, 10),
            (72, 180, 24, 912, 5),
            (88, 228, 32, 980, 7),
        ] {
            b.copy_within(old..old + len, new);
            put(&mut b, header, count);
            put(&mut b, header + 4, new as u32);
        }
        for (i, s) in [
            PAGER,
            "I",
            "[I",
            "setAdapter",
            "getCount",
            "access",
            "layouts",
        ]
        .into_iter()
        .enumerate()
        {
            let pos = b.len() as u32;
            put(&mut b, 840 + 4 * i, pos);
            if i < 3 {
                put(&mut b, 900 + 4 * i, 10 + i as u32);
            }
            b.push(s.len() as u8);
            b.extend(s.bytes());
            b.push(0);
        }
        b.copy_within(212..228, 1040);
        for (at, v) in [
            (80, 3),
            (84, 1040),
            (1056, 4 | (9 << 16)),
            (1060, 16),
            (940, 6),
            (944, 972),
            (972, 1),
            (976, 2),
            (952, 8),
            (964, 9),
            (968, 204),
            (1012, 7 | (2 << 16)),
            (1016, 13),
            (1020, 5 | (3 << 16)),
            (1024, 14),
            (1028, 4 | (4 << 16)),
            (1032, 15),
        ] {
            put(&mut b, at, v);
        }
        b[356..366].copy_from_slice(&[0, 1, 1, 0, 2, 1, 6, 9, 0xe0, 8]);
        b[375] = 1;
        b[384..388].copy_from_slice(&[5, 1, 0xc0, 8]);
        for (at, regs, words) in [
            (1064, 0x20002, &[0x206e_u16, 4, 0x10, 0xe][..]),
            (1088, 0x10002, &[0x1054, 0, 0x1071, 6, 0, 0xc, 0x21, 0xf]),
            (1120, 0x10001, &[0x54, 2, 0x11]),
        ] {
            put(&mut b, at, regs);
            put(&mut b, at + 4, 2);
            put(&mut b, at + 12, words.len() as u32);
            for (j, w) in words.iter().enumerate() {
                b[at + 16 + 2 * j..at + 18 + 2 * j].copy_from_slice(&w.to_le_bytes());
            }
        }
        b
    }

    fn pager_fixture(bytes: Vec<u8>) -> (App, [Dex; 1], Reg) {
        let dexes = [Dex(crate::Storage::Heap(bytes))];
        let mut app = App::load(&dexes, ENTRY.into()).unwrap();
        app.code.insert((ENTRY.into(), "bind()V".into()), 1064);
        app.layout = Some(1);
        app.pending_root = Some(Node {
            name: layout::PAGER_TAG.into(),
            attrs: HashMap::from([("id".into(), Value::Ref(7))]),
            children: vec![],
        });
        app.objects
            .insert(2, Reg::IntArray(Rc::new(RefCell::new(vec![9, 8, 7]))));
        let adapter = radio_object(PAGE, HashMap::new());
        app.exec(
            &dexes,
            PAGE,
            "<init>(Ltest/Entry;)V",
            &[adapter.clone(), Reg::This],
            0,
            &mut 64,
            None,
        )
        .unwrap();
        (app, dexes, adapter)
    }

    const LISTENER: &str = "Ltest/ScrollListener;";

    fn pager_listener_dex() -> Vec<u8> {
        let mut b = pager_bind_dex();
        b.resize(2200, 0);
        // Extend the binding fixture with a listener class, interface and three virtuals.
        for (header, old, len, new, count) in [
            (56, 800, 68, 1500, 24),
            (64, 872, 40, 1600, 13),
            (72, 912, 60, 1660, 8),
            (88, 980, 56, 1760, 11),
            (96, 260, 96, 1850, 4),
        ] {
            b.copy_within(old..old + len, new);
            put(&mut b, header, count);
            put(&mut b, header + 4, new as u32);
        }
        for (i, s) in [
            LISTENER,
            "Landroidx/viewpager/widget/ViewPager$OnPageChangeListener;",
            "F",
            "addOnPageChangeListener",
            "onPageScrollStateChanged",
            "onPageScrolled",
            "onPageSelected",
        ]
        .into_iter()
        .enumerate()
        {
            let pos = b.len() as u32;
            put(&mut b, 1568 + 4 * i, pos);
            if i < 3 {
                put(&mut b, 1640 + 4 * i, 17 + i as u32);
            }
            b.push(s.len() as u8);
            b.extend(s.bytes());
            b.push(0);
        }
        for (i, params) in [1980, 1988, 1996].into_iter().enumerate() {
            put(&mut b, 1724 + i * 12, 10);
            put(&mut b, 1728 + i * 12, params);
        }
        for (i, (owner, proto)) in [(7, 5), (6, 6), (6, 7), (6, 6)].into_iter().enumerate() {
            put(&mut b, 1816 + 8 * i, owner | (proto << 16));
            put(&mut b, 1820 + 8 * i, 20 + i as u32);
        }
        for (at, value) in [
            // Keep the listener between Page and V for descriptor lookup.
            (1624, 17),
            (1640, 6),
            (1664, 10),
            (1676, 10),
            (1688, 10),
            (1946, 6),
            (1954, 3),
            (1958, 1980),
            (1970, 2010),
            (1980, 1),
            (1984, 11),
            (1988, 1),
            (1992, 8),
            (1996, 3),
            (2000, 8 | (12 << 16)),
            (2004, 8),
            (2032, 0x20002),
            (2036, 2),
            (2044, 4),
            (2048, 0x7206e),
            (2052, 0xe0010),
        ] {
            put(&mut b, at, value);
        }
        b[2010..2026]
            .copy_from_slice(&[0, 0, 0, 3, 8, 1, 0x90, 16, 1, 1, 0xa4, 16, 1, 1, 0xb8, 16]);
        for (at, n) in [(2064, 2), (2084, 4), (2104, 2)] {
            put(&mut b, at, n | (n << 16));
            put(&mut b, at + 12, 1);
            put(&mut b, at + 16, 0xe);
        }
        b
    }

    fn listener_fixture(bytes: Vec<u8>) -> (App, [Dex; 1], Reg) {
        let (mut app, dexes, adapter) = pager_fixture(bytes);
        app.exec(
            &dexes,
            ENTRY,
            "bind()V",
            &[Reg::Pending(7), adapter],
            0,
            &mut 64,
            None,
        )
        .unwrap();
        app.code.insert((ENTRY.into(), "listen()V".into()), 2032);
        let listener = radio_object(LISTENER, HashMap::from([(0, Reg::This)]));
        (app, dexes, listener)
    }

    fn button_listener_dex() -> Vec<u8> {
        // Reuse the listener fixture's registration and first virtual method slots.
        let mut b = pager_listener_dex();
        for (index, text) in [
            (18, "Landroid/view/View$OnClickListener;"),
            (19, "Landroid/view/View;"),
            (20, "setOnClickListener"),
            (21, "onClick"),
            (22, BUTTON),
        ] {
            let pos = b.len() as u32;
            put(&mut b, 1500 + 4 * index, pos);
            b.push(text.len() as u8);
            b.extend(text.bytes());
            b.push(0);
        }
        put(&mut b, 1628, 22); // type 7: Button instead of ViewPager
        put(&mut b, 1992, 12);
        b[2013] = 1;
        // onClick(View): retain the actual view on the listener, then return.
        put(&mut b, 2076, 3);
        put(&mut b, 2080, 0x0003015b);
        put(&mut b, 2084, 0xe);
        b
    }

    fn button_fixture(bytes: Vec<u8>) -> (App, [Dex; 1], Reg) {
        let (mut app, dexes, _) = pager_fixture(bytes);
        app.code.insert((ENTRY.into(), "listen()V".into()), 2032);
        let listener = radio_object(LISTENER, HashMap::from([(0, Reg::This)]));
        app.pending_root.as_mut().unwrap().children.push(Node {
            name: "Button".into(),
            attrs: HashMap::from([("id".into(), Value::Ref(8))]),
            children: vec![],
        });
        (app, dexes, listener)
    }

    #[test]
    fn pending_button_listener_rejects_invalid_call_or_callback() {
        for (offset, byte) in [
            (2048, 0x71), // invoke-static
            (2049, 0x10), // wrong arity
            (1984, 12),   // wrong setter parameter / interface
            (1958, 0),    // no interface list
            (1951, 4),    // abstract class
            (2015, 9),    // static callback
            (1992, 8),    // onClick(int)
            (2066, 1),    // wrong callback input count
            (2076, 0),    // empty code
        ] {
            let mut bytes = button_listener_dex();
            bytes[offset] = byte;
            let (mut app, dexes, listener) = button_fixture(bytes);
            assert!(
                app.exec(
                    &dexes,
                    ENTRY,
                    "listen()V",
                    &[Reg::Pending(8), listener],
                    0,
                    &mut 2,
                    None
                )
                .is_none(),
                "offset {offset}"
            );
            assert!(app.holds.is_empty());
        }
    }

    #[test]
    fn pending_button_listener_requires_unique_xml_and_app_object() {
        for case in 0..8 {
            let (mut app, dexes, listener) = button_fixture(button_listener_dex());
            let mut args = [Reg::Pending(8), listener];
            let children = &mut app.pending_root.as_mut().unwrap().children;
            match case {
                0 => args[0] = Reg::Pending(9),
                1 => args[0] = Reg::View(0),
                2 => args[1] = Reg::This,
                3 => args[1] = Reg::Nil,
                4 => args[1] = radio_object(PAGE, HashMap::new()),
                5 => children[0].name = "ImageButton".into(),
                6 => children.push(children[0].clone()),
                _ => app.layout = None,
            }
            assert!(
                app.exec(&dexes, ENTRY, "listen()V", &args, 0, &mut 2, None)
                    .is_none(),
                "case {case}"
            );
            assert!(app.holds.is_empty());
        }
    }

    #[test]
    fn pending_button_listener_retains_receiver_across_snapshot_and_click() {
        let (mut app, dexes, listener) = button_fixture(button_listener_dex());
        app.objects.insert(3, listener.clone());
        app.exec(
            &dexes,
            ENTRY,
            "listen()V",
            &[Reg::Pending(8), listener],
            0,
            &mut 2,
            None,
        )
        .expect("register only");
        let check = |app: &App| {
            let (Some(Reg::Object(actual)), Reg::Object(expected)) =
                (&app.holds[&8].click, &app.objects[&3])
            else {
                panic!()
            };
            assert!(Rc::ptr_eq(actual, expected));
            assert!(matches!(actual.borrow().fields.get(&0), Some(Reg::This)));
            assert!(!actual.borrow().fields.contains_key(&3));
            actual.clone()
        };
        let original = check(&app);
        let (mut copy, _) = device::clone_activities(&app, &None);
        let saved = check(&copy);
        assert!(!Rc::ptr_eq(&original, &saved));
        let receiver = copy.holds[&8].click.clone().unwrap();
        copy.exec(
            &dexes,
            LISTENER,
            "onClick(Landroid/view/View;)V",
            &[receiver, Reg::View(4)],
            0,
            &mut 2,
            None,
        )
        .unwrap();
        assert!(matches!(saved.borrow().fields.get(&3), Some(Reg::View(4))));
        check(&app);
    }

    #[test]
    fn pager_listener_registers_without_dispatch() {
        let (mut app, dexes, listener) = listener_fixture(pager_listener_dex());
        app.exec(
            &dexes,
            ENTRY,
            "listen()V",
            &[Reg::Pending(7), listener],
            0,
            &mut 2,
            None,
        )
        .expect("register without executing callbacks");
    }

    #[test]
    fn pager_listener_snapshot_preserves_order_duplicates_and_aliases() {
        let (mut app, dexes, first) = listener_fixture(pager_listener_dex());
        let other = radio_object(LISTENER, HashMap::new());
        app.objects.insert(3, first.clone());
        app.objects.insert(4, other.clone());
        for listener in [first.clone(), other, first] {
            app.exec(
                &dexes,
                ENTRY,
                "listen()V",
                &[Reg::Pending(7), listener],
                0,
                &mut 2,
                None,
            )
            .unwrap();
        }
        let check = |app: &App| {
            let pager = app.pager.as_ref().unwrap();
            assert_eq!(
                (pager.id, pager.count, pager.page_listeners.len()),
                (7, 3, 3)
            );
            for (value, key) in pager.page_listeners.iter().zip([3, 4, 3]) {
                let (Reg::Object(actual), Reg::Object(expected)) = (value, &app.objects[&key])
                else {
                    panic!()
                };
                assert!(Rc::ptr_eq(actual, expected));
            }
            let Reg::Object(first) = &pager.page_listeners[0] else {
                panic!()
            };
            assert!(matches!(first.borrow().fields.get(&0), Some(Reg::This)));
            first.clone()
        };
        let (copy, _) = device::clone_activities(&app, &None);
        assert!(!Rc::ptr_eq(&check(&app), &check(&copy)));
    }

    #[test]
    fn pager_listener_rejects_unbound_or_invalid_receivers() {
        for case in 0..10 {
            let (mut app, dexes, listener) = listener_fixture(pager_listener_dex());
            let mut args = [Reg::Pending(7), listener];
            match case {
                0 => app.pager = None,
                1 => args[0] = Reg::Pending(8),
                2 => args[0] = Reg::This,
                3 => args[1] = Reg::Nil,
                4 => args[1] = Reg::New(LISTENER.into()),
                5 => args[1] = app.pager.as_ref().unwrap().adapter.clone(),
                6 => app.pending_root.as_mut().unwrap().name = "ViewPager".into(),
                7 => {
                    let duplicate = app.pending_root.clone().unwrap();
                    app.pending_root.as_mut().unwrap().children.push(duplicate);
                }
                8 => app.pending_root = None,
                _ => app.layout = None,
            }
            assert!(
                app.exec(&dexes, ENTRY, "listen()V", &args, 0, &mut 2, None)
                    .is_none(),
                "case {case}"
            );
            assert!(app.pager.is_none_or(|p| p.page_listeners.is_empty()));
        }
    }

    #[test]
    fn pager_listener_requires_exact_call_interface_and_virtual_callbacks() {
        for (offset, byte) in [
            (2048, 0x71),
            (2049, 0x10),
            (1816, 4),
            (1958, 0),
            (1951, 4),
            (2013, 2),
            (2015, 9),
            (2019, 2),
            (2023, 0),
            (2086, 2),
            (2116, 0),
        ] {
            let mut bytes = pager_listener_dex();
            bytes[offset] = byte;
            let (mut app, dexes, listener) = listener_fixture(bytes);
            assert!(
                app.exec(
                    &dexes,
                    ENTRY,
                    "listen()V",
                    &[Reg::Pending(7), listener],
                    0,
                    &mut 2,
                    None
                )
                .is_none(),
                "offset {offset}"
            );
            assert!(app.pager.unwrap().page_listeners.is_empty());
        }
    }

    #[test]
    fn pager_bind_executes_captured_array_count() {
        let (mut app, dexes, adapter) = pager_fixture(pager_bind_dex());
        let args = [Reg::Pending(7), adapter];
        assert!(matches!(
            app.exec(&dexes, PAGE, "getCount()I", &args[1..], 0, &mut 64, None),
            Some(Reg::Int(3))
        ));
        app.exec(&dexes, ENTRY, "bind()V", &args, 0, &mut 64, None)
            .expect("bind pager");
        app.objects.insert(3, args[1].clone());
        let (copy, _) = device::clone_activities(&app, &None);
        let bound = |app: &App| {
            let pager = app.pager.as_ref().unwrap();
            assert_eq!((pager.id, pager.count), (7, 3));
            let (Reg::Object(a), Reg::Object(b)) = (&pager.adapter, &app.objects[&3]) else {
                panic!()
            };
            assert!(Rc::ptr_eq(a, b));
            a.clone()
        };
        assert!(!Rc::ptr_eq(&bound(&app), &bound(&copy)));
    }

    #[test]
    fn pager_bind_requires_virtual_integer_count() {
        for (offset, value) in [
            (385, 9),     // static
            (375, 0),     // no virtual definition
            (1118, 0x11), // return-object, even with an integer in the register
            (1104, 0xff), // unsupported opcode
        ] {
            let mut bytes = pager_bind_dex();
            bytes[offset] = value;
            let (mut app, dexes, adapter) = pager_fixture(bytes);
            let args = [Reg::Pending(7), adapter];
            assert!(
                app.exec(&dexes, ENTRY, "bind()V", &args, 0, &mut 64, None)
                    .is_none(),
                "offset {offset}"
            );
            assert!(app.pager.is_none());
        }
    }

    #[test]
    fn pager_bind_rejects_invalid_receivers_and_counts() {
        for case in 0..7 {
            let mut bytes = pager_bind_dex();
            if case == 4 || case == 5 {
                // const/16 v0, -1 or 4097; return v0
                put(
                    &mut bytes,
                    1104,
                    if case == 4 { 0xffff0013 } else { 0x10010013 },
                );
                bytes[1108] = 0xf;
                bytes[1109] = 0;
            }
            let (mut app, dexes, adapter) = pager_fixture(bytes);
            let mut args = [Reg::Pending(7), adapter];
            let mut fuel = 64;
            match case {
                0 => args[0] = Reg::Pending(8),
                1 => app.pending_root.as_mut().unwrap().name = "ViewPager".into(),
                2 => args[1] = radio_object(PAGE, HashMap::new()),
                3 => fuel = 4,
                6 => {
                    app.objects.remove(&2);
                }
                _ => {}
            }
            assert!(
                app.exec(&dexes, ENTRY, "bind()V", &args, 0, &mut fuel, None)
                    .is_none(),
                "case {case}"
            );
            assert!(app.pager.is_none());
        }
    }

    #[test]
    fn pager_bind_rejects_incomplete_constructor() {
        let (mut app, dexes, _) = pager_fixture(pager_bind_dex());
        let partial = radio_object(PAGE, HashMap::new());
        // Stop immediately after super, before the subclass returns.
        assert!(app
            .exec(
                &dexes,
                PAGE,
                "<init>(Ltest/Entry;)V",
                &[partial.clone(), Reg::This],
                0,
                &mut 2,
                None
            )
            .is_none());
        assert!(app
            .exec(
                &dexes,
                ENTRY,
                "bind()V",
                &[Reg::Pending(7), partial],
                0,
                &mut 64,
                None
            )
            .is_none());
        assert!(app.pager.is_none());
    }

    #[test]
    fn pager_bind_uses_dex_result_not_array_size() {
        for n in [0, 19, 4096] {
            let mut bytes = pager_bind_dex();
            put(&mut bytes, 1104, (n << 16) | 0x13);
            put(&mut bytes, 1108, 0xf);
            let (mut app, dexes, adapter) = pager_fixture(bytes);
            let args = [Reg::Pending(7), adapter];
            app.exec(&dexes, ENTRY, "bind()V", &args, 0, &mut 64, None)
                .unwrap();
            assert_eq!(app.pager.as_ref().unwrap().count, n as usize);
            assert!(app
                .exec(&dexes, ENTRY, "bind()V", &args, 0, &mut 64, None)
                .is_none());
        }
    }

    #[test]
    fn pager_ctor_preserves_capture_and_snapshot_aliases() {
        use std::rc::Rc;
        let dexes = [Dex(crate::Storage::Heap(pager_ctor_dex()))];
        let mut app = App::load(&dexes, ENTRY.into()).unwrap();
        let mut instances = Vec::new();
        for i in 0..2 {
            let receiver = radio_object(PAGE, HashMap::new());
            app.exec(
                &dexes,
                PAGE,
                "<init>(Ltest/Entry;)V",
                &[receiver.clone(), Reg::This],
                0,
                &mut 64,
                None,
            )
            .expect("adapter constructor");
            let Reg::Object(obj) = &receiver else {
                panic!()
            };
            assert!(matches!(obj.borrow().fields.get(&0), Some(Reg::This)));
            let observable = obj
                .borrow()
                .fields
                .values()
                .find_map(|v| match v {
                    Reg::Object(o) => Some(o.clone()),
                    _ => None,
                })
                .unwrap();
            assert_eq!(
                observable.borrow().class,
                "Landroid/database/DataSetObservable;"
            );
            instances.push(observable);
            app.objects.insert(i, receiver);
        }
        assert!(!Rc::ptr_eq(&instances[0], &instances[1]));
        app.objects.insert(2, Reg::Object(instances[0].clone()));
        let (copy, _) = device::clone_activities(&app, &None);
        let Reg::Object(obj) = &copy.objects[&0] else {
            panic!()
        };
        let Reg::Object(alias) = &copy.objects[&2] else {
            panic!()
        };
        assert!(!Rc::ptr_eq(alias, &instances[0]));
        assert!(obj
            .borrow()
            .fields
            .values()
            .any(|v| matches!(v, Reg::Object(o) if Rc::ptr_eq(o, alias))));
    }

    #[test]
    fn pager_ctor_requires_direct_subclass_and_exact_super_call() {
        // Class parent, invoke opcode/count/register, constructor flags, field
        // name/type/staticness and the allocation and store in the library body.
        for (at, byte) in [
            (297, 4),
            (300, 3),
            (424, 0x6e),
            (425, 0x20),
            (428, 1),
            (238, 1),
            (379, 0x89),
            (393, 0x1a),
            (224, 8),
            (222, 3),
            (468, 3),
            (478, 0),
            (480, 0),
        ] {
            let mut bytes = pager_ctor_dex();
            bytes[at] = byte;
            let dexes = [Dex(crate::Storage::Heap(bytes))];
            let mut app = App::load(&dexes, ENTRY.into()).unwrap();
            let receiver = radio_object(PAGE, HashMap::new());
            assert!(
                app.exec(
                    &dexes,
                    PAGE,
                    "<init>(Ltest/Entry;)V",
                    &[receiver.clone(), Reg::This],
                    0,
                    &mut 64,
                    None
                )
                .is_none(),
                "offset {at}"
            );
            let Reg::Object(obj) = receiver else { panic!() };
            assert!(!obj.borrow().fields.contains_key(&PAGER_OBSERVABLE));
        }
    }

    #[test]
    fn pager_ctor_requires_fresh_receiver_and_reads_inherited_field() {
        for (invoke, fresh, skip_super) in [
            (0x2070, true, false),
            (0x206e, true, false),
            (0x2070, false, false),
            (0x2070, true, true),
        ] {
            let mut bytes = pager_ctor_dex();
            // new-instance, invoke-direct, iget-object mObservable, return-object
            let words: [u16; 8] = [0x22, 5, invoke, 0, 0x10, 0x0054, 1, 0x11];
            put(&mut bytes, 484, 0x20002);
            put(&mut bytes, 496, 8);
            for (i, w) in words.into_iter().enumerate() {
                bytes[500 + 2 * i..502 + 2 * i].copy_from_slice(&w.to_le_bytes());
            }
            if skip_super {
                bytes[424] = 0xe;
                bytes[425] = 0;
            }
            if !fresh {
                put(&mut bytes, 500, 0);
            }
            let dexes = [Dex(crate::Storage::Heap(bytes))];
            let mut app = App::load(&dexes, ENTRY.into()).unwrap();
            app.code.insert((ENTRY.into(), "make()V".into()), 484);
            let value = app.exec(
                &dexes,
                ENTRY,
                "make()V",
                &[radio_object(PAGE, HashMap::new()), Reg::This],
                0,
                &mut 64,
                None,
            );
            if fresh && invoke == 0x2070 && !skip_super {
                assert!(
                    matches!(value, Some(Reg::Object(o)) if o.borrow().class == DATA_SET_OBSERVABLE)
                );
            } else {
                assert!(value.is_none(), "invoke {invoke:#x}, fresh {fresh}");
            }
        }
    }

    // Minimal interpreter fixture: two Activity classes with separate onCreate bodies.
    fn dex(entry: &[u16], page: &[u16]) -> Dex {
        let strings = [
            "I",
            ACT,
            "Landroid/content/Context;",
            "Landroid/content/Intent;",
            BUNDLE,
            "Ljava/lang/Class;",
            ENTRY,
            PAGE,
            "V",
            "<init>",
            "onCreate",
            "startActivity",
            "finish",
            "setContentView",
            "Landroid/view/Window;",
            OBJECT,
            "getWindow",
            "getDecorView",
            "setSystemUiVisibility",
            "getSystemUiVisibility",
        ];
        let mut b = vec![0; 592];
        for (i, v) in [
            (56, 20),
            (60, 112),
            (64, 11),
            (68, 192),
            (72, 8),
            (76, 236),
            (88, 15),
            (92, 372),
            (96, 2),
            (100, 492),
        ] {
            put(&mut b, i, v);
        }
        for (i, s) in strings.iter().enumerate() {
            let pos = b.len() as u32;
            put(&mut b, 112 + 4 * i, pos);
            if i < 9 {
                put(&mut b, 192 + 4 * i, i as u32);
            }
            b.push(s.len() as u8);
            b.extend(s.bytes());
            b.push(0);
        }
        for (i, params) in [vec![], vec![4], vec![2, 5], vec![3], vec![0]]
            .iter()
            .enumerate()
        {
            put(&mut b, 240 + 12 * i, 8);
            if !params.is_empty() {
                let pos = 332 + 8 * i;
                put(&mut b, 244 + 12 * i, pos as u32);
                put(&mut b, pos, params.len() as u32);
                b[pos + 4..pos + 4 + 2 * params.len()]
                    .chunks_mut(2)
                    .zip(params)
                    .for_each(|(dst, &ty)| dst[0] = ty);
            }
        }
        put(&mut b, 192 + 4 * 9, 14);
        put(&mut b, 192 + 4 * 10, 15);
        for (i, ret) in [9, 10, 0].into_iter().enumerate() {
            put(&mut b, 240 + 12 * (5 + i), ret);
        }
        // owner type, prototype, name
        for (i, (ty, proto, name)) in [
            (6, 0, 9),
            (6, 1, 10),
            (7, 0, 9),
            (7, 1, 10),
            (1, 1, 10),
            (3, 2, 9),
            (6, 3, 11),
            (6, 0, 12),
            (7, 4, 13),
            (1, 0, 9),
            (7, 5, 16),
            (9, 6, 17),
            (10, 4, 18),
            (10, 7, 19),
            (10, 0, 18), // wrong setter descriptor
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut b, 372 + 8 * i, ty | (proto << 16));
            put(&mut b, 376 + 8 * i, name);
        }
        for (i, body) in [entry, page].into_iter().enumerate() {
            let c = 492 + 32 * i;
            put(&mut b, c, 6 + i as u32);
            put(&mut b, c + 8, 1);
            put(&mut b, c + 24, (556 + 16 * i) as u32);
            let mut data = vec![0, 0, 1, 1];
            for (j, words) in [&[0x1070, 9, 0, 0xe][..], body].into_iter().enumerate() {
                let at = b.len();
                data.extend([(2 * i + j) as u8, 1, at as u8 | 128, (at >> 7) as u8]);
                b.resize(at + 16, 0);
                put(&mut b, at, if j == 0 { 0x10001 } else { 0x20004 });
                put(&mut b, at + 12, words.len() as u32);
                for w in words {
                    b.extend(w.to_le_bytes());
                }
            }
            b[556 + 16 * i..556 + 16 * i + data.len()].copy_from_slice(&data);
        }
        b[..8].copy_from_slice(b"dex\n038\0");
        let len = b.len();
        put(&mut b, 32, len as u32);
        Dex(crate::Storage::Heap(b))
    }
    fn chunk(kind: u16, h: usize, body: &[u8]) -> Vec<u8> {
        let mut b = vec![0; h];
        b.extend(body);
        put(&mut b, 0, kind as u32 | ((h as u32) << 16));
        put(&mut b, 4, (h + body.len()) as u32);
        b
    }
    fn pool(strings: &[&str]) -> Vec<u8> {
        let start = 4 * strings.len();
        let mut b = vec![0; start];
        for (i, s) in strings.iter().enumerate() {
            let off = b.len() - start;
            put(&mut b, 4 * i, off as u32);
            b.extend([s.len() as u8; 2]);
            b.extend(s.bytes());
            b.push(0);
        }
        let mut p = chunk(1, 28, &b);
        put(&mut p, 8, strings.len() as u32);
        put(&mut p, 16, 256);
        put(&mut p, 20, (28 + start) as u32);
        p
    }
    fn element(name: u32, attrs: &[(u32, u32)], children: &[u8]) -> Vec<u8> {
        let mut e = vec![0; 20 + 20 * attrs.len()];
        put(&mut e, 4, name);
        put(&mut e, 8, 20 | (20 << 16));
        put(&mut e, 12, attrs.len() as u32);
        for (i, &(key, value)) in attrs.iter().enumerate() {
            put(&mut e, 24 + 20 * i, key);
            put(&mut e, 32 + 20 * i, 8 | (3 << 24));
            put(&mut e, 36 + 20 * i, value);
        }
        [
            chunk(0x102, 16, &e),
            children.to_vec(),
            chunk(0x103, 16, &e[..8]),
        ]
        .concat()
    }
    fn archive(d: &Dex) -> std::path::PathBuf {
        archive_with_types(d, &[])
    }
    fn archive_with_types(d: &Dex, types: &[u8]) -> std::path::PathBuf {
        archive_page(d, types, None)
    }
    fn archive_page(d: &Dex, types: &[u8], custom: Option<Vec<u8>>) -> std::path::PathBuf {
        archive_pages(d, types, custom, false)
    }
    fn archive_pages(
        d: &Dex,
        types: &[u8],
        custom: Option<Vec<u8>>,
        second: bool,
    ) -> std::path::PathBuf {
        let mut ty = chunk(
            0x201,
            28,
            &[0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 3, 0, 0, 0, 0],
        );
        for (i, v) in [(8, 1), (12, 1), (16, 32), (20, 8)] {
            put(&mut ty, i, v);
        }
        if second {
            let mut next = ty.clone();
            put(&mut next, 8, 3);
            put(&mut next, 44, 1);
            ty.extend(next);
        }
        ty.extend(types);
        let mut pkg = chunk(0x200, 288, &ty);
        put(&mut pkg, 8, 127);
        let paths = if second {
            pool(&["page.xml", "second.xml"])
        } else {
            pool(&["page.xml"])
        };
        let mut table = chunk(2, 12, &[paths, pkg].concat());
        put(&mut table, 8, 1);
        let layout = chunk(
            3,
            8,
            &[
                pool(&["TextView", "text", "Destination"]),
                element(0, &[(1, 2)], &[]),
            ]
            .concat(),
        );
        let layout = custom.unwrap_or(layout);
        let filter = element(
            6,
            &[],
            &[element(7, &[(4, 8)], &[]), element(9, &[(4, 10)], &[])].concat(),
        );
        let application = element(
            2,
            &[],
            &[element(3, &[(4, 5)], &filter), element(3, &[(4, 11)], &[])].concat(),
        );
        let manifest = chunk(
            3,
            8,
            &[
                pool(&[
                    "manifest",
                    "package",
                    "application",
                    "activity",
                    "name",
                    "Entry",
                    "intent-filter",
                    "action",
                    "android.intent.action.MAIN",
                    "category",
                    "android.intent.category.LAUNCHER",
                    "Page",
                    "test",
                ]),
                element(0, &[(1, 12)], &application),
            ]
            .concat(),
        );
        let path = std::env::temp_dir().join(format!(
            "launch-{}-{:?}.zip",
            std::process::id(),
            std::thread::current().id()
        ));
        let f = File::options()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();

        let mut zip = zip::ZipWriter::new(f);
        for (name, bytes) in [
            ("AndroidManifest.xml", &manifest[..]),
            ("resources.arsc", &table),
            ("page.xml", &layout),
            ("classes.dex", &d.0),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        if second {
            let next = chunk(
                3,
                8,
                &[
                    pool(&["TextView", "text", "Second XML"]),
                    element(0, &[(1, 2)], &[]),
                ]
                .concat(),
            );
            zip.start_file("second.xml", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(&next).unwrap();
        }
        zip.finish().unwrap();
        path
    }
    #[test]
    fn int_array_from_apk_before_inflation() {
        // Reuse the window/decor method slots for getResources and getIntArray.
        let words = [
            0x106e, 10, 2, 0x0c, 0x115, 0x7f02, 0x206e, 11, 0x10, 0x0c, 0x11,
        ];
        let Dex(crate::Storage::Heap(mut b)) = dex(&[], &words) else {
            unreachable!()
        };
        for (i, text) in [
            (14, "Landroid/content/res/Resources;"),
            (15, "[I"),
            (16, "getResources"),
            (17, "getIntArray"),
        ] {
            let at = b.len() as u32;
            put(&mut b, 112 + i * 4, at);
            b.push(text.len() as u8);
            b.extend(text.bytes());
            b.push(0);
        }
        put(&mut b, 244 + 12 * 6, 364); // (I)[I
        let len = b.len() as u32;
        put(&mut b, 32, len);
        let dexes = [Dex(crate::Storage::Heap(b))];
        let mut ty = chunk(0x201, 28, &[0; 32]);
        for (i, v) in [
            (8, 2),
            (12, 1),
            (16, 32),
            (20, 8),
            (32, 0x10010),
            (44, 1),
            (48, 0x01000001),
            (52, 0x1c000008),
            (56, 0xff123456),
        ] {
            put(&mut ty, i, v);
        }
        let path = archive_with_types(&dexes[0], &ty);
        let mut z = package(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let mut app = App::load(&dexes, PAGE.into()).unwrap();
        let code = app.code_for(&dexes, "onCreate", BUNDLE).unwrap();
        let desc = "read(Landroid/os/Bundle;)[I";
        app.code.insert((PAGE.into(), desc.into()), code);
        for apk in [Some(&mut z), None] {
            let result = app.exec(
                &dexes,
                PAGE,
                desc,
                &[Reg::This, Reg::Bundle],
                0,
                &mut 20,
                apk,
            );
            let Some(Reg::IntArray(values)) = result else {
                panic!("missing resource array")
            };
            assert_eq!(&*values.borrow(), &[0xff123456u32 as i32]);
            values.borrow_mut()[0] = 0;
        }
    }
    // super.onCreate; new Intent(this, Page.class); startActivity; finish; return
    const FORWARD: &[u16] = &[
        0x206f, 4, 0x32, 0x22, 3, 0x11c, 7, 0x3070, 5, 0x120, 0x206e, 6, 2, 0x106e, 7, 2, 0xe,
    ];
    const CONTENT: &[u16] = &[0x206f, 4, 0x32, 0x14, 0, 0x7f01, 0x206e, 8, 2, 0xe];
    fn start(entry: &[u16], page: &[u16]) -> Option<(App, Images)> {
        start_dex(&dex(entry, page))
    }
    fn start_dex(input: &Dex) -> Option<(App, Images)> {
        let path = archive(input);
        let mut z = package(&path).unwrap();
        let dexes = load_dexes(&mut z).unwrap();
        std::fs::remove_file(path).unwrap();
        create(
            &dexes,
            ENTRY.into(),
            Intent::launcher(),
            &mut z,
            watch::Watch::off(),
            NamedPreferences::default(),
            true,
        )
    }
    // v2 = Activity, v0 = window then decor, v1 = requested flags.
    const DECOR: &[u16] = &[0x106e, 10, 2, 0x0c, 0x106e, 11, 0, 0x0c];
    #[test]
    fn decor_layout_survives_content_installation() {
        for flags in [0x500, 0x100, 0x400, 0] {
            let page = [
                &CONTENT[..3],
                DECOR,
                &[0x113, flags, 0x206e, 12, 0x10],
                &CONTENT[3..CONTENT.len() - 1],
                DECOR,
                // Read back from a fresh lookup; skip the invalid instruction on equality.
                &[0x106e, 13, 0, 0x0a, 0x1032, 3, 0xff, 0xe],
            ]
            .concat();
            let (app, _) = start(FORWARD, &page).unwrap();
            assert_eq!(app.widgets[0].text, "Destination");
        }
    }

    #[test]
    fn decor_rejects_unsupported_calls_before_content() {
        let page = [
            &CONTENT[..3],
            DECOR,
            &[0x113, 0x500, 0x206e, 12, 0x10],
            &CONTENT[3..],
        ]
        .concat();
        assert!(start(FORWARD, &page).is_some());
        for (slot, word) in [
            (5, 3),      // Bundle.getWindow
            (9, 2),      // Activity.getDecorView
            (12, 0x504), // fullscreen mode, not just layout
            (12, 0xffff),
            (13, 0x2071), // invoke-static
            (15, 0x12),   // Activity instead of decor
            (15, 0x20),   // non-integer flags
        ] {
            let mut bad = page.clone();
            bad[slot] = word;
            assert!(start(FORWARD, &bad).is_none(), "slot {slot}: {word:#x}");
        }
        let wrong_signature = [DECOR, &[0x106e, 14, 0], CONTENT].concat();
        assert!(start(FORWARD, &wrong_signature).is_none());
    }

    // Use the decor fixture's slots 11..13 for Window methods instead.
    fn status_page(words: &[u16], wrong_descriptor: Option<usize>) -> Option<(App, Images)> {
        start_dex(&Dex(crate::Storage::Heap(status_bytes(
            words,
            wrong_descriptor,
        ))))
    }

    fn status_bytes(words: &[u16], wrong_descriptor: Option<usize>) -> Vec<u8> {
        let Dex(crate::Storage::Heap(mut b)) = dex(FORWARD, words) else {
            unreachable!()
        };
        for (i, name) in ["addFlags", "setStatusBarColor", "getStatusBarColor"]
            .into_iter()
            .enumerate()
        {
            let at = b.len() as u32;
            put(&mut b, 112 + (17 + i) * 4, at);
            b.push(name.len() as u8);
            b.extend(name.bytes());
            b.push(0);
            let proto = if wrong_descriptor == Some(i) {
                0 // ()V
            } else if i == 2 {
                7 // ()I
            } else {
                4 // (I)V
            };
            put(&mut b, 372 + (11 + i) * 8, 9 | (proto << 16));
        }
        let len = b.len() as u32;
        put(&mut b, 32, len);
        b
    }

    const STATUS: &[u16] = &[
        0x106e, 10, 2, 0x0c, // v0 = getWindow()
        0x115, 0x8000, 0x206e, 11, 0x10, // addFlags(FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS)
        0x112, 0x206e, 12, 0x10, // setStatusBarColor(TRANSPARENT)
    ];

    fn bridge_dex(definition: bool) -> Vec<u8> {
        let mut b = status_bytes(&[&STATUS[..10], &[0x2071, 14, 0x10, 0xe]].concat(), None);
        for (id, value) in [
            (2, "Lother/Outline;"),
            (5, "Ljava/lang/Object;"),
            (15, "relay"),
        ] {
            let pos = b.len() as u32;
            put(&mut b, 112 + id * 4, pos);
            b.push(value.len() as u8);
            b.extend(value.bytes());
            b.push(0);
        }
        put(&mut b, 352, 9); // proto 2: (Window, int)void
        put(&mut b, 484, 2 | (2 << 16));
        put(&mut b, 488, 15);
        if definition {
            put(&mut b, 96, 1);
            put(&mut b, 492, 2);
            put(&mut b, 496, 0x1011);
            put(&mut b, 500, 5);
            // One direct method, flags 0x1049, code at 2048.
            b[556..565].copy_from_slice(&[0, 0, 1, 0, 14, 0xc9, 0x20, 0x80, 16]);
            b.resize(2048, 0);
            for word in [2u16, 2, 2, 0, 0, 0, 4, 0, 0x206e, 12, 0x10, 0xe] {
                b.extend(word.to_le_bytes());
            }
        }
        let len = b.len() as u32;
        put(&mut b, 32, len);
        b
    }

    fn run_bridge(bytes: Vec<Vec<u8>>) -> Option<i32> {
        let dexes: Vec<_> = bytes
            .into_iter()
            .map(|b| Dex(crate::Storage::Heap(b)))
            .collect();
        let mut app = App::load(&dexes, PAGE.into())?;
        app.exec(
            &dexes,
            PAGE,
            "onCreate(Landroid/os/Bundle;)V",
            &[Reg::This, Reg::Nil],
            0,
            &mut 50,
            None,
        )?;
        app.status_bar_color
    }

    #[test]
    fn status_bridge_forwards_across_dexes() {
        let mut caller = bridge_dex(false);
        // The caller need not even reference Window.setStatusBarColor itself.
        put(&mut caller, 472, 17);
        assert_eq!(run_bridge(vec![bridge_dex(true), caller]), Some(0));
    }

    #[test]
    fn status_bridge_rejects_unproven_definitions() {
        let def = bridge_dex(true);
        let caller = bridge_dex(false);
        assert_eq!(run_bridge(vec![caller.clone()]), None);
        assert_eq!(
            run_bridge(vec![def.clone(), def.clone(), caller.clone()]),
            None
        );
        for (at, byte) in [
            (496, 1),
            (500, 1),
            (504, 1),
            (520, 1), // class flags, parent, interfaces, values
            (559, 1),
            (561, 0x89),
            (562, 0), // virtual methods, missing bridge or synthetic
            (484, 1),
            (488, 11),
            (352, 1),
            (354, 9),
            (264, 0), // owner, name, parameters, return
            (2048, 3),
            (2050, 1),
            (2052, 1),
            (2054, 1),
            (2060, 5), // frame, catches, extras
            (2064, 0x71),
            (2065, 0x10),
            (2066, 11),
            (2068, 1),
            (2070, 0xf),
            (468, 1),
            (470, 0), // wrong target owner or prototype
        ] {
            let mut bad = def.clone();
            bad[at] = byte;
            assert_eq!(run_bridge(vec![bad, caller.clone()]), None, "offset {at}");
        }
        let mut duplicate = def.clone();
        duplicate[558] = 2;
        duplicate[565..570].copy_from_slice(&[0, 0xc9, 0x20, 0x80, 16]);
        assert_eq!(run_bridge(vec![duplicate, caller.clone()]), None);

        let mut init = def.clone();
        init[558] = 2;
        init[560..569].copy_from_slice(&[13, 8, 0x80, 16, 1, 0xc9, 0x20, 0x80, 16]);
        put(&mut init, 476, 2); // method 13: ()V
        put(&mut init, 188, 2000);
        init[2000..2010].copy_from_slice(b"\x08<clinit>\0");
        assert_eq!(run_bridge(vec![init, caller.clone()]), None);

        let mut invalid = vec![def, caller];
        for b in &mut invalid {
            put(b, 200, 0); // primitive I cannot own a bridge
        }
        assert_eq!(run_bridge(invalid), None);
    }

    #[test]
    fn status_bridge_checks_caller_and_transparent_binding() {
        let caller = bridge_dex(false);
        let page = (caller[582] as usize & 127) | ((caller[583] as usize) << 7);
        for (at, byte) in [
            (484, 1),
            (488, 11),
            (352, 1),
            (354, 9),
            (264, 0),
            (page + 27, 0),    // missing draws-system-bar flag
            (page + 35, 0xf1), // opaque white
            (page + 36, 0x6e),
            (page + 37, 0x10),
            (page + 40, 1),
        ] {
            let mut bad = caller.clone();
            bad[at] = byte;
            assert_eq!(run_bridge(vec![bridge_dex(true), bad]), None, "offset {at}");
        }
    }

    #[test]
    fn status_bar_transparent_survives_content_installation() {
        let page = [
            &CONTENT[..3],
            STATUS,
            &CONTENT[3..CONTENT.len() - 1],
            &STATUS[..4],
            &[0x106e, 13, 0, 0x0a, 0x38, 3, 0xff, 0xe], // if-eqz skips invalid opcode
        ]
        .concat();
        let (app, _) = status_page(&page, None).unwrap();
        assert_eq!(app.widgets[0].text, "Destination");
    }

    #[test]
    fn status_bar_rejects_invalid_calls_and_unsupported_modes() {
        let page = [STATUS, &[0x106e, 13, 0], CONTENT].concat();
        assert!(status_page(&page, None).is_some());
        for i in 0..3 {
            assert!(status_page(&page, Some(i)).is_none());
        }
        for (slot, word) in [
            (5, 0),
            (5, 0x8001), // mixed flags
            (5, 0x0400), // translucent status
            (6, 0x2071), // static instead of virtual
            (6, 0x106e), // wrong argument count
            (8, 0x12),   // Activity receiver
            (8, 0x20),   // non-integer argument
            (9, 0xf112), // opaque white
            (10, 0x2071),
            (10, 0x106e),
            (12, 0x12),
            (12, 0x20),
            (13, 0x1071),
            (13, 0x206e),
            (15, 2),
        ] {
            let mut bad = page.clone();
            bad[slot] = word;
            assert!(status_page(&bad, None).is_none(), "slot {slot}: {word:#x}");
        }
        let no_flags = [&STATUS[..4], &STATUS[9..], CONTENT].concat();
        assert!(status_page(&no_flags, None).is_none());
        let unset = [&STATUS[..9], &[0x106e, 13, 0], CONTENT].concat();
        assert!(status_page(&unset, None).is_none());
    }

    // Synthetic calls to Intent.getAction and String.equals(Object).
    fn action_call(words: &[u16], args: &[Reg]) -> Option<Reg> {
        let mut b = vec![0; 264];
        for (at, value) in [
            (56, 8),
            (60, 112),
            (64, 6),
            (68, 144),
            (72, 2),
            (76, 168),
            (88, 2),
            (92, 192),
            (96, 1),
            (100, 208),
            (172, 3),
            (184, 4),
            (188, 240),
            (192, 2),
            (196, 6),
            (200, 3 | (1 << 16)),
            (204, 7),
            (216, 1),
            (232, 256),
            (240, 1),
            (244, 5),
            (248, 2 | ((args.len() as u32) << 16)),
            (260, words.len() as u32),
        ] {
            put(&mut b, at, value);
        }
        for word in words {
            b.extend(word.to_le_bytes());
        }
        for (i, s) in [
            PAGE,
            ACT,
            "Landroid/content/Intent;",
            "Ljava/lang/String;",
            "Z",
            "Ljava/lang/Object;",
            "getAction",
            "equals",
        ]
        .iter()
        .enumerate()
        {
            let pos = b.len() as u32;
            put(&mut b, 112 + 4 * i, pos);
            if i < 6 {
                put(&mut b, 144 + 4 * i, i as u32);
            }
            b.push(s.len() as u8);
            b.extend(s.bytes());
            b.push(0);
        }
        let dexes = [Dex(crate::Storage::Heap(b))];
        let (mut app, _) = start(FORWARD, CONTENT).unwrap();
        let desc = "check()Ljava/lang/Object;";
        app.code.insert((PAGE.into(), desc.into()), 248);
        app.exec(&dexes, PAGE, desc, args, 0, &mut 10, None)
    }

    #[test]
    fn intent_action_is_null_after_explicit_redirect() {
        let (app, _) = start(FORWARD, CONTENT).unwrap();
        let get = [0x106e, 0, 1, 0x0c, 0x11];
        assert!(matches!(
            action_call(&get, &[Reg::Intent(app.incoming)]),
            Some(Reg::Nil)
        ));
    }

    #[test]
    fn intent_action_string_equals_null_is_false() {
        let (app, _) = start(FORWARD, CONTENT).unwrap();
        let check = [0x106e, 0, 1, 0x10c, 0x206e, 1, 0x10, 0x0a, 0x0f];
        let args = [Reg::Text("SHOW".into()), Reg::Intent(app.incoming)];
        assert!(matches!(action_call(&check, &args), Some(Reg::Int(0))));
        let equals = [0x206e, 1, 0x10, 0x0a, 0x0f];
        let text = Reg::Text("null".into());
        for arg in [Reg::Nil, Reg::Int(0), Reg::Text("NULL".into())] {
            assert!(matches!(
                action_call(&equals, &[text.clone(), arg]),
                Some(Reg::Int(0))
            ));
        }
        assert!(matches!(
            action_call(&equals, &[text.clone(), text.clone()]),
            Some(Reg::Int(1))
        ));
        assert!(action_call(&equals, &[Reg::Nil, text]).is_none());
    }

    #[test]
    fn intent_action_launcher_is_main() {
        let get = [0x106e, 0, 1, 0x0c, 0x11];
        assert!(
            matches!(action_call(&get, &[Reg::Intent(Intent::launcher())]),
            Some(Reg::Text(action)) if action == "android.intent.action.MAIN")
        );
        assert!(action_call(&get, &[Reg::Nil]).is_none());
    }

    #[test]
    fn pending_linear_replaces_xml_children() {
        let clear = [0x106e, 11, 0];
        let app = linear_page("LinearLayout", &clear).unwrap();
        assert!(app.widgets.iter().all(|w| w.text != "old"));
        assert!(layout::container_field(
            &app.tree,
            &app.widgets,
            7,
            "LinearLayout"
        ));
        assert!(linear_page("RadioGroup", &clear).is_none());
    }

    #[test]
    fn pending_linear_inflates_dynamic_text_in_order() {
        let body = [
            0x106e, 11, 0, // removeAllViews
            0x122, 11, 0x2070, 15, 0x21, // new TextView(this)
            0x1312, 0x3323, 14, // v3 = new TextView[1]
            0x12, 0x14d, 3, 0x112, 0x146, 3, // array[0] = child; child = array[0]
            0x7012, 0x206e, 10, 2, 0xc, // recover parent
            0x31a, 32, 0x1071, 20, 3, 0x30c, 0x206e, 17, 0x31, // numeric HTML
            0x315, 0x41a0, 0x206e, 18, 0x31, // 20sp
            0x206e, 16, 0x10, // addView
            0x314, 0x3456, 0xff12, 0x206e, 19, 0x31, // color after attachment
        ];
        let add = [0x206e, 16, 0x10];
        let app = linear_page("LinearLayout", &body).unwrap();
        let [w] = app.widgets.as_slice() else {
            panic!("{:?}", app.widgets)
        };
        assert_eq!((&*w.text, w.size, w.color, w.id), ("★", 20., 0xff123456, 0));
        assert!(w.rect[2] > 0 && w.rect[3] > 0);
        assert!(linear_page("LinearLayout", &[&body[..], &add].concat()).is_none());
        let replace = [&body[..], &[0x106e, 11, 0], &add].concat();
        assert_eq!(
            linear_page("LinearLayout", &replace).unwrap().widgets.len(),
            1
        );
        let second = [&body[..], &body[3..]].concat();
        let app = linear_page("LinearLayout", &second).unwrap();
        assert_eq!(app.widgets.len(), 2);
        assert!(app.widgets[1].rect[0] > app.widgets[0].rect[0]);
        let appended = linear_page("LinearLayout", &body[3..]).unwrap();
        assert_eq!(appended.widgets[0].text, "old");
        assert_eq!(appended.widgets[1].text, "★");
        assert_eq!(appended.dynamic_text[0].painted, Some(1));
        assert!(linear_page("LinearLayout", &[0x106e, 11, 0, 0x112, 0x206e, 16, 0x10]).is_none());
    }

    #[test]
    fn clearing_ancestor_discards_nested_attachments() {
        let body = [
            0x6012, 0x206e, 10, 2, 0xc, // nested layout 6
            0x122, 11, 0x2070, 15, 0x21, 0x206e, 16, 0x10, // attach child
            0x7012, 0x206e, 10, 2, 0xc, 0x106e, 11, 0, // clear ancestor 7
            0x206e, 16, 0x10,
        ]; // reattach to ancestor
        let app = linear_fixture("LinearLayout", &body, true).unwrap();
        assert_eq!(app.dynamic_text[0].painted, Some(0));
    }
    fn linear_page(tag: &str, body: &[u16]) -> Option<App> {
        linear_fixture(tag, body, false)
    }
    fn linear_fixture(tag: &str, body: &[u16], nested: bool) -> Option<App> {
        // v0 = findViewById(7), v2 = this. Reuse the trampoline's spare slots.
        let words = [&CONTENT[..9], &[0x7012, 0x206e, 10, 2, 0xc], body, &[0xe]].concat();
        let Dex(crate::Storage::Heap(mut b)) = dex(&[], &words) else {
            unreachable!()
        };
        for (i, text) in [
            (14, LINEAR_LAYOUT),
            (15, OBJECT),
            (16, "findViewById"),
            (17, "removeAllViews"),
        ] {
            let at = b.len() as u32;
            put(&mut b, 112 + 4 * i, at);
            b.push(text.len() as u8);
            b.extend(text.bytes());
            b.push(0);
        }
        put(&mut b, 240 + 12 * 5, 10);
        put(&mut b, 244 + 12 * 5, 332 + 8 * 4);
        put(&mut b, 372 + 8 * 11, 9);
        // Extend the DEX tables for the TextView constructor, setters and array.
        let extra = [
            VIEW,
            "Ljava/lang/CharSequence;",
            "F",
            TEXT_VIEW_ARRAY,
            "Landroid/text/Html;",
            "Ljava/lang/String;",
            "Landroid/text/Spanned;",
            "addView",
            "setText",
            "setTextSize",
            "setTextColor",
            "fromHtml",
            "&#9733;",
        ];
        let strings = b.len();
        b.extend_from_within(112..192);
        b.resize(strings + 4 * (20 + extra.len()), 0);
        put(&mut b, 56, 20 + extra.len() as u32);
        put(&mut b, 60, strings as u32);
        for (i, text) in extra.iter().enumerate() {
            let at = b.len() as u32;
            put(&mut b, strings + 4 * (20 + i), at);
            b.push(text.len() as u8);
            b.extend(text.bytes());
            b.push(0);
        }
        let types = b.len();
        b.extend_from_within(192..236);
        for i in 20..25u32 {
            b.extend(i.to_le_bytes());
        }
        put(&mut b, types + 3 * 4, 25);
        put(&mut b, types + 5 * 4, 26);
        put(&mut b, 64, 16);
        put(&mut b, 68, types as u32);
        let methods = b.len();
        b.extend_from_within(372..492);
        b.resize(methods + 21 * 8, 0);
        put(&mut b, 88, 21);
        put(&mut b, 92, methods as u32);
        let protos = b.len();
        b.extend_from_within(236..332);
        b.resize(protos + 14 * 12, 0);
        put(&mut b, 72, 14);
        put(&mut b, 76, protos as u32);
        for (i, (owner, name, arg, ret)) in [
            (11, 9, 2, 8),
            (9, 27, 10, 8),
            (11, 28, 12, 8),
            (11, 29, 13, 8),
            (11, 30, 0, 8),
            (15, 31, 3, 5),
        ]
        .into_iter()
        .enumerate()
        {
            let list = b.len() as u32;
            b.extend(1u32.to_le_bytes());
            b.extend((arg as u32).to_le_bytes());
            put(&mut b, protos + 12 * (8 + i) + 4, ret);
            put(&mut b, protos + 12 * (8 + i) + 8, list);
            put(
                &mut b,
                methods + 8 * (15 + i),
                owner | ((8 + i as u32) << 16),
            );
            put(&mut b, methods + 8 * (15 + i) + 4, name);
        }
        let len = b.len() as u32;
        put(&mut b, 32, len);
        let mut content = element(2, &[(3, 4)], &[]);
        if nested {
            content = element(0, &[(1, 6)], &content);
            put(&mut content, 16 + 32, 8 | (1 << 24));
        }
        let mut parent = element(0, &[(1, 7)], &content);
        put(&mut parent, 16 + 32, 8 | (1 << 24));
        let xml = chunk(
            3,
            8,
            &[pool(&[tag, "id", "TextView", "text", "old"]), parent].concat(),
        );
        let path = archive_page(&Dex(crate::Storage::Heap(b)), &[], Some(xml));
        let mut z = package(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        create(
            &load_dexes(&mut z)?,
            PAGE.into(),
            Intent::launcher(),
            &mut z,
            watch::Watch::off(),
            NamedPreferences::default(),
            true,
        )
        .map(|x| x.0)
    }

    #[test]
    fn vector_src_compat_measures_and_paints_compiled_paths() {
        fn typed(name: u32, attrs: &[(u32, u32, u32)], children: &[u8]) -> Vec<u8> {
            let mut e = element(
                name,
                &attrs.iter().map(|&(k, _, v)| (k, v)).collect::<Vec<_>>(),
                children,
            );
            for (i, &(_, ty, _)) in attrs.iter().enumerate() {
                put(&mut e, 48 + 20 * i, 8 | (ty << 24));
            }
            e
        }
        let paths = [
            typed(1, &[(6, 3, 10), (7, 0x1d, 0xff336699)], &[]),
            typed(
                1,
                &[(6, 3, 11), (8, 0x1f, 0xff000000), (9, 4, 0.75f32.to_bits())],
                &[],
            ),
        ]
        .concat();
        let vector = chunk(
            3,
            8,
            &[
                pool(&[
                    "vector",
                    "path",
                    "width",
                    "height",
                    "viewportWidth",
                    "viewportHeight",
                    "pathData",
                    "fillColor",
                    "strokeColor",
                    "strokeWidth",
                    "M1,1l6,0 0,6L1,7z",
                    "M4,0v8",
                ]),
                typed(
                    0,
                    &[
                        (2, 5, 0x1001),
                        (3, 5, 0x1001),
                        (4, 4, 8f32.to_bits()),
                        (5, 4, 8f32.to_bits()),
                    ],
                    &paths,
                ),
            ]
            .concat(),
        );
        let dexes = [dex(FORWARD, CONTENT)];
        let path = archive_page(&dexes[0], &[], Some(vector));
        let mut z = package(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let (mut app, _) = start(FORWARD, CONTENT).unwrap();
        let xml_view = |name: &str, children| Node {
            name: name.into(),
            attrs: HashMap::new(),
            children,
        };
        let mut image = xml_view("ImageView", vec![]);
        image
            .attrs
            .insert("srcCompat".into(), Value::Ref(0x7f010000));
        app.pending_root = Some(xml_view("FrameLayout", vec![image]));
        install_layout(&mut app, &dexes, &mut z).unwrap();
        let [x, y, w, h] = app.widgets.last().unwrap().rect;
        assert_eq!([w, h], [16, 16]);
        let mut frame = Frame::new().unwrap();
        frame
            .draw(
                &app.widgets,
                &app.scrolls,
                &load_images(&app, &mut z).unwrap(),
            )
            .unwrap();
        let row = &frame.pixels[(y + 5) * W + x..];
        assert_eq!(row[0], 0xfafafa);
        assert_eq!(row[4], 0x336699);
        assert!(row[8] < row[4]);
    }
    #[test]
    fn layoutless_launcher_draws_destination() {
        let (app, images) = start(FORWARD, CONTENT).unwrap();
        assert_eq!(app.owner, PAGE);
        assert_eq!(app.incoming.target.as_deref(), Some(PAGE));
        assert!(!app.finished && app.launch.is_none());
        assert_eq!(app.widgets[0].text, "Destination");
        let mut frame = Frame::new().unwrap();
        frame.draw(&app.widgets, &app.scrolls, &images).unwrap();
        assert!(frame.pixels.windows(2).any(|w| w[0] != w[1]));
    }

    #[test]
    fn rejects_incomplete_redirects() {
        assert!(start(&[0x206f, 4, 0x32, 0xe], CONTENT).is_none());
        assert!(start(&[0x106e, 7, 2, 0xe], CONTENT).is_none());
        assert!(start(&[&FORWARD[..13], &[0xe]].concat(), CONTENT).is_none());
        let mut unknown = FORWARD.to_vec();
        unknown[6] = 5;
        assert!(start(&unknown, CONTENT).is_none());
    }
    #[test]
    fn bounds_layoutless_cycle() {
        let mut cycle = FORWARD.to_vec();
        cycle[6] = 6;
        assert!(start(&cycle, CONTENT).is_none());
    }
    #[test]
    fn rejects_failed_on_create_even_after_finish_or_set_content() {
        assert!(start(&FORWARD[..FORWARD.len() - 1], CONTENT).is_none());
        assert!(start(FORWARD, &CONTENT[..CONTENT.len() - 1]).is_none());
    }
    #[test]
    #[ignore = "requires local API 31 FRAMEWORK"]
    fn result_request_cannot_follow_splash() {
        let jar = std::path::PathBuf::from(std::env::var_os("FRAMEWORK").unwrap());
        let getter = Rc::new(platform(&jar).unwrap());
        let path = archive(&dex(FORWARD, CONTENT));
        let mut session = open(getter, &path, false).unwrap();
        std::fs::remove_file(path).unwrap();
        let intent = Intent {
            target: Some(ENTRY.into()),
            ..Intent::default()
        };
        session.app.launch = Some((intent, 42));
        assert!(session.settle().is_none());
        assert!(session.caller.is_none());
        assert_eq!(session.app.owner, PAGE);
    }
    #[test]
    #[ignore = "requires local API 31 FRAMEWORK"]
    fn no_splash_caller_on_back() {
        let jar = std::path::PathBuf::from(std::env::var_os("FRAMEWORK").unwrap());
        let getter = Rc::new(platform(&jar).unwrap());
        let path = archive(&dex(FORWARD, CONTENT));
        let session = open(getter, &path, false);
        std::fs::remove_file(path).unwrap();
        let mut session = session.unwrap();
        assert_eq!(session.app.owner, PAGE);
        assert!(session.frame.pixels.windows(2).any(|w| w[0] != w[1]));
        assert!(session.caller.is_none());
        assert!(matches!(session.back(), Some(Back::Home)));
    }
}

#[cfg(test)]
mod static_encoding {
    use super::*;

    const OWNER: &str = "Ltest/Main;";

    // Each synthetic wrapper invokes one framework method on its input registers.
    fn named_fixture() -> (App, [Dex; 1]) {
        let strings = [
            "I",
            ACT,
            "Landroid/content/Context;",
            "Landroid/content/SharedPreferences;",
            "Landroid/content/SharedPreferences$Editor;",
            "Ljava/lang/String;",
            OWNER,
            "V",
            "Z",
            "getSharedPreferences",
            "edit",
            "putBoolean",
            "getBoolean",
            "commit",
            "apply",
            "clear",
        ];
        let methods: &[(u32, u32, &[u16])] = &[
            (2, 3, &[5, 0]),
            (3, 4, &[]),
            (4, 4, &[5, 8]),
            (3, 8, &[5, 8]),
            (4, 8, &[]),
            (4, 7, &[]),
            (4, 4, &[]),
        ];
        let mut b = vec![0; 512];
        let put = |b: &mut Vec<u8>, at: usize, v: u32| {
            b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        };
        for (at, v) in [
            (56, strings.len() as u32),
            (60, 112),
            (64, 9),
            (68, 176),
            (72, methods.len() as u32),
            (76, 212),
            (88, methods.len() as u32),
            (92, 296),
            (96, 1),
            (100, 352),
            (352, 6),
            (360, 1),
            (376, 384),
        ] {
            put(&mut b, at, v);
        }
        for (i, s) in strings.iter().enumerate() {
            let pos = b.len() as u32;
            put(&mut b, 112 + i * 4, pos);
            if i < 9 {
                put(&mut b, 176 + i * 4, i as u32);
            }
            b.push(s.len() as u8);
            b.extend(s.bytes());
            b.push(0);
        }
        let mut code = HashMap::new();
        for (i, &(owner, ret, params)) in methods.iter().enumerate() {
            put(&mut b, 296 + i * 8, owner | ((i as u32) << 16));
            put(&mut b, 300 + i * 8, 9 + i as u32);
            put(&mut b, 216 + i * 12, ret);
            if !params.is_empty() {
                let list = 388 + i * 8;
                put(&mut b, 220 + i * 12, list as u32);
                put(&mut b, list, 2);
                put(
                    &mut b,
                    list + 4,
                    params[0] as u32 | ((params[1] as u32) << 16),
                );
            }
            let at = b.len().next_multiple_of(4);
            code.insert((OWNER.into(), strings[9 + i].into()), at);
            b.resize(at + 16, 0);
            let count = 1 + params.len() as u32;
            put(&mut b, at, count | (count << 16));
            put(&mut b, at + 4, count);
            put(&mut b, at + 12, if ret == 7 { 4 } else { 5 });
            let op = if i == 0 { 0x6e } else { 0x72 };
            let regs = if count == 3 { 0x210 } else { 0 };
            for word in [op | ((count as u16) << 12), i as u16, regs] {
                b.extend(word.to_le_bytes());
            }
            match ret {
                7 => b.extend([0xe, 0]),
                8 => b.extend([0xa, 0, 0xf, 0]),
                _ => b.extend([0xc, 0, 0x11, 0]),
            }
        }
        let dexes = [Dex(crate::Storage::Heap(b))];
        let mut app = App::load(&dexes, OWNER.into()).unwrap();
        app.code = code;
        (app, dexes)
    }

    #[test]
    fn named_preferences_snapshot_isolates_each_restore_and_preserves_aliases() {
        let (mut app, dexes) = named_fixture();
        let call = |app: &mut App, name: &str, args: &[Reg]| {
            app.exec(&dexes, OWNER, name, args, 0, &mut 20, None)
                .unwrap()
        };
        let open = |app: &mut App| {
            call(
                app,
                "getSharedPreferences",
                &[Reg::This, Reg::Text("alpha".into()), Reg::Int(0)],
            )
        };
        let prefs = open(&mut app);
        let editor = call(&mut app, "edit", std::slice::from_ref(&prefs));
        let put = |app: &mut App, editor: &Reg, key: &str, value| {
            call(
                app,
                "putBoolean",
                &[editor.clone(), Reg::Text(key.into()), Reg::Int(value)],
            );
        };
        let read = |app: &mut App, prefs: &Reg, key: &str| {
            matches!(
                call(
                    app,
                    "getBoolean",
                    &[prefs.clone(), Reg::Text(key.into()), Reg::Int(0)]
                ),
                Reg::Int(1)
            )
        };
        put(&mut app, &editor, "published", 1);
        call(&mut app, "commit", std::slice::from_ref(&editor));
        put(&mut app, &editor, "pending", 1);
        let mut caller = app.clone();
        caller.objects.insert(1, editor.clone());
        app.objects.insert(
            2,
            radio_object(OWNER, HashMap::from([(0, editor.clone()), (1, prefs)])),
        );
        caller.objects.insert(2, app.objects[&2].clone());
        let saved = device::clone_activities(&app, &Some((caller, Images::new(), 42)));
        put(&mut app, &editor, "published", 0);
        call(&mut app, "commit", &[editor]);

        for _ in 0..2 {
            let (mut active, caller) = device::clone_activities(&saved.0, &saved.1);
            let (mut caller, _, _) = caller.unwrap();
            let (Reg::Object(child), Reg::Object(parent)) =
                (&active.objects[&2], &caller.objects[&2])
            else {
                panic!("missing shared object");
            };
            assert!(Rc::ptr_eq(child, parent));
            assert!(Rc::ptr_eq(&active.preferences, &caller.preferences));
            assert!(!child.borrow().fields.contains_key(&3));
            child.borrow_mut().fields.insert(3, Reg::Nil);
            let prefs = object_field(&active.objects[&2], 1).unwrap();
            let nested = object_field(&active.objects[&2], 0).unwrap();
            assert!(read(&mut active, &prefs, "published"));
            assert!(!read(&mut active, &prefs, "pending"));
            put(&mut active, &nested, "published", 0);
            let alias = caller.objects[&1].clone();
            call(&mut caller, "commit", &[alias]);
            let reopened = open(&mut caller);
            for store in [prefs, reopened, open(&mut active)] {
                assert!(read(&mut active, &store, "pending"));
                assert!(!read(&mut active, &store, "published"));
            }
            put(&mut active, &nested, "pending", 0);
        }
    }

    #[test]
    fn named_preferences_publish_only_to_the_selected_store() {
        let (mut app, dexes) = named_fixture();
        let mut call =
            |name: &str, args: &[Reg]| app.exec(&dexes, OWNER, name, args, 0, &mut 20, None);
        let open = "getSharedPreferences";
        let a = [Reg::This, Reg::Text("alpha".into()), Reg::Int(0)];
        let prefs = call(open, &a).unwrap();
        let editor = call("edit", std::slice::from_ref(&prefs)).unwrap();
        let key = Reg::Text("flag".into());
        let chained = call("putBoolean", &[editor.clone(), key.clone(), Reg::Int(1)]).unwrap();
        let read = |p| [p, key.clone(), Reg::Int(0)];
        assert!(matches!(
            call("getBoolean", &read(prefs.clone())),
            Some(Reg::Int(0))
        ));
        assert!(matches!(call("commit", &[chained]), Some(Reg::Int(1))));
        let again = call(open, &[Reg::Context, a[1].clone(), Reg::Int(0)]).unwrap();
        assert!(matches!(
            call("getBoolean", &read(again)),
            Some(Reg::Int(1))
        ));
        let other = call(open, &[Reg::This, Reg::Text("beta".into()), Reg::Int(0)]).unwrap();
        assert!(matches!(
            call("getBoolean", &read(other)),
            Some(Reg::Int(0))
        ));
        call("putBoolean", &[editor.clone(), key.clone(), Reg::Int(0)]).unwrap();
        call("apply", &[editor]).unwrap();
        assert!(matches!(
            call("getBoolean", &[prefs, key, Reg::Int(1)]),
            Some(Reg::Int(0))
        ));
    }

    #[test]
    fn named_preferences_reject_invalid_calls() {
        let (mut app, dexes) = named_fixture();
        let mut call =
            |name: &str, args: &[Reg]| app.exec(&dexes, OWNER, name, args, 0, &mut 20, None);
        let open = "getSharedPreferences";
        let name = Reg::Text("example".into());
        for args in [
            [Reg::Nil, name.clone(), Reg::Int(0)],
            [Reg::This, Reg::Nil, Reg::Int(0)],
            [Reg::Context, Reg::Text("a/b".into()), Reg::Int(0)],
            [Reg::This, name.clone(), Reg::Int(1)],
            [Reg::This, name.clone(), Reg::Nil],
        ] {
            assert!(call(open, &args).is_none());
        }
        let prefs = call(open, &[Reg::This, name.clone(), Reg::Int(0)]).unwrap();
        let editor = call("edit", std::slice::from_ref(&prefs)).unwrap();
        assert!(call("clear", std::slice::from_ref(&editor)).is_none());
        assert!(call("putBoolean", &[editor, name.clone(), Reg::Int(2)]).is_none());
        assert!(call("commit", &[prefs]).is_none());
        let wrong = radio_object(OWNER, HashMap::new());
        assert!(call("getBoolean", &[wrong, name, Reg::Int(0)]).is_none());
    }

    // Synthetic method reference: SharedPreferences.getLong(String, long): long.
    fn pref_long(default: Reg, invoke: u16, registers: u16) -> Option<Reg> {
        let prefs = "Landroid/content/SharedPreferences;";
        let strings = ["J", ACT, prefs, "Ljava/lang/String;", OWNER, "getLong"];
        let mut bytes = vec![0u8; 236];
        for (at, value) in [
            (56, 6u32),
            (60, 112), // strings
            (64, 5),
            (68, 136), // types
            (72, 1),
            (76, 156),
            (164, 176), // proto returning type 0
            (88, 1),
            (92, 168),
            (168, 2),
            (172, 5), // method
            (176, 2),
            (180, 3), // parameter types 3, 0
            (96, 1),
            (100, 184),
            (184, 4),
            (192, 1),
            (208, 216), // class
            (220, 4 | (4 << 16)),
            (224, 4),
            (232, 5), // code header
        ] {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        for word in [invoke, 0, registers, 0x000b, 0x0010] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for (i, text) in strings.iter().enumerate() {
            let at = 112 + 4 * i;
            let offset = bytes.len() as u32;
            bytes[at..at + 4].copy_from_slice(&offset.to_le_bytes());
            if i < 5 {
                bytes[136 + 4 * i] = i as u8;
            }
            bytes.push(text.len() as u8);
            bytes.extend_from_slice(text.as_bytes());
            bytes.push(0);
        }
        let dexes = [Dex(crate::Storage::Heap(bytes))];
        let mut app = App::load(&dexes, OWNER.into())?;
        let desc = "read(Landroid/content/SharedPreferences;Ljava/lang/String;J)J";
        app.code.insert((OWNER.into(), desc.into()), 220);
        let args = [
            radio_object(prefs, HashMap::new()),
            Reg::Text("key".into()),
            default,
            Reg::Nil,
        ];
        app.exec(&dexes, OWNER, desc, &args, 0, &mut 10, None)
    }

    #[test]
    fn pref_long_preserves_wide_default() {
        for value in [0x00dc_6acf_ac00, i64::MIN, -1, i64::MAX] {
            assert!(
                matches!(pref_long(Reg::Wide(value), 0x4072, 0x3210), Some(Reg::Wide(v)) if v == value)
            );
        }
    }

    #[test]
    fn pref_long_rejects_invalid_arguments() {
        assert!(pref_long(Reg::Int(1), 0x4072, 0x3210).is_none());
        assert!(pref_long(Reg::Wide(1), 0x3072, 0x0210).is_none());
        assert!(pref_long(Reg::Wide(1), 0x4072, 0x1210).is_none());
    }

    #[test]
    fn const_wide_high16() {
        assert!(matches!(
            execute_getter("D", &[0], &[0x19, 0xc004, 0x10]),
            Some(Reg::Wide(bits)) if bits as u64 == (-2.5f64).to_bits()
        ));
    }

    #[test]
    fn const_wide_signed_literals() {
        for (words, expected) in [
            (&[0x16, 0x8001, 0x10][..], -32767i64),
            (&[0x17, 0x1234, 0x8000, 0x10], -0x7fff_edcc),
            (
                &[0x18, 0x3210, 0x7654, 0xba98, 0xfedc, 0x10],
                0xfedc_ba98_7654_3210u64 as i64,
            ),
        ] {
            assert!(
                matches!(execute_getter("J", &[0], words), Some(Reg::Wide(v)) if v == expected)
            );
        }
    }

    #[test]
    fn const_wide_requires_register_pair() {
        for (op, width) in [(0x16, 2), (0x17, 3), (0x18, 5), (0x19, 2)] {
            let mut words = vec![0; width];
            words[0] = 0x100 | op;
            words.push(0x110);
            assert!(execute_getter("J", &[0], &words).is_none());
        }
    }

    #[test]
    fn const_wide_rejects_truncated_literals() {
        for (op, width) in [(0x16, 2), (0x17, 3), (0x18, 5), (0x19, 2)] {
            let words = [op, 1, 2, 3];
            for len in 1..width {
                assert!(execute_getter("J", &[0], &words[..len]).is_none());
            }
        }
    }

    #[test]
    fn object_instance_int_fields() {
        let obj = radio_object(OWNER, HashMap::new());
        let get = [0x1052, 0, 0x0f];
        let put = [0x7012, 0x1059, 0, 0x0e];
        let run = |words: &[u16]| execute_field("I", &[], words, Some(obj.clone()));
        assert!(matches!(run(&get), Some(Reg::Int(0))));
        assert!(run(&put).is_some());
        assert!(matches!(run(&get), Some(Reg::Int(7))));
        assert!(execute_field("Z", &[], &put, Some(obj.clone())).is_none());
        let other = radio_object(OWNER, HashMap::new());
        assert!(matches!(
            execute_field("I", &[], &get, Some(other)),
            Some(Reg::Int(0))
        ));
        assert!(run(&[0x0012, 0x1059, 0, 0x0e]).is_some());
        assert!(matches!(run(&get), Some(Reg::Int(0))));
        assert!(run(&[0x1059, 0, 0x0e]).is_none());
        assert!(run(&[0x1012, 0x105c, 0, 0x0e]).is_none());
        assert!(execute_field("I", &[], &put, Some(radio_object(ACT, HashMap::new()))).is_none());
    }

    #[test]
    fn instance_reference_zero_is_null() {
        let ops = [0x0012, 0x105b, 0, 0x1054, 0, 0x11];
        for receiver in [Reg::This, radio_object(OWNER, HashMap::new())] {
            let run = |ty, words: &[u16]| execute_field(ty, &[], words, Some(receiver.clone()));
            assert!(matches!(run(ACT, &ops), Some(Reg::Nil)));
            assert!(run("I", &ops).is_none());
            assert!(run(ACT, &[0x1012, 0x105b, 0, 0x0e]).is_none());
        }
    }

    #[test]
    fn activity_float_fields() {
        let ops = [0x15, 0x3f80, 0x1059, 0, 0x12, 0x1052, 0, 0x0f];
        assert!(
            matches!(execute_getter("F", &[], &ops), Some(Reg::Float(v)) if v == 1f32.to_bits())
        );
        assert!(execute_getter("D", &[], &ops).is_none());
    }

    #[test]
    fn activity_wide_fields() {
        let ops = [0x16, 123, 0x205a, 0, 0x16, 0, 0x2053, 0, 0x10];
        assert!(matches!(
            execute_getter("J", &[], &ops),
            Some(Reg::Wide(123))
        ));
        assert!(matches!(
            execute_getter("D", &[], &[0x2053, 0, 0x10]),
            Some(Reg::Wide(0))
        ));
        assert!(execute_getter("F", &[], &ops).is_none());
        assert!(execute_getter("J", &[], &[0x205a, 0, 0x10]).is_none());
    }

    #[test]
    fn dex_string_units() {
        fn decode(n: u8, s: &[u8]) -> Option<String> {
            let mut bytes = vec![0u8; 68];
            bytes[56] = 1;
            bytes[60] = 64;
            bytes[64] = 68;
            bytes.push(n);
            bytes.extend_from_slice(s);
            Dex(crate::Storage::Heap(bytes))
                .string(0)
                .map(str::to_owned)
        }
        assert_eq!(decode(1, "…\0".as_bytes()).as_deref(), Some("…"));
        assert_eq!(decode(2, "¢a\0".as_bytes()).as_deref(), Some("¢a"));
        assert!(decode(2, "😀\0".as_bytes()).is_none());
        assert!(decode(3, "…\0".as_bytes()).is_none());
        assert!(decode(3, b"a\0b\0").is_none());
        assert!(decode(1, b"a").is_none());
    }

    #[test]
    fn string_is_empty_checks_receiver() {
        let mut bytes = vec![0u8; 246];
        for (at, value) in [
            (56, 5u32),
            (60, 112),
            (64, 4),
            (68, 136),
            (72, 1),
            (76, 156),
            (88, 1),
            (92, 168),
            (96, 1),
            (100, 176),
            (168, 2),
            (172, 4),
            (176, 3),
            (184, 1),
            (200, 216),
            (220, 1 | (1 << 16)),
            (224, 1),
            (232, 5),
        ] {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (i, s) in ["Z", ACT, "Ljava/lang/String;", OWNER, "isEmpty"]
            .iter()
            .enumerate()
        {
            let at = 112 + 4 * i;
            let offset = bytes.len() as u32;
            bytes[at..at + 4].copy_from_slice(&offset.to_le_bytes());
            if i < 4 {
                bytes[136 + 4 * i] = i as u8;
            }
            bytes.push(s.len() as u8);
            bytes.extend_from_slice(s.as_bytes());
            bytes.push(0);
        }
        bytes[236..246].copy_from_slice(&[0x6e, 0x10, 0, 0, 0, 0, 0x0a, 0, 0x0f, 0]);
        let dexes = [Dex(crate::Storage::Heap(bytes))];
        let mut app = App::load(&dexes, OWNER.into()).unwrap();
        let desc = "empty(Ljava/lang/String;)Z";
        app.code.insert((OWNER.into(), desc.into()), 220);
        let mut run = |r| app.exec(&dexes, OWNER, desc, &[r], 0, &mut 10, None);
        assert!(matches!(run(Reg::Text(String::new())), Some(Reg::Int(1))));
        assert!(matches!(run(Reg::Text("…".into())), Some(Reg::Int(0))));
        assert!(run(Reg::Nil).is_none());
    }

    #[test]
    fn find_view_zero_returns_null_before_inflation() {
        // Synthetic Activity with a single method reference: findViewById(I)View.
        let mut bytes = vec![0u8; 246];
        for (at, value) in [
            (56, 5u32),
            (60, 112),
            (64, 4),
            (68, 136),
            (72, 1),
            (76, 156),
            (88, 1),
            (92, 168),
            (96, 1),
            (100, 176),
            (160, 2),
            (164, 208),
            (168, 3),
            (172, 4),
            (176, 3),
            (184, 1),
            (200, 216),
            (208, 1),
        ] {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (i, s) in ["I", ACT, OBJECT, OWNER, "findViewById"].iter().enumerate() {
            let at = 112 + 4 * i;
            let offset = bytes.len() as u32;
            bytes[at..at + 4].copy_from_slice(&offset.to_le_bytes());
            if i < 4 {
                bytes[136 + 4 * i] = i as u8;
            }
            bytes.push(s.len() as u8);
            bytes.extend_from_slice(s.as_bytes());
            bytes.push(0);
        }
        let words = [0x206eu16, 0, 0x10, 0x0c, 0x11];
        bytes[220] = 2;
        bytes[222] = 2;
        bytes[224] = 2;
        bytes[232] = words.len() as u8;
        for (slot, word) in bytes[236..246].as_chunks_mut::<2>().0.iter_mut().zip(words) {
            slot.copy_from_slice(&word.to_le_bytes());
        }
        let dexes = [Dex(crate::Storage::Heap(bytes))];
        let mut app = App::load(&dexes, OWNER.into()).unwrap();
        app.layout = Some(1);
        let desc = "lookup(I)Landroid/view/View;";
        app.code.insert((OWNER.into(), desc.into()), 220);
        let mut lookup = |id| {
            app.exec(
                &dexes,
                OWNER,
                desc,
                &[Reg::This, Reg::Int(id)],
                0,
                &mut 10,
                None,
            )
        };
        assert!(matches!(lookup(7), Some(Reg::Pending(7))));
        assert!(matches!(lookup(0), Some(Reg::Nil)));
    }

    fn xml_view(name: &str, id: u32, children: Vec<Node>) -> Node {
        Node {
            name: name.into(),
            attrs: HashMap::from([("id".into(), Value::Ref(id))]),
            children,
        }
    }

    #[test]
    fn manifest_theme_matches_destination_before_application() {
        let mut activity = xml_view("activity", 1, vec![]);
        activity
            .attrs
            .insert("name".into(), Value::Text(".Second".into()));
        activity.attrs.insert("theme".into(), Value::Ref(2));
        let mut app = xml_view("application", 2, vec![activity]);
        app.attrs.insert("theme".into(), Value::Ref(1));
        let mut manifest = xml_view("manifest", 3, vec![app]);
        manifest
            .attrs
            .insert("package".into(), Value::Text("org.test".into()));
        assert_eq!(manifest_theme(&manifest, "Lorg/test/Second;"), Some(2));
        assert_eq!(manifest_theme(&manifest, "Lorg/test/First;"), Some(1));
    }

    #[test]
    fn coordinator_sources_reject_hidden_pagers() {
        let mut root = xml_view(
            "android.support.design.widget.CoordinatorLayout",
            1,
            vec![xml_view("include", 2, vec![])],
        );
        let mut inner = xml_view(
            "LinearLayout",
            3,
            vec![xml_view(
                "android.support.v7.widget.RecyclerView",
                4,
                vec![],
            )],
        );
        assert!(coordinator_sources_ready(&root, &inner));
        root.children.push(xml_view(layout::PAGER_TAG, 5, vec![]));
        let sibling = coordinator_sources_ready(&root, &inner);
        inner.children.push(root.children.pop().unwrap());
        let projected = coordinator_sources_ready(&root, &inner);
        assert_eq!((sibling, projected), (false, false));
    }
    #[test]
    fn deferred_linear_layout_requires_unique_literal_id() {
        let ty = "Landroid/widget/LinearLayout;";
        for tag in ["LinearLayout", "android.widget.LinearLayout"] {
            let mut root = xml_view(
                "RelativeLayout",
                1,
                vec![
                    xml_view(layout::PAGER_TAG, 2, vec![]),
                    xml_view(tag, 7, vec![]),
                    xml_view("Button", 8, vec![]),
                ],
            );
            assert!(unique_container(&root, 7, ty));
            assert!(!unique_container(&root, 9, ty));
            assert!(!unique_container(&root, 2, ty));
            for duplicate in [tag, "Button"] {
                root.children[0].children = vec![xml_view(duplicate, 7, vec![])];
                assert!(!unique_container(&root, 7, ty));
            }
        }
        for tag in ["custom.LinearLayout", "RadioGroup", "Button"] {
            assert!(!unique_container(&xml_view(tag, 7, vec![]), 7, ty));
        }
        assert!(!unique_container(
            &xml_view("LinearLayout", 0, vec![]),
            0,
            ty
        ));
    }

    #[test]
    fn deferred_button_requires_literal_button_not_normalized_kind() {
        let ty = "Landroid/widget/Button;";
        let mut root = xml_view(
            "RelativeLayout",
            1,
            vec![
                xml_view("Button", 7, vec![]),
                xml_view("android.widget.Button", 8, vec![]),
            ],
        );
        assert!(unique_container(&root, 7, ty));
        assert!(unique_container(&root, 8, ty));
        assert!(!unique_container(&root, 9, ty));
        for tag in ["ImageButton", "custom.Button", "CheckBox", "LinearLayout"] {
            assert!(!unique_container(&xml_view(tag, 7, vec![]), 7, ty));
        }
        root.children.push(xml_view("Button", 7, vec![]));
        assert!(!unique_container(&root, 7, ty));
    }

    #[test]
    fn deferred_view_pager_requires_unique_exact_xml_type() {
        let tag = "androidx.viewpager.widget.ViewPager";
        let ty = "Landroidx/viewpager/widget/ViewPager;";
        let root = xml_view("RelativeLayout", 1, vec![xml_view(tag, 7, vec![])]);
        assert!(unique_container(&root, 7, ty));
        assert!(!unique_container(&root, 8, ty));
        assert!(!unique_container(&xml_view(tag, 0, vec![]), 0, ty));
        assert!(!unique_container(&root, 7, SCROLL));
        for name in [
            "ViewPager",
            "custom.ViewPager",
            "android.support.v4.view.ViewPager",
            "ScrollView",
            "TextView",
        ] {
            assert!(!unique_container(&xml_view(name, 7, vec![]), 7, ty));
        }
        for name in [tag, "Button"] {
            let group = xml_view("FrameLayout", 8, vec![xml_view(name, 7, vec![])]);
            let root = xml_view("RelativeLayout", 1, vec![xml_view(tag, 7, vec![]), group]);
            assert!(!unique_container(&root, 7, ty));
        }
    }

    #[test]
    fn deferred_scroll_cast_accepts_unique_nested_id() {
        for name in ["ScrollView", "android.widget.ScrollView"] {
            let scroll = xml_view(name, 7, vec![]);
            let group = xml_view("FrameLayout", 2, vec![scroll]);
            let root = xml_view("LinearLayout", 1, vec![group]);
            assert!(unique_container(&root, 7, SCROLL));
        }
    }

    #[test]
    fn deferred_scroll_cast_rejects_wrong_type_or_missing_id() {
        let root = xml_view("ScrollView", 8, vec![]);
        assert!(!unique_container(&root, 7, SCROLL));
        for name in [
            "TextView",
            "WebView",
            "custom.ScrollView",
            "HorizontalScrollView",
        ] {
            let root = xml_view(name, 7, vec![xml_view("ScrollView", 8, vec![])]);
            assert!(!unique_container(&root, 7, SCROLL));
        }
    }

    #[test]
    fn deferred_scroll_cast_rejects_duplicate_ids_even_with_different_types() {
        for name in ["ScrollView", "TextView"] {
            let nested = xml_view("FrameLayout", 8, vec![xml_view(name, 7, vec![])]);
            let root = xml_view("ScrollView", 7, vec![nested]);
            assert!(!unique_container(&root, 7, SCROLL));
        }
    }

    #[test]
    fn check_cast_accepts_null_only_for_reference_types() {
        let cast = |target| execute_getter(ACT, &[], &[0x1054, 0, 0x1f, target, 0x11]);
        assert!(cast(2).is_none()); // long
        assert!(matches!(cast(3), Some(Reg::Nil))); // Activity
    }

    #[test]
    fn unassigned_activity_reference_is_null() {
        assert!(matches!(
            getter("Ljava/lang/Class;", &[], 0x1054, 0x11),
            Some(Reg::Nil)
        ));
        assert!(getter("J", &[], 0x1054, 0x11).is_none());
    }

    const HELPER: &str = "Ltest/StaticCache;";

    fn static_fixture(class: u8, flags: u8, fields: &[(u8, u8, u8)], words: &[u16]) -> Dex {
        let mut bytes = vec![0u8; 272];
        for (at, value) in [
            (56, 5u32),
            (60, 112),
            (64, 3),
            (68, 216),
            (80, fields.len() as u32),
            (84, 228),
            (96, 1),
            (100, 140),
            (220, 1),
            (224, 2),
            (140, class as u32),
            (164, 172),
        ] {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        if flags != 0 {
            bytes[172..178].copy_from_slice(&[1, 0, 0, 0, 0, flags]);
        }
        for (i, &(owner, ty, name)) in fields.iter().enumerate() {
            let at = 228 + 8 * i;
            bytes[at] = owner;
            bytes[at + 2] = ty;
            bytes[at + 4] = name;
        }
        bytes[180] = 2;
        bytes[182] = 1;
        bytes[192] = words.len() as u8;
        for (i, word) in words.iter().enumerate() {
            let at = 196 + 2 * i;
            bytes[at..at + 2].copy_from_slice(&word.to_le_bytes());
        }
        for (i, text) in [ACT, OWNER, HELPER, "cached", "other"].iter().enumerate() {
            let at = 112 + 4 * i;
            let offset = bytes.len() as u32;
            bytes[at..at + 4].copy_from_slice(&offset.to_le_bytes());
            bytes.push(text.len() as u8);
            bytes.extend_from_slice(text.as_bytes());
            bytes.push(0);
        }
        Dex(crate::Storage::Heap(bytes))
    }

    fn cross_dex_read(fields: &[(u8, u8, u8)], id: u16, same_field: bool) {
        let dexes = [
            static_fixture(1, 8, &[(1, 1, 3)], &[0x169, 0, 0x111]),
            static_fixture(2, 0, fields, &[0x62, id, 0x11]),
        ];
        let mut app = App::load(&dexes, OWNER.into()).unwrap();
        let obj = std::rc::Rc::new(std::cell::RefCell::new(Object {
            class: OWNER.into(),
            fields: HashMap::new(),
        }));
        let desc = format!("cache({OWNER}){OWNER}");
        let mut call = |class: &str, input| {
            app.code.insert((class.into(), desc.clone()), 180);
            app.exec(&dexes, class, &desc, &[input], 0, &mut 10, None)
        };
        assert!(matches!(
            call(OWNER, Reg::Object(obj.clone())),
            Some(Reg::Object(_))
        ));
        let result = call(HELPER, Reg::Nil);
        if same_field {
            assert!(
                matches!(result, Some(Reg::Object(saved)) if std::rc::Rc::ptr_eq(&obj, &saved))
            );
        } else {
            assert!(matches!(result, Some(Reg::Nil)));
        }
    }

    #[test]
    fn cross_dex_equal_index() {
        cross_dex_read(&[(1, 1, 3)], 0, true);
    }

    #[test]
    fn cross_dex_different_index() {
        cross_dex_read(&[(1, 0, 3), (1, 1, 3)], 1, true);
    }

    #[test]
    fn cross_dex_unrelated_fields_do_not_alias() {
        // Change exactly one of declaring class, type or name at the same index.
        for field in [(2, 1, 3), (1, 0, 3), (1, 1, 4)] {
            cross_dex_read(&[field], 0, false);
        }
    }

    #[test]
    fn helper_static_reference_round_trip() {
        // Both DEX files use field #0. A helper write must not alter the activity.
        let round_trip = |flags, value| {
            let dexes = [
                static_fixture(1, 8, &[(1, 1, 3)], &[0x62, 0, 0x11]),
                static_fixture(2, flags, &[(2, 2, 3)], &[0x169, 0, 0x62, 0, 0x11]),
            ];
            let mut app = App::load(&dexes, OWNER.into()).unwrap();
            let mut call = |class: &str, input| {
                let desc = format!("cache({class}){class}");
                app.code.insert((class.into(), desc.clone()), 180);
                app.exec(&dexes, class, &desc, &[input], 0, &mut 10, None)
            };
            let result = call(HELPER, value)?;
            assert!(matches!(call(OWNER, Reg::Nil), Some(Reg::Nil)));
            Some(result)
        };
        let obj = std::rc::Rc::new(std::cell::RefCell::new(Object {
            class: HELPER.into(),
            fields: HashMap::new(),
        }));
        assert!(matches!(round_trip(10, Reg::Object(obj.clone())),
            Some(Reg::Object(saved)) if std::rc::Rc::ptr_eq(&obj, &saved)));
        assert!(round_trip(26, Reg::Object(obj.clone())).is_none()); // final
        assert!(round_trip(2, Reg::Object(obj)).is_none()); // not static
        assert!(round_trip(10, Reg::Int(7)).is_none());
    }

    // Minimal DEX tables and a getter for a static or instance field.
    fn getter(ty: &str, values: &[u8], op: u16, ret: u16) -> Option<Reg> {
        execute_getter(ty, values, &[op, 0, ret])
    }

    fn execute_getter(ty: &str, values: &[u8], words: &[u16]) -> Option<Reg> {
        execute_field(ty, values, words, None)
    }

    fn execute_field(ty: &str, values: &[u8], words: &[u16], receiver: Option<Reg>) -> Option<Reg> {
        field_fixture(ty, values, words, receiver, None)
    }

    const DOTS: &str = "[Landroid/widget/TextView;";

    fn field_fixture(
        ty: &str,
        values: &[u8],
        words: &[u16],
        receiver: Option<Reg>,
        view: Option<Reg>,
    ) -> Option<Reg> {
        let scalar = if matches!(ty, "I" | "Z") || ty.starts_with('[') {
            ty
        } else {
            "D"
        };
        let types = [scalar, "F", "J", ACT, "Ljava/lang/Class;", OWNER];
        let mut bytes = vec![0u8; 200];
        for (at, value) in [
            (56, 6u32),
            (60, 112),
            (64, 6),
            (68, 136),
            (80, 1),
            (84, 160),
            (96, 1),
            (100, 168),
            (168, 5),
            (176, 3),
        ] {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes[160] = 5;
        bytes[162] = types.iter().position(|s| *s == ty)? as u8;
        for (i, s) in types.iter().enumerate() {
            let at = 112 + 4 * i;
            let offset = bytes.len() as u32;
            bytes[at..at + 4].copy_from_slice(&offset.to_le_bytes());
            bytes[136 + 4 * i] = i as u8;
            bytes.push(s.len() as u8);
            bytes.extend_from_slice(s.as_bytes());
            bytes.push(0);
        }
        let data = bytes.len() as u32;
        bytes[192..196].copy_from_slice(&data.to_le_bytes());
        let wide_instance = words.contains(&0x205a) || words.contains(&0x2053);
        let instance = receiver.is_some()
            || wide_instance
            || words.first() == Some(&0x1054)
            || words.contains(&0x1059);
        if instance {
            bytes.extend_from_slice(&[0, 1, 0, 0, 0, 1]);
        } else {
            bytes.extend_from_slice(&[1, 0, 0, 0, 0, 8]);
        }
        let code = bytes.len().next_multiple_of(4);
        bytes.resize(code + 16, 0);
        bytes[code] = if ty.starts_with('[') {
            6
        } else if wide_instance {
            3
        } else {
            2
        };
        bytes[code + 2] = u8::from(instance) + u8::from(view.is_some());
        bytes[code + 12] = u8::try_from(words.len()).unwrap();
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        let offset = bytes.len() as u32;
        if !instance {
            bytes[196..200].copy_from_slice(&offset.to_le_bytes());
        }
        bytes.extend_from_slice(values);
        let dexes = [Dex(crate::Storage::Heap(bytes))];
        let mut app = App::load(&dexes, OWNER.into())?;
        let desc = if words.last() == Some(&0x0e) {
            "<init>()V".to_owned()
        } else {
            format!("get(){ty}")
        };
        app.code.insert((OWNER.into(), desc.clone()), code);
        let mut input = Vec::new();
        if let Some(view) = view {
            for kind in ["TextView", "Button"] {
                app.widgets.push(Widget {
                    kind: kind.into(),
                    rect: [0; 4],
                    text: String::new(),
                    id: 0,
                    size: 14.,
                    color: 0,
                    background: None,
                    src: None,
                    vector: None,
                    click: None,
                });
            }
            input.push(view);
        }
        if instance {
            input.push(receiver.unwrap_or(Reg::This));
        }
        let args = &input;
        let mut fuel = if ty.starts_with('[') { 20 } else { 10 };
        app.exec(&dexes, OWNER, &desc, args, 0, &mut fuel, None)
    }

    #[test]
    fn text_view_array_retains_field_alias() {
        let words = [
            0x2012, 0x23, 0, 0x505b, 0, // dots = new TextView[2]
            0x0307, 0x1212, 0x44d, 0x0203, // alias[1] = v4
            0x5354, 0, 0x346, 0x0203, 0x311, // v3 = dots[1]
        ];
        for receiver in [Reg::This, radio_object(OWNER, HashMap::new())] {
            assert!(matches!(
                field_fixture(DOTS, &[], &words, Some(receiver), Some(Reg::View(0))),
                Some(Reg::View(0))
            ));
        }
    }

    #[test]
    fn text_view_array_checks_types_bounds_and_nulls() {
        let run = |code: &[u16], view| field_fixture(DOTS, &[], code, Some(Reg::This), Some(view));
        let roundtrip = [0x1012, 0x23, 0, 0x112, 0x44d, 0x100, 0x46, 0x100, 0x11];
        for view in [
            Reg::View(1),
            Reg::View(2),
            Reg::This,
            Reg::Int(1),
            Reg::Pending(1),
        ] {
            assert!(run(&roundtrip, view).is_none());
        }
        for view in [Reg::Nil, Reg::Int(0)] {
            assert!(matches!(run(&roundtrip, view), Some(Reg::Nil)));
        }
        assert!(matches!(
            run(&[0x1012, 0x23, 0, 0x112, 0x46, 0x100, 0x11], Reg::Nil),
            Some(Reg::Nil)
        ));
        assert!(matches!(
            run(&[0x2012, 0x23, 0, 0x21, 0xf], Reg::Nil),
            Some(Reg::Int(2))
        ));
        for index in [0xf112, 0x1112] {
            for op in [0x44d, 0x46] {
                assert!(run(&[0x1012, 0x23, 0, index, op, 0x100, 0x11], Reg::View(0)).is_none());
            }
        }
        for code in [
            &[0xf012, 0x23, 0, 0x11][..],
            &[0x13, 4097, 0x23, 0, 0x11],
            &[0x1012, 0x23, 0, 0x112, 0x44, 0x100, 0xf],
            &[0x1012, 0x23, 0, 0x46, 0x400, 0x11],
            &[0x1012, 0x23, 0, 0x46],
        ] {
            assert!(run(code, Reg::View(0)).is_none());
        }
        for ty in [
            "[Ljava/lang/Object;",
            "[[Landroid/widget/TextView;",
            "[Landroid/widget/Button;",
        ] {
            assert!(execute_field(ty, &[], &[0x1012, 0x23, 0, 0x11], Some(Reg::This)).is_none());
        }
        assert!(execute_field("[I", &[], &roundtrip, Some(Reg::This)).is_none());
        let array = Reg::TextViewArray(Rc::new(RefCell::new(vec![])));
        assert!(
            field_fixture("[I", &[], &[0x545b, 0, 0xe], Some(Reg::This), Some(array)).is_none()
        );
    }

    #[test]
    fn text_view_array_snapshot_preserves_aliases_without_sharing_slots() {
        let (mut app, _) = named_fixture();
        let slots = Rc::new(RefCell::new(vec![Some(TextSlot::Painted(0))]));
        app.objects.insert(0, Reg::TextViewArray(slots.clone()));
        let mut caller = app.clone();
        caller.objects.insert(
            0,
            radio_object(
                OWNER,
                HashMap::from([(1, Reg::TextViewArray(slots.clone()))]),
            ),
        );
        let saved = device::clone_activities(&app, &Some((caller, Images::new(), 1)));
        slots.borrow_mut()[0] = None;
        for _ in 0..2 {
            let (active, caller) = device::clone_activities(&saved.0, &saved.1);
            let Reg::TextViewArray(a) = &active.objects[&0] else {
                panic!()
            };
            let Reg::Object(obj) = &caller.as_ref().unwrap().0.objects[&0] else {
                panic!()
            };
            let Reg::TextViewArray(b) = &obj.borrow().fields[&1] else {
                panic!()
            };
            assert!(Rc::ptr_eq(a, b));
            assert_eq!(a.borrow()[0], Some(TextSlot::Painted(0)));
            b.borrow_mut()[0] = None;
        }
    }

    #[test]
    fn int_array_filled_layouts_roundtrip() {
        // Nonconsecutive source registers, then overwrite the result register.
        let words = [
            0x414, 0x9a, 0x7f0c, 0x14, 0x9b, 0x7f0c, 0x114, 0x98, 0x7f0c, 0x214, 0x99, 0x7f0c,
            0x4024, 0, 0x0421, 0x40c, 0x545b, 0, 0x2412, 0x5354, 0, 0x44, 0x0403, 0xf,
        ];
        for receiver in [Reg::This, radio_object(OWNER, HashMap::new())] {
            assert!(matches!(
                execute_field("[I", &[], &words, Some(receiver)),
                Some(Reg::Int(0x7f0c009a))
            ));
        }
    }

    #[test]
    fn int_array_payload_updates_field_alias() {
        let mut words = [
            0x2212, 0x2223, 0, 0x525b, 0, 0x226, 9, 0, 0x5154, 0, 0x1012, 0x44, 1, 0xf, 0x300, 4,
            2, 0, 0x9a, 0x7f0c, 0xfffe, 0xffff,
        ];
        let run = |code: &[u16]| execute_field("[I", &[], code, Some(Reg::This));
        assert!(matches!(run(&words), Some(Reg::Int(-2))));
        words[10] = 0x0012;
        assert!(matches!(run(&words), Some(Reg::Int(0x7f0c009a))));
        words[10] = 0x2012;
        assert!(run(&words).is_none());
        words[10] = 0x1012;
        for (index, bad) in [(6, 8), (6, 0xffff), (14, 0), (15, 2), (16, 3), (17, 1)] {
            let mut invalid = words;
            invalid[index] = bad;
            assert!(run(&invalid).is_none());
        }
        assert!(run(&words[..21]).is_none());
        assert!(matches!(
            run(&[0x2212, 0x2223, 0, 0x2021, 0xf]),
            Some(Reg::Int(2))
        ));
    }

    #[test]
    fn int_array_snapshot_detaches_shared_fields() {
        let (mut app, _) = named_fixture();
        let data = Rc::new(RefCell::new(vec![17]));
        app.objects.insert(0, Reg::IntArray(data.clone()));
        let mut caller = app.clone();
        caller.objects.insert(
            0,
            radio_object(OWNER, HashMap::from([(1, Reg::IntArray(data.clone()))])),
        );
        let saved = device::clone_activities(&app, &Some((caller, Images::new(), 1)));
        data.borrow_mut()[0] = 18;
        for _ in 0..2 {
            let (active, caller) = device::clone_activities(&saved.0, &saved.1);
            let Reg::IntArray(a) = &active.objects[&0] else {
                panic!()
            };
            let Reg::Object(obj) = &caller.as_ref().unwrap().0.objects[&0] else {
                panic!()
            };
            let Reg::IntArray(b) = &obj.borrow().fields[&1] else {
                panic!()
            };
            assert!(Rc::ptr_eq(a, b));
            assert_eq!(a.borrow()[0], 17);
            b.borrow_mut()[0] = 19;
        }
    }

    #[test]
    fn int_array_rejects_invalid_operands_and_stale_results() {
        let run = |code: &[u16]| execute_field("[I", &[], code, Some(Reg::This));
        for code in [
            &[0xf012, 0x23, 0, 0x11][..],
            &[0x13, 4097, 0x23, 0, 0x11],
            &[0x1012, 0x23, 1, 0x11],
            &[0x1012, 0x6024, 0, 0, 0xc, 0x11],
            &[0x1024, 0, 5, 0xc, 0x11],
            &[0x1012, 0x1024, 0, 0, 0xa, 0x11],
            &[0x1012, 0x1024, 0, 0, 0x12, 0xc, 0x11],
        ] {
            assert!(run(code).is_none(), "{code:x?}");
        }
        assert!(matches!(
            run(&[0x1012, 0x2112, 0x225, 0, 0, 0xc, 0x21, 0xf]),
            Some(Reg::Int(2))
        ));
    }

    #[test]
    fn compact_float() {
        assert!(matches!(getter("F", &[1, 0x30, 0xc0, 0xbf], 0x60, 0x0f),
            Some(Reg::Float(bits)) if bits == (-1.5f32).to_bits()));
    }
    #[test]
    fn wide_constants() {
        assert!(matches!(
            getter("J", &[1, 6, 0x80], 0x61, 0x10),
            Some(Reg::Wide(-128))
        ));
        assert!(matches!(
            getter("J", &[1, 0xe6, 1, 2, 3, 4, 5, 6, 7, 8], 0x61, 0x10),
            Some(Reg::Wide(0x0807060504030201))
        ));
        assert!(matches!(getter("D", &[1, 0x31, 0x04, 0x40], 0x61, 0x10),
            Some(Reg::Wide(bits)) if bits as u64 == 2.5f64.to_bits()));
        assert!(matches!(getter("D", &[0], 0x61, 0x10), Some(Reg::Wide(0))));
        assert!(matches!(getter("F", &[0], 0x60, 0x0f), Some(Reg::Float(0))));
    }
    #[test]
    fn class_constant() {
        assert!(
            matches!(getter("Ljava/lang/Class;", &[1, 24, 5], 0x62, 0x11), Some(Reg::Class(name)) if name == OWNER)
        );
        assert!(getter("Ljava/lang/Class;", &[1, 24, 6], 0x62, 0x11).is_none());
    }

    #[test]
    fn invalid_constants_and_reads_fail_closed() {
        assert!(getter("F", &[1, 0x90, 1, 2, 3, 4, 5], 0x60, 0x0f).is_none());
        assert!(getter("D", &[1, 0xf1, 1], 0x61, 0x10).is_none());
        assert!(getter("J", &[1, 6, 1], 0x60, 0x0f).is_none());
        assert!(getter("J", &[1, 6, 1], 0x161, 0x10).is_none());
        assert!(getter("F", &[1, 6, 1], 0x61, 0x10).is_none());
    }
}
