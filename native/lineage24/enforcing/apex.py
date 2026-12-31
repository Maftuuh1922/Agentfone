"""One bounded, isolated enforcing test. No console input, writes to guest storage or network."""
import os, subprocess as sp, tempfile, time
from pathlib import Path
import candidate as c


def flags():
    modules={'com.android.hardware.graphics.allocator':'minigbm_upstream',
             'com.android.hardware.graphics.composer':'drm_hwcomposer_upstream',
             'com.android.hardware.usb.gadget':'none',
             'org.lineageos.device.graphics.vulkan':'swiftshader'}
    return ' '.join(f'androidboot.vendor.apex.{key}={key}.{value}.apex' for key,value in modules.items())


def failed(data):
    return any(x in data for x in (b'bootstrap-apexd-failed',b'InitFatalReboot:',b'Reboot start, reason:',b'Kernel panic')) or data.count(b'generic init first stage started!')>1


def once():
    os.umask(0o077)
    os.chdir(c.HERE)
    image=(c.OUT/'enforcing.img').read_bytes()
    c.validate(c.original(),image)
    src=c.runner(image).replace('androidboot.selinux=enforcing','androidboot.selinux=enforcing '+flags())
    assert src.count('androidboot.vendor.apex.')==4 and 'permissive' not in src
    w=Path(tempfile.mkdtemp(prefix='run-apex-',dir=c.HERE))
    print(w,flush=True)
    (w/'runner.m').write_text(src)
    (w/'enforcing.img').write_bytes(image)
    (w/'enforcing.img').chmod(0o400)
    sp.run(['clang','-arch','x86_64','-Wall','-Wextra','-Werror','-fobjc-arc','-framework','Cocoa','-framework','Virtualization','runner.m','-o','trial'],cwd=w,check=True)
    sp.run(['codesign','-s','-','--entitlements',c.HERE.parent/'vz.plist',w/'trial'],check=True)
    sp.run(['codesign','--verify','--strict',w/'trial'],check=True)
    procs=sp.check_output(['ps','-axo','comm='],text=True).splitlines()
    if any(p.endswith(('/trial','/com.apple.Virtualization.VirtualMachine','/Gawai24Lab','/GawaiNative')) or 'qemu-system-' in p for p in procs):
        raise SystemExit('Another VM detected')
    log=w/'serial.log'
    with log.open('xb') as serial,(w/'host.log').open('xb') as host:
        proc=sp.Popen([w/'trial','--live-enforcing'],stdin=sp.DEVNULL,stdout=serial,stderr=host)
        try:
            while proc.poll() is None:
                if failed(log.read_bytes()):
                    print('Guest failure; stopping before reboot')
                    raise SystemExit(3)
                time.sleep(.2)
        finally:
            if proc.poll() is None: proc.kill()
            proc.wait()
    data=log.read_bytes()
    if proc.returncode or failed(data) or b'enforcing=1 old_enforcing=0' not in data or b'processing action (sys.boot_completed=1)' not in data:
        raise SystemExit(2)
    print('Boot marker reached; launcher not verified')

if __name__=='__main__': once()
