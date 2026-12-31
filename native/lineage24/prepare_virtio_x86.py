"""Fetch and prepare the pinned LineageOS 24 virtio x86_64 guest.

Gawai downloads the published UTM disk image, checks SHA-256, and never stores
images in git. The guest is virtio_x86_64, not the Generic x86_64 live ISO.
SELinux stays enforcing: persist grubenv is locked to permissive=0.
"""
from __future__ import annotations

import hashlib
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

TAG = "v2026.12.17"
BASE = "https://github.com/jqssun/android-lineage-qemu/releases/download/" + TAG
UTM_ZIP = "UTM-VM-lineage-24.0-20261217-jqssun-virtio_x86_64.zip"
ASSETS = {
    UTM_ZIP: (
        1204614752,
        "b15676f176ae75c6fd01bc187b1aec13fd55ff34ba79c9b2d13d684fd8883e4d",
    ),
}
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


def virtio_dir(root: Path | None = None) -> Path:
    return (root or media_root()) / "x86_64"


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


def find_ovmf_vars() -> Path | None:
    candidates = [
        Path("/usr/share/OVMF/OVMF_VARS_4M.fd"),
        Path("/usr/share/edk2/x64/OVMF_VARS.fd"),
        Path("/usr/share/qemu/OVMF_VARS.fd"),
    ]
    for path in candidates:
        if path.is_file():
            return path
    return None


def write_efi_vars(dst: Path) -> None:
    src = find_ovmf_vars()
    if src is None:
        raise FileNotFoundError("OVMF variable store was not found")
    tmp = dst.with_suffix(".tmp")
    tmp.write_bytes(src.read_bytes())
    tmp.chmod(0o600)
    tmp.replace(dst)


def _u16(buf: bytes, offset: int) -> int:
    return int.from_bytes(buf[offset : offset + 2], "little")


def _u32(buf: bytes, offset: int) -> int:
    return int.from_bytes(buf[offset : offset + 4], "little")


def read_persist(vda: Path) -> bytearray:
    offset = PERSIST_LBA * 512
    size = PERSIST_SECTORS * 512
    with vda.open("rb") as disk:
        disk.seek(offset)
        persist = bytearray(disk.read(size))
    if len(persist) != size:
        raise ValueError("short persist partition read")
    return persist


def write_persist(vda: Path, persist: bytes) -> None:
    offset = PERSIST_LBA * 512
    with vda.open("r+b") as disk:
        disk.seek(offset)
        disk.write(persist)


def fat32_layout(persist: bytes) -> tuple[int, int, int, int]:
    if persist[82:90] != b"FAT32   ":
        raise ValueError("persist is not FAT32")
    bytes_per_sector = _u16(persist, 11)
    sectors_per_cluster = persist[13]
    reserved = _u16(persist, 14)
    fat_count = persist[16]
    fat_sectors = _u32(persist, 36)
    root_cluster = _u32(persist, 44)
    if bytes_per_sector != 512 or sectors_per_cluster < 1 or fat_count < 1:
        raise ValueError("unsupported persist FAT32 layout")
    fat_offset = reserved * bytes_per_sector
    data_offset = (reserved + fat_count * fat_sectors) * bytes_per_sector
    cluster_size = sectors_per_cluster * bytes_per_sector
    return fat_offset, data_offset, cluster_size, root_cluster


def fat32_next_cluster(persist: bytes, fat_offset: int, cluster: int) -> int:
    return _u32(persist, fat_offset + cluster * 4) & 0x0FFFFFFF


def fat32_cluster_chain(persist: bytes, fat_offset: int, start: int) -> list[int]:
    chain = []
    cluster = start
    seen = set()
    while 2 <= cluster < 0x0FFFFFF8:
        if cluster in seen:
            raise ValueError("persist FAT32 cluster loop")
        seen.add(cluster)
        chain.append(cluster)
        cluster = fat32_next_cluster(persist, fat_offset, cluster)
    return chain


def fat32_read_clusters(
    persist: bytes, data_offset: int, cluster_size: int, chain: list[int]
) -> bytes:
    out = bytearray()
    for cluster in chain:
        start = data_offset + (cluster - 2) * cluster_size
        out.extend(persist[start : start + cluster_size])
    return bytes(out)


def fat32_write_clusters(
    persist: bytearray,
    data_offset: int,
    cluster_size: int,
    chain: list[int],
    payload: bytes,
) -> None:
    needed = (len(payload) + cluster_size - 1) // cluster_size
    if needed > len(chain):
        raise ValueError("grubenv grew beyond its FAT32 clusters")
    padded = payload + b"\x00" * (len(chain) * cluster_size - len(payload))
    for index, cluster in enumerate(chain):
        start = data_offset + (cluster - 2) * cluster_size
        persist[start : start + cluster_size] = padded[
            index * cluster_size : (index + 1) * cluster_size
        ]


