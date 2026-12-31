"""Offline replay only. Never mount, execute guest files, or write images."""
import argparse
import ctypes as c
import difflib
import hashlib
import re
from pathlib import Path
CACHE = Path.home() / 'Library/Application Support/Gawai/native/lineage24'
LOG = CACHE / 'run-m17wdwoi/serial.log'


SRC = '/vendor/xbin/overlay_remounter_override'
DST = '/system/xbin/overlay_remounter'


def trace(lines):
    marks = []
    device = None
    for i, line in enumerate(lines, 1):
        if 'generic init first stage started' in line or 'Reboot ending' in line:
            marks = []
            device = None
        vendor = re.search(r'__mount\(source=/dev/block/(loop\d+),target=/vendor,type=erofs\)=0: Success', line)
        if vendor:
            device = vendor[1]
            marks = []
        if not device:
            continue
        if f'__mount(source={SRC},target={DST},type=none)=0: Success' in line:
            marks = [i]
        elif len(marks) == 1 and ' enforcing=1 old_enforcing=0 ' in line:
            marks.append(i)
        elif len(marks) == 2 and f'Failed to copy "{DST}" to "/second_stage_resources/overlay_remounter" Permission denied' in line:
            marks.append(i)
        elif len(marks) == 3 and 'avc: denied { getattr }' in ' '.join(line.split()) and {
                'pid=1', 'comm="init"', f'path="{DST}"', f'dev="{device}"', 'scontext=u:r:kernel:s0',
                'tcontext=u:object_r:vendor_file:s0', 'tclass=file', 'permissive=0'} <= set(line.split()):
            marks.append(i)
        elif 'InitFatalReboot: signal' in line:
            if len(marks) == 4 and line.endswith('signal 6'):
                return (*marks, i)
            marks = []
    return None


NAME = 'fstab.generic_init.addon.basic'
RAM_HASH = 'eac1867fab1e7b30e4dc2a917be668141005e92ca511a47e7ff87ced62e41476'
FSTAB_HASH = '28ba0aea512898fb6d98419c4abfb5c3e01b7e52a3db776b4a3adc2a2075b547'


def fstab():
    # Only this local legacy LZ4/newc layout. Verify before native decoding.
    with (CACHE / 'ramdisk-all-combined.img').open('rb') as f:
        image = f.read(88666811)
    if hashlib.sha256(image).hexdigest() != RAM_HASH:
        raise ValueError('unrecognized ramdisk')
    size = int.from_bytes(image[4:8], 'little')
    decode = c.CDLL('/usr/lib/libcompression.dylib').compression_decode_buffer
    decode.argtypes = [c.c_void_p, c.c_size_t, c.c_char_p, c.c_size_t, c.c_void_p, c.c_int]
    decode.restype = c.c_size_t
    buf = c.create_string_buffer(8388608)
    length = decode(buf, len(buf), image[8:8+size], size, None, 0x101)  # LZ4_RAW
    block = buf.raw[:length]
    name = ('system/etc/' + NAME).encode() + b'\0'
    pos = block.index(name)
    header = block[pos-110:pos]
    if not header.startswith(b'070701') or int(header[94:102], 16) != len(name):
        raise ValueError('unexpected newc header')
    start = (pos + len(name) + 3) & ~3
    return block[start:start+int(header[54:62], 16)].decode('ascii')


def candidate(text):
    if hashlib.sha256(text.encode()).hexdigest() != FSTAB_HASH:
        raise ValueError('unexpected addon fstab; review upstream changes')
    return ''.join(row for row in text.splitlines(True)
                   if row.split() != [SRC, DST, 'none', 'bind', 'nofail'])


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--diff', action='store_true')
    parser.add_argument('log', nargs='?', type=Path, default=LOG)
    args = parser.parse_args()
    original = fstab()
    proposed = candidate(original)
    if args.diff:
        print(''.join(difflib.unified_diff(original.splitlines(True), proposed.splitlines(True),
                                           'a/' + NAME, 'b/' + NAME)), end='')
    else:
        with args.log.open(errors='replace') as stream:
            evidence = trace(line.rstrip() for line in stream)
        if not evidence:
            print('INCONCLUSIVE: exact sequence absent; not a boot verification')
            raise SystemExit(2)
        print('BLOCKED: bind, enforcing, copy denied, AVC kernel -> vendor_file getattr, abort:', evidence)
        raise SystemExit(3)
