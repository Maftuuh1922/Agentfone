//! Host network and location shared by the lite runtime and the VM launcher.
//! Network stays off until Settings or MCP turns it on. Location starts empty.
use std::{
    fs,
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::Duration,
};

#[derive(Clone)]
pub struct Fix {
    pub lat: f64,
    pub lon: f64,
    pub accuracy: f32,
}

#[derive(Clone)]
struct Reply {
    method: String,
    host: String,
    path: String,
    status: u16,
    body: Vec<u8>,
}

#[derive(Clone, Copy)]
pub struct Cursor {
    pub play: usize,
    pub route_at: usize,
}

struct State {
    network: bool,
    fix: Option<Fix>,
    route: Vec<Fix>,
    route_at: usize,
    tape: Vec<Reply>,
    play: usize,
    record: bool,
    logs: Vec<String>,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(State {
            network: read_flag(),
            fix: None,
            route: Vec::new(),
            route_at: 0,
            tape: Vec::new(),
            play: 0,
            record: false,
            logs: Vec::new(),
        })
    })
}

fn dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("AGENTFONE_STATE") {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".agentfone")
}

fn read_flag() -> bool {
    fs::read_to_string(dir().join("network"))
        .map(|text| text.trim() == "on")
        .unwrap_or(false)
}

pub fn network_on() -> bool {
    state().lock().map(|s| s.network).unwrap_or(false) || read_flag()
}

pub fn set_network(on: bool) {
    if let Ok(mut state) = state().lock() {
        state.network = on;
        let _ = fs::create_dir_all(dir());
        let _ = fs::write(dir().join("network"), if on { "on\n" } else { "off\n" });
        state
            .logs
            .push(format!("network {}", if on { "on" } else { "off" }));
    }
}

pub fn set_deterministic(on: bool) {
    if let Ok(mut state) = state().lock() {
        state.record = on;
        state.play = 0;
        if on {
            state.tape = load_tape();
        }
    }
}

pub fn cursor() -> Cursor {
    state()
        .lock()
        .map(|state| Cursor {
            play: state.play,
            route_at: state.route_at,
        })
        .unwrap_or(Cursor {
            play: 0,
            route_at: 0,
        })
}

pub fn restore(cursor: Cursor) {
    if let Ok(mut state) = state().lock() {
        state.play = cursor.play;
        state.route_at = cursor.route_at;
    }
}

pub fn take_logs() -> Vec<String> {
    state()
        .lock()
        .map(|mut state| std::mem::take(&mut state.logs))
        .unwrap_or_default()
}

pub fn set_location(lat: f64, lon: f64, accuracy: f32) {
    if let Ok(mut state) = state().lock() {
        state.fix = Some(Fix { lat, lon, accuracy });
        state.route.clear();
        state.route_at = 0;
        state
            .logs
            .push(format!("location {lat:.5} {lon:.5} accuracy {accuracy:.1}"));
    }
    push_vm_location();
}

pub fn clear_location() {
    if let Ok(mut state) = state().lock() {
        state.fix = None;
        state.route.clear();
        state.route_at = 0;
        state.logs.push("location cleared".into());
    }
}

pub fn peek_location() -> Option<Fix> {
    let state = state().lock().ok()?;
    if !state.route.is_empty() {
        return state
            .route
            .get(state.route_at.min(state.route.len() - 1))
            .cloned();
    }
    state.fix.clone()
}

pub fn location() -> Option<Fix> {
    let mut state = state().lock().ok()?;
    if !state.route.is_empty() {
        let fix = state.route[state.route_at.min(state.route.len() - 1)].clone();
        if state.route_at + 1 < state.route.len() {
            state.route_at += 1;
        }
        state.fix = Some(fix.clone());
        state.logs.push(format!(
            "location {:.5} {:.5} accuracy {:.1}",
            fix.lat, fix.lon, fix.accuracy
        ));
        return Some(fix);
    }
    let fix = state.fix.clone()?;
    state.logs.push(format!(
        "location {:.5} {:.5} accuracy {:.1}",
        fix.lat, fix.lon, fix.accuracy
    ));
    Some(fix)
}