def live_grubenv_location(persist: bytes) -> tuple[int, int, int, list[int], int]:
    fat_offset, data_offset, cluster_size, root_cluster = fat32_layout(persist)
    root = fat32_read_clusters(
        persist,
        data_offset,
        cluster_size,
        fat32_cluster_chain(persist, fat_offset, root_cluster),
    )
    for offset in range(0, len(root), 32):
        entry = root[offset : offset + 32]
        if not entry or entry[0] in (0x00, 0xE5) or entry[11] == 0x0F:
            continue
        if entry[0:11] != b"GRUBENV    ":
            continue
        start = _u16(entry, 26) | (_u16(entry, 20) << 16)
        size = _u32(entry, 28)
        chain = fat32_cluster_chain(persist, fat_offset, start)
        return data_offset, cluster_size, size, chain, start
    raise ValueError("persist FAT32 is missing live grubenv")


def read_live_grubenv(vda: Path) -> bytes:
    persist = read_persist(vda)
    data_offset, cluster_size, size, chain, _start = live_grubenv_location(persist)
    return fat32_read_clusters(persist, data_offset, cluster_size, chain)[:size]


def write_live_grubenv(vda: Path, payload: bytes) -> None:
    persist = read_persist(vda)
    data_offset, cluster_size, size, chain, _start = live_grubenv_location(persist)
    if len(payload) != size:
        raise ValueError("live grubenv size must stay unchanged")
    fat32_write_clusters(persist, data_offset, cluster_size, chain, payload)
    write_persist(vda, persist)


def set_grubenv_value(payload: bytes, key: bytes, value: bytes) -> bytes:
    marker = key + b"="
    idx = payload.find(marker)
    if idx < 0:
        raise ValueError(f"live grubenv is missing {key.decode()}")
    value_at = idx + len(marker)
    end = payload.find(b"\n", value_at)
    if end < 0:
        end = payload.find(b"\r", value_at)
    if end < 0:
        raise ValueError(f"unterminated grubenv key {key.decode()}")
    old = payload[value_at:end]
    if len(value) > len(old):
        raise ValueError(f"grubenv value for {key.decode()} is too long")
    return payload[:value_at] + value + b" " * (len(old) - len(value)) + payload[end:]


def gpt_partition(vda: Path, name: str) -> tuple[int, int]:
    with vda.open("rb") as disk:
        disk.seek(512)
        header = disk.read(512)
        table_lba = int.from_bytes(header[72:80], "little")
        count = int.from_bytes(header[80:84], "little")
        entry_size = int.from_bytes(header[84:88], "little")
        disk.seek(table_lba * 512)
        table = disk.read(count * entry_size)
    for index in range(count):
        entry = table[index * entry_size : (index + 1) * entry_size]
        part_name = entry[56:128].decode("utf-16le").rstrip("\x00")
        if part_name != name:
            continue
        first = int.from_bytes(entry[32:40], "little")
        last = int.from_bytes(entry[40:48], "little")
        return first, last
    raise ValueError(f"GPT is missing partition {name}")


def struct_table(header: bytes, offset: int) -> tuple[int, int, int]:
    return _u32(header, offset), _u32(header, offset + 4), _u32(header, offset + 8)


def lp_partition_extent(super_image: Path, name: str) -> tuple[int, int]:
    with super_image.open("rb") as disk:
        disk.seek(12288)
        header = disk.read(128)
        if header[:4] != b"0PLA":
            raise ValueError("super metadata header is missing")
        header_size = _u32(header, 8)
        tables_size = _u32(header, 44)
        part_offset, part_count, part_size = struct_table(header, 80)
        ext_offset, ext_count, ext_size = struct_table(header, 92)
        disk.seek(12288 + header_size)
        tables = disk.read(tables_size)
    for index in range(part_count):
        entry = tables[part_offset + index * part_size : part_offset + (index + 1) * part_size]
        part_name = entry[:36].split(b"\x00", 1)[0].decode()
        if part_name != name:
            continue
        first_ext = _u32(entry, 40)
        num_ext = _u32(entry, 44)
        if num_ext != 1:
            raise ValueError(f"{name} is not a single-extent partition")
        extent = tables[ext_offset + first_ext * ext_size : ext_offset + (first_ext + 1) * ext_size]
        sectors = int.from_bytes(extent[0:8], "little")
        start = int.from_bytes(extent[12:20], "little")
        if first_ext >= ext_count:
            raise ValueError(f"{name} extent is out of range")
        return start * 512, sectors * 512
    raise ValueError(f"super is missing partition {name}")


