#!/usr/bin/env python3
"""Build the reviewed enforcing ramdisk from the pinned upstream image.

The live ISO boots permissive by default. Under enforcing, first-stage init
aborts while copying /system/xbin/overlay_remounter. The existing Gawai fix
comments out that bind row and keeps every newc length unchanged. This script
does the same edit on Linux with liblz4, without Apple compression.
"""
import argparse
import ctypes
import ctypes.util
import hashlib
import os
import struct
from pathlib import Path

MAGIC = bytes.fromhex("02214c18")
RAM_HASH = "eac1867fab1e7b30e4dc2a917be668141005e92ca511a47e7ff87ced62e41476"
FSTAB_HASH = "28ba0aea512898fb6d98419c4abfb5c3e01b7e52a3db776b4a3adc2a2075b547"
SRC = "/vendor/xbin/overlay_remounter_override"
DST = "/system/xbin/overlay_remounter"
NAME = b"system/etc/fstab.generic_init.addon.basic\0"


def lz4():
    path = ctypes.util.find_library("lz4") or "liblz4.so.1"
    lib = ctypes.CDLL(path)
    lib.LZ4_decompress_safe.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_int, ctypes.c_int]
    lib.LZ4_decompress_safe.restype = ctypes.c_int
    lib.LZ4_compress_default.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_int, ctypes.c_int]
    lib.LZ4_compress_default.restype = ctypes.c_int
    return lib


def decode(blob):
    lib = lz4()
    out = ctypes.create_string_buffer(8 * 1024 * 1024)
    n = lib.LZ4_decompress_safe(blob, out, len(blob), len(out))
    if n <= 0:
        raise ValueError("LZ4 decode failed")
    return out.raw[:n]


def encode(blob):
    lib = lz4()
    cap = len(blob) + 65536
    out = ctypes.create_string_buffer(cap)
    n = lib.LZ4_compress_default(blob, out, len(blob), cap)
    if n <= 0:
        raise ValueError("LZ4 encode failed")
    return out.raw[:n]


def split(image):
    if not image.startswith(MAGIC):
        raise ValueError("not a legacy LZ4 ramdisk")
    size = struct.unpack_from("<I", image, 4)[0]
    end = 8 + size
    if image[end:end + 4] != MAGIC:
        raise ValueError("missing second LZ4 stream")
    return decode(image[8:end]), image[end:]


def fstab(block):
    pos = block.index(NAME)
    header = block[pos - 110:pos]
    if not header.startswith(b"070701") or int(header[94:102], 16) != len(NAME):
        raise ValueError("unexpected newc header")
    start = (pos + len(NAME) + 3) & ~3
    return block[start:start + int(header[54:62], 16)].decode("ascii")


def edit(block):
    text = fstab(block)
    if hashlib.sha256(text.encode()).hexdigest() != FSTAB_HASH:
        raise ValueError("unexpected addon fstab; review upstream changes")
    row = text.splitlines(True)[1].encode()
    if row.split() != [SRC.encode(), DST.encode(), b"none", b"bind", b"nofail"]:
        raise ValueError("unexpected overlay_remounter row")
    if block.count(text.encode()) != 1 or block.count(row) != 1:
        raise ValueError("fstab row is not unique")
    return block.replace(row, b"#" + b" " * (len(row) - 2) + b"\n")


def make(image):
    if hashlib.sha256(image).hexdigest() != RAM_HASH:
        raise ValueError("unrecognized ramdisk")
    block, tail = split(image)
    packed = encode(edit(block))
    return MAGIC + struct.pack("<I", len(packed)) + packed + tail


def media_root():
    override = os.environ.get("GW_MEDIA_ROOT")
    if override:
        return Path(override)
    xdg = os.environ.get("XDG_DATA_HOME")
    return (Path(xdg) if xdg else Path.home() / ".local/share") / "gawai/native/lineage24"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--src", type=Path)
    parser.add_argument("--dst", type=Path)
    args = parser.parse_args()
    root = media_root()
    src = args.src or (root / "ramdisk-all-combined.img")
    dst = args.dst or (root / "enforcing-ramdisk.img")
    image = make(src.read_bytes())
    dst.write_bytes(image)
    dst.chmod(0o400)
    print(hashlib.sha256(image).hexdigest(), dst)


if __name__ == "__main__":
    main()