pub fn play_route(path: &str, speed: f64) -> Result<usize, String> {
    let text = fs::read_to_string(path).map_err(|err| err.to_string())?;
    let mut route = Vec::new();
    for chunk in text.split("<trkpt").skip(1) {
        route.push(Fix {
            lat: attr(chunk, "lat")?,
            lon: attr(chunk, "lon")?,
            accuracy: 5.0,
        });
    }
    if route.is_empty() {
        return Err("GPX has no trkpt".into());
    }
    let count = route.len();
    if let Ok(mut state) = state().lock() {
        state.fix = route.first().cloned();
        state.route = route;
        state.route_at = 0;
        state
            .logs
            .push(format!("route {count} points speed {speed}"));
    }
    let _ = speed;
    push_vm_location();
    Ok(count)
}

fn attr(chunk: &str, name: &str) -> Result<f64, String> {
    let key = format!("{name}=\"");
    let start = chunk.find(&key).ok_or_else(|| format!("missing {name}"))? + key.len();
    let end = chunk[start..]
        .find('"')
        .ok_or_else(|| format!("bad {name}"))?;
    chunk[start..start + end]
        .parse()
        .map_err(|_| format!("bad {name}"))
}

pub fn request(method: &str, url: &str, allowed: bool) -> Result<(u16, Vec<u8>), String> {
    let (host, path, port, tls) = split_url(url)?;
    let mut guard = state().lock().map_err(|_| "radio lock".to_string())?;
    if !allowed {
        guard.logs.push(format!("{method} {host} {path} denied"));
        return Err("INTERNET permission missing".into());
    }
    if guard.record && guard.play < guard.tape.len() {
        let reply = guard.tape[guard.play].clone();
        guard.play += 1;
        guard.logs.push(format!(
            "{method} {host} {path} {} {} replay",
            reply.status,
            reply.body.len()
        ));
        return Ok((reply.status, reply.body));
    }
    if !guard.network && !read_flag() {
        guard.logs.push(format!("{method} {host} {path} offline"));
        return Err("network is off".into());
    }
    guard.network = true;
    drop(guard);
    let (status, body) = fetch(method, &host, &path, port, tls)?;
    if let Ok(mut guard) = state().lock() {
        guard
            .logs
            .push(format!("{method} {host} {path} {status} {}", body.len()));
        if guard.record {
            guard.tape.push(Reply {
                method: method.into(),
                host,
                path,
                status,
                body: body.clone(),
            });
            save_tape(&guard.tape);
            guard.play = guard.tape.len();
        }
    }
    Ok((status, body))
}

pub fn resolve(host: &str, allowed: bool) -> Result<String, String> {
    if !allowed {
        return Err("INTERNET permission missing".into());
    }
    if !network_on() {
        return Err("network is off".into());
    }
    let addr = (host, 0)
        .to_socket_addrs()
        .map_err(|err| err.to_string())?
        .next()
        .ok_or_else(|| "dns failed".to_string())?;
    if let Ok(mut state) = state().lock() {
        state.logs.push(format!("dns {host} {}", addr.ip()));
    }
    Ok(addr.ip().to_string())
}

pub fn connect(host: &str, port: u16, allowed: bool, tls: bool) -> Result<Vec<u8>, String> {
    if !allowed {
        return Err("INTERNET permission missing".into());
    }
    if !network_on() {
        return Err("network is off".into());
    }
    let scheme = if tls { "https" } else { "http" };
    let url = format!("{scheme}://{host}:{port}/");
    let (_, body) = request("GET", &url, allowed)?;
    Ok(body)
}

