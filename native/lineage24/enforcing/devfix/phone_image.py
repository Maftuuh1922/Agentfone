"""Prepare the local-only Gawai VZ derivative. Never write to upstream media."""
from pathlib import Path
import hashlib, os, subprocess, tempfile, stat
BASE=Path.home()/'Library/Application Support/Gawai/native/lineage24'
ORIGINAL='7480ef70a3f424082538abe5fc9ef5fd63d9a0e5659c7788e5bf7750f6adb75d'
OFFSET=2546086768
RC=b"""#
# SPDX-FileCopyrightText: The LineageOS Project
# SPDX-License-Identifier: Apache-2.0
#

service vendor.tablet2multitouch /vendor/bin/tablet2multitouch
    class main
    user uhid
    group uhid input
    oneshot
"""
# Adapted tablet2multitouch.rc, The LineageOS Project, Apache-2.0.
# Preserve the inode size, service, credentials and SELinux policy.
def adapt(raw):
    if raw!=RC: raise ValueError('not the pinned tablet service')
    action=b'on post-fs-data\n setprop vendor.tablet2multitouch.device_names "Apple Inc. Virtual USB Digitizer"\n'
    body=action+b'\n'.join(line.strip() for line in raw.splitlines()[-5:])+b'\n'
    if len(body)>len(raw): raise ValueError('rc overflow')
    return body.ljust(len(raw),b'\n')

def digest(p):
    h=hashlib.sha256()
    with p.open('rb') as f:
        for chunk in iter(lambda:f.read(2**20),b''):h.update(chunk)
    return h.hexdigest()

def build():
    src=BASE/'live.iso'; dst=BASE/'preview5/phone-touch-v1.iso'
    if os.path.lexists(dst): raise FileExistsError(dst)
    if not stat.S_ISREG(src.lstat().st_mode) or src.stat().st_size!=2857142272:raise ValueError('unexpected media')
    with tempfile.TemporaryDirectory(dir=dst.parent) as d:
        tmp=Path(d)/'derived.iso'
        subprocess.run(['/bin/cp','-c',src,tmp],check=True)
        if tmp.samefile(src) or digest(tmp)!=ORIGINAL:raise ValueError('source integrity')
        tmp.chmod(0o600)
        with tmp.open('r+b') as f:
            f.seek(OFFSET);data=adapt(f.read(len(RC)));f.seek(OFFSET);f.write(data);f.flush();os.fsync(f.fileno())
        tmp.chmod(0o400)
        result=digest(tmp)
        os.link(tmp,dst)
        print(result,flush=True)
ELF="f9a29322c0ed7611f223725b038d1dfa1a6d34ef90ba251630109765b8cbcdc5"
def ramdisk():
    import struct,nodes
    from build import c
    src=(BASE/'preview5/mesa.img').read_bytes()
    if c.digest(src)!='d3711c42a9aba989c9f9c6d8055e89c7946a92759f02626f9f23ffbaca4560a7':raise ValueError('unexpected ramdisk')
    b,tail=c.split(src);elf=(Path(__file__).parent/'phone-out/generic_init').read_bytes()
    if c.digest(elf)!=ELF:raise ValueError('incorrect phone init')
    b=nodes.replace(b,elf);z=c.codec(b,True);out=c.MAGIC+struct.pack('<I',len(z))+z+tail
    if c.split(out)!=(b,tail):raise ValueError('ramdisk mismatch')
    return out

if __name__=='__main__':
    if not (BASE/'preview5/phone-touch-v1.iso').exists():build()
    dest=BASE/'preview5/phone-init-v1.img'
    if not dest.exists():
        data=ramdisk()
        with dest.open('xb') as f:f.write(data)
        dest.chmod(0o400)
    print(digest(dest))
