#!/bin/sh
set -eu
cd "$(dirname "$0")"
d=$(mktemp -d ./frame-test.XXXXXX)
trap 'rm -rf "$d"' EXIT
GW_FRAME_DIR="$d" sh bridge.sh --frame
python3 - "$d" <<'PY'
import pathlib, struct, sys, zlib
frames=[]
for i in range(3):
    data=(pathlib.Path(sys.argv[1])/f'frame-{i}.png').read_bytes()
    assert data[:8]==b'\x89PNG\r\n\x1a\n'
    assert struct.unpack('>IIBB',data[16:26])==(540,960,8,6)
    assert data[37:41]==b'IDAT'
    pixels=zlib.decompress(data[41:41+int.from_bytes(data[33:37],'big')])
    assert len(pixels)==960*2161
    assert all(pixels[n]==0 and pixels[n+4:n+2161:4]==b'\xff'*540 for n in range(0,len(pixels),2161))
    assert len(set(pixels))>10
    frames.append(pixels)
assert len(set(frames))==3
print('PASS: three distinct opaque RGBA frames')
PY
