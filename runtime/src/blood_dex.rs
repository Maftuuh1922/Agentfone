#[link(name = "phone_dex")]
extern "C" {
    fn phone_uleb(packed: u64, count: u64) -> u64;
}

pub(crate) fn leb(bytes: &[u8], pos: &mut usize) -> Option<usize> {
    let rest = bytes.get(*pos..)?;
    let n = rest.len().min(5);
    let mut buf = [0; 8];
    buf[..n].copy_from_slice(&rest[..n]);
    // SAFETY: the Blood export receives two by-value u64s, no pointers or shared state.
    let result = unsafe { phone_uleb(u64::from_le_bytes(buf), n as u64) };
    let consumed = (result & 7) as usize;
    if consumed > n || consumed == 0 {
        return None;
    }
    *pos += consumed;
    u32::try_from((result >> 3).checked_sub(1)?)
        .ok()
        .map(|value| value as usize)
}

#[test]
fn dex_cursor_matches_dalvik() {
    let mut p = 1;
    let bytes = [9, 0xe5, 0x8e, 0x26, 0xff, 0xff, 0xff, 0xff, 16];
    assert_eq!(leb(&bytes, &mut p), Some(624485));
    assert_eq!(p, 4);
    assert_eq!(leb(&bytes, &mut p), None);
    assert_eq!(p, 9);
    assert_eq!(leb(&bytes, &mut p), None);
    assert_eq!(p, 9);
}
