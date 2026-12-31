//! Resolve real class definitions, not method references in the fixture.
use super::{Dex, File, Path, Read, ZipArchive, ACT, VIEW};
pub const BUTTON: &str = "Landroid/widget/Button;";
pub const LAYOUT: &str = "Landroid/widget/LinearLayout;";
const MAX: u64 = 128 * 1024 * 1024;
// Decode just the executed path. The translation flag is fixed to false.
// Retain the original code units, not the DEX images or borrowed string data.
pub struct TextGetter(Vec<usize>);
impl TextGetter {
    pub fn run<'a>(&self, text: &'a str) -> Option<&'a str> {
        let mut zero = None;
        let mut value = None;
        for &word in &self.0 {
            let a = word >> 8;
            match word & 255 {
                0x55 => {
                    zero = Some(a & 15);
                    value = None;
                }
                0x38 if zero == Some(a) => {}
                0x54 => {
                    value = Some(a & 15);
                    zero = None;
                }
                0x11 if value == Some(a) => return Some(text),
                _ => return None,
            }
        }
        None
    }
}
pub struct Framework {
    images: Vec<Dex>,
}
impl Framework {
    pub fn open(path: &Path) -> Option<Self> {
        Self::load(path, false)
    }
    pub fn open_ui(path: &Path) -> Option<Self> {
        Self::load(path, true)
    }
    fn load(path: &Path, ui: bool) -> Option<Self> {
        let file = File::open(path).ok()?;
        if file.metadata().ok()?.len() > MAX {
            return None;
        }
        let mut jar = ZipArchive::new(file).ok()?;
        let mut images = vec![];
        let mut remaining = MAX;
        for n in 1..=32 {
            let name = if n == 1 {
                "classes.dex".to_owned()
            } else {
                format!("classes{n}.dex")
            };
            if !jar.file_names().any(|s| s == name) {
                break;
            }
            // The pinned API 37 r6 jar stores Activity in 1, LayoutInflater
            // and the widgets in 4. Require the definitions below; never
            // substitute a method when a different image changes this split.
            if ui && !matches!(n, 1 | 4) {
                continue;
            }
            let entry = jar.by_name(&name).ok()?;
            let size = entry.size();
            if size > remaining {
                return None;
            }
            let mut bytes = vec![0u8; size as usize];
            let mut input = entry.take(size + 1);
            input.read_exact(&mut bytes).ok()?;
            if input.read(&mut [0u8; 1]).ok()? != 0 {
                return None;
            }
            remaining = remaining.checked_sub(bytes.len() as u64)?;
            let d = Dex(bytes);
            if !matches!(
                d.0.get(..8)?,
                b"dex\n039\0" | b"dex\n038\0" | b"dex\n040\0" | b"dex\n035\0"
            ) || d.u32(32)? != d.0.len()
                || d.u32(36)? != 112
                || d.u32(40)? != 0x12345678
                || d.u32(96)? > d.0.len() / 32
            {
                return None;
            }
            images.push(d);
        }
        let f = Self { images };
        for ty in [ACT, VIEW, BUTTON, LAYOUT] {
            f.class(ty)?;
        }
        #[cfg(debug_assertions)]
        assert!(
            f.images.iter().all(|d| d.0.capacity() == d.0.len()),
            "excess DEX capacity"
        );
        Some(f)
    }
    fn class(&self, name: &str) -> Option<(&Dex, usize)> {
        for d in &self.images {
            for i in 0..d.u32(96)? {
                let c = d.row(96, 32, i)?;
                if d.ty(d.u32(c)?) == Some(name) {
                    return Some((d, c));
                }
            }
        }
        None
    }
    // Search encoded direct and virtual definitions, following inherited methods.
    pub fn resolve(&self, name: &str, method: &str, arg: &str) -> Option<(&str, &Dex, usize)> {
        self.lookup(name, method, arg, "V")
    }
    pub fn lookup(
        &self,
        name: &str,
        method: &str,
        arg: &str,
        ret: &str,
    ) -> Option<(&str, &Dex, usize)> {
        let mut owner = name;
        for _ in 0..24 {
            let (d, c) = self.class(owner)?;
            let mut pos = d.u32(c + 24)?;
            if pos != 0 {
                let fields = d.leb(&mut pos)? + d.leb(&mut pos)?;
                let counts = [d.leb(&mut pos)?, d.leb(&mut pos)?];
                for _ in 0..fields {
                    d.leb(&mut pos)?;
                    d.leb(&mut pos)?;
                }
                for count in counts {
                    let mut index = 0;
                    for _ in 0..count {
                        index += d.leb(&mut pos)?;
                        let flags = d.leb(&mut pos)?;
                        let code = d.leb(&mut pos)?;
                        if let Some((ty, m, a)) = d.signature(index, ret) {
                            if (ty, m, a) == (owner, method, arg)
                                && flags & 8 == 0
                                && code != 0
                                && d.u32(code + 12)? > 0
                            {
                                return Some((ty, d, code));
                            }
                        }
                    }
                }
            }
            if method == "<init>" {
                break;
            }
            owner = d.ty(d.u32(c + 8)?)?;
        }
        None
    }
    // Execute the no-translation path of the platform getter. Field slots are
    // supplied by the host; follow the DEX branch, not a fixed file offset.
    pub fn text_getter(&self) -> Option<TextGetter> {
        let mut path = Vec::new();
        let (_, d, c) = self.lookup(VIEW, "getText", "", "Ljava/lang/CharSequence;")?;
        let this = d.u16(c)?.checked_sub(1)?;
        let mut pc = c + 16;
        let end = pc + 2 * d.u32(c + 12)?;
        let mut zero = None;
        let mut object = None;
        for _ in 0..12 {
            if pc >= end {
                return None;
            }
            let w = d.u16(pc)?;
            path.push(w);
            let a = w >> 8;
            match w & 255 {
                op @ (0x55 | 0x54) if a >> 4 == this && pc + 4 <= end => {
                    let f = d.row(80, 8, d.u16(pc + 2)?)?;
                    if d.ty(d.u16(f)?)? != VIEW {
                        return None;
                    }
                    let key = (op, d.string(d.u32(f + 4)?)?, d.ty(d.u16(f + 2)?)?);
                    match key {
                        (0x55, "mUseTextPaddingForUiTranslation", "Z") => {
                            zero = Some(a & 15);
                            object = None
                        }
                        (0x54, "mText", "Ljava/lang/CharSequence;") => {
                            object = Some(a & 15);
                            zero = None
                        }
                        _ => return None,
                    }
                    pc += 4;
                }
                0x38 if zero == Some(a) && pc + 4 <= end => {
                    let delta = d.u16(pc + 2)? as i16;
                    if delta < 2 {
                        return None;
                    }
                    pc += 2 * delta as usize;
                }
                0x11 if object == Some(a) => return Some(TextGetter(path)),
                _ => return None,
            }
        }
        None
    }
    pub fn inflater(&self) -> Option<(&str, &Dex, usize)> {
        self.lookup(
            "Landroid/view/LayoutInflater;",
            "inflate",
            "ILandroid/view/ViewGroup;",
            "Landroid/view/View;",
        )
    }
    pub fn inspect(&self) -> Option<()> {
        let (owner, _, code) = self.inflater()?;
        println!("{owner}->inflate(int,ViewGroup) code={code:#x} (host binding)");
        println!(
            "{} DEX files, {} class definitions",
            self.images.len(),
            self.images
                .iter()
                .map(|d| d.u32(96).unwrap_or(0))
                .sum::<usize>()
        );
        for (ty, m, arg) in [
            (ACT, "onCreate", "Landroid/os/Bundle;"),
            (VIEW, "setText", "Ljava/lang/CharSequence;"),
            (BUTTON, "<init>", "Landroid/content/Context;"),
            (LAYOUT, "<init>", "Landroid/content/Context;"),
        ] {
            let (owner, d, code) = self.resolve(ty, m, arg)?;
            let op = d.u16(code + 16)? & 255;
            println!("{owner}->{m}({arg})V code={code:#x} first={op:#04x}");
        }
        if self.text_getter()?.run("probe")? != "probe" {
            return None;
        }
        println!("getText executed (translation disabled)");
        Some(())
    }
}
