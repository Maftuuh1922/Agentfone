#!/bin/sh
set -eu
cd "$(dirname "$0")"
d=$(mktemp -d ./live-test.XXXXXX)
trap 'rm -rf "$d"' EXIT
GW_FRAME_DIR="$d" sh bridge.sh "${1:---live}" > "$d/log" || { cat "$d/log"; exit 1; }
python3 - "$d" <<'PY'
import pathlib, re, sys, zlib
root=pathlib.Path(sys.argv[1])
log=(root/'log').read_text()
rows=re.findall(r'LIVE running seq=(\d+) slot=(\d+) crc=([0-9a-f]{8}) window=([01])',log)
assert len(rows)==9 and len({r[2] for r in rows})==9,log
for i,(seq,slot,crc,window) in enumerate(rows):
    assert (int(seq),int(slot))==(i+1,i%3)
    assert f'GW-PIPE ack seq={seq} crc={crc}' in log
    assert int(window)==int('LIVE window closed' in log)
    if i in (0,8):
        data=(root/f'live-{seq}.png').read_bytes()
        raw=zlib.decompress(data[41:41+int.from_bytes(data[33:37],'big')])
        pixels=b''.join(raw[n+1:n+2161] for n in range(0,len(raw),2161))
        assert len(pixels)==2073600 and zlib.crc32(pixels)==int(crc,16)
assert 'LIVE complete before exit' in log
print('PASS: 9 validated live frames, three slot cycles, guest ACK, first/last PNG',rows[0],rows[-1])
PY
