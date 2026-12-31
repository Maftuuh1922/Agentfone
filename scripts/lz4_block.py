"""Minimal LZ4 block codec used when liblz4 is not installed.

The enforcing ramdisk stores raw LZ4 blocks, not LZ4 frames. This module
round-trips those blocks so Windows hosts can rebuild the ramdisk without a
native lz4 DLL.
"""
from __future__ import annotations


def decompress(src: bytes, max_out: int = 8 * 1024 * 1024) -> bytes:
    out = bytearray()
    i = 0
    n = len(src)
    while i < n:
        token = src[i]
        i += 1
        lit_len = token >> 4
        if lit_len == 15:
            while True:
                if i >= n:
                    raise ValueError("truncated LZ4 literal length")
                extra = src[i]
                i += 1
                lit_len += extra
                if extra != 255:
                    break
        if i + lit_len > n:
            raise ValueError("truncated LZ4 literals")
        out.extend(src[i : i + lit_len])
        i += lit_len
        if i == n:
            break
        if i + 2 > n:
            raise ValueError("truncated LZ4 offset")
        offset = src[i] | (src[i + 1] << 8)
        i += 2
        if offset == 0 or offset > len(out):
            raise ValueError("invalid LZ4 offset")
        match_len = (token & 0x0F) + 4
        if (token & 0x0F) == 15:
            while True:
                if i >= n:
                    raise ValueError("truncated LZ4 match length")
                extra = src[i]
                i += 1
                match_len += extra
                if extra != 255:
                    break
        start = len(out) - offset
        for _ in range(match_len):
            out.append(out[start])
            start += 1
        if len(out) > max_out:
            raise ValueError("LZ4 output exceeds limit")
    if len(out) > max_out:
        raise ValueError("LZ4 output exceeds limit")
    return bytes(out)


def _emit_len(buf: bytearray, length: int) -> None:
    while length >= 255:
        buf.append(255)
        length -= 255
    buf.append(length)


def compress(src: bytes) -> bytes:
    if not src:
        return b"\x00"
    out = bytearray()
    table = {}
    i = 0
    anchor = 0
    n = len(src)
    last_literals = 5
    while i + 4 <= n - last_literals:
        key = src[i : i + 4]
        prev = table.get(key)
        table[key] = i
        if prev is None or i - prev > 65535 or src[prev : prev + 4] != key:
            i += 1
            continue
        match_len = 4
        while (
            i + match_len < n - last_literals
            and src[prev + match_len] == src[i + match_len]
        ):
            match_len += 1
        lit_len = i - anchor
        token_lit = 15 if lit_len >= 15 else lit_len
        match_code = match_len - 4
        token_match = 15 if match_code >= 15 else match_code
        out.append((token_lit << 4) | token_match)
        if lit_len >= 15:
            _emit_len(out, lit_len - 15)
        out.extend(src[anchor:i])
        offset = i - prev
        out.append(offset & 0xFF)
        out.append(offset >> 8)
        if match_code >= 15:
            _emit_len(out, match_code - 15)
        i += match_len
        anchor = i
    lit_len = n - anchor
    token_lit = 15 if lit_len >= 15 else lit_len
    out.append(token_lit << 4)
    if lit_len >= 15:
        _emit_len(out, lit_len - 15)
    out.extend(src[anchor:])
    return bytes(out)


class Codec:
    def decompress_safe(self, blob: bytes) -> bytes:
        return decompress(blob)

    def compress_default(self, blob: bytes) -> bytes:
        packed = compress(blob)
        if decompress(packed) != blob:
            raise ValueError("LZ4 round-trip failed")
        return packed


def codec() -> Codec:
    return Codec()
