"""Fetch and prepare the pinned LineageOS 24 ARM64 virt guest.

Gawai downloads the published artifacts, checks SHA-256, and never stores
images in git. The guest is virtio_arm64only, not a Generic ARM64 live ISO.
SELinux stays enforcing: persist grubenv is locked to permissive=0.
"""
from __future__ import annotations

import hashlib
import os
import shutil
import stat
import subprocess
import sys
import zipfile
from pathlib import Path

TAG = "v2026.12.17"
BASE = "https://github.com/jqssun/android-lineage-qemu/releases/download/" + TAG
UTM_ZIP = "UTM-VM-lineage-24.0-20261217-jqssun-virtio_arm64only.zip"
BOOT_IMG = "boot_arm64only.img"
ASSETS = {
    UTM_ZIP: (
        1123468373,
        "0368b4352f31998647d48e1ddb6a907ac455fa4167751993f562070e669791a4",
    ),
    BOOT_IMG: (
        49070080,
        "60af91e7802d69d277dc53becc9f408e675f7f24c2c51e676f9954ebf9bcf445",
    ),
}
KERNEL_SHA256 = "5f7e27831f195729deb58c9d5b1b60bb7382ab6d70fc9b38ccbd663dce264a97"
RAMDISK_SHA256 = "3ecc8123b4fcaf11516922ce85a388d57411c346c11b11516a7efad39135b941"
AAVMF_VARS_SIZE = 64 * 1024 * 1024
PERSIST_LBA = 9609216
PERSIST_SECTORS = 9641983 - 9609216 + 1


def media_root() -> Path:
    override = os.environ.get("GW_MEDIA_ROOT")
    if override:
        return Path(override)
    if sys.platform == "darwin":
        return Path.home() / "Library/Application Support/Gawai/native/lineage24"
    if sys.platform == "win32":
        base = Path(os.environ.get("LOCALAPPDATA", Path.home()))
        return base / "Gawai/native/lineage24"
    xdg = os.environ.get("XDG_DATA_HOME")
    return (Path(xdg) if xdg else Path.home() / ".local/share") / "gawai/native/lineage24"


def arm64_dir(root: Path | None = None) -> Path:
    return (root or media_root()) / "arm64"


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as src:
        for block in iter(lambda: src.read(2**20), b""):
            digest.update(block)
    return digest.hexdigest()


def verify(path: Path, size: int, digest: str) -> None:
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or info.st_size != size:
        raise ValueError(f"invalid size/type: {path}")
    actual = sha256_file(path)
    print(path.name, size, actual, flush=True)
    if actual != digest:
        raise ValueError(f"invalid sha256: {path}")


def tool(name: str, fallbacks: list[str] | None = None) -> str:
    found = shutil.which(name)
    if found:
        return found
    for path in fallbacks or []:
        if Path(path).is_file():
            return path
    raise FileNotFoundError(name)


def fetch(cache: Path, name: str, download: bool) -> Path:
    path = cache / name
    size, digest = ASSETS[name]
    if not path.exists():
        if not download:
            raise FileNotFoundError(path)
        curl = tool("curl", ["/usr/bin/curl"])
        tmp = cache / (name + ".part")
        if tmp.exists():
            tmp.unlink()
        with tmp.open("xb") as dst:
            subprocess.run(
                [
                    curl,
                    "-q",
                    "-fL",
                    "--proto",
                    "=https",
                    "--max-time",
                    "7200",
                    "--max-filesize",
                    str(size),
                    BASE + "/" + name,
                ],
                stdout=dst,
                check=True,
            )
        tmp.chmod(0o400)
        tmp.replace(path)
    verify(path, size, digest)
    path.chmod(0o400)
    return path


def qemu_img() -> str:
    return tool("qemu-img", ["/usr/bin/qemu-img"])


def convert_raw(src: Path, dst: Path) -> None:
    tmp = dst.with_suffix(dst.suffix + ".tmp")
    if tmp.exists():
        tmp.unlink()
    subprocess.run(
        [qemu_img(), "convert", "-O", "raw", str(src), str(tmp)],
        check=True,
    )
    tmp.chmod(0o600)
    tmp.replace(dst)


def find_aavmf_vars() -> Path | None:
    candidates = [
        Path("/usr/share/AAVMF/AAVMF_VARS.fd"),
        Path("/usr/share/qemu-efi-aarch64/QEMU_VARS.fd"),
        Path("/opt/homebrew/share/qemu/edk2-arm-vars.fd"),
        Path("/usr/local/share/qemu/edk2-arm-vars.fd"),
        Path("/usr/share/edk2/aarch64/vars.fd"),
    ]
    for path in candidates:
        if path.is_file():
            return path
    return None


def write_efi_vars(dst: Path) -> None:
    src = find_aavmf_vars()
    if src is None:
        # Fall back to a 64 MiB empty store. Firmware still boots the default
        # EFI entry; persist grubenv remains the SELinux source of truth.
        blob = bytes(AAVMF_VARS_SIZE)
    else:
        blob = src.read_bytes()
    tmp = dst.with_suffix(".tmp")
    tmp.write_bytes(blob)
    tmp.chmod(0o600)
    tmp.replace(dst)


