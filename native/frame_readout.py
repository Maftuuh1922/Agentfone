"""Verify guest posts and encode PNGs from offline or live snapshots."""
from pathlib import Path
import os
import re
import struct
import tempfile
import zlib

W, H = 540, 960
SIZE = W * H * 4


def chunk(tag, data):
    return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data))


def png(pixels):
    rows = b''.join(b'\0' + pixels[n:n+W*4] for n in range(0, SIZE, W*4))
    header = struct.pack('>IIBBBBB', W, H, 8, 6, 0, 0, 0)
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', header) +
            chunk(b'IDAT', zlib.compress(rows)) + chunk(b'IEND', b''))


def export(stage, guest, dest):
    records = re.findall(r'GW-PIPE presented slot=(\d+) crc=([0-9a-f]{8})\b', guest)
    if [slot for slot, _ in records] != ['0', '1', '2']:
        raise SystemExit('Missing or unordered HWC presents')
    images = []
    with open(stage, 'rb') as disk:
        for i, (_, crc) in enumerate(records):
            disk.seek((8 + 2*i) << 20)
            pixels = disk.read(SIZE)
            if len(pixels) != SIZE or zlib.crc32(pixels) != int(crc, 16):
                raise SystemExit(f'Guest frame {i} length/CRC mismatch')
            if pixels[3::4] != b'\xff' * (W*H) or len(set(pixels[::4])) < 2:
                raise SystemExit(f'Empty or non-opaque frame {i}')
            images.append(png(pixels))
    if len(set(images)) != 3:
        raise SystemExit('Repeated guest frames')
    save_images(dest, ((f'frame-{i}', image, records[i][1]) for i, image in enumerate(images)))


def export_live(stage, guest, dest):
    window = int(os.environ['GW_LIVE'] == 'window')
    posts = re.findall(r'GW-PIPE presented slot=(\d+) crc=([0-9a-f]{8})', guest)
    reads = re.findall(r'LIVE running seq=(\d+) slot=(\d+) crc=([0-9a-f]{8}) window=(\d)', guest)
    acks = re.findall(r'GW-PIPE ack seq=(\d+) crc=([0-9a-f]{8})', guest)
    if len(posts) != 9 or len(set(crc for _, crc in posts)) != 9:
        raise SystemExit('Missing or repeated live frames')
    expected = [(str(i+1), str(i%3), crc, str(window)) for i, (_, crc) in enumerate(posts)]
    if (reads != expected or posts != [(slot, crc) for _, slot, crc, _ in reads] or
            acks != [(seq, crc) for seq, _, crc, _ in reads] or
            guest.find('LIVE complete before exit') < guest.find('GW-PIPE ack seq=9 ') or
            (window and 'LIVE window closed' not in guest)):
        raise SystemExit('Live transport or ACK mismatch')
    images = []
    for seq in (1, 9):
        pixels = Path(f'{stage}.{seq}').read_bytes()
        crc = posts[seq-1][1]
        if len(pixels) != SIZE or zlib.crc32(pixels) != int(crc, 16):
            raise SystemExit('Live snapshot mismatch')
        images.append((f'live-{seq}', png(pixels), crc))
    save_images(dest, images)


def save_images(dest, images):
    dest = Path(dest)
    dest.mkdir(mode=0o700, exist_ok=True)
    for name, image, crc in images:
        path = dest / f'{name}.png'
        with tempfile.NamedTemporaryFile(dir=dest, delete=False) as tmp:
            tmp.write(image)
        os.replace(tmp.name, path)
        print(f'Guest RGBA verified {W}x{H} {SIZE} bytes CRC={crc} -> {path}')