def append_ext4_build_prop(image: Path, key: str, value: str) -> None:
    if shutil.which("debugfs") is None:
        raise ValueError("debugfs is required to set the smoke timeout multiplier")
    current = subprocess.check_output(
        ["debugfs", "-R", "cat /build.prop", str(image)], stderr=subprocess.DEVNULL
    )
    line = f"{key}={value}".encode()
    if line in current.splitlines():
        return
    if any(row.startswith(key.encode() + b"=") for row in current.splitlines()):
        raise ValueError(f"{key} is already set to a different value")
    updated = current
    if updated and not updated.endswith(b"\n"):
        updated += b"\n"
    updated += line + b"\n"
    handle = tempfile.NamedTemporaryFile(delete=False)
    try:
        handle.write(updated)
        handle.close()
        subprocess.check_call(
            ["debugfs", "-w", "-R", "rm /build.prop", str(image)],
            stdout=subprocess.DEVNULL,
        )
        subprocess.check_call(
            ["debugfs", "-w", "-R", f"write {handle.name} build.prop", str(image)],
            stdout=subprocess.DEVNULL,
        )
        subprocess.check_call(
            ["debugfs", "-w", "-R", "set_inode_field /build.prop mode 0100600", str(image)],
            stdout=subprocess.DEVNULL,
        )
    finally:
        Path(handle.name).unlink(missing_ok=True)
    check = subprocess.check_output(
        ["debugfs", "-R", "cat /build.prop", str(image)], stderr=subprocess.DEVNULL
    )
    if line not in check.splitlines():
        raise ValueError(f"failed to write {key} into vendor build.prop")


def inject_smoke_timeout_multiplier(vda: Path, multiplier: int = 10) -> None:
    """Raise framework timeouts on the smoke copy. Does not change SELinux."""
    super_lba, super_last = gpt_partition(vda, "super")
    super_off = super_lba * 512
    super_size = (super_last - super_lba + 1) * 512
    with vda.open("rb") as disk:
        disk.seek(super_off)
        super_blob = disk.read(super_size)
    super_path = vda.with_suffix(".super.tmp")
    super_path.write_bytes(super_blob)
    try:
        vendor_off, vendor_size = lp_partition_extent(super_path, "vendor")
        vendor_path = vda.with_suffix(".vendor.tmp")
        vendor_path.write_bytes(super_blob[vendor_off : vendor_off + vendor_size])
        try:
            append_ext4_build_prop(vendor_path, "ro.hw_timeout_multiplier", str(multiplier))
            patched = vendor_path.read_bytes()
        finally:
            vendor_path.unlink(missing_ok=True)
    finally:
        super_path.unlink(missing_ok=True)
    if len(patched) != vendor_size:
        raise ValueError("patched vendor image changed size")
    with vda.open("r+b") as disk:
        disk.seek(super_off + vendor_off)
        disk.write(patched)


def lock_enforcing_grubenv(vda: Path) -> None:
    """Force live persist grubenv to SELinux enforcing. Never write permissive=1."""
    payload = read_live_grubenv(vda)
    if b"android_selinux_permissive=" not in payload:
        raise ValueError("live grubenv is missing android_selinux_permissive")
    payload = set_grubenv_value(payload, b"android_selinux_permissive", b"0")
    write_live_grubenv(vda, payload)
    live = read_live_grubenv(vda)
    if b"android_selinux_permissive=1" in live:
        raise ValueError("refusing virtio x86_64 media that boots SELinux permissive")
    if b"android_selinux_permissive=0" not in live:
        raise ValueError("virtio x86_64 media is missing enforcing grubenv")


def enable_smoke_adb(vda: Path) -> None:
    """Enable guest TCP ADB on a writable smoke copy. Does not change SELinux."""
    payload = read_live_grubenv(vda)
    payload = set_grubenv_value(payload, b"android_insecure_adb", b"1")
    write_live_grubenv(vda, payload)
    lock_enforcing_grubenv(vda)
    live = read_live_grubenv(vda)
    if b"android_insecure_adb=1" not in live:
        raise ValueError("smoke ADB flag did not land in live grubenv")


def enable_smoke_profile(vda: Path) -> None:
    """Prepare a writable smoke disk: enforcing, localhost ADB, lighter TCG boot."""
    enable_smoke_adb(vda)
    payload = read_live_grubenv(vda)
    if b"android_nobootanim=" not in payload:
        raise ValueError("live grubenv is missing android_nobootanim")
    payload = set_grubenv_value(payload, b"android_nobootanim", b"1")
    write_live_grubenv(vda, payload)
    inject_smoke_timeout_multiplier(vda, 10)
    lock_enforcing_grubenv(vda)
    live = read_live_grubenv(vda)
    if b"android_nobootanim=1" not in live:
        raise ValueError("smoke boot animation flag did not land in live grubenv")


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
    needed = ["vda.img", "vdb.img", "efi_vars.fd", "READY"]
    return all((cache / name).is_file() for name in needed)


def prepare(download: bool) -> Path:
    os.umask(0o077)
    root = media_root()
    root.mkdir(parents=True, exist_ok=True)
    cache = virtio_dir(root)
    cache.mkdir(parents=True, exist_ok=True)
    if cache.is_symlink():
        raise SystemExit("unsafe virtio x86_64 cache")
    fetch(cache, UTM_ZIP, download)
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


def main() -> None:
    args = sys.argv[1:]
    if args == ["--download"]:
        prepare(download=True)
    elif args == ["--verify"]:
        prepare(download=False)
    else:
        sys.exit("use --download or --verify")


if __name__ == "__main__":
    main()
