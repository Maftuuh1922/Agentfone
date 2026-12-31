"""Fetch only the pinned GitHub assets. Never mount the ISO."""
import hashlib
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor


def media_root():
    override = os.environ.get('GW_MEDIA_ROOT')
    if override:
        return Path(override)
    if sys.platform == 'darwin':
        return Path.home() / 'Library/Application Support/Gawai/native/lineage24'
    if sys.platform == 'win32':
        base = Path(os.environ.get('LOCALAPPDATA', Path.home()))
        return base / 'Gawai/native/lineage24'
    xdg = os.environ.get('XDG_DATA_HOME')
    return (Path(xdg) if xdg else Path.home() / '.local/share') / 'gawai/native/lineage24'


CACHE = media_root()
TAG = 'lineage-24.0-20261122-UNOFFICIAL-0xCAFEBABE-Generic_x86_64-live'
BASE = 'https://github.com/IzumiSenaSora/Generic_X86_64/releases/download/' + TAG
PARTS = {
    'lineage-24.0_aa': (1428571136, 'a00d0c35d1a6db14d26b1b1452adc96c378f7b8ec22ae43dcd201d6048da1150'),
    'lineage-24.0_ab': (1428571136, '0dafad9058b1da022b1b343595a906952d0e7169e95b48307f57a2df1f5649a4'),
}
ISO = CACHE / 'live.iso'


def cache_mode_ok(cache):
    if sys.platform == 'win32':
        return cache.is_dir()
    return cache.stat().st_mode & 0o777 == 0o700


def tool(name, fallbacks):
    found = shutil.which(name)
    if found:
        return found
    for path in fallbacks:
        if Path(path).is_file():
            return path
    raise FileNotFoundError(name)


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
        curl = tool('curl', ['/usr/bin/curl', r'C:\Windows\System32\curl.exe'])
        with path.open('xb') as dst:
            subprocess.run([curl, '-q', '-fL', '--proto', '=https',
                            '--max-time', '7200', '--max-filesize', str(size),
                            BASE + '/' + name], stdout=dst, check=True)
    verify(path, size, digest)
    path.chmod(0o400)


def extract_member(iso, member, dest):
    bsdtar = (
        shutil.which('bsdtar')
        or shutil.which('tar')
        or ('/usr/bin/bsdtar' if Path('/usr/bin/bsdtar').is_file() else None)
    )
    if bsdtar:
        with dest.open('wb') as out:
            subprocess.run([bsdtar, '-xOf', str(iso), member], stdout=out, check=True)
        return
    # Fallback: 7z keeps the smoke test usable on a minimal Debian install.
    seven = shutil.which('7z') or shutil.which('7za')
    if not seven:
        raise FileNotFoundError('need bsdtar or 7z to extract the live ISO')
    tmp = dest.parent / (dest.name + '.extract')
    tmp.mkdir(exist_ok=True)
    subprocess.run([seven, 'e', '-y', f'-o{tmp}', str(iso), member], check=True)
    extracted = tmp / Path(member).name
    extracted.replace(dest)
    shutil.rmtree(tmp, ignore_errors=True)


def main():
    global CACHE, ISO
    CACHE = media_root()
    ISO = CACHE / 'live.iso'
    if sys.argv[1:] not in (['--download'], ['--verify']):
        sys.exit('use --download or --verify')
    os.umask(0o077)
    CACHE.mkdir(parents=True, exist_ok=True)
    if CACHE.is_symlink() or not cache_mode_ok(CACHE):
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
            dest = Path(out.name)
        extract_member(ISO, 'android-Generic_x86_64/' + name, dest)
        if dest.stat().st_size != expected:
            raise ValueError(name)
        dest.chmod(0o400)
        target = CACHE / name
        if target.exists() and sys.platform == 'win32':
            target.chmod(0o600)
        dest.replace(target)


if __name__ == '__main__':
    main()
