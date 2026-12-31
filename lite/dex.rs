use std::convert::TryInto;
fn leb(b: &[u8], p: &mut usize) -> Option<usize> {
    let mut v = 0;
    for j in 0..5 {
        let x = *b.get(*p)?;
        *p += 1;
        v |= ((x & 127) as usize) << (7 * j);
        if x < 128 {
            return Some(v);
        }
    }
    None
}
// Restricted D8 straight-line Activity subset. No guest native calls.
fn label(b: &[u8], click: bool) -> Option<&str> {
    let u = |p: usize| Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?) as usize);
    let w = |p: usize| Some(u16::from_le_bytes(b.get(p..p + 2)?.try_into().ok()?) as usize);
    if b.get(..8)? != b"dex\n035\0" || u(32)? != b.len() || u(96)? != 1 {
        return None;
    }
    let string = |i: usize| {
        if i >= u(56)? {
            return None;
        }
        let mut p = u(u(60)? + i * 4)?;
        leb(b, &mut p)?;
        let rest = b.get(p..)?;
        std::str::from_utf8(&rest[..rest.iter().position(|c| *c == 0)?]).ok()
    };
    let method = |i: usize| {
        if i >= u(88)? {
            return None;
        }
        let m = u(92)? + 8 * i;
        Some((string(u(u(68)? + 4 * w(m)?)?)?, string(u(m + 4)?)?))
    };
    let mut p = u(u(100)? + 24)?;
    if leb(b, &mut p)? != 0 || leb(b, &mut p)? != 0 {
        return None;
    }
    let groups = [leb(b, &mut p)?, leb(b, &mut p)?];
    let mut start = 0;
    for n in groups {
        if n > 64 {
            return None;
        }
        let mut id = 0;
        for _ in 0..n {
            id += leb(b, &mut p)?;
            leb(b, &mut p)?;
            let code = leb(b, &mut p)?;
            if method(id)?.1 == if click { "onClick" } else { "onCreate" } {
                start = code
            }
        }
    }
    if start == 0 || w(start)? > 16 || w(start + 2)? != 2 {
        return None;
    }
    let mut pc = start + 16;
    let end = pc + u(start + 12)? * 2;
    let mut regs = [None; 16];
    let mut text = None;
    let mut listener = false;
    let mut view = false;
    while pc < end {
        let ins = w(pc)?;
        match ins & 255 {
            14 if pc + 2 == end && (click || listener && view) => return text,
            0x1a => {
                *regs.get_mut(ins >> 8)? = Some(string(w(pc + 2)?)?);
                pc += 4
            }
            0x1f | 0x22 if string(u(u(68)? + 4 * w(pc + 2)?)?)? == "Landroid/widget/Button;" => {
                pc += 4
            }
            0x6e..=0x70 if ins >> 12 == 2 => {
                let args = w(pc + 4)?;
                match method(w(pc + 2)?)? {
                    ("Landroid/widget/Button;", "setText") => text = regs[(args >> 4) & 15],
                    ("Landroid/widget/Button;", "setOnClickListener") => listener = true,
                    (_, "setContentView") => view = true,
                    ("Landroid/app/Activity;", "onCreate")
                    | ("Landroid/widget/Button;", "<init>") => (),
                    _ => return None,
                }
                pc += 6
            }
            _ => return None,
        }
    }
    None
}
#[no_mangle]
pub extern "C" fn gw_label(click: bool) -> *mut std::os::raw::c_char {
    let b = include_bytes!("out/classes.dex");
    let s = label(b, click).unwrap_or("Unsupported DEX");
    std::ffi::CString::new(s).unwrap().into_raw()
}
#[no_mangle]
pub unsafe extern "C" fn gw_free(p: *mut std::os::raw::c_char) {
    drop(std::ffi::CString::from_raw(p))
}
#[cfg(test)]
mod tests {
    use super::*;
    const D: &[u8] = include_bytes!("out/classes.dex");
    #[test]
    fn lifecycle() {
        assert_eq!(label(D, false), Some("Ketuk untuk mulai"));
        assert_eq!(label(D, true), Some("Halo dari Android!"));
    }
    #[test]
    fn reject_short() {
        for n in 0..D.len() {
            assert!(label(&D[..n], true).is_none());
        }
    }
    #[test]
    fn dynamic() {
        let mut b = D.to_vec();
        let i = b.windows(4).position(|s| s == b"Halo").unwrap();
        b[i..i + 4].copy_from_slice(b"Hai!");
        assert_eq!(label(&b, true), Some("Hai! dari Android!"));
    }
}
