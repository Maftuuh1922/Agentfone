#!/usr/bin/env python3
"""Buat ikon aplikasi Gawai (assets/AppIcon.icns) tanpa dependensi luar.

Menggambar master 1024x1024 RGBA secara prosedural: kotak membulat hijau
Android dengan kepala robot Android putih (kubah + dua antena + dua mata),
lalu merakit iconset memakai `sips` + `iconutil` bawaan macOS.
"""

import math
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib

SIZE = 1024
MARGIN = 100
RADIUS = 186.0

# Geometri kepala robot (koordinat piksel, origin kiri-atas).
HEAD_CX = 512.0
HEAD_CY = 652.0
HEAD_R = 252.0
EYE_DX = 84.0
EYE_DY = -104.0
EYE_R = 37.0
ANT_THICK = 17.0  # setengah tebal garis antena (total 34 px)


def clamp(v, lo=0.0, hi=1.0):
    return lo if v < lo else hi if v > hi else v


def smooth(e0, e1, x):
    t = clamp((x - e0) / (e1 - e0))
    return t * t * (3.0 - 2.0 * t)


def rounded_rect_sdf(x, y, cx, cy, half_w, half_h, r):
    """Signed distance ke rounded rect (negatif di dalam)."""
    qx = abs(x - cx) - (half_w - r)
    qy = abs(y - cy) - (half_h - r)
    ax, ay = max(qx, 0.0), max(qy, 0.0)
    return math.hypot(ax, ay) + min(max(qx, qy), 0.0) - r


def segment_sdf(px, py, ax, ay, bx, by):
    """Jarak ke segmen garis AB."""
    vx, vy = bx - ax, by - ay
    wx, wy = px - ax, py - ay
    denom = vx * vx + vy * vy
    t = clamp((wx * vx + wy * vy) / denom) if denom > 0 else 0.0
    return math.hypot(px - (ax + t * vx), py - (ay + t * vy))


def bg_color(x, y, d):
    """Gradasi hijau + pencahayaan lembut; `d` = SDF kotak latar."""
    t = clamp((y - MARGIN) / (SIZE - 2.0 * MARGIN))
    # #43DC8B (atas) -> #14A158 (bawah), sedikit lebih hangat di puncak.
    top = (67.0, 220.0, 139.0)
    bot = (20.0, 161.0, 88.0)
    r = top[0] + (bot[0] - top[0]) * t
    g = top[1] + (bot[1] - top[1]) * t
    b = top[2] + (bot[2] - top[2]) * t

    # Cahaya lembut dari kiri atas.
    glow = 0.22 * math.exp(-(((x - 330.0) ** 2 + (y - 250.0) ** 2) / (470.0 ** 2)))
    r += (255.0 - r) * glow * 0.55
    g += (255.0 - g) * glow * 0.45
    b += (214.0 - b) * glow * 0.35

    # Kilau tepi atas & bayangan tepi bawah (kesan tombol kaca).
    if d > -10.0:
        e = clamp((d + 10.0) / 10.0)
        hi = e * smooth(820.0, 120.0, y)
        r += (255.0 - r) * hi * 0.38
        g += (255.0 - g) * hi * 0.30
        b += (255.0 - b) * hi * 0.24
        lo = e * smooth(300.0, 900.0, y)
        r += (6.0 - r) * lo * 0.30
        g += (92.0 - g) * lo * 0.30
        b += (52.0 - b) * lo * 0.30
    return r, g, b


