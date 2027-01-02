//! API 31 straight-line no-arg constructor subset. Object is the host root.
use super::{Dex, File, Read, ZipArchive};
use std::collections::HashMap;
#[derive(Clone)]
pub struct Instance {
    pub ty: String,
    pub strings: std::cell::RefCell<Vec<String>>,
    fields: HashMap<String, usize>,
}
fn image(name: &str) -> Option<Dex> {
    let dir = std::path::PathBuf::from(std::env::var_os("PHONE_BOOT")?);
    let mut z = ZipArchive::new(File::open(dir.join(name)).ok()?).ok()?;
    let mut data = vec![];
    z.by_name("classes.dex")
        .ok()?
        .take(16777217)
        .read_to_end(&mut data)
        .ok()?;
    let d = Dex(super::Storage::Heap(data));
    (d.0.len() <= 16777216 && d.0.starts_with(b"dex\n039\0") && d.u32(32)? == d.0.len())
        .then_some(d)
}
fn methods(d: &Dex, def: usize) -> Option<(Option<usize>, usize)> {
    let mut p = d.u32(def + 24)?;
    let fields = d.leb(&mut p)? + d.leb(&mut p)?;
    let n = d.leb(&mut p)?;
    d.leb(&mut p)?;
    for _ in 0..fields {
        d.leb(&mut p)?;
        d.leb(&mut p)?;
    }
    let (mut idx, mut init, mut cl) = (0, None, None);
    for _ in 0..n {
        idx += d.leb(&mut p)?;
        d.leb(&mut p)?;
        let code = d.leb(&mut p)?;
        if let Some((_, m, "")) = d.method(idx) {
            match m {
                "<init>" => init = Some(code),
                "<clinit>" => cl = Some(code),
                _ => {}
            }
        }
    }
    Some((cl, init?))
}
pub fn construct(ty: &str) -> Option<Instance> {
    let jars = [image("core-oj.jar")?, image("core-libart.jar")?];
    let mut obj = Instance {
        ty: ty.into(),
        strings: Default::default(),
        fields: HashMap::new(),
    };
    let mut chain = vec![];
    let mut owner = ty;
    while owner != "Ljava/lang/Object;" {
        if !owner.starts_with("Ljava/util/") || chain.len() >= 16 {
            return None;
        }
        let (d, c) = jars.iter().find_map(|d| {
            (0..d.u32(96)?).find_map(|i| {
                let c = d.row(96, 32, i)?;
                (d.ty(d.u32(c)?)? == owner).then_some((d, c))
            })
        })?;
        if chain.is_empty() && d.u32(c + 4)? & 0x600 != 0 {
            return None;
        }
        let parent = d.ty(d.u32(c + 8)?)?;
        chain.push((d, owner, parent, methods(d, c)?));
        owner = parent;
    }
    for (d, owner, parent, (cl, init)) in chain.into_iter().rev() {
        let mut statics = HashMap::new();
        for (code, is_static) in cl.into_iter().map(|c| (c, true)).chain([(init, false)]) {
            let n = d.u16(code)?;
            if code == 0 || n > 16 || d.u16(code + 2)? != usize::from(!is_static) {
                return None;
            }
            let mut regs = vec![None; n];
            let mut pc = code + 16;
            let end = pc + 2 * d.u32(code + 12)?;
            d.0.get(pc..end)?;
            let mut called = is_static;
            loop {
                if pc >= end {
                    return None;
                }
                let ins = d.u16(pc)?;
                let op = ins & 255;
                let a = ins >> 8;
                let lo = a & 15;
                let hi = a >> 4;
                pc += 2;
                if !called && op != 0x70 {
                    return None;
                }
                match op {
                    0x70 if !called
                        && hi == 1
                        && d.u16(pc + 2)? == n - 1
                        && d.method(d.u16(pc)?)? == (parent, "<init>", "") =>
                    {
                        called = true;
                        pc += 4;
                    }
                    0x12 => *regs.get_mut(lo)? = Some((ins as i16 >> 12) as usize),
                    0x15 => {
                        *regs.get_mut(a)? = Some(d.u16(pc)? << 16);
                        pc += 2;
                    }
                    // Empty reference arrays need only an identity in this subset.
                    0x23 if *regs.get(hi)? == Some(0)
                        && d.ty(d.u16(pc)?)? == "[Ljava/lang/Object;" =>
                    {
                        *regs.get_mut(lo)? = Some(pc);
                        pc += 2;
                    }
                    0x69 if is_static => {
                        statics.insert(d.u16(pc)?, (*regs.get(a)?)?);
                        pc += 2;
                    }
                    0x62 => {
                        *regs.get_mut(a)? = Some(*statics.get(&d.u16(pc)?)?);
                        pc += 2;
                    }
                    0x59 | 0x5b | 0x5c if !is_static && hi == n - 1 => {
                        let f = d.row(80, 8, d.u16(pc)?)?;
                        if d.ty(d.u16(f)?)? != owner {
                            return None;
                        }
                        obj.fields.insert(
                            format!("{owner}{}", d.string(d.u32(f + 4)?)?),
                            (*regs.get(lo)?)?,
                        );
                        pc += 2;
                    }
                    0x0e if pc == end => break,
                    _ => return None,
                }
            }
            if std::env::var_os("PHONE_TRACE").is_some() {
                eprintln!("boot {owner} code={code:#x} static={is_static}");
            }
        }
    }
    Some(obj)
}
#[test]
#[ignore = "requires API 31 PHONE_BOOT"]
fn boot_collections() {
    for name in ["LinkedList", "ArrayList", "HashMap", "LinkedHashMap"] {
        let o = construct(&format!("Ljava/util/{name};")).expect(name);
        assert!(!o.fields.is_empty());
    }
    assert!(construct("Ljava/util/List;").is_none());
}
