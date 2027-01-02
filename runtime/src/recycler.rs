//! Host lowering for one straight-line support-v7 adapter pattern. Reject other bodies.
use super::*;
use std::rc::Rc;
const LINKED: &str = "Ljava/util/LinkedList;";
const ARRAY: &str = "Ljava/util/ArrayList;";
const INFLATER: &str = "Landroid/view/LayoutInflater;";
const BASE: &str = "Landroid/support/v7/widget/RecyclerView$Adapter;";
const HOLDER: &str = "Landroid/support/v7/widget/RecyclerView$ViewHolder;";

struct Bodies<'a> {
    dex: &'a Dex,
    owner: &'a str,
    methods: HashMap<String, usize>,
}
impl<'a> Bodies<'a> {
    fn load(d: &'a Dex, owner: &'a str, parent: &str) -> Option<Self> {
        let c = (0..d.u32(96)?).find_map(|i| {
            let c = d.row(96, 32, i)?;
            (d.ty(d.u32(c)?)? == owner).then_some(c)
        })?;
        if d.ty(d.u32(c + 8)?)? != parent || d.u32(c + 28)? != 0 {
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
        for n in counts {
            let mut idx = 0;
            for _ in 0..n {
                idx += d.leb(&mut p)?;
                let flags = d.leb(&mut p)?;
                let code = d.leb(&mut p)?;
                if flags & 8 == 0 && code != 0 && d.ty(d.u16(d.row(88, 8, idx)?)?)? == owner {
                    methods.insert(call_descriptor(d, idx)?, code);
                }
            }
        }
        Some(Self {
            dex: d,
            owner,
            methods,
        })
    }
    // ANY in the pattern is a pool index or a resource constant, checked below.
    fn body(&self, sig: &str, regs: usize, pattern: &[usize]) -> Option<Vec<usize>> {
        let c = *self.methods.get(sig)?;
        let d = self.dex;
        if d.u16(c)? != regs || d.u16(c + 6)? != 0 || d.u32(c + 12)? != pattern.len() {
            return None;
        }
        pattern
            .iter()
            .enumerate()
            .map(|(i, &want)| {
                let got = d.u16(c + 16 + i * 2)?;
                (want == ANY || got == want).then_some(got)
            })
            .collect()
    }
    fn field(&self, id: usize, ty: &str) -> Option<()> {
        let f = self.dex.row(80, 8, id)?;
        (self.dex.ty(self.dex.u16(f)?)? == self.owner && self.dex.ty(self.dex.u16(f + 2)?)? == ty)
            .then_some(())
    }
}
const ANY: usize = usize::MAX;
fn call(d: &Dex, id: usize, owner: &str, sig: &str) -> Option<()> {
    (d.ty(d.u16(d.row(88, 8, id)?)?)? == owner && call_descriptor(d, id)? == sig).then_some(())
}
#[derive(Clone)]
pub(super) struct Adapter {
    pub ty: String,
    items: Rc<crate::boot::Instance>,
    row: u32,
    text: u32,
    pub holder: String,
}
impl Adapter {
    pub fn items(&self) -> &Rc<crate::boot::Instance> {
        &self.items
    }
    pub fn bind(d: &Dex, owner: &str, items: Rc<crate::boot::Instance>) -> Option<Self> {
        let list = items.ty.as_str();
        if list != LINKED && list != ARRAY {
            return None;
        }
        let a = Bodies::load(d, owner, BASE)?;
        let init = a.body(
            &format!("<init>(Landroid/content/Context;{list})V"),
            3,
            &[
                0x1070, ANY, 0, 0x1071, ANY, 1, 0x10c, 0x15b, ANY, 0x25b, ANY, 0xe,
            ],
        )?;
        call(d, init[1], BASE, "<init>()V")?;
        call(
            d,
            init[4],
            INFLATER,
            "from(Landroid/content/Context;)Landroid/view/LayoutInflater;",
        )?;
        a.field(init[8], INFLATER)?;
        a.field(init[10], list)?;
        let count = a.body(
            "getItemCount()I",
            2,
            &[0x1054, init[10], 0x106e, ANY, 0, 0xa, 0xf],
        )?;
        call(d, count[3], list, "size()I")?;
        let bridge = a.body(
            &format!("onBindViewHolder({HOLDER}I)V"),
            3,
            &[0x11f, ANY, 0x306e, ANY, 0x210, 0xe],
        )?;
        let holder = d.ty(bridge[1])?;
        let bind_sig = format!("onBindViewHolder({holder}I)V");
        call(d, bridge[3], owner, &bind_sig)?;
        let bind = a.body(
            &bind_sig,
            4,
            &[
                0x1054, init[10], 0x206e, ANY, 0x30, 0x30c, 0x31f, ANY, 0x2254, ANY, 0x206e, ANY,
                0x32, 0xe,
            ],
        )?;
        call(d, bind[3], list, "get(I)Ljava/lang/Object;")?;
        if d.ty(bind[7])? != "Ljava/lang/String;" {
            return None;
        }
        call(d, bind[11], VIEW, "setText(Ljava/lang/CharSequence;)V")?;
        let create_sig = format!("onCreateViewHolder(Landroid/view/ViewGroup;I){holder}");
        let make = a.body(
            &format!("onCreateViewHolder(Landroid/view/ViewGroup;I){HOLDER}"),
            3,
            &[0x306e, ANY, 0x210, 0x10c, 0x111],
        )?;
        call(d, make[1], owner, &create_sig)?;
        let create = a.body(
            &create_sig,
            5,
            &[
                0x2454, init[8], 0x14, ANY, ANY, 0x112, 0x406e, ANY, 0x1304, 0x30c, 0x422,
                bridge[1], 0x4070, ANY, 0x2324, 0x411,
            ],
        )?;
        call(
            d,
            create[7],
            INFLATER,
            "inflate(ILandroid/view/ViewGroup;Z)Landroid/view/View;",
        )?;
        let ctor = format!("<init>({owner}{OBJECT}{owner})V");
        call(d, create[13], holder, &ctor)?;
        let h = Bodies::load(d, holder, HOLDER)?;
        h.field(bind[9], VIEW)?;
        let view = h.body(
            &ctor,
            4,
            &[
                0x15b, ANY, 0x2070, ANY, 0x20, 0x114, ANY, ANY, 0x206e, ANY, 0x12, 0x10c, 0x11f,
                ANY, 0x15b, bind[9], 0x35b, ANY, 0x206e, ANY, 2, 0xe,
            ],
        )?;
        h.field(view[1], owner)?;
        h.field(view[17], owner)?;
        call(d, view[3], HOLDER, "<init>(Landroid/view/View;)V")?;
        call(d, view[9], OBJECT, "findViewById(I)Landroid/view/View;")?;
        if d.ty(view[13])? != VIEW {
            return None;
        }
        call(
            d,
            view[19],
            OBJECT,
            "setOnClickListener(Landroid/view/View$OnClickListener;)V",
        )?;
        Some(Self {
            ty: owner.into(),
            items,
            row: (create[3] | create[4] << 16) as u32,
            text: (view[6] | view[7] << 16) as u32,
            holder: holder.into(),
        })
    }
    pub fn rows(&self, res: &Resources, z: &mut ZipArchive<File>) -> Option<Vec<Widget>> {
        let row = resources::xml(&entry(z, res.string(self.row)?)?)?;
        if row.name != "LinearLayout" || row.children.len() != 1 {
            return None;
        }
        let label = row.children.first()?;
        if label.name != "TextView" || label.attrs.get("id") != Some(&Value::Ref(self.text)) {
            return None;
        }
        let items = self.items.strings.try_borrow().ok()?;
        Some(
            items
                .iter()
                .enumerate()
                .map(|(i, text)| Widget {
                    kind: "TextView".into(),
                    id: self.text,
                    rect: [12, i * 48, W - 24, 47],
                    size: 18.,
                    color: 0xff192b40,
                    background: Some(if i % 2 == 0 { 0xfff0f4fa } else { 0xffffffff }),
                    text: text.clone(),
                    click: Some("row".into()),
                    src: None,
                    vector: None,
                })
                .collect(),
        )
    }
}
