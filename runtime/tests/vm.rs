//! VM manifest download against a local fake server. No release is published.
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    thread,
};

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("agentfone-vm-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sha256_hex(data: &[u8]) -> String {
    let out = Command::new("sha256sum")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            child.stdin.take().unwrap().write_all(data).unwrap();
            child.wait_with_output()
        })
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned()
}

fn sign(manifest: &Path, key: &Path, sig: &Path) {
    let status = Command::new("openssl")
        .args([
            "pkeyutl",
            "-sign",
            "-inkey",
            key.to_str().unwrap(),
            "-rawin",
            "-in",
            manifest.to_str().unwrap(),
            "-out",
            sig.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
}

fn pubkey_hex(key: &Path) -> String {
    let der = Command::new("openssl")
        .args([
            "pkey",
            "-in",
            key.to_str().unwrap(),
            "-pubout",
            "-outform",
            "DER",
        ])
        .output()
        .unwrap();
    assert!(der.status.success());
    der.stdout[der.stdout.len() - 32..]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct Server {
    base: String,
}

fn serve(files: Vec<(String, Vec<u8>)>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 2048];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req.split_whitespace().nth(1).unwrap_or("/");
            let range = req.lines().find_map(|line| {
                let line = line.strip_prefix("Range: bytes=")?;
                line.split('-').next()?.parse::<usize>().ok()
            });
            let body = files
                .iter()
                .find(|(name, _)| path == format!("/{name}") || path.ends_with(name))
                .map(|(_, data)| data.as_slice());
            let Some(body) = body else {
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                continue;
            };
            if let Some(start) = range {
                let slice = &body[start.min(body.len())..];
                let header = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\n\r\n",
                    slice.len(),
                    start,
                    body.len().saturating_sub(1),
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(slice);
            } else {
                let header = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(body);
            }
        }
    });
    Server {
        base: format!("http://{addr}"),
    }
}