def render():
    cx = cy = SIZE / 2.0
    half = (SIZE - 2.0 * MARGIN) / 2.0
    buf = bytearray(SIZE * SIZE * 4)

    # Antena: dua ruas miring 45° keluar dari kubah.
    ant_len_in = 150.0
    ant_len_out = 308.0
    inv = math.sqrt(0.5)
    ant_l = (
        HEAD_CX - ant_len_in * inv,
        HEAD_CY - ant_len_in * inv,
        HEAD_CX - ant_len_out * inv,
        HEAD_CY - ant_len_out * inv,
    )
    ant_r = (
        HEAD_CX + ant_len_in * inv,
        HEAD_CY - ant_len_in * inv,
        HEAD_CX + ant_len_out * inv,
        HEAD_CY - ant_len_out * inv,
    )
    eye_l = (HEAD_CX - EYE_DX, HEAD_CY + EYE_DY)
    eye_r = (HEAD_CX + EYE_DX, HEAD_CY + EYE_DY)

    # Batas kotak gambar supaya piksel transparan tidak dihitung.
    x0 = MARGIN - 2
    x1 = SIZE - MARGIN + 2
    y0 = MARGIN - 2
    y1 = SIZE - MARGIN + 2

    for y in range(y0, y1):
        py = y + 0.5
        for x in range(x0, x1):
            px = x + 0.5
            d = rounded_rect_sdf(px, py, cx, cy, half, half, RADIUS)
            if d > 0.5:
                continue
            cov = clamp(0.5 - d)
            r, g, b = bg_color(px, py, d)

            # --- Robot Android putih ---
            # 1) Kubah: setengah lingkaran dengan alas datar di HEAD_CY.
            dome = max(math.hypot(px - HEAD_CX, py - HEAD_CY) - HEAD_R, py - HEAD_CY)
            robot_d = dome
            # 2) Dua antena berujung bulat.
            dl = segment_sdf(px, py, ant_l[0], ant_l[1], ant_l[2], ant_l[3]) - ANT_THICK
            dr = segment_sdf(px, py, ant_r[0], ant_r[1], ant_r[2], ant_r[3]) - ANT_THICK
            robot_d = min(robot_d, dl, dr)
            rc = clamp(0.5 - robot_d)
            if rc > 0.0:
                # Putih dengan gradasi sangat halus (atas lebih terang).
                wt = clamp((py - (HEAD_CY - HEAD_R)) / (2.0 * HEAD_R + 80.0))
                wr = 255.0 + (236.0 - 255.0) * wt
                wg = 255.0 + (248.0 - 255.0) * wt
                wb = 255.0 + (242.0 - 255.0) * wt
                r += (wr - r) * rc
                g += (wg - g) * rc
                b += (wb - b) * rc

            # 3) Dua mata: "dilubangi" sehingga memperlihatkan latar hijau.
            de = min(math.hypot(px - eye_l[0], py - eye_l[1]), math.hypot(px - eye_r[0], py - eye_r[1])) - EYE_R
            ec = clamp(0.5 - de)
            if ec > 0.0:
                r += (bg_color(px, py, -20.0)[0] - r) * ec
                g += (bg_color(px, py, -20.0)[1] - g) * ec
                b += (bg_color(px, py, -20.0)[2] - b) * ec

            idx = (y * SIZE + x) * 4
            buf[idx] = int(clamp(round(r), 0, 255))
            buf[idx + 1] = int(clamp(round(g), 0, 255))
            buf[idx + 2] = int(clamp(round(b), 0, 255))
            buf[idx + 3] = int(round(cov * 255.0))
    return bytes(buf)


def write_png(path, width, height, rgba):
    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    stride = width * 4
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr)
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)


def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    assets = os.path.join(root, "assets")
    os.makedirs(assets, exist_ok=True)
    rgba = render()

    with tempfile.TemporaryDirectory() as tmp:
        master = os.path.join(tmp, "AppIcon-1024.png")
        write_png(master, SIZE, SIZE, rgba)

        iconset = os.path.join(tmp, "AppIcon.iconset")
        os.makedirs(iconset)
        sizes = [
            (16, "icon_16x16.png"),
            (32, "icon_16x16@2x.png"),
            (32, "icon_32x32.png"),
            (64, "icon_32x32@2x.png"),
            (128, "icon_128x128.png"),
            (256, "icon_128x128@2x.png"),
            (256, "icon_256x256.png"),
            (512, "icon_256x256@2x.png"),
            (512, "icon_512x512.png"),
            (1024, "icon_512x512@2x.png"),
        ]
        for px, name in sizes:
            dst = os.path.join(iconset, name)
            if px == SIZE:
                shutil.copyfile(master, dst)
            else:
                subprocess.run(
                    ["sips", "-z", str(px), str(px), master, "--out", dst],
                    check=True,
                    stdout=subprocess.DEVNULL,
                )

        icns = os.path.join(assets, "AppIcon.icns")
        subprocess.run(
            ["iconutil", "-c", "icns", iconset, "-o", icns],
            check=True,
        )
        preview = os.path.join(assets, "AppIcon-1024.png")
        shutil.copyfile(master, preview)
        print(f"ok: {icns} ({os.path.getsize(icns)} byte), pratinjau: {preview}")


if __name__ == "__main__":
    sys.exit(main())