fn split_url(url: &str) -> Result<(String, String, u16, bool), String> {
    let (tls, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err("unsupported url".into());
    };
    let (hostport, path) = rest.split_once('/').unwrap_or((rest, ""));
    let path = format!("/{path}");
    let (host, port) = if let Some((host, port)) = hostport.rsplit_once(':') {
        (
            host.to_string(),
            port.parse().map_err(|_| "bad port".to_string())?,
        )
    } else {
        (hostport.to_string(), if tls { 443 } else { 80 })
    };
    Ok((host, path, port, tls))
}

fn fetch(
    method: &str,
    host: &str,
    path: &str,
    port: u16,
    tls: bool,
) -> Result<(u16, Vec<u8>), String> {
    let addr = (host, port)
        .to_socket_addrs()
        .map_err(|err| err.to_string())?
        .next()
        .ok_or_else(|| "dns failed".to_string())?;
    let stream =
        TcpStream::connect_timeout(&addr, Duration::from_secs(5)).map_err(|err| err.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|err| err.to_string())?;
    let request = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    let raw = if tls {
        tls_roundtrip(stream, host, request.as_bytes())?
    } else {
        plain_roundtrip(stream, request.as_bytes())?
    };
    parse_http(&raw)
}

fn plain_roundtrip(mut stream: TcpStream, request: &[u8]) -> Result<Vec<u8>, String> {
    stream.write_all(request).map_err(|err| err.to_string())?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|err| err.to_string())?;
    Ok(raw)
}

#[allow(deprecated)]
fn tls_roundtrip(stream: TcpStream, host: &str, request: &[u8]) -> Result<Vec<u8>, String> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    if let Ok(path) = std::env::var("AGENTFONE_TEST_CA") {
        if let Ok(pem) = fs::read(&path) {
            let mut reader = pem.as_slice();
            for cert in rustls_pem_certs(&mut reader) {
                let _ = roots.add(cert);
            }
        }
    }
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|err| err.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name =
        rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|err| err.to_string())?;
    let mut conn = rustls::ClientConnection::new(std::sync::Arc::new(config), name)
        .map_err(|err| err.to_string())?;
    let mut stream = stream;
    let mut tls = rustls::Stream::new(&mut conn, &mut stream);
    tls.write_all(request).map_err(|err| err.to_string())?;
    let mut raw = Vec::new();
    let _ = tls.read_to_end(&mut raw);
    Ok(raw)
}

fn rustls_pem_certs(reader: &mut dyn Read) -> Vec<rustls::pki_types::CertificateDer<'static>> {
    let mut bytes = Vec::new();
    let _ = reader.read_to_end(&mut bytes);
    let text = String::from_utf8_lossy(&bytes);
    let mut certs = Vec::new();
    for block in text.split("-----BEGIN CERTIFICATE-----").skip(1) {
        let Some(body) = block.split("-----END CERTIFICATE-----").next() else {
            continue;
        };
        let cleaned: String = body.chars().filter(|c| !c.is_whitespace()).collect();
        if let Ok(der) = decode_b64(&cleaned) {
            certs.push(rustls::pki_types::CertificateDer::from(der));
        }
    }
    certs
}

fn decode_b64(text: &str) -> Result<Vec<u8>, ()> {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0;
    for byte in text.bytes() {
        if byte == b'=' {
            break;
        }
        let Some(value) = TABLE.iter().position(|item| *item == byte) else {
            return Err(());
        };
        buf = (buf << 6) | value as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Ok(out)
}

fn parse_http(raw: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "bad http".to_string())?;
    let head = std::str::from_utf8(&raw[..split]).map_err(|_| "bad http".to_string())?;
    let body = &raw[split + 4..];
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "bad status".to_string())?;
    let body = if head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        dechunk(body)?
    } else {
        body.to_vec()
    };
    Ok((status, body))
}