#[test]
fn vm_install_resumes_and_rejects_a_bad_digest() {
    if Command::new("openssl").arg("version").output().is_err() {
        return;
    }
    let dir = scratch();
    let key = dir.join("key.pem");
    assert!(Command::new("openssl")
        .args([
            "genpkey",
            "-algorithm",
            "ED25519",
            "-out",
            key.to_str().unwrap()
        ])
        .status()
        .unwrap()
        .success());
    let payload = b"agentfone-vm-image-bytes-0123456789".repeat(40);
    let digest = sha256_hex(&payload);
    let manifest_path = dir.join("vm-manifest.json");
    let sig_path = dir.join("vm-manifest.json.sig");
    let (host, names): (&str, &[&str]) = if cfg!(target_os = "macos") {
        (
            if cfg!(target_arch = "aarch64") {
                "mac-arm64"
            } else {
                "mac-x86_64"
            },
            &[
                "kernel",
                "preview5/seed.img",
                "preview5/driver.img",
                "preview5/phone-init-v1.img",
                "preview5/phone-vz-v3.iso",
            ],
        )
    } else if cfg!(target_os = "windows") {
        (
            "windows-x86_64",
            &[
                "x86_64/vda.img",
                "x86_64/vdb.img",
                "x86_64/efi_vars.fd",
                "x86_64/READY",
            ],
        )
    } else {
        (
            "linux-x86_64",
            &[
                "x86_64/vda.img",
                "x86_64/vdb.img",
                "x86_64/efi_vars.fd",
                "x86_64/READY",
            ],
        )
    };
    let file_json = |base: &str| {
        names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                format!(
                    "{{\"name\":\"{name}\",\"size\":{},\"sha256\":\"{digest}\",\"parts\":[{{\"url\":\"{base}/part-{index}\",\"size\":{},\"sha256\":\"{digest}\"}}]}}",
                    payload.len(),
                    payload.len()
                )
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    let base = format!("http://127.0.0.1:{port}");
    let files_json = file_json(&base);
    let manifest = format!(
        "{{\"format\":2,\"version\":\"test-1\",\"hosts\":{{\"{host}\":{{\"files\":[{files_json}]}}}}}}"
    );
    fs::write(&manifest_path, manifest.as_bytes()).unwrap();
    sign(&manifest_path, &key, &sig_path);
    let mut served = vec![
        ("vm-manifest.json".into(), manifest.clone().into_bytes()),
        ("vm-manifest.json.sig".into(), fs::read(&sig_path).unwrap()),
    ];
    for index in 0..names.len() {
        served.push((format!("part-{index}"), payload.clone()));
    }
    let server = serve(served);
    let files_json = file_json(&server.base);
    let manifest = format!(
        "{{\"format\":2,\"version\":\"test-1\",\"hosts\":{{\"{host}\":{{\"files\":[{files_json}]}}}}}}"
    );
    fs::write(&manifest_path, manifest.as_bytes()).unwrap();
    sign(&manifest_path, &key, &sig_path);
    let mut served = vec![
        ("vm-manifest.json".into(), manifest.clone().into_bytes()),
        ("vm-manifest.json.sig".into(), fs::read(&sig_path).unwrap()),
    ];
    for index in 0..names.len() {
        served.push((format!("part-{index}"), payload.clone()));
    }
    let server = serve(served);

    let home = dir.join("home");
    fs::create_dir_all(home.join(".agentfone/vm/test-1")).unwrap();
    // Leave a partial file so curl resumes with Range.
    fs::write(
        home.join(".agentfone/vm/test-1/part-0-0.partial"),
        &payload[..20],
    )
    .unwrap();

    let key_hex = pubkey_hex(&key);
    let out = Command::new(env!("CARGO_BIN_EXE_agentfone"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("AGENTFONE_VM_BASE", &server.base)
        .env("AGENTFONE_MANIFEST_KEY", &key_hex)
        .args(["vm", "install"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let image = home.join(".agentfone/vm/test-1").join(names[0]);
    assert_eq!(fs::read(&image).unwrap(), payload);
    assert!(home.join(".agentfone/vm/test-1/SHA256SUMS").is_file());
    for name in names {
        assert!(
            home.join(".agentfone/vm/test-1").join(name).is_file(),
            "{name}"
        );
    }

    let status = Command::new(env!("CARGO_BIN_EXE_agentfone"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .args(["vm", "status"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&status.stdout);
    assert!(text.contains("test-1"), "{text}");
    assert!(text.contains("gambar ada"), "{text}");

    // A bad digest must not replace a verified install with a ready marker for a new version.
    let bad = fs::read_to_string(&manifest_path)
        .unwrap()
        .replace(&digest, &"0".repeat(64));
    fs::write(&manifest_path, bad.as_bytes()).unwrap();
    sign(&manifest_path, &key, &sig_path);
    let mut bad_files = vec![
        ("vm-manifest.json".into(), bad.into_bytes()),
        ("vm-manifest.json.sig".into(), fs::read(&sig_path).unwrap()),
    ];
    for index in 0..names.len() {
        bad_files.push((format!("part-{index}"), payload.clone()));
    }
    let bad_server = serve(bad_files);
    let home2 = dir.join("home2");
    fs::create_dir_all(&home2).unwrap();
    let bad_out = Command::new(env!("CARGO_BIN_EXE_agentfone"))
        .env("HOME", &home2)
        .env("USERPROFILE", &home2)
        .env("AGENTFONE_VM_BASE", &bad_server.base)
        .env("AGENTFONE_MANIFEST_KEY", &key_hex)
        .args(["vm", "install"])
        .output()
        .unwrap();
    assert!(!bad_out.status.success());
    assert!(!home2.join(".agentfone/vm/current").exists());

    let removed = Command::new(env!("CARGO_BIN_EXE_agentfone"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .args(["vm", "remove"])
        .output()
        .unwrap();
    assert!(removed.status.success());
    assert!(!home.join(".agentfone/vm").exists());
}
