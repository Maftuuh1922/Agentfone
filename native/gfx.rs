//! Standalone graphics host. SDK 37.3.10, Intel macOS. No guest disks.
use std::ffi::{c_char, c_void};
#[repr(C)]
struct Param(u64, u64);
#[link(name = "gfxstream_backend")]
extern "C" {
    fn stream_renderer_init(params: *mut Param, n: u64) -> i32;
    fn stream_renderer_context_create(id: u32, len: u32, name: *const c_char, init: u32) -> i32;
    fn stream_renderer_context_destroy(id: u32);
    fn stream_renderer_teardown();
    fn stream_renderer_resource_create(args: *mut u32, iov: *mut Io, count: u32) -> i32;
    fn stream_renderer_resource_unref(id: u32);
    fn stream_renderer_ctx_attach_resource(ctx: i32, id: i32);
    fn stream_renderer_ctx_detach_resource(ctx: i32, id: i32);
    fn stream_renderer_transfer_write_iov(
        id: u32,
        ctx: u32,
        level: i32,
        stride: u32,
        layer: u32,
        region: *mut u32,
        off: u64,
        iov: *mut Io,
        n: u32,
    ) -> i32;
    fn stream_renderer_transfer_read_iov(
        id: u32,
        ctx: u32,
        level: u32,
        stride: u32,
        layer: u32,
        region: *mut u32,
        off: u64,
        iov: *mut Io,
        n: i32,
    ) -> i32;
    fn alarm(seconds: u32) -> u32;
}
extern "C" fn fence(_: *mut c_void, _: *mut c_void) {}
#[repr(C)]
struct Io(*mut u8, usize);
unsafe fn pixels() -> Result<(), String> {
    let (w, h) = (540u32, 960u32);
    // VirtIO 2D texture, R8G8B8A8_UNORM, render target + sampler view.
    let mut args = [7, 2, 67, 10, w, h, 1, 1, 0, 0, 0];
    let mut region = [0, 0, 0, w, h, 1];
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for (i, p) in buf.chunks_exact_mut(4).enumerate() {
        p.copy_from_slice(&[i as u8, (i >> 8) as u8, (i >> 16) as u8, 255]);
    }
    let expected = buf.clone();
    let mut io = Io(buf.as_mut_ptr(), buf.len());
    let rc = stream_renderer_resource_create(args.as_mut_ptr(), &mut io, 1);
    if rc != 0 {
        return Err(format!("resource: {rc}"));
    }
    stream_renderer_ctx_attach_resource(1, 7);
    let wr =
        stream_renderer_transfer_write_iov(7, 1, 0, 4 * w, 0, region.as_mut_ptr(), 0, &mut io, 1);
    buf.fill(0);
    let rd =
        stream_renderer_transfer_read_iov(7, 1, 0, 4 * w, 0, region.as_mut_ptr(), 0, &mut io, 1);
    stream_renderer_ctx_detach_resource(1, 7);
    stream_renderer_resource_unref(7);
    if wr != 0 || rd != 0 || buf != expected {
        return Err(format!(
            "write={wr} read={rd} mismatch={:?}",
            buf.iter().zip(&expected).position(|(a, b)| a != b)
        ));
    }
    println!("RGBA verified {w}x{h}: {} bytes", buf.len());
    Ok(())
}
unsafe fn composer(
    stream: &mut std::os::unix::net::UnixStream,
    buf: &mut [u8],
    io: &mut Io,
) -> Result<(), String> {
    use std::io::{Read, Write};
    let mut region = [0, 0, 0, 0, 1, 1];
    let mut send = |data: &[u8], n: usize| -> Result<Vec<u8>, String> {
        buf[..data.len()].copy_from_slice(data);
        region[3] = data.len() as u32;
        let wr = stream_renderer_transfer_write_iov(9, 1, 0, 0, 0, region.as_mut_ptr(), 0, io, 1);
        if wr != 0 {
            return Err(format!("write {wr}"));
        }
        let mut reply = Vec::new();
        while reply.len() < n {
            let count = (n - reply.len()).min(buf.len());
            region[3] = count as u32;
            let rd =
                stream_renderer_transfer_read_iov(9, 1, 0, 0, 0, region.as_mut_ptr(), 0, io, 1);
            if rd != 0 {
                return Err(format!("read {rd}"));
            }
            reply.extend_from_slice(&buf[..count]);
        }
        Ok(reply)
    };
    let mut hello = [0u8; 18];
    stream.read_exact(&mut hello).map_err(|e| e.to_string())?;
    if &hello[..14] != b"pipe:opengles\0" || hello[14..] != [0; 4] {
        return Err(format!("bad hello {hello:?}"));
    }
    send(&hello[..14], 0)?;
    send(&hello[14..], 0)?;
    let mut queries = 0;
    let mut process = None;
    let mut storage = [0u8; 4096];
    let mut backing = Io(storage.as_mut_ptr(), storage.len());
    struct ProcessPipe;
    impl Drop for ProcessPipe {
        fn drop(&mut self) {
            unsafe {
                stream_renderer_ctx_detach_resource(2, 10);
                stream_renderer_resource_unref(10);
                stream_renderer_context_destroy(2);
            }
        }
    }
    let mut process_id = [0u8; 8];
    for _ in 0..64 {
        let mut packet = [0u8; 128];
        if let Err(e) = stream.read_exact(&mut packet[..8]) {
            if queries >= 2 && e.kind() == std::io::ErrorKind::UnexpectedEof {
                return Ok(());
            }
            return Err(e.to_string());
        }
        let word = |d: &[u8]| u32::from_le_bytes(d[..4].try_into().unwrap()) as usize;
        if &packet[..8] == b"pipe:ope" {
            stream
                .read_exact(&mut packet[8..18])
                .map_err(|e| e.to_string())?;
            if packet[..18] != hello {
                return Err("bad reconnect".into());
            }
            println!("RC additional opengles connection");
            continue;
        }
        if &packet[..8] == b"pipe:GLP" && process.is_none() {
            stream
                .read_exact(&mut packet[8..23])
                .map_err(|e| e.to_string())?;
            if &packet[..19] != b"pipe:GLProcessPipe\0" || word(&packet[19..]) != 100 {
                return Err(format!("process header {:?}", &packet[..23]));
            }
            if stream_renderer_context_create(2, 4, b"proc\0".as_ptr().cast(), 0) != 0 {
                return Err("process context".into());
            }
            let mut args = [10, 0, 64, 1 << 17, 4096, 1, 1, 1, 0, 0, 0];
            if stream_renderer_resource_create(args.as_mut_ptr(), &mut backing, 1) != 0 {
                stream_renderer_context_destroy(2);
                return Err("process resource".into());
            }
            stream_renderer_ctx_attach_resource(2, 10);
            process = Some(ProcessPipe);
            for data in [&packet[..19], &packet[19..23]] {
                storage[..data.len()].copy_from_slice(data);
                let mut area = [0, 0, 0, data.len() as u32, 1, 1];
                if stream_renderer_transfer_write_iov(
                    10,
                    2,
                    0,
                    0,
                    0,
                    area.as_mut_ptr(),
                    0,
                    &mut backing,
                    1,
                ) != 0
                {
                    return Err("process write".into());
                }
            }
            let mut area = [0, 0, 0, 8, 1, 1];
            if stream_renderer_transfer_read_iov(
                10,
                2,
                0,
                0,
                0,
                area.as_mut_ptr(),
                0,
                &mut backing,
                1,
            ) != 0
            {
                return Err("process read".into());
            }
            process_id.copy_from_slice(&storage[..8]);
            stream.write_all(&process_id).map_err(|e| e.to_string())?;
            println!("RC GLProcessPipe established");
            continue;
        }
        let op = word(&packet);
        let len = word(&packet[4..]);
        if !(8..=128).contains(&len) {
            return Err(format!("unexpected header {:?}", &packet[..8]));
        }
        stream
            .read_exact(&mut packet[8..len])
            .map_err(|e| e.to_string())?;
        println!("RC op={op} len={len} args={:?}", &packet[8..len]);
        let n = match (op, len) {
            (10033, 16) if process.is_some() && packet[8..16] == process_id => 0,
            (10000, 8) => 4,
            (10002 | 10003, 20)
                if word(&packet[12..]) == word(&packet[16..]) && word(&packet[12..]) <= 16384 =>
            {
                word(&packet[12..]) + 4
            }
            (10007, 12) => {
                queries += 1;
                4
            }
            _ => return Err(format!("unsupported opcode {op}")),
        };
        let reply = send(&packet[..len], n)?;
        stream.write_all(&reply).map_err(|e| e.to_string())?;
    }
    Err("too many queries".into())
}
unsafe fn pipe_test() -> Result<(), String> {
    let mut args = [9, 0, 64, 1 << 17, 4096, 1, 1, 1, 0, 0, 0];
    let mut buf = [0u8; 4096];
    let mut io = Io(buf.as_mut_ptr(), buf.len());
    let rc = stream_renderer_resource_create(args.as_mut_ptr(), &mut io, 1);
    if rc != 0 {
        return Err(format!("pipe resource: {rc}"));
    }
    stream_renderer_ctx_attach_resource(1, 9);
    let result = (|| {
        use std::io::{Read, Write};
        use std::os::unix::io::FromRawFd;
        use std::os::unix::net::UnixStream;
        if matches!(
            std::env::args().nth(1).as_deref(),
            Some("--hwc" | "--frame")
        ) {
            return composer(&mut UnixStream::from_raw_fd(0), &mut buf, &mut io);
        }
        let mut socket = None;
        let mut request = *b"pipe:opengles\0\0\0\0\0\x10\x27\0\0\x08\0\0\0";
        if std::env::args().nth(1).as_deref() == Some("--pipe-test") {
            let mut stream = UnixStream::from_raw_fd(0);
            let expected = request;
            stream.read_exact(&mut request).map_err(|e| e.to_string())?;
            if request != expected {
                return Err("invalid guest handshake".into());
            }
            socket = Some(stream);
        }
        for data in [&request[..14], &request[14..18], &request[18..]] {
            buf[..data.len()].copy_from_slice(data);
            let mut region = [0, 0, 0, data.len() as u32, 1, 1];
            let wr = stream_renderer_transfer_write_iov(
                9,
                1,
                0,
                0,
                0,
                region.as_mut_ptr(),
                0,
                &mut io,
                1,
            );
            if wr != 0 {
                return Err(format!("pipe write {wr}"));
            }
        }
        let mut region = [0, 0, 0, 4, 1, 1];
        buf.fill(0);
        let rd =
            stream_renderer_transfer_read_iov(9, 1, 0, 0, 0, region.as_mut_ptr(), 0, &mut io, 1);
        let version = u32::from_le_bytes(buf[..4].try_into().unwrap());
        if rd != 0 || version == 0 || version > 1000 {
            return Err(format!("pipe read {rd}, version={version}"));
        }
        if let Some(mut s) = socket {
            s.write_all(&buf[..4]).map_err(|e| e.to_string())?;
        }
        println!("rcGetRendererVersion={version}");
        Ok(())
    })();
    stream_renderer_ctx_detach_resource(1, 9);
    stream_renderer_resource_unref(9);
    result
}
fn main() -> Result<(), String> {
    static COOKIE: u8 = 0;
    let mut params = [
        Param(1, &COOKIE as *const _ as u64),
        Param(2, 1 | 8 | 16),
        Param(3, fence as *const () as u64),
        Param(4, 540),
        Param(5, 960),
    ];
    // Isolate unstable SDK ABI in this short-lived child process.
    unsafe {
        alarm(15);
        let rc = stream_renderer_init(params.as_mut_ptr(), params.len() as u64);
        if rc != 0 {
            return Err(format!("renderer init: {rc}"));
        }
        println!("gfxstream init OK");
        let rc = stream_renderer_context_create(1, 5, b"gawai\0".as_ptr().cast(), 0);
        let result = if rc == 0 {
            let test = if std::env::args().nth(1).as_deref() == Some("--frame") {
                pipe_test() // No host pattern in guest frame mode.
            } else {
                pixels().and_then(|_| pipe_test())
            };
            stream_renderer_context_destroy(1);
            test
        } else {
            Err(format!("context: {rc}"))
        };
        stream_renderer_teardown();
        result?;
        println!("gfxstream host context OK");
    }
    Ok(())
}
