// One selected APK or the pinned GPS pair on an isolated USB disk. No mounts, folders, ADB, or execution of the supplied APK.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

const SECTOR: usize = 512;
const LBA: usize = 2048;
const CLUSTERS: usize = 32768;
const FAT: usize = (CLUSTERS + 2).div_ceil(SECTOR / 2);
const ROOT: usize = 32;
const HEADER: usize = 1 + FAT * 2 + ROOT;
const LIMIT: u64 = 512 * 1024 * 1024;

fn safe_open_flags() -> i32 {
    #[cfg(target_os = "macos")]
    {
        0x100 | 0x4
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        0x20000 | 0x800
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "android")))]
    {
        0
    }
}

fn le16(b: &mut [u8], pos: usize, v: usize) {
    b[pos..pos + 2].copy_from_slice(&(v as u16).to_le_bytes());
}
fn le32(b: &mut [u8], pos: usize, v: usize) {
    b[pos..pos + 4].copy_from_slice(&(v as u32).to_le_bytes());
}
struct Apk {
    file: File,
    len: usize,
    name: &'static [u8; 11],
}

fn open_apk(src: &Path, name: &'static [u8; 11]) -> io::Result<Apk> {
    let bad = || io::Error::new(io::ErrorKind::InvalidInput, "invalid APK input");
    if !src
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("apk"))
        || !src.symlink_metadata()?.is_file()
    {
        return Err(bad());
    }
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NOFOLLOW | O_NONBLOCK prevents symlinks and blocking on a swapped FIFO.
        opts.custom_flags(safe_open_flags());
    }
    let mut file = opts.open(src)?;
    let meta = file.metadata()?;
    if !meta.is_file() || !(22..=LIMIT).contains(&meta.len()) {
        return Err(bad());
    }
    let len = meta.len() as usize;
    let mut magic = [0; 4];
    file.read_exact(&mut magic)?;
    if magic != *b"PK\x03\x04" {
        return Err(bad());
    }
    file.rewind()?;
    Ok(Apk { file, len, name })
}

pub fn write_usb(src: &Path, dst: &Path, monitor: Option<&Path>) -> io::Result<()> {
    disk(src, dst, monitor)
}

fn disk(src: &Path, dst: &Path, monitor: Option<&Path>) -> io::Result<()> {
    // Fixed 8.3 entries only: never expose user-supplied names to Android.
    let mut files = if let Some(receiver) = monitor {
        vec![
            open_apk(src, b"GPSTEST APK")?,
            open_apk(receiver, b"MONITOR APK")?,
        ]
    } else {
        vec![open_apk(src, b"INSTALL APK")?]
    };
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut out = opts.open(dst)?;
    let result = write_disk(&mut files, &mut out);
    if result.is_err() {
        let _ = fs::remove_file(dst);
    }
    result
}
fn write_disk(files: &mut [Apk], out: &mut File) -> io::Result<()> {
    let len = files.iter().map(|f| f.len).sum::<usize>();
    if len > LIMIT as usize {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "USB size limit",
        ));
    }
    // Allow a partial last cluster per file, never exceed 32 KiB/cluster.
    let spc = len
        .div_ceil((CLUSTERS - files.len()) * SECTOR)
        .next_power_of_two();
    let bytes = spc * SECTOR;
    let sectors = HEADER + CLUSTERS * spc;
    let mut m = [0u8; SECTOR];
    m[447..450].copy_from_slice(&[32, 33, 0]);
    m[450] = 0x0e;
    m[451..454].copy_from_slice(&[254, 255, 255]);
    le32(&mut m, 454, LBA);
    le32(&mut m, 458, sectors);
    le16(&mut m, 510, 0xaa55);
    out.set_len(((LBA + sectors) * SECTOR) as u64)?;
    out.write_all(&m)?;
    out.seek(SeekFrom::Start((LBA * SECTOR) as u64))?;
    let mut b = [0u8; SECTOR];
    b[..11].copy_from_slice(b"\xeb\x3c\x90MSDOS5.0");
    le16(&mut b, 11, SECTOR);
    b[13] = spc as u8;
    le16(&mut b, 14, 1);
    b[16] = 2;
    le16(&mut b, 17, 512);
    if sectors <= 65535 {
        le16(&mut b, 19, sectors);
    } else {
        le32(&mut b, 32, sectors);
    }
    b[21] = 0xf8;
    le16(&mut b, 22, FAT);
    le16(&mut b, 24, 63);
    le16(&mut b, 26, 255);
    le32(&mut b, 28, LBA);
    b[36] = 0x80;
    b[38] = 0x29;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    le32(&mut b, 39, stamp.as_micros() as usize | 1);
    b[43..62].copy_from_slice(b"GAWAI      FAT16   ");
    le16(&mut b, 510, 0xaa55);
    out.write_all(&b)?;
    let mut fat = vec![0; FAT * SECTOR];
    le16(&mut fat, 0, 0xfff8);
    le16(&mut fat, 2, 0xffff);
    let mut root = [0u8; ROOT * SECTOR];
    root[..11].copy_from_slice(&b[43..54]);
    root[11] = 8;
    let mut first = 2;
    for (idx, apk) in files.iter().enumerate() {
        let end = first + apk.len.div_ceil(bytes);
        if end > CLUSTERS + 2 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "volume overflow",
            ));
        }
        for cluster in first..end {
            le16(
                &mut fat,
                2 * cluster,
                if cluster + 1 == end {
                    0xffff
                } else {
                    cluster + 1
                },
            );
        }
        let entry = &mut root[(idx + 1) * 32..][..32];
        entry[..11].copy_from_slice(apk.name);
        entry[11] = 0x21;
        for pos in [16, 18, 24] {
            le16(entry, pos, 0x5821);
        }
        le16(entry, 26, first);
        le32(entry, 28, apk.len);
        first = end;
    }
    out.write_all(&fat)?;
    out.write_all(&fat)?;
    out.write_all(&root)?;
    for apk in files {
        let len = apk.len as u64;
        if io::copy(&mut (&mut apk.file).take(len), out)? != len
            || apk.file.metadata()?.len() != len
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "APK changed while copying",
            ));
        }
        out.seek(SeekFrom::Current(
            (apk.len.next_multiple_of(bytes) - apk.len) as i64,
        ))?;
    }
    out.sync_all()
}
#[cfg(cli)]
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    if !(3..=4).contains(&args.len()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: src dest [monitor]",
        ));
    }
    disk(
        Path::new(&args[1]),
        Path::new(&args[2]),
        args.get(3).map(Path::new),
    )
}
#[cfg(all(not(cli), unix))]
#[no_mangle]
/// # Safety
/// src, dst and any non-null monitor must be valid NUL-terminated paths for this call.
pub unsafe extern "C" fn gw_write_usb(
    src: *const std::ffi::c_char,
    dst: *const std::ffi::c_char,
    monitor: *const std::ffi::c_char,
) -> i32 {
    use std::{
        ffi::{CStr, OsStr},
        os::unix::ffi::OsStrExt,
    };
    if src.is_null() || dst.is_null() {
        return 1;
    }
    let path = |s| Path::new(OsStr::from_bytes(CStr::from_ptr(s).to_bytes()));
    let receiver = if monitor.is_null() {
        None
    } else {
        Some(path(monitor))
    };
    match disk(path(src), path(dst), receiver) {
        Ok(()) => 0,
        Err(e) => e.raw_os_error().unwrap_or(1),
    }
}