fn dechunk(mut data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let line = data
            .split(|b| *b == b'\n')
            .next()
            .ok_or_else(|| "bad chunk".to_string())?;
        let hex = std::str::from_utf8(line)
            .map_err(|_| "bad chunk".to_string())?
            .trim();
        let size = usize::from_str_radix(hex, 16).map_err(|_| "bad chunk".to_string())?;
        data = &data[line.len() + 1..];
        if size == 0 {
            break;
        }
        if data.len() < size {
            return Err("short chunk".into());
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size..];
        if data.starts_with(b"\r\n") {
            data = &data[2..];
        }
    }
    Ok(out)
}

fn tape_path() -> PathBuf {
    dir().join("net-tape.bin")
}

fn save_tape(tape: &[Reply]) {
    let mut out = Vec::new();
    for reply in tape {
        for part in [
            reply.method.as_bytes(),
            reply.host.as_bytes(),
            reply.path.as_bytes(),
        ] {
            out.extend_from_slice(&(part.len() as u32).to_le_bytes());
            out.extend_from_slice(part);
        }
        out.extend_from_slice(&reply.status.to_le_bytes());
        out.extend_from_slice(&(reply.body.len() as u32).to_le_bytes());
        out.extend_from_slice(&reply.body);
    }
    let _ = fs::create_dir_all(dir());
    let _ = fs::write(tape_path(), out);
}

fn load_tape() -> Vec<Reply> {
    let Ok(bytes) = fs::read(tape_path()) else {
        return Vec::new();
    };
    let mut at = 0;
    let mut tape = Vec::new();
    let read_str = |bytes: &[u8], at: &mut usize| -> Option<String> {
        let len = u32::from_le_bytes(bytes.get(*at..*at + 4)?.try_into().ok()?) as usize;
        *at += 4;
        let text = std::str::from_utf8(bytes.get(*at..*at + len)?)
            .ok()?
            .to_owned();
        *at += len;
        Some(text)
    };
    while at < bytes.len() {
        let Some(method) = read_str(&bytes, &mut at) else {
            break;
        };
        let Some(host) = read_str(&bytes, &mut at) else {
            break;
        };
        let Some(path) = read_str(&bytes, &mut at) else {
            break;
        };
        let Some(status) = bytes
            .get(at..at + 2)
            .and_then(|s| s.try_into().ok())
            .map(u16::from_le_bytes)
        else {
            break;
        };
        at += 2;
        let Some(len) = bytes
            .get(at..at + 4)
            .and_then(|s| s.try_into().ok())
            .map(|b| u32::from_le_bytes(b) as usize)
        else {
            break;
        };
        at += 4;
        let Some(body) = bytes.get(at..at + len) else {
            break;
        };
        at += len;
        tape.push(Reply {
            method,
            host,
            path,
            status,
            body: body.to_vec(),
        });
    }
    tape
}

