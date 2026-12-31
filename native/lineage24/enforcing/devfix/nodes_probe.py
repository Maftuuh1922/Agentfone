"""Output-only second VZ console for stock Lineage crash buffer, disposable VM."""
from pathlib import Path
import hashlib, os, subprocess as sp, tempfile, time, re
base=Path(__file__).resolve().parent
os.umask(0o077)
s=(base/'gpu-diag/runner.m').read_text()
if hashlib.sha256(s.encode()).hexdigest()!='1df75388fbb7608ee3b1ec7687ed3bcbd97af330e527ca8f06b0aef691af11e7':raise ValueError('runner drift')
s=s.replace('../gpu-out/gpu.img','../nodes-out/gpu.img').replace('88ef4a78bf53bd3115745cb1a051f3b23eab2a6680ea42c9e0f455a366bae78d','557138d139de6697ee141bfae4ea5f787903d3aaffc32742b648967863ffee3d')
s=s.replace('trace_event=signal:signal_generate,signal:signal_deliver tp_printk print-fatal-signals=1 drm.debug=0x07','androidboot.seriallogging=hvc1 androidboot.seriallogging.logcat_buffer=crash')
s=s.replace('c.serialPorts=@[port];','''VZVirtioConsoleDeviceSerialPortConfiguration *crash=[[VZVirtioConsoleDeviceSerialPortConfiguration alloc] init];
    crash.attachment=[[VZFileHandleSerialPortAttachment alloc] initWithFileHandleForReading:nil fileHandleForWriting:NSFileHandle.fileHandleWithStandardError];
    c.serialPorts=@[port,crash];''')
if not all(x in s for x in ('@[port,crash]','androidboot.selinux=enforcing','androidboot.seriallogging=hvc1','androidboot.mount_userdata=tmpfs','c.networkDevices=@[]','c.directorySharingDevices=@[]')):raise ValueError('configuration')
w=Path(tempfile.mkdtemp(dir=base,prefix='run-crash-'));print(w,flush=True);os.chdir(w)
Path('runner.m').write_text(s)
for cmd in [['clang','-arch','x86_64','-Wall','-Wextra','-Werror','-fobjc-arc','-framework','Cocoa','-framework','Virtualization','runner.m','-o','trial'],['codesign','-s','-','--entitlements',base.parents[1]/'vz.plist','trial'],['codesign','--verify','--strict','trial'],['./trial','--check']]:sp.run(cmd,check=True)
ps=sp.check_output(['ps','-axo','comm='],text=True)
if not ps or re.search(r'Virtualization.VirtualMachine|qemu-system-|/(trial|Gawai24Lab|GawaiNative|emulator|vmware-vmx|VirtualBoxVM)$',ps,re.M):raise SystemExit('another VM')
log=Path('serial.log'); err=Path('crash.log')
with log.open('xb') as serial,err.open('xb') as crash:
    p=sp.Popen(['./trial','--live-enforcing'],stdin=sp.DEVNULL,stdout=serial,stderr=crash);start=time.monotonic()
    try:
        while p.poll() is None:
            b=log.read_bytes()
            if time.monotonic()-start>60 or len(b)+err.stat().st_size>16*1024**2 or re.search(rb'InitFatalReboot:|Kernel panic|Reboot start|bootstrap-apexd-failed|Got shutdown_command|failed, shutting down system|Restarting system|enforcing=0 old_enforcing=1',b) or b.count(b'generic init first stage started!')>1:break
            if len(re.findall(rb"Service 'surfaceflinger' .*received SIGABRT",b))>=2:break
            time.sleep(.15)
    finally:
        if p.poll() is None:p.kill()
        p.wait()
print('diagnostic only',err.stat().st_size)
for line in err.read_text(errors='replace').splitlines():
    if 'Abort message' in line or ' F DEBUG' in line and '#0' in line: print(line[:240])
if b'Abort message' not in err.read_bytes():raise SystemExit(2)