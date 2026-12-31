include!("main.rs");
const RAM: usize = 128 << 20;
const BASE: usize = 16 << 20;
const ENTRY: usize = BASE + 512;
const BP: usize = 0x7000;
const CMD: usize = 0x20000;
const RD: usize = 112 << 20;
fn images() -> (Vec<u8>, Vec<u8>) {
    let p = std::path::PathBuf::from(std::env::var_os("HOME").unwrap())
        .join("Library/Android/sdk/system-images/android-30/google_apis/x86_64");
    (
        std::fs::read(p.join("kernel-ranchu")).unwrap(),
        std::fs::read(p.join("ramdisk.img")).unwrap(),
    )
}
fn load(m: &mut [u8], k: &[u8], r: &[u8]) -> Result<(), String> {
    let cmd=b"earlyprintk=serial,ttyS0,115200,keep earlycon=uart8250,io,0x3f8,115200 console=ttyS0,115200 nokaslr noapic nolapic nosmp tsc=reliable ignore_loglevel panic=-1\0";
    if m.len() != RAM
        || k.len() < 0x300
        || &k[0x1fe..0x200] != b"\x55\xaa"
        || &k[0x202..0x208] != b"HdrS\x0d\x02"
        || k[0x211] & 1 == 0
        || k[0x236] & 1 == 0
        || !r.starts_with(&[31, 139, 8])
        || r.len() > RAM - RD
    {
        return Err("expected ranchu 2.13 x64 + gzip".into());
    }
    let word = |i: usize| u32::from_le_bytes(k[i..i + 4].try_into().unwrap()) as usize;
    let off = 512 * (1 + if k[0x1f1] == 0 { 4 } else { k[0x1f1] as usize });
    let end = 0x202 + k[0x201] as usize;
    if !(0x264..=0x300).contains(&end)
        || k.len() < off + 528
        || k.len() - off > word(0x260)
        || word(0x260) > RD - BASE
        || word(0x258) != BASE
        || word(0x25c) != 0
        || word(0x238) < cmd.len()
        || word(0x22c) < RD + r.len() - 1
    {
        return Err("unsupported layout".into());
    }
    m[BASE..BASE + k.len() - off].copy_from_slice(&k[off..]);
    m[RD..RD + r.len()].copy_from_slice(r);
    m[CMD..CMD + cmd.len()].copy_from_slice(cmd);
    let b = &mut m[BP..BP + 4096];
    b.fill(0);
    b[0x1f1..end].copy_from_slice(&k[0x1f1..end]);
    b[0x210] = 0xff;
    for (i, v) in [(0x214, BASE), (0x218, RD), (0x21c, r.len()), (0x228, CMD)] {
        b[i..i + 4].copy_from_slice(&(v as u32).to_le_bytes());
    }
    b[0x1e8] = 3;
    for (row, (start, len, kind)) in b[0x2d0..].chunks_exact_mut(20).zip([
        (0u64, 0xa0000u64, 1u32),
        (0xa0000, 0x60000, 2),
        (0x100000, (RAM - 0x100000) as u64, 1),
    ]) {
        row[..8].copy_from_slice(&start.to_le_bytes());
        row[8..16].copy_from_slice(&len.to_le_bytes());
        row[16..].copy_from_slice(&kind.to_le_bytes());
    }
    // Identity map RAM with 2 MiB pages. Linux boot GDT slots 2 and 3.
    let mut put = |i: usize, v: u64| m[i..i + 8].copy_from_slice(&v.to_le_bytes());
    put(0x1000, 0x2003);
    put(0x2000, 0x3003);
    for i in 0..RAM >> 21 {
        put(0x3000 + i * 8, ((i as u64) << 21) | 0x83);
    }
    put(0x4010, 0x00cf9b000000ffff);
    put(0x4018, 0x00cf93000000ffff);
    Ok(())
}
#[test]
fn ranchu() -> Result<(), String> {
    let (k, r) = images();
    let log = boot(&k, &r)?;
    assert!(
        log.contains("Booting the kernel.")
            && log.contains("Linux version 5.4.249-android11")
            && log.ends_with('\n'),
        "COM1={log:?}"
    );
    Ok(())
}
include!("long_mode.rs");
#[test]
fn layout() {
    let (mut k, r) = images();
    let mut m = vec![0; RAM];
    assert!(load(&mut m, &k[..512], &r).is_err());
    load(&mut m, &k, &r).unwrap();
    assert_eq!(&m[ENTRY..ENTRY + 16], &k[0x3e00..0x3e10]);
    assert_eq!(&m[RD..RD + r.len()], r.as_slice());
    assert_eq!(&m[BP + 0x218..BP + 0x21c], &(RD as u32).to_le_bytes());
    assert_eq!(m[BP + 0x1e8], 3);
    k[0x202] = 0;
    assert!(load(&mut m, &k, &r).is_err());
}
