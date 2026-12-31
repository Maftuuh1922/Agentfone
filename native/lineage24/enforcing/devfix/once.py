import os, subprocess as sp, tempfile, time
from pathlib import Path
os.chdir(Path(__file__).resolve().parent)
os.umask(0o077)
import sys
trials={(): './out/trial', ('--ro-vendor',): './ro-out/trial', ('--gpu',): './gpu-out/trial'}
trial=trials.get(tuple(sys.argv[1:]))
if not trial: raise SystemExit(64)
sp.run(['codesign','--verify','--strict',trial],check=True)
if any(x.endswith(('/trial','/Gawai24Lab','/GawaiNative','/com.apple.Virtualization.VirtualMachine')) or 'qemu-system-' in x for x in sp.check_output(['ps','-axo','comm='],text=True).splitlines()):
    raise SystemExit('Other VM active')
w=Path(tempfile.mkdtemp(dir='.',prefix='run-'))
print(w,flush=True)
log=w/'serial.log'
with log.open('xb') as serial,(w/'host.log').open('xb') as host:
    p=sp.Popen([trial,'--live-enforcing'],stdin=sp.DEVNULL,stdout=serial,stderr=host)
    start=time.monotonic()
    try:
        while p.poll() is None:
            b=log.read_bytes()
            if any(x in b for x in (b'InitFatalReboot:',b'Kernel panic',b'Reboot start, reason:',b'bootstrap-apexd-failed',b'failed, shutting down system')) or b.count(b'generic init first stage started!')>1:
                raise SystemExit(3)
            if time.monotonic()-start>155: raise SystemExit(4)
            time.sleep(.15)
    finally:
        if p.poll() is None: p.kill()
        p.wait()
b=log.read_bytes()
if p.returncode or b'enforcing=1 old_enforcing=0' not in b or b'processing action (sys.boot_completed=1)' not in b: raise SystemExit(2)