pub fn push_vm_location() {
    let Some(fix) = peek_location() else {
        return;
    };
    let port = std::env::var("GW_ADB_PORT").unwrap_or_else(|_| "5555".into());
    let target = format!("127.0.0.1:{port}");
    let lon = fix.lon.to_string();
    let lat = fix.lat.to_string();
    let _ = std::process::Command::new("adb")
        .args(["-s", &target, "emu", "geo", "fix", &lon, &lat])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let pair = format!("{lat},{lon}");
    let _ = std::process::Command::new("adb")
        .args([
            "-s",
            &target,
            "shell",
            "cmd",
            "location",
            "providers",
            "set-test-provider-location",
            "gps",
            "--location",
            &pair,
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        LOCK.lock().unwrap_or_else(|err| err.into_inner())
    }

    #[test]
    fn offline_request_is_refused() {
        let _guard = lock();
        set_network(false);
        let err = request("GET", "http://127.0.0.1:9/", true).unwrap_err();
        assert!(err.contains("off"));
    }

    #[test]
    fn local_http_and_replay() {
        let _guard = lock();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0; 256];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello");
            }
        });
        let dir = std::env::temp_dir().join(format!("agentfone-radio-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        std::env::set_var("AGENTFONE_STATE", &dir);
        set_network(true);
        set_deterministic(true);
        let _ = fs::remove_file(dir.join("net-tape.bin"));
        set_deterministic(true);
        let url = format!("http://127.0.0.1:{port}/hi");
        let (status, body) = request("GET", &url, true).unwrap();
        assert_eq!(status, 200);
        assert_eq!(body, b"hello");
        set_network(false);
        restore(Cursor {
            play: 0,
            route_at: 0,
        });
        set_network(true);
        let (status, body) = request("GET", &url, true).unwrap();
        assert_eq!(status, 200);
        assert_eq!(body, b"hello");
        set_deterministic(false);
        set_network(false);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn gpx_route_advances() {
        let _guard = lock();
        let path = std::env::temp_dir().join("agentfone-route.gpx");
        fs::write(
            &path,
            r#"<gpx><trk><trkseg>
            <trkpt lat="-6.20000" lon="106.81666"></trkpt>
            <trkpt lat="-6.21000" lon="106.82000"></trkpt>
            </trkseg></trk></gpx>"#,
        )
        .unwrap();
        play_route(path.to_str().unwrap(), 1.0).unwrap();
        let first = location().unwrap();
        let second = location().unwrap();
        assert!((first.lat + 6.2).abs() < 0.0001);
        assert!((second.lat + 6.21).abs() < 0.0001);
        clear_location();
    }

    #[test]
    fn local_https_uses_the_test_ca() {
        let _guard = lock();
        let dir = std::env::temp_dir().join(format!("agentfone-tls-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let ca = dir.join("ca.pem");
        let ca_key = dir.join("ca.key");
        let cert = dir.join("cert.pem");
        let key = dir.join("key.pem");
        let csr = dir.join("cert.csr");
        let run = |args: &[&str]| {
            std::process::Command::new("openssl")
                .args(args)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap()
                .success()
        };
        assert!(run(&[
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-days",
            "1",
            "-subj",
            "/CN=agentfone-test-ca",
            "-keyout",
            ca_key.to_str().unwrap(),
            "-out",
            ca.to_str().unwrap(),
        ]));
        assert!(run(&[
            "req",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-subj",
            "/CN=127.0.0.1",
            "-keyout",
            key.to_str().unwrap(),
            "-out",
            csr.to_str().unwrap(),
        ]));
        let ext = dir.join("ext.cnf");
        fs::write(
            &ext,
            "basicConstraints=CA:FALSE\nsubjectAltName=IP:127.0.0.1\n",
        )
        .unwrap();
        assert!(run(&[
            "x509",
            "-req",
            "-in",
            csr.to_str().unwrap(),
            "-CA",
            ca.to_str().unwrap(),
            "-CAkey",
            ca_key.to_str().unwrap(),
            "-CAcreateserial",
            "-days",
            "1",
            "-extfile",
            ext.to_str().unwrap(),
            "-out",
            cert.to_str().unwrap(),
        ]));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let mut server = std::process::Command::new("openssl")
            .args([
                "s_server",
                "-quiet",
                "-accept",
                &port.to_string(),
                "-cert",
                cert.to_str().unwrap(),
                "-key",
                key.to_str().unwrap(),
                "-www",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        thread::sleep(std::time::Duration::from_millis(200));
        std::env::set_var("AGENTFONE_STATE", &dir);
        std::env::set_var("AGENTFONE_TEST_CA", &ca);
        set_deterministic(false);
        set_network(true);
        let url = format!("https://127.0.0.1:{port}/");
        let result = request("GET", &url, true);
        let _ = server.kill();
        let _ = server.wait();
        set_network(false);
        let _ = fs::remove_dir_all(&dir);
        let (status, body) = result.unwrap();
        assert_eq!(status, 200);
        assert!(!body.is_empty());
    }
}
