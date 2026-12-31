//! Klien minimal gRPC/HTTP2 (h2c) untuk `streamScreenshot` Android Emulator.
//!
//! Tanpa crate eksternal: hanya `std::net::TcpStream`, frame HTTP/2, HPACK
//! statis, dan wire format protobuf `android.emulation.control.EmulatorController`.
//! Emulator mengirim frame RGBA8888 (byte B,G,R,A, dari atas ke bawah) setiap
//! kali layar berubah — tanpa polling, tanpa encode/decode PNG, dan tanpa
//! `adb screencap` yang memakan ± 0,5 dtk per frame.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";
const STREAM_SCREENSHOT: &str = "/android.emulation.control.EmulatorController/streamScreenshot";
const FRAME_DATA: u8 = 0;
const FRAME_HEADERS: u8 = 1;
const FRAME_RST_STREAM: u8 = 3;
const FRAME_SETTINGS: u8 = 4;
const FRAME_PING: u8 = 6;
const FRAME_WINDOW_UPDATE: u8 = 8;

const FLAG_ACK: u8 = 0x1;
const FLAG_END_STREAM: u8 = 0x1;
const FLAG_END_HEADERS: u8 = 0x4;

/// Frame mentah RGBA8888 (B,G,R,A per piksel, baris atas ke bawah).
#[derive(Clone, Debug)]
pub struct RawFrame {
    pub seq: u64,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub timestamp_us: u64,
}

pub struct StreamClient {
    sock: TcpStream,
    h2_buf: Vec<u8>,
    grpc_buf: Vec<u8>,
    win_pending: u32,
}

