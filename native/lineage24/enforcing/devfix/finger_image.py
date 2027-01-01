"""Build the pinned Intel VZ finger image without touching the original or QEMU media."""
import ctypes as c
import hashlib
import os
from pathlib import Path
import stat
import subprocess
import tempfile

from phone_image import digest
from vz_profile import DST as SOURCE, PIN as SOURCE_SHA
from vz_pins import ISO_SHA

DEST = SOURCE.with_name('phone-vz-v3.iso')
OFFSET = 2539384832
BLOCK_SHA = '6f18cc16ca41a743944ac34e0ded633c338d5bdc94c0f8e5c38b7056eac98e44'
ELF_SHA = '260e7e26b4fbd288ed4ef4a037e0261b18026a35df536f605db05721e711f119'


def require(ok, message):
    if not ok:
        raise ValueError(message)


def checked(path, pin):
    mode = path.lstat().st_mode
    require(stat.S_ISREG(mode) and not mode & 0o222 and digest(path) == pin,
            'unexpected read-only media: ' + path.name)


def transform(fn, data):
    fn.restype = c.c_size_t
    fn.argtypes = [c.c_void_p, c.c_size_t, c.c_void_p, c.c_size_t, c.c_void_p, c.c_int]
    out = c.create_string_buffer(32768)
    n = fn(out, len(out), data, len(data), None, 0x101)  # raw LZ4
    require(n, 'compression failed')
    return out.raw[:n]


def build():
    if os.path.lexists(DEST):
        checked(DEST, ISO_SHA)
        return ISO_SHA
    ndk = Path(os.environ.get('ANDROID_NDK_HOME') or
               Path.home() / 'Library/Android/sdk/ndk/28.2.13676358')
    cc = ndk.resolve() / 'toolchains/llvm/prebuilt/darwin-x86_64/bin/x86_64-linux-android35-clang'
    with tempfile.TemporaryDirectory(dir=DEST.parent) as directory:
        elf = Path(directory) / 'tablet2multitouch'
        subprocess.run([cc, '-Oz', '-s', '-Wl,-z,max-page-size=4096', '-Wall', '-Werror',
                        'finger.c', '-o', elf], cwd=Path(__file__).resolve().parent, check=True)
        require(digest(elf) == ELF_SHA, 'unexpected translator; use NDK 28.2.13676358')
        lib = c.CDLL('/usr/lib/libcompression.dylib')
        # The pinned EROFS member starts with a zero-padded 4 KiB cluster.
        # The new executable fits entirely in its first 18730 decoded bytes.
        raw = elf.read_bytes().ljust(18730, b'\0')
        packed = transform(lib.compression_encode_buffer, raw)
        require(len(raw) == 18730 and len(packed) <= 4096, 'translator overflow')
        image = Path(directory) / 'phone.iso'
        require(stat.S_ISREG(SOURCE.lstat().st_mode), 'unexpected source')
        subprocess.run(['/bin/cp', '-c', SOURCE, image], check=True)
        require(not image.samefile(SOURCE), 'aliased source')
        checked(image, SOURCE_SHA)
        image.chmod(0o600)
        with image.open('r+b') as f:
            f.seek(OFFSET)
            require(hashlib.sha256(f.read(4096)).hexdigest() == BLOCK_SHA, 'wrong cluster')
            f.seek(OFFSET)
            f.write(packed.rjust(4096, b'\0'))
            f.flush()
            os.fsync(f.fileno())
            f.seek(OFFSET)
            require(transform(lib.compression_decode_buffer, f.read(4096).lstrip(b'\0')) == raw,
                    'translator readback failed')
        image.chmod(0o400)
        checked(image, ISO_SHA)
        os.link(image, DEST)
    return ISO_SHA


if __name__ == '__main__':
    print(build())
