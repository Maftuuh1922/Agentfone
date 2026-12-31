"""Fetch only the two pinned GitHub assets. Never mount the ISO."""
import hashlib
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

CACHE = Path.home() / 'Library/Application Support/Gawai/native/lineage24'
TAG = 'lineage-24.0-20261122-UNOFFICIAL-0xCAFEBABE-Generic_x86_64-live'
BASE = 'https://github.com/IzumiSenaSora/Generic_X86_64/releases/download/' + TAG
PARTS = {
    'lineage-24.0_aa': (1428571136, 'a00d0c35d1a6db14d26b1b1452adc96c378f7b8ec22ae43dcd201d6048da1150'),
    'lineage-24.0_ab': (1428571136, '0dafad9058b1da022b1b343595a906952d0e7169e95b48307f57a2df1f5649a4'),
}
ISO = CACHE / 'live.iso'


def verify(path, size, digest):
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or info.st_size != size:
        raise ValueError(f'invalid size/type: {path}')
    h = hashlib.sha256()
    with path.open('rb') as src:
        for block in iter(lambda: src.read(2**20), b''):
            h.update(block)
    print(path.name, size, h.hexdigest(), flush=True)
    if not h.hexdigest().startswith(digest):
        raise ValueError(f'invalid sha256: {path}')


def fetch(name):
    path = CACHE / name
    size, digest = PARTS[name]
    if not path.exists() and sys.argv[1:] == ['--download']:
        with path.open('xb') as dst:
            subprocess.run(['/usr/bin/curl', '-q', '-fsSL', '--proto', '=https',
                            '--max-time', '2650', '--max-filesize', str(size),
                            BASE + '/' + name], stdout=dst, check=True)
    verify(path, size, digest)
    path.chmod(0o400)


def main():
    if sys.argv[1:] not in (['--download'], ['--verify']):
        sys.exit('use --download or --verify')
    os.umask(0o077)
    CACHE.mkdir(parents=True, exist_ok=True)
    if CACHE.is_symlink() or CACHE.stat().st_mode & 0o777 != 0o700:
        sys.exit('unsafe cache')
    with ThreadPoolExecutor(2) as workers:
        list(workers.map(fetch, PARTS))
    size = sum(n for n, _ in PARTS.values())
    if not ISO.exists():
        tmp = CACHE / 'checked.tmp'
        with tmp.open('xb') as out:
            for name in PARTS:
                with (CACHE / name).open('rb') as src:
                    shutil.copyfileobj(src, out, 2**20)
        verify(tmp, size, '7480ef7')
        tmp.chmod(0o400)
        tmp.rename(ISO)
    else:
        verify(ISO, size, '7480ef7')
    verify(ISO, size, '7480ef70a3f424082538abe5fc9ef5fd63d9a0e5659c7788e5bf7750f6adb75d')
    for name, expected in [('kernel', 14393344), ('ramdisk-all-combined.img', 88666810)]:
        import tempfile
        with tempfile.NamedTemporaryFile(dir=CACHE, delete=False) as out:
            subprocess.run(['/usr/bin/bsdtar', '-xOf', ISO, 'android-Generic_x86_64/'+name], stdout=out, check=True)
        extracted = Path(out.name)
        if extracted.stat().st_size != expected:
            raise ValueError(name)
        extracted.chmod(0o400)
        extracted.replace(CACHE / name)


if __name__ == '__main__':
    main()
