import os,sys,time,hashlib,subprocess as sp,re
from pathlib import Path
os.chdir(Path(__file__).resolve().parent)
os.umask(0o077)
assert os.environ['TMPDIR']==os.environ['HERMES_HOME']+'/cache/scratch'
def run(*a):sp.run(a,check=True)
s=Path('../gpu-out/runner.m').read_bytes()
assert hashlib.sha256(s).hexdigest()=='64b262274ff953e72811a77f615103a39714f0fc5b3fbaf0a841d43fe04bd827'
l=s.decode().splitlines(True)
s=''.join(l[:16]+l[17:44]).replace('@"gpu.img"','@"../gpu-out/gpu.img"').replace('check?90:160','check?90:60').replace('swiftshader.apex";', 'swiftshader.apex trace_event=signal:signal_generate,signal:signal_deliver tp_printk print-fatal-signals=1 drm.debug=0x07";')
s+='    c.graphicsDevices=@[gpu]; c.keyboards=@[]; c.pointingDevices=@[];\n'+''.join(l[46:48])+l[49]+l[56].replace('started window=%ld\\n",(long)window.windowNumber','started output-only\\n"')+l[57]+'    dispatch_main();\n}}\n'
def digest():return hashlib.sha256(Path('trial').read_bytes()).hexdigest()
if sys.argv[1:]==['build']:
    with open('runner.m','x') as f:f.write(s)
    run('clang','-arch','x86_64','-fobjc-arc','-Wall','-Wextra','-Werror','-framework','Cocoa','-framework','Virtualization','runner.m','-o','trial')
    run('codesign','-s','-','--entitlements','../../../vz.plist','trial')
    with open('sha256','x') as f:f.write(digest())
assert Path('runner.m').read_text()==s and Path('sha256').read_text()==digest()
run(sys.executable,'-B','test.py')
run('codesign','--verify','--strict','./trial')
run('./trial','--check')
if sys.argv[1:]!=['once']:sys.exit()
names=sp.check_output(['ps','-axo','pid,etime,comm'],text=True).splitlines()[1:]
if not names or any(re.search(r'(/|\s)(trial|Gawai24Lab|GawaiNative|vmware-vmx|VirtualBoxVM|VBoxHeadless|prl_vm_app|emulator|vz[^/]*)$|Virtualization.VirtualMachine|qemu-system-',x) for x in names):sys.exit('other VM or unknown')
log=Path('serial.log')
with log.open('xb') as serial, open('host.log','xb') as host:
    start=time.monotonic()
    p=sp.Popen(['./trial','--live-enforcing'],stdin=sp.DEVNULL,stdout=serial,stderr=host)
    try:
        while p.poll() is None:
            if time.monotonic()-start>=60 or log.stat().st_size>16*1024**2:raise SystemExit(4)
            b=log.read_bytes()
            if any(x in b for x in (b'InitFatalReboot:',b'Kernel panic',b'Reboot start, reason:',b'bootstrap-apexd-failed',b'failed, shutting down system',b'Got shutdown_command',b'Restarting system',b'enforcing=0 old_enforcing=1')) or b.count(b'generic init first stage started!')>1:raise SystemExit(3)
            if re.search(rb"Service 'zygote' .*received SIG(?:ABRT|SEGV)",b) or len(re.findall(rb"Service 'surfaceflinger' .*received SIG(?:ABRT|SEGV)",b))>=2:raise SystemExit(2)
            time.sleep(.1)
    finally:
        if p.poll() is None:p.kill()
        print('runner',p.pid,p.wait(),'elapsed',round(time.monotonic()-start,2))
b=log.read_bytes()
if p.returncode or b'enforcing=1 old_enforcing=0' not in b or b'processing action (sys.boot_completed=1)' not in b:raise SystemExit(2)
