"""Local only. No VM, app installation, media access or publication."""
import argparse
import hashlib
import io
import os
from pathlib import Path
import plistlib
import stat
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
PINS = {
    "README.md": "dc06a04d8500b17ce8a12ed82fdebcda9357fcc51ea69a80e8859ae9e85b7a3d",
    "build.sh": "9114f0b1e62db9e941afe0e54edb108635fa4203903cecb762578e0338b3d0f3",
    "lab.sh": "a2bd2bf5d2d10b804c8fd5fcbca2d8a917a62ee4705107645f64b076463956d5",
    "main.m": "2a70937db8490d595af5a896b9d11d241bf90dc467509ac54c55327056d819f6",
    "prepare.py": "e5000ea6cc42dc408a080d4a6f2001cb8857d67a2509da45b313b4c19e0e750e",
    "run.py": "dfc6ad45639a61360bef95f46db05940d2d9de001e8a35e884a2b7802e09b9c2",
    "test.sh": "5e771fae6e32445e5c423e8976f00cff8231494a966048aef95b487c911cab4d",
    "test_focus.py": "0483bf7c44d58ad145fed658270173c154286ec126533b49a21577e1d2b9c9be",
    "test_input.sh": "dd804d73db131439c8a5a0121fa244947ce3f1c83b44fe6f827b0a0a29e0bbbd",
    "test_run.py": "dd2ced47548db98e0c56f0e371ea34f13fc7fbddd2a6ac2211d96189e40bf6ed",
    "test_touch.m": "1b8b452adb0de4afa052ba76315225f56d17a33e397318221b6e0bb10fa06be6",
    "touch.h": "25b9efd28716fa9a3546a71c1c145a1511f1cbf241d3cc5a709ba1e060708dde",
    "verify.rs": "8974adeeb47a3cacd7da7de6b62bdf639b15eed71eeafd3a5a33db9e8af4a381",
    "vz.plist": "59ce0309e0a4c93092f9ecfd14c417d41c0d6ad244b7a6e5f57c1f8d6809e9d2",
}


def snapshot(root):
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode='w', format=tarfile.USTAR_FORMAT) as tar:
        for name, digest in sorted(PINS.items()):
            path = root / name
            if not stat.S_ISREG(path.lstat().st_mode):
                raise ValueError(name)
            with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), 'rb') as f:
                info = os.fstat(f.fileno())
                if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1 or info.st_size > 65536:
                    raise ValueError(name)
                data = f.read(65537)
            if hashlib.sha256(data).hexdigest() != digest:
                raise ValueError('review required: ' + name)
            if name == 'test_run.py':
                # Remove private capture reference, keep failure detection covered.
                start = data.index(b'    def test_real_failure')
                end = data.index(b'    def test_start_is_not_failure', start)
                data = data[:start] + (
                    b'    def test_overlay_failure(self):\n'
                    b'        log = b"Failed to copy overlay_remounter: Permission denied\\nInitFatalReboot: signal 6"\n'
                    b'        self.assertEqual(run.failure(log), "overlay_remounter: permission denied")\n'
                ) + data[end:]
            entry = tarfile.TarInfo(name)
            entry.size = len(data)
            entry.mode = 0o644
            tar.addfile(entry, io.BytesIO(data))
    return buf.getvalue()


def save(path, data):
    with os.fdopen(os.open(path, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), 'wb') as out:
        out.write(data)


def offline(data):
    rust = Path(os.environ.get('RUSTC', Path.home() / '.rustup/toolchains/stable-x86_64-apple-darwin/bin/rustc')).resolve()
    with tempfile.TemporaryDirectory(dir=HERE) as folder:
        tmp = Path(folder)
        src = tmp / 'src'
        src.mkdir()
        with tarfile.open(fileobj=io.BytesIO(data)) as archive:
            if archive.getnames() != sorted(PINS):
                raise ValueError('unexpected inventory')
            for entry in archive:
                if not entry.isfile():
                    raise ValueError('unexpected archive member')
                save(src / entry.name, archive.extractfile(entry).read())
        env = dict(PATH='/usr/bin:/bin', HOME=folder, TMPDIR=folder,
                   CLANG_MODULE_CACHE_PATH=str(tmp / 'modules'), LC_ALL='C')

        def check(*argv):
            subprocess.run(argv, cwd=src, env=env, check=True, timeout=90, stdin=subprocess.DEVNULL)

        if plistlib.loads((src/'vz.plist').read_bytes()) != {'com.apple.security.virtualization': True}:
            raise ValueError('entitlements')
        for script in sorted(src.glob('*.sh')):
            check('/bin/sh', '-n', script.name)
        check(sys.executable, '-B', '-s', '-m', 'unittest', 'test_run', 'test_focus')
        check('/usr/bin/clang', '-arch', 'x86_64', '-Wall', '-Wextra', '-Werror', '-fobjc-arc',
              '-framework', 'Cocoa', '-framework', 'Virtualization', 'main.m', '-o', tmp/'runner')
        check('/usr/bin/clang', '-fobjc-arc', '-framework', 'Cocoa', 'test_touch.m', '-o', tmp/'touch')
        check(tmp/'touch')
        check(rust, '--test', 'verify.rs', '-o', tmp/'verify-tests')
        check(tmp/'verify-tests')
        check(rust, 'verify.rs', '-o', tmp/'verify')
        home = b'GW_STATE 1 running running\nmCurrentFocus=Window{com.android.launcher3/.Launcher}\n'
        prefs = home.replace(b'com.android.launcher3/.Launcher', b'com.android.settings/.Settings')
        trip = home + prefs + home
        for log, expected in [(trip, 0), (home + prefs, 2), (trip + b'Kernel panic', 2),
                              (home + prefs + b'generic init first stage started!\n' + home, 2),
                              (trip + b'GW_STATE 1 stopped running\n', 2)]:
            result = subprocess.run([tmp/'verify'], cwd=src, env=env, input=log,
                                    capture_output=True, timeout=10)
            if result.returncode != expected:
                raise ValueError('verify CLI regression')


BLOCKS = {
    'LICENSE': 'Lisensi sumber dan audit hak pihak ketiga belum disetujui.',
    'ROM': 'Media komunitas tidak disertakan; tanpa izin redistribusi.',
    'SIGNING': 'Lab ad hoc saja; Developer ID dan notarisasi belum terbukti.',
    'ENFORCING': 'HANDOFF: overlay_remounter ditolak; Lab permissive bukan bukti enforcing.',
    'APPROVAL': 'Tidak ada izin publikasi.',
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--strict', action='store_true', help='fail on release blockers')
    mode.add_argument('--stage', action='store_true', help='save local source tar once')
    args = parser.parse_args()
    os.umask(0o077)
    for key, reason in BLOCKS.items():
        print('BLOCK', key, reason, flush=True)
    try:
        data = snapshot(HERE.parent)
        offline(data)
        if snapshot(HERE.parent) != data:
            raise ValueError('non-reproducible staging')
        print('PASS offline;', len(PINS), 'files; SHA256', hashlib.sha256(data).hexdigest())
        if args.stage:
            save(HERE/'source-dry-run.tar', data)
            print('Saved source-dry-run.tar')
    except (OSError, ValueError, subprocess.SubprocessError, tarfile.TarError) as error:
        print('FAIL:', error, file=sys.stderr)
        return 1
    return 2 if args.strict else 0


if __name__ == '__main__':
    sys.exit(main())