def lock_enforcing_grubenv(vda: Path) -> None:
    """Force persist grubenv to SELinux enforcing. Never write permissive=1."""
    offset = PERSIST_LBA * 512
    size = PERSIST_SECTORS * 512
    with vda.open("r+b") as disk:
        disk.seek(offset)
        persist = bytearray(disk.read(size))
    marker = b"android_selinux_permissive="
    idx = persist.find(marker)
    if idx < 0:
        raise ValueError("persist grubenv is missing android_selinux_permissive")
    value_at = idx + len(marker)
    if persist[value_at : value_at + 1] not in (b"0", b"1"):
        raise ValueError("unexpected grubenv SELinux value")
    persist[value_at] = ord("0")
    timeout = b"grub_timeout="
    tidx = persist.find(timeout)
    if tidx >= 0:
        # Keep a short menu so a headless boot does not wait on GRUB.
        end = persist.find(b"\n", tidx)
        if end < 0:
            end = persist.find(b"\r", tidx)
        if end > tidx:
            replacement = b"grub_timeout=3"
            old = persist[tidx:end]
            if len(replacement) <= len(old):
                persist[tidx:end] = replacement + b" " * (len(old) - len(replacement))
    with vda.open("r+b") as disk:
        disk.seek(offset)
        disk.write(persist)
    # Re-read and refuse a permissive guest.
    with vda.open("rb") as disk:
        disk.seek(offset)
        check = disk.read(size)
    if b"android_selinux_permissive=1" in check:
        raise ValueError("refusing ARM64 media that boots SELinux permissive")
    if b"android_selinux_permissive=0" not in check:
        raise ValueError("ARM64 media is missing enforcing grubenv")


def extract_boot_payloads(boot_img: Path, dest: Path) -> None:
    blob = boot_img.read_bytes()
    if blob[:8] != b"ANDROID!":
        raise ValueError("not an Android boot image")
    kernel_size = int.from_bytes(blob[8:12], "little")
    ramdisk_size = int.from_bytes(blob[12:16], "little")
    header_version = int.from_bytes(blob[40:44], "little")
    if header_version < 3:
        raise ValueError("expected boot header v3/v4")
    page = 4096
    kernel = blob[page : page + kernel_size]
    ram_off = page + ((kernel_size + page - 1) // page) * page
    ramdisk = blob[ram_off : ram_off + ramdisk_size]
    if hashlib.sha256(kernel).hexdigest() != KERNEL_SHA256:
        raise ValueError("unexpected ARM64 kernel hash")
    if hashlib.sha256(ramdisk).hexdigest() != RAMDISK_SHA256:
        raise ValueError("unexpected ARM64 ramdisk hash")
    if kernel[56:60] != b"ARMd":
        raise ValueError("kernel is not an ARM64 Image")
    kernel_path = dest / "kernel"
    ramdisk_path = dest / "ramdisk.img"
    kernel_path.write_bytes(kernel)
    ramdisk_path.write_bytes(ramdisk)
    kernel_path.chmod(0o400)
    ramdisk_path.chmod(0o400)


def extract_utm(zip_path: Path, dest: Path) -> tuple[Path, Path]:
    vda = dest / "vda.qcow2"
    vdb = dest / "vdb.qcow2"
    with zipfile.ZipFile(zip_path) as archive:
        names = archive.namelist()
        vda_name = next(n for n in names if n.endswith("vda.qcow2"))
        vdb_name = next(n for n in names if n.endswith("vdb.qcow2"))
        for member, out in ((vda_name, vda), (vdb_name, vdb)):
            tmp = out.with_suffix(out.suffix + ".tmp")
            with archive.open(member) as src, tmp.open("wb") as dst:
                shutil.copyfileobj(src, dst, 2**20)
            tmp.chmod(0o400)
            tmp.replace(out)
    return vda, vdb


def prepared(cache: Path) -> bool:
    needed = ["vda.img", "vdb.img", "efi_vars.fd", "kernel", "ramdisk.img", "READY"]
    return all((cache / name).is_file() for name in needed)


def prepare(download: bool) -> Path:
    os.umask(0o077)
    root = media_root()
    root.mkdir(parents=True, exist_ok=True)
    cache = arm64_dir(root)
    cache.mkdir(parents=True, exist_ok=True)
    if cache.is_symlink():
        raise SystemExit("unsafe arm64 cache")
    fetch(cache, UTM_ZIP, download)
    boot = fetch(cache, BOOT_IMG, download)
    extract_boot_payloads(boot, cache)
    if download or not prepared(cache):
        vda_qcow, vdb_qcow = extract_utm(cache / UTM_ZIP, cache)
        convert_raw(vda_qcow, cache / "vda.img")
        convert_raw(vdb_qcow, cache / "vdb.img")
        write_efi_vars(cache / "efi_vars.fd")
        (cache / "READY").write_text(TAG + "\n", encoding="ascii")
        (cache / "READY").chmod(0o400)
    lock_enforcing_grubenv(cache / "vda.img")
    print("prepared", cache)
    return cache


def fetch_boot_only(download: bool) -> Path:
    os.umask(0o077)
    cache = arm64_dir()
    cache.mkdir(parents=True, exist_ok=True)
    boot = fetch(cache, BOOT_IMG, download)
    extract_boot_payloads(boot, cache)
    print("prepared boot payloads", cache)
    return cache


def main() -> None:
    args = sys.argv[1:]
    if args == ["--download"]:
        prepare(download=True)
    elif args == ["--verify"]:
        prepare(download=False)
    elif args == ["--download-boot"]:
        fetch_boot_only(download=True)
    elif args == ["--verify-boot"]:
        fetch_boot_only(download=False)
    else:
        sys.exit("use --download, --verify, --download-boot, or --verify-boot")


if __name__ == "__main__":
    main()