fn h2_frame(typ: u8, flags: u8, sid: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(9 + payload.len());
    let len = (payload.len() as u32).to_be_bytes();
    out.extend_from_slice(&len[1..4]);
    out.push(typ);
    out.push(flags);
    out.extend_from_slice(&sid.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

/// HPACK literal header (tanpa indexing dinamis di sisi klien).
fn hpack_lit(name: &str, value: &str) -> Vec<u8> {
    let n = name.as_bytes();
    let v = value.as_bytes();
    let mut out = Vec::with_capacity(3 + n.len() + v.len());
    out.push(0x00); // literal tanpa indexing
    out.push(n.len() as u8);
    out.extend_from_slice(n);
    out.push(v.len() as u8);
    out.extend_from_slice(v);
    out
}

fn varint_put(out: &mut Vec<u8>, mut v: u64) {
    while v >= 128 {
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn varint_get(data: &[u8], i: &mut usize) -> Result<u64, String> {
    let mut v = 0u64;
    let mut shift = 0u32;
    loop {
        let &b = data
            .get(*i)
            .ok_or_else(|| "protobuf terpotong".to_string())?;
        *i += 1;
        v |= ((b & 0x7f) as u64) << shift;
        if b & 0x80 == 0 {
            return Ok(v);
        }
        shift += 7;
        if shift > 63 {
            return Err("varint protobuf terlalu panjang".into());
        }
    }
}

#[cfg(test)]
fn field_len_delimited(out: &mut Vec<u8>, field: u64, data: &[u8]) {
    varint_put(out, (field << 3) | 2);
    varint_put(out, data.len() as u64);
    out.extend_from_slice(data);
}

fn field_varint(out: &mut Vec<u8>, field: u64, v: u64) {
    varint_put(out, field << 3);
    varint_put(out, v);
}

/// `ImageFormat { format: RGBA8888(1), width, height }`.
fn request_payload(width: u32, height: u32) -> Vec<u8> {
    let mut fmt = Vec::with_capacity(10);
    field_varint(&mut fmt, 1, 1);
    if width > 0 {
        field_varint(&mut fmt, 3, width as u64);
    }
    if height > 0 {
        field_varint(&mut fmt, 4, height as u64);
    }
    let mut out = Vec::with_capacity(5 + fmt.len());
    out.push(0); // grpc compressed flag
    out.extend_from_slice(&(fmt.len() as u32).to_be_bytes());
    out.extend_from_slice(&fmt);
    out
}

/// Parse pesan `Image` protobuf menjadi `RawFrame`.
pub fn parse_image(msg: &[u8]) -> Result<Option<RawFrame>, String> {
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bgra: Option<Vec<u8>> = None;
    let mut seq = 0u64;
    let mut timestamp_us = 0u64;
    let mut i = 0usize;
    while i < msg.len() {
        let key = varint_get(msg, &mut i)?;
        let field = key >> 3;
        let wire = key & 7;
        match wire {
            0 => {
                let v = varint_get(msg, &mut i)?;
                match field {
                    5 => seq = v,
                    6 => timestamp_us = v,
                    _ => {}
                }
            }
            2 => {
                let n = varint_get(msg, &mut i)? as usize;
                let end = i
                    .checked_add(n)
                    .ok_or_else(|| "panjang field jelek".to_string())?;
                let chunk = msg
                    .get(i..end)
                    .ok_or_else(|| "field terpotong".to_string())?;
                i = end;
                match field {
                    4 => bgra = Some(chunk.to_vec()),
                    1 => {
                        // ImageFormat: field 3 = width, field 4 = height
                        let mut j = 0usize;
                        while j < chunk.len() {
                            let k = varint_get(chunk, &mut j)?;
                            let f = k >> 3;
                            let w = k & 7;
                            if w == 0 {
                                let v = varint_get(chunk, &mut j)?;
                                if f == 3 {
                                    width = v.min(u32::MAX as u64) as u32;
                                } else if f == 4 {
                                    height = v.min(u32::MAX as u64) as u32;
                                }
                            } else if w == 2 {
                                let m = varint_get(chunk, &mut j)? as usize;
                                j = j
                                    .checked_add(m)
                                    .filter(|&end| end <= chunk.len())
                                    .ok_or_else(|| "ImageFormat terpotong".to_string())?;
                            } else {
                                return Err("wire type ImageFormat tidak dikenal".into());
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => return Err("wire type Image tidak dikenal".into()),
        }
    }
    let Some(bgra) = bgra else {
        return Ok(None);
    };
    if width == 0 || height == 0 || bgra.is_empty() {
        return Ok(None);
    }
    let need = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "ukuran frame terlalu besar".to_string())?;
    if bgra.len() != need {
        return Err(format!(
            "ukuran piksel tidak cocok: {} vs {need}",
            bgra.len()
        ));
    }
    Ok(Some(RawFrame {
        seq,
        width,
        height,
        bgra,
        timestamp_us,
    }))
}

/// Nama header statis HPACK tambahan gRPC (dari RFC 7541 + registry gRPC).
fn hpack_static_name(idx: u64) -> Option<&'static [u8]> {
    match idx {
        8 => Some(b":status"),
        23 => Some(b"authorization"),
        31 => Some(b"content-type"),
        62 => Some(b"grpc-encoding"),
        63 => Some(b"grpc-accept-encoding"),
        64 => Some(b"grpc-message"),
        65 => Some(b"grpc-status"),
        _ => None,
    }
}

/// HPACK ringkas untuk membaca `grpc-status` dari trailers bila ada.
fn hpack_status(block: &[u8]) -> Option<u32> {
    let mut i = 0usize;
    let mut status = None;
    while i < block.len() {
        let b = block[i];
        i += 1;
        if b & 0x80 != 0 {
            // Header terindeks penuh (tidak membawa nilai baru).
            let mut idx = (b & 0x7f) as u64;
            if idx == 127 {
                idx = 127 + varint_get(block, &mut i).ok()?;
            }
            if idx == 65 {
                status = Some(0);
            }
            continue;
        }
        if b & 0x20 != 0 {
            // Dynamic table size update.
            let _ = varint_get(block, &mut i).ok()?;
            continue;
        }
        // Literal header: 6-bit name index (0 = nama ditulis eksplisit).
        let mut idx = (b & 0x3f) as u64;
        if idx == 63 {
            idx = 63 + varint_get(block, &mut i).ok()?;
        }
        let name: &[u8] = if idx == 0 {
            let nlen = *block.get(i)? as usize;
            i += 1;
            let n = block.get(i..i + nlen)?;
            i += nlen;
            n
        } else {
            hpack_static_name(idx)?
        };
        let vlen = *block.get(i)? as usize;
        i += 1;
        let val = block.get(i..i + vlen)?;
        i += vlen;
        if name == b"grpc-status" {
            status = std::str::from_utf8(val).ok()?.parse().ok();
        }
    }
    status
}

impl StreamClient {
    /// Buka koneksi h2c dan mulai `streamScreenshot` dengan ukuran yang diminta.
    pub fn connect(port: u16, token: &str, width: u32, height: u32) -> Result<Self, String> {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let mut sock = TcpStream::connect_timeout(&addr, Duration::from_millis(1200))
            .map_err(|e| format!("gRPC {port}: {e}"))?;
        sock.set_nodelay(true)
            .map_err(|e| format!("gRPC nodelay: {e}"))?;
        sock.set_read_timeout(Some(Duration::from_millis(220)))
            .map_err(|e| format!("gRPC timeout: {e}"))?;

        // SETTINGS: perbesar window stream (8 MB) + connection window (16 MB)
        // agar frame RGBA 0,9 MB tidak menunggu WINDOW_UPDATE berulang kali.
        let mut settings = Vec::new();
        settings.extend_from_slice(&4u16.to_be_bytes()); // SETTINGS_INITIAL_WINDOW_SIZE
        settings.extend_from_slice(&(8u32 * 1024 * 1024).to_be_bytes());
        let mut init = Vec::new();
        init.extend_from_slice(PREFACE);
        init.extend_from_slice(&h2_frame(FRAME_SETTINGS, 0, 0, &settings));
        init.extend_from_slice(&h2_frame(
            FRAME_WINDOW_UPDATE,
            0,
            0,
            &(16u32 * 1024 * 1024).to_be_bytes(),
        ));

        let mut headers = vec![0x83, 0x86]; // :method POST, :scheme http
        headers.extend_from_slice(&hpack_lit(":path", STREAM_SCREENSHOT));
        headers.extend_from_slice(&hpack_lit(":authority", &format!("127.0.0.1:{port}")));
        headers.extend_from_slice(&hpack_lit("content-type", "application/grpc"));
        headers.extend_from_slice(&hpack_lit("te", "trailers"));
        headers.extend_from_slice(&hpack_lit("authorization", &format!("Bearer {token}")));
        init.extend_from_slice(&h2_frame(FRAME_HEADERS, FLAG_END_HEADERS, 1, &headers));
        init.extend_from_slice(&h2_frame(
            FRAME_DATA,
            FLAG_END_STREAM,
            1,
            &request_payload(width, height),
        ));
        sock.write_all(&init)
            .map_err(|e| format!("gRPC kirim permintaan: {e}"))?;

        Ok(Self {
            sock,
            h2_buf: Vec::with_capacity(64 * 1024),
            grpc_buf: Vec::with_capacity(1024 * 1024),
            win_pending: 0,
        })
    }

    fn send_frame(&mut self, typ: u8, flags: u8, sid: u32, payload: &[u8]) -> Result<(), String> {
        self.sock
            .write_all(&h2_frame(typ, flags, sid, payload))
            .map_err(|e| format!("gRPC kirim frame: {e}"))
    }

    fn pump_window(&mut self) -> Result<(), String> {
        if self.win_pending >= 65536 {
            let inc = self.win_pending.to_be_bytes();
            self.win_pending = 0;
            self.send_frame(FRAME_WINDOW_UPDATE, 0, 0, &inc)?;
            self.send_frame(FRAME_WINDOW_UPDATE, 0, 1, &inc)?;
        }
        Ok(())
    }

    /// Tarik satu frame berikutnya. `Ok(None)` = belum ada frame baru (timeout).
    pub fn next_frame(&mut self) -> Result<Option<RawFrame>, String> {
        let mut tmp = [0u8; 32768];
        loop {
            // Cek apakah sudah ada satu pesan gRPC lengkap di buffer.
            if let Some(frame) = self.take_grpc_message()? {
                return Ok(Some(frame));
            }
            match self.sock.read(&mut tmp) {
                Ok(0) => return Err("gRPC menutup koneksi".into()),
                Ok(n) => self.h2_buf.extend_from_slice(&tmp[..n]),
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    return Ok(None);
                }
                Err(e) => return Err(format!("gRPC baca: {e}")),
            }
            // Proses semua frame HTTP/2 yang sudah lengkap di buffer.
            while self.h2_buf.len() >= 9 {
                let len = ((self.h2_buf[0] as usize) << 16)
                    | ((self.h2_buf[1] as usize) << 8)
                    | self.h2_buf[2] as usize;
                if self.h2_buf.len() < 9 + len {
                    break;
                }
                let typ = self.h2_buf[3];
                let flags = self.h2_buf[4];
                let sid = u32::from_be_bytes([
                    self.h2_buf[5] & 0x7f,
                    self.h2_buf[6],
                    self.h2_buf[7],
                    self.h2_buf[8],
                ]);
                if typ == FRAME_DATA && sid == 1 {
                    self.win_pending += len as u32;
                    self.grpc_buf.extend_from_slice(&self.h2_buf[9..9 + len]);
                    self.h2_buf.drain(..9 + len);
                    self.pump_window()?;
                    continue;
                }
                let payload: Vec<u8> = self.h2_buf[9..9 + len].to_vec();
                self.h2_buf.drain(..9 + len);
                match typ {
                    FRAME_SETTINGS => {
                        if flags & FLAG_ACK == 0 {
                            self.send_frame(FRAME_SETTINGS, FLAG_ACK, 0, &[])?;
                        }
                    }
                    FRAME_PING => {
                        if flags & FLAG_ACK == 0 {
                            self.send_frame(FRAME_PING, FLAG_ACK, 0, &payload)?;
                        }
                    }
                    FRAME_WINDOW_UPDATE | FRAME_HEADERS => {
                        if typ == FRAME_HEADERS {
                            if let Some(status) = hpack_status(&payload) {
                                if status != 0 {
                                    return Err(format!("gRPC grpc-status={status}"));
                                }
                            }
                        }
                    }
                    FRAME_RST_STREAM => {
                        let code = if payload.len() >= 4 {
                            u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]])
                        } else {
                            0
                        };
                        return Err(format!("gRPC RST_STREAM sid={sid} code={code}"));
                    }
                    FRAME_DATA => {}
                    _ => {}
                }
            }
        }
    }

    fn take_grpc_message(&mut self) -> Result<Option<RawFrame>, String> {
        while self.grpc_buf.len() >= 5 {
            let len = u32::from_be_bytes([
                self.grpc_buf[1],
                self.grpc_buf[2],
                self.grpc_buf[3],
                self.grpc_buf[4],
            ]) as usize;
            if len > 16 * 1024 * 1024 || self.grpc_buf[0] != 0 {
                return Err("ukuran atau kompresi frame gRPC tidak didukung".into());
            }
            if self.grpc_buf.len() < 5 + len {
                return Ok(None);
            }
            let frame = parse_image(&self.grpc_buf[5..5 + len])?;
            self.grpc_buf.drain(..5 + len);
            if let Some(frame) = frame {
                return Ok(Some(frame));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_truncated_format() {
        let mut data = vec![];
        field_len_delimited(&mut data, 1, &[24, 1, 32, 1, 10, 8]);
        field_len_delimited(&mut data, 4, &[0; 4]);
        assert!(parse_image(&data).is_err());
    }

    #[test]
    fn frame_h2_header() {
        let f = h2_frame(FRAME_DATA, FLAG_END_STREAM, 1, &[1, 2, 3]);
        assert_eq!(&f[..9], &[0, 0, 3, 0, 1, 0, 0, 0, 1]);
        assert_eq!(&f[9..], &[1, 2, 3]);
    }

    #[test]
    fn permintaan_stream_screenshot() {
        let p = request_payload(360, 640);
        assert_eq!(p[0], 0);
        assert_eq!(
            u32::from_be_bytes([p[1], p[2], p[3], p[4]]) as usize,
            p.len() - 5
        );
        // field 1 = 1 (RGBA8888), field 3 = 360, field 4 = 640
        assert_eq!(&p[5..], &[0x08, 0x01, 0x18, 0xe8, 0x02, 0x20, 0x80, 0x05]);
    }

    #[test]
    fn parse_image_valid() {
        let mut inner = Vec::new();
        field_varint(&mut inner, 3, 2);
        field_varint(&mut inner, 4, 2);
        let mut msg = Vec::new();
        field_len_delimited(&mut msg, 1, &inner);
        field_len_delimited(
            &mut msg,
            4,
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        );
        field_varint(&mut msg, 5, 7);
        field_varint(&mut msg, 6, 123456);
        let f = parse_image(&msg).unwrap().unwrap();
        assert_eq!(
            (f.width, f.height, f.seq, f.timestamp_us),
            (2, 2, 7, 123456)
        );
        assert_eq!(f.bgra.len(), 16);
    }

    #[test]
    fn parse_image_tolak_ukuran_salah() {
        let mut inner = Vec::new();
        field_varint(&mut inner, 3, 2);
        field_varint(&mut inner, 4, 2);
        let mut msg = Vec::new();
        field_len_delimited(&mut msg, 1, &inner);
        field_len_delimited(&mut msg, 4, &[0; 8]);
        assert!(parse_image(&msg).is_err());
    }

    #[test]
    fn hpack_status_trailers() {
        let mut b = vec![0x40, 11];
        b.extend_from_slice(b"grpc-status");
        b.push(1);
        b.push(b'0');
        assert_eq!(hpack_status(&b), Some(0));
        b[14] = b'3';
        assert_eq!(hpack_status(&b), Some(3));
    }
}
