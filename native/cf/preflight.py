"""Read public Android CI metadata only. No extraction or full image fallback."""
import io
import json
import re
import sys
import struct
import zlib
import urllib.request as http
import zipfile

BUILD = '17293813'
TARGET = 'aosp_cf_x86_64_phone-userdebug'
BRANCH = 'aosp-android13-gsi'
VIEW = f'https://ci.android.com/builds/submitted/{BUILD}/{TARGET}/latest/view/'
IMAGE = f'aosp_cf_x86_64_phone-img-{BUILD}.zip'
TAIL = 65536


def bounded(response, limit):
    if int(response.headers.get('Content-Length', 0)) > limit:
        raise ValueError('response too large')
    data = response.read(limit + 1)
    if len(data) > limit:
        raise ValueError('response exceeds budget')
    return data


def resolve(name):
    with http.urlopen(VIEW + name, timeout=20) as response:
        page = bounded(response, 256 * 1024).decode()
    match = re.search(r'var JSVariables\s*=\s*', page)
    if not match:
        raise ValueError('no CI metadata for ' + name)
    info, _ = json.JSONDecoder().raw_decode(page[match.end():])
    if (info['buildId'], info['target'], info['branch'], info['artifact']) != (BUILD, TARGET, BRANCH, name):
        raise ValueError('unexpected CI identity')
    url = info['artifactUrl']
    if not url.startswith('https://storage.googleapis.com/android-build-postsubmit/') or not url.split('?')[0].endswith('/' + name):
        raise ValueError('unexpected artifact location')
    return url


def validate(status, header, length):
    m = re.fullmatch(r'bytes (\d+)-(\d+)/(\d+)', header)
    if status != 206 or not m:
        raise ValueError('HTTP range required')
    start, end, total = map(int, m.groups())
    if end + 1 != total or total - start != length:
        raise ValueError('incorrect suffix')
    return total


def vendor_paths(text):
    pattern = r'minigbm|pastel|swiftshader|_angle\.so|vsock|virtio[-_]gpu|drm.*\.ko|graphics\.composer|hwcomposer'
    return sorted(line.split()[-1] for line in text.splitlines() if re.search(pattern, line, re.I))


def directory(tail, start=0):
    # ZipFile corrects offsets relative to EOCD, even without the payload prefix.
    with zipfile.ZipFile(io.BytesIO(tail)) as z:
        return {i.filename: {'bytes': i.file_size, 'compressed': i.compress_size,
                             'offset': i.header_offset + start, 'method': i.compress_type}
                for i in z.infolist()}


def prefix(raw, name, limit):
    n, extra = struct.unpack_from('<HH', raw, 26)
    if raw[:4] != b'PK\x03\x04' or raw[8:10] != b'\x08\x00' or raw[30:30+n] != name.encode():
        raise ValueError('unexpected local header: ' + name)
    return zlib.decompressobj(-15).decompress(raw[30+n+extra:], limit)


def probe(url, result, name):
    start = result['entries'][name]['offset']
    length = 32768
    span = f'{start}-{start+length-1}'
    req = http.Request(url, headers={'Range': 'bytes=' + span, 'Accept-Encoding': 'identity'})
    with http.urlopen(req, timeout=20) as r:
        if r.status != 206 or r.headers.get('Content-Range') != f"bytes {span}/{result['bytes']}":
            raise ValueError('wrong header range')
        raw = bounded(r, length)
    if len(raw) != length:
        raise ValueError('short header range')
    data = prefix(raw, name, 65536)
    info = dict(fetched=length, magic_hex=data[:8].hex())
    if data.startswith(b'ANDROID!'):
        info['version'] = struct.unpack_from('<I', data, 40)[0]
        info['kernel_bytes'], info['ramdisk_bytes'] = struct.unpack_from('<II', data, 8)
    elif data.startswith(b'VNDRBOOT'):
        info['version'] = struct.unpack_from('<I', data, 8)[0]
        info['vendor_ramdisk_bytes'] = struct.unpack_from('<I', data, 24)[0]
    elif data[4096:4100] == b'gDla' and data[12288:12292] == b'0PLA':
        header = data[12288:]
        table = struct.unpack_from('<I', header, 8)[0]
        off, count, stride = struct.unpack_from('<III', header, 80)
        if stride < 36 or table + off + count * stride > len(header):
            raise ValueError('invalid LP table')
        info['partitions'] = [header[i:i+36].split(b'\0')[0].decode('ascii')
                              for i in range(table+off, table+off+count*stride, stride)]
    return info


def inspect(headers=False):
    url = resolve(IMAGE)
    request = http.Request(url, headers={'Range': f'bytes=-{TAIL}', 'Accept-Encoding': 'identity'})
    with http.urlopen(request, timeout=25) as r:
        header = r.headers.get('Content-Range', '')
        size = validate(r.status, header, TAIL)
        data = bounded(r, TAIL)
        if len(data) != TAIL:
            raise ValueError('short read')
        entries = directory(data, size - TAIL)
        result = dict(source=VIEW + IMAGE, branch=BRANCH, status=r.status, content_range=header,
                    bytes=size, fetched=len(data), entries=entries)
    if headers:
        for name in ('super.img', 'boot.img', 'init_boot.img', 'vendor_boot.img'):
            entries[name]['probe'] = probe(url, result, name)
    return result


if __name__ == '__main__':
    try:
        result = inspect('--headers' in sys.argv)
        parts = ('vendor', 'vendor_dlkm', 'vendor-ramdisk', 'system_dlkm')
        for part in parts if '--vendor' in sys.argv else ():
            name = 'installed-files-' + part + '.txt'
            with http.urlopen(resolve(name), timeout=20) as r:
                text = bounded(r, 1024 * 1024)
            result[part] = dict(source=VIEW + name, fetched=len(text), paths=vendor_paths(text.decode()))
        print(json.dumps(result, indent=2))
    except (OSError, ValueError, KeyError, zipfile.BadZipFile, struct.error, zlib.error) as error:
        sys.exit(f'preflight failed: {error}')
