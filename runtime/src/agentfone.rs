//! Trusted fixture only. No guest kernel, JNI, platform services or subprocesses.
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};
use zip::{CompressionMethod, ZipArchive};

// Diagnostics are built separately so allocator probes do not perturb the benchmark.
#[cfg(feature = "heap-profile")]
fn heap_phase(phase: &str) {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // SAFETY: glibc returns a value snapshot and takes no pointers.
        let m = unsafe { libc::mallinfo2() };
        eprintln!(
            "heap-phase={phase} arena={} allocated={} free={} mmap_alloc={} top={}",
            m.arena, m.uordblks, m.fordblks, m.hblkhd, m.keepcost
        );
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    eprintln!("heap-phase={phase} (no glibc counters)");
}

mod boot;
mod ed25519;
mod fetch;
mod framework;
mod launcher;
mod layout;
mod library;
mod logo;
mod mcp;
#[cfg(not(target_os = "macos"))]
mod native;
mod radio;
mod resources;
mod screen;
mod sha256;
mod shell;
mod ui;
mod update;
mod vm;
const MAIN: &str = "Ldev/lab/hello/Main;";
const ACT: &str = "Landroid/app/Activity;";
const VIEW: &str = "Landroid/widget/TextView;";
/// DEX string bytes that are valid UTF-8, including non-ASCII text.
fn mutf8(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes).ok()
}
const LIMIT: u64 = 65536;
enum Storage {
    Heap(Vec<u8>),
    Mapped(memmap2::Mmap),
}
impl std::ops::Deref for Storage {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Self::Heap(v) => v,
            Self::Mapped(m) => m,
        }
    }
}
struct Dex(Storage);
#[cfg(test)]
thread_local! { static DECODES:std::cell::Cell<usize>=const {std::cell::Cell::new(0)}; }
impl Dex {
    fn load(path: &Path) -> Option<Self> {
        let file = File::open(path).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > LIMIT {
            return None;
        }
        let mut apk = ZipArchive::new(file).ok()?;
        if apk.len() != 3
            || !apk.file_names().any(|s| s == "AndroidManifest.xml")
            || !apk.file_names().any(|s| s == "resources.arsc")
        {
            return None;
        }
        let entry = apk.by_name("classes.dex").ok()?;
        if entry.compression() != CompressionMethod::Stored || entry.size() > LIMIT {
            return None;
        }
        let mut bytes = Vec::new();
        entry.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
        let d = Self(Storage::Heap(bytes));
        (d.0.starts_with(b"dex\n038\0")
            && d.u32(32)? == d.0.len()
            && d.u32(36)? == 112
            && d.u32(40)? == 0x12345678)
            .then_some(d)
    }
    fn u16(&self, p: usize) -> Option<usize> {
        Some(u16::from_le_bytes(self.0.get(p..p.checked_add(2)?)?.try_into().ok()?) as usize)
    }
    fn u32(&self, p: usize) -> Option<usize> {
        Some(u32::from_le_bytes(self.0.get(p..p.checked_add(4)?)?.try_into().ok()?) as usize)
    }
    #[cfg(feature = "blood-dex")]
    fn leb(&self, p: &mut usize) -> Option<usize> {
        blood_dex::leb(&self.0, p)
    }
    #[cfg(not(feature = "blood-dex"))]
    fn leb(&self, p: &mut usize) -> Option<usize> {
        let mut n = 0;
        for shift in [0, 7, 14, 21, 28] {
            let b = *self.0.get(*p)? as usize;
            *p += 1;
            if shift == 28 && b > 15 {
                return None;
            }
            n |= (b & 127) << shift;
            if b < 128 {
                return Some(n);
            }
        }
        None
    }
    fn row(&self, table: usize, width: usize, i: usize) -> Option<usize> {
        if i >= self.u32(table)? {
            return None;
        }
        let p = self.u32(table + 4)?.checked_add(i.checked_mul(width)?)?;
        self.0.get(p..p.checked_add(width)?)?;
        Some(p)
    }
    fn string(&self, i: usize) -> Option<&str> {
        #[cfg(test)]
        DECODES.with(|n| n.set(n.get() + 1));
        let mut p = self.u32(self.row(56, 4, i)?)?;
        let n = self.leb(&mut p)?;
        if n > 8192 {
            return None;
        }
        // DEX counts UTF-16 units, not bytes. Only borrow the UTF-8-compatible
        // subset of MUTF-8; encoded NUL and surrogate pairs need transcoding.
        let tail = self.0.get(p..)?;
        let end = tail.iter().take(3 * n + 1).position(|&b| b == 0)?;
        let s = mutf8(&tail[..end])?;
        (s.is_ascii() && end == n
            || !s.is_ascii() && s.bytes().all(|b| b < 0xf0) && s.chars().count() == n)
            .then_some(s)
    }
    // Compare only the prefix required for an ASCII query. In DEX MUTF-8,
    // encoded NUL sorts before ASCII; non-ASCII code units sort after it.
    fn compare_name(&self, index: usize, key: &str) -> Option<std::cmp::Ordering> {
        use std::cmp::Ordering::*;
        if !key.is_ascii() {
            return None;
        }
        let mut p = self.u32(self.row(56, 4, index)?)?;
        self.leb(&mut p)?;
        for b in key.bytes().chain(std::iter::once(0)) {
            let x = *self.0.get(p)?;
            if x == 0xc0 && b != 0 {
                return Some(Less);
            }
            match x.cmp(&b) {
                Equal => p += 1,
                order => return Some(order),
            }
        }
        Some(Equal)
    }
    fn definition(&self, name: &str) -> Option<usize> {
        // type_ids are descriptor-sorted, but class_defs are dependency-ordered.
        let (mut lo, mut hi) = (0, self.u32(64)?);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let id = self.u32(self.row(64, 4, mid)?)?;
            match self.compare_name(id, name)? {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => {
                    if self.ty(mid)? != name {
                        return None;
                    }
                    for i in 0..self.u32(96)? {
                        let c = self.row(96, 32, i)?;
                        if self.u32(c)? == mid {
                            return Some(c);
                        }
                    }
                    return None;
                }
            }
        }
        None
    }
    fn ty(&self, i: usize) -> Option<&str> {
        self.string(self.u32(self.row(64, 4, i)?)?)
    }
    // The app interpreter accepts at most one explicit argument.
    fn method(&self, i: usize) -> Option<(&str, &str, &str)> {
        self.signature(i, "V")
    }
    fn signature(&self, i: usize, ret: &str) -> Option<(&str, &str, &str)> {
        let m = self.row(88, 8, i)?;
        let proto = self.row(72, 12, self.u16(m + 2)?)?;
        if self.ty(self.u32(proto + 4)?)? != ret {
            return None;
        }
        let list = self.u32(proto + 8)?;
        let arg = if list == 0 {
            ""
        } else if self.u32(list)? == 1 {
            self.ty(self.u16(list + 4)?)?
        } else if self.u32(list)? == 2
            && self.ty(self.u16(list + 4)?)? == "I"
            && self.ty(self.u16(list + 6)?)? == "Landroid/view/ViewGroup;"
        {
            "ILandroid/view/ViewGroup;"
        } else if self.u32(list)? == 2
            && self.ty(self.u16(list + 4)?)? == "I"
            && self.ty(self.u16(list + 6)?)? == "Landroid/content/DialogInterface$OnClickListener;"
        {
            "ILandroid/content/DialogInterface$OnClickListener;"
        } else if self.u32(list)? == 3
            && self.ty(self.u16(list + 4)?)? == "I"
            && self.ty(self.u16(list + 6)?)? == "I"
            && self.ty(self.u16(list + 8)?)? == "Landroid/content/Intent;"
        {
            "IILandroid/content/Intent;"
        } else {
            return None;
        };
        Some((self.ty(self.u16(m)?)?, self.string(self.u32(m + 4)?)?, arg))
    }
    fn activity(&self) -> Option<&str> {
        let c = self.row(96, 32, 0)?;
        if self.u32(96)? != 1 || self.ty(self.u32(c)?)? != MAIN || self.ty(self.u32(c + 8)?)? != ACT
        {
            return None;
        }
        let mut p = self.u32(c + 24)?;
        // No fields, one direct constructor and one virtual entry point.
        for expected in [0, 0, 1, 1] {
            if self.leb(&mut p)? != expected {
                return None;
            }
        }
        let mut result = None;
        for (name, arg) in [("<init>", ""), ("onCreate", "Landroid/os/Bundle;")] {
            if self.method(self.leb(&mut p)?)? != (MAIN, name, arg) || self.leb(&mut p)? & 8 != 0 {
                return None;
            }
            result = self.execute(self.leb(&mut p)?, arg.is_empty())?;
        }
        result
    }
    fn execute(&self, code: usize, ctor: bool) -> Option<Option<&str>> {
        use Value::*;
        let count = self.u16(code)?;
        let ins = self.u16(code + 2)?;
        let words = self.u32(code + 12)?;
        if ins != (if ctor { 1 } else { 2 })
            || !(ins..=16).contains(&count)
            || words > 128
            || self.u16(code + 6)? != 0
        {
            return None;
        }
        let mut regs = [Empty; 16];
        regs[count - ins] = This;
        if !ctor {
            regs[count - 1] = Bundle
        }
        let mut pc = code + 16;
        let end = pc + 2 * words;
        self.0.get(pc..end)?;
        let mut parent = false;
        let mut display = None;
        while pc < end {
            let word = self.u16(pc)?;
            let op = word & 255;
            let dst = word >> 8;
            pc += 2;
            if word == 14 && pc == end && parent && ctor == display.is_none() {
                return Some(display);
            }
            if pc >= end {
                return None;
            }
            let id = self.u16(pc)?;
            pc += 2;
            match op {
                0x1a if dst < count => regs[dst] = Text(self.string(id)?),
                0x22 if dst < count && self.ty(id)? == VIEW => regs[dst] = Allocated,
                0x6e..=0x70 if pc < end => {
                    let pair = self.u16(pc)?;
                    pc += 2;
                    let a = pair & 15;
                    let b = (pair >> 4) & 15;
                    let (owner, name, arg) = self.method(id)?;
                    let argc = if arg.is_empty() { 1 } else { 2 };
                    if dst != argc << 4 || a >= count || (argc == 2 && b >= count) {
                        return None;
                    }
                    match (op, owner, name, arg, regs[a], regs[b]) {
                        (0x70, ACT, "<init>", "", This, _) if ctor => parent = true,
                        (0x6f, ACT, "onCreate", "Landroid/os/Bundle;", This, Bundle) if !ctor => {
                            parent = true
                        }
                        (0x70, VIEW, "<init>", "Landroid/content/Context;", Allocated, This) => {
                            regs[a] = Widget(None)
                        }
                        (0x6e, VIEW, "setText", "Ljava/lang/CharSequence;", Widget(_), Text(s)) => {
                            regs[a] = Widget(Some(s))
                        }
                        (
                            0x6e,
                            MAIN,
                            "setContentView",
                            "Landroid/view/View;",
                            This,
                            Widget(Some(s)),
                        ) if !ctor => display = Some(s),
                        _ => return None,
                    }
                }
                _ => return None,
            }
        }
        None
    }
}
#[derive(Clone, Copy)]
enum Value<'a> {
    Empty,
    This,
    Bundle,
    Allocated,
    Text(&'a str),
    Widget(Option<&'a str>),
}
fn parse_engine(name: &str) -> Option<launcher::Engine> {
    match name {
        "lite" => Some(launcher::Engine::Lite),
        "vm" => Some(launcher::Engine::Vm),
        "auto" => Some(launcher::Engine::Auto),
        _ => None,
    }
}
fn start_engine(engine: launcher::Engine) {
    let resolved = match engine {
        launcher::Engine::Auto if launcher::vm_ready() => launcher::Engine::Vm,
        launcher::Engine::Auto => launcher::Engine::Lite,
        other => other,
    };
    match resolved {
        launcher::Engine::Vm => {
            if !launcher::vm_ready() {
                eprintln!("Gambar VM belum diunduh. Jalankan: agentfone vm install");
                std::process::exit(1);
            }
            if shell::launch_vm().is_none() {
                eprintln!("Peluncur VM belum terpasang");
                std::process::exit(1);
            }
        }
        launcher::Engine::Lite | launcher::Engine::Auto => {
            match shell::run(Some(launcher::Engine::Lite), true) {
                Some(shell::Next::Vm) => start_engine(launcher::Engine::Vm),
                Some(shell::Next::Quit) => {}
                None => {
                    eprintln!("launcher window failed");
                    std::process::exit(1);
                }
            }
        }
    }
}
#[cfg(feature = "blood-dex")]
mod blood_dex;

fn main() {
    let mut args = std::env::args_os().skip(1).peekable();
    let named = std::env::args().next().is_some_and(|name| {
        matches!(
            name.rsplit(['/', '\\']).next(),
            Some("agentfone" | "agentfone.exe")
        )
    });
    if args.peek().and_then(|s| s.to_str()) == Some("install") {
        args.next();
        let Some(apk) = args.next() else {
            eprintln!("install needs an APK path");
            std::process::exit(2);
        };
        match library::install(Path::new(&apk)) {
            Some(path) => println!("{}", path.display()),
            None => {
                eprintln!("APK rejected");
                std::process::exit(1);
            }
        }
        return;
    }
    if args.peek().and_then(|s| s.to_str()) == Some("vm") {
        args.next();
        match args
            .next()
            .and_then(|s| s.to_str().map(str::to_owned))
            .as_deref()
        {
            Some("status") => {
                println!("{}", vm::status_text());
            }
            Some("remove") => match vm::remove() {
                Ok(()) => println!("gambar VM dihapus"),
                Err(err) => {
                    eprintln!("{err}");
                    std::process::exit(1);
                }
            },
            Some("install") => {
                let progress = std::sync::Arc::new(fetch::Progress::new(0));
                match vm::install(&progress) {
                    Ok(path) => println!("{}", path.display()),
                    Err(err) => {
                        eprintln!("{err}");
                        std::process::exit(1);
                    }
                }
            }
            _ => {
                eprintln!("pakai: agentfone vm install|status|remove");
                std::process::exit(2);
            }
        }
        return;
    }
    if args.peek().and_then(|s| s.to_str()) == Some("update") {
        args.next();
        let flag = args.next();
        match flag.as_deref().and_then(|s| s.to_str()) {
            Some("--check") => match update::check(true) {
                Ok(Some(release)) => println!("Update tersedia v{}", release.version),
                Ok(None) => println!("sudah versi terbaru"),
                Err(err) => {
                    eprintln!("{err}");
                    std::process::exit(1);
                }
            },
            Some("--apply") => match update::check(true) {
                Ok(Some(release)) => match update::apply(&release) {
                    Ok(prev) => println!("terpasang, cadangan {}", prev.display()),
                    Err(err) => {
                        eprintln!("{err}");
                        std::process::exit(1);
                    }
                },
                Ok(None) => println!("sudah versi terbaru"),
                Err(err) => {
                    eprintln!("{err}");
                    std::process::exit(1);
                }
            },
            Some("--rollback") => match update::rollback() {
                Ok(()) => println!("versi sebelumnya dikembalikan"),
                Err(err) => {
                    eprintln!("{err}");
                    std::process::exit(1);
                }
            },
            _ => {
                eprintln!("pakai: agentfone update --check|--apply|--rollback");
                std::process::exit(2);
            }
        }
        return;
    }
    if args.peek().and_then(|s| s.to_str()) == Some("apps") {
        for app in library::list() {
            println!("{}\t{}", app.package, app.label);
        }
        return;
    }
    if args.peek().and_then(|s| s.to_str()) == Some("--home-shot") {
        args.next();
        let Some(path) = args.next() else {
            eprintln!("--home-shot needs a new PNG path");
            std::process::exit(2);
        };
        let view = args.next().and_then(|s| s.to_str().map(str::to_owned));
        let pane = match view.as_deref() {
            Some("drawer") => launcher::Pane::Drawer,
            Some("recents") => launcher::Pane::Recents,
            Some("shade") => launcher::Pane::Shade,
            Some("about") => launcher::Pane::About,
            Some("lokasi") => launcher::Pane::Location,
            _ => launcher::Pane::Home,
        };
        let mut frame = match screen::Frame::new() {
            Some(frame) => frame,
            None => std::process::exit(1),
        };
        let apps = library::list();
        let clock = launcher::clock();
        let notices = vec!["Contoh notifikasi".to_owned()];
        let recents = vec!["Court Counter".to_owned()];
        let home = launcher::Home {
            apps: &apps,
            note: "",
            engine: "LITE",
            clock: &clock,
            update: None,
            settings: view.as_deref() == Some("settings"),
            updates_on: true,
            browse: None,
            pane,
            query: "",
            notices: &notices,
            recents: &recents,
            wallpaper: true,
            menu: None,
            ram: launcher::LITE_RAM,
            network: crate::radio::network_on(),
            location: "Jakarta -6.20880, 106.84560",
        };
        if launcher::paint_home(&mut frame, &home, 1).is_none()
            || frame.save(path.to_str().unwrap_or("")).is_none()
        {
            eprintln!("home shot failed");
            std::process::exit(1);
        }
        return;
    }
    if args.peek().and_then(|s| s.to_str()) == Some("--vm-shot") {
        args.next();
        let Some(path) = args.next() else {
            eprintln!("--vm-shot needs a new PNG path");
            std::process::exit(2);
        };
        let mut frame = match screen::Frame::new() {
            Some(frame) => frame,
            None => std::process::exit(1),
        };
        let consent = launcher::Consent {
            version: "lineage-24.0-20261122",
            size: vm::PLANNED_SIZE,
            note: "",
        };
        if launcher::paint_consent(&mut frame, &consent, 1).is_none()
            || frame.save(path.to_str().unwrap_or("")).is_none()
        {
            eprintln!("vm shot failed");
            std::process::exit(1);
        }
        return;
    }
    if args.peek().and_then(|s| s.to_str()) == Some("--update-shot") {
        args.next();
        let Some(path) = args.next() else {
            eprintln!("--update-shot needs a new PNG path");
            std::process::exit(2);
        };
        let mut frame = match screen::Frame::new() {
            Some(frame) => frame,
            None => std::process::exit(1),
        };
        if launcher::paint_picker(&mut frame, None, None, false, 1, None, Some("0.2.0")).is_none()
            || frame.save(path.to_str().unwrap_or("")).is_none()
        {
            eprintln!("update shot failed");
            std::process::exit(1);
        }
        return;
    }
    if args.peek().and_then(|s| s.to_str()) == Some("--launcher-shot") {
        args.next();
        let Some(path) = args.next() else {
            eprintln!("--launcher-shot needs a new PNG path");
            std::process::exit(2);
        };
        if launcher::shot(path.to_str().unwrap_or("")).is_none() {
            eprintln!("launcher shot failed");
            std::process::exit(1);
        }
        return;
    }
    if args.peek().and_then(|s| s.to_str()) == Some("--engine") {
        args.next();
        let Some(engine) = args.next().and_then(|s| s.to_str().and_then(parse_engine)) else {
            eprintln!("--engine needs lite, vm, or auto");
            std::process::exit(2);
        };
        if args.peek().is_none() {
            start_engine(engine);
            return;
        }
    } else if args.peek().is_none() && named {
        match shell::run(None, true) {
            Some(shell::Next::Vm) => start_engine(launcher::Engine::Vm),
            Some(shell::Next::Quit) => {}
            None => {
                eprintln!("launcher window failed");
                std::process::exit(1);
            }
        }
        return;
    }
    if args
        .next_if_eq(std::ffi::OsStr::new("--framework"))
        .is_some()
    {
        if args
            .next()
            .and_then(|path| framework::Framework::open(Path::new(&path)))
            .and_then(|f| f.inspect())
            .is_none()
        {
            eprintln!("framework rejected");
            std::process::exit(1)
        }
        return;
    }
    let mode = args.peek().and_then(|s| match s.to_str()? {
        "--ui" => Some(ui::Mode::Commands),
        "--window" => Some(ui::Mode::Window),
        "--mcp" => Some(ui::Mode::Mcp),
        _ => None,
    });
    if let Some(mode) = mode {
        args.next();
        let mut deterministic = false;
        let mut seed = 0u64;
        let mut trace = mode == ui::Mode::Mcp;
        if mode == ui::Mode::Mcp {
            while let Some(flag) = args.peek().and_then(|s| s.to_str()) {
                match flag {
                    "--deterministic" => {
                        deterministic = true;
                        args.next();
                    }
                    "--no-trace" => {
                        trace = false;
                        args.next();
                    }
                    "--seed" => {
                        args.next();
                        let Some(value) = args.next().and_then(|s| s.to_str()?.parse().ok()) else {
                            eprintln!("--seed needs a number");
                            std::process::exit(2)
                        };
                        seed = value;
                    }
                    _ => break,
                }
            }
        }
        let watch = ui::watch_for(trace, deterministic, seed);
        if args
            .next()
            .zip(args.next())
            .and_then(|(jar, apk)| ui::start_with(Path::new(&jar), Path::new(&apk), mode, watch))
            .is_none()
        {
            eprintln!("unsupported UI, framework, font or input");
            std::process::exit(1)
        }
        return;
    }
    let hold = args.next_if_eq(std::ffi::OsStr::new("--hold")).is_some();
    let mut state = Vec::new();
    for path in args {
        if state.len() >= 2 {
            std::process::exit(2)
        }
        let Some(d) = Dex::load(Path::new(&path)) else {
            eprintln!("invalid fixture");
            std::process::exit(1)
        };
        let Some(s) = d.activity() else {
            eprintln!("unsupported activity");
            std::process::exit(1)
        };
        println!("{s}");
        state.push((s.to_owned(), d));
    }
    if hold {
        println!("READY {}", state.len());
        std::io::stdout().flush().unwrap();
        let mut byte = [0];
        let _ = std::io::stdin().read(&mut byte);
        std::hint::black_box(&state);
    } else if state.is_empty() {
        std::process::exit(2)
    }
}
