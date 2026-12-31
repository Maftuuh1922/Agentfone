"""Single disposable, output-only VZ experiment. No guest commands."""
from pathlib import Path
import argparse,hashlib,os,subprocess as sp,tempfile,time
HERE=Path(__file__).resolve().parent
BASE=HERE.parent/'ro-out/runner.m'
LOG=HERE.parent/'run-x35eytsm/serial.log'
OUT=HERE/'out'
TRIAL=OUT/'trial'


def source():
    data=BASE.read_bytes()
    if hashlib.sha256(data).hexdigest()!='51a3b0233a74b83aa3fbd2079168116eb53eb4d7338f8a0e05ccc7a45f5af2ed':
        raise ValueError('runner drift')
    lines=data.decode().splitlines(True)
    s=''.join(lines[:16]+lines[17:44])
    s=s.replace('@"ro.img"','@"../../ro-out/ro.img"').replace('check?90:160','check?90:70')
    s=s.replace('allocator.minigbm_upstream.apex','allocator.fb.apex').replace('composer.drm_hwcomposer_upstream.apex','composer.empty.apex')
    s=s.replace('androidboot.selinux=enforcing','androidboot.selinux=enforcing androidboot.seriallogging=hvc0 androidboot.seriallogging.logcat_buffer=crash')
    s+='    c.graphicsDevices=@[gpu]; c.keyboards=@[]; c.pointingDevices=@[];\n'+''.join(lines[46:48])+lines[49]
    s+='''    [vm startWithCompletionHandler:^(NSError *e){if(e){NSLog(@"%@",e);exit(3);}fprintf(stderr,"started output-only\\n");}];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,48LL*NSEC_PER_SEC),dispatch_get_main_queue(),^{if(vm.canStop)[vm stopWithCompletionHandler:^(NSError *e){exit(e?4:0);}];else exit(5);});
    dispatch_main();
}}
'''
    return s


def fail(b):
    return b'received SIGABRT' in b or b'received SIGSEGV' in b or any(k in b for k in (b'InitFatalReboot:',b'Kernel panic',b'Reboot start, reason:',b'bootstrap-apexd-failed',b'Got shutdown_command',b'failed, shutting down system',b'Restarting system',b'enforcing=0 old_enforcing=1')) or b.count(b'generic init first stage started!')>1


def build():
    OUT.mkdir(mode=0o700)
    with (OUT/'runner.m').open('x') as f:f.write(source())
    with tempfile.TemporaryDirectory(dir=OUT) as tmp:
        env=dict(os.environ,TMPDIR=tmp,CLANG_MODULE_CACHE_PATH=tmp)
        sp.run(['clang','-arch','x86_64','-Wall','-Wextra','-Werror','-fobjc-arc','-framework','Cocoa','-framework','Virtualization','runner.m','-o','trial'],cwd=OUT,env=env,check=True)
        sp.run(['codesign','-s','-','--entitlements',HERE.parents[2]/'vz.plist',TRIAL],env=env,check=True)
    with (OUT/'sha256').open('x') as f:f.write(hashlib.sha256(TRIAL.read_bytes()).hexdigest())


def check():
    if (OUT/'runner.m').read_text()!=source() or hashlib.sha256(TRIAL.read_bytes()).hexdigest()!=(OUT/'sha256').read_text():
        raise ValueError('output drift')
    sp.run(['codesign','--verify','--strict',TRIAL],check=True)
    sp.run([TRIAL,'--check'],check=True)


def once():
    names=sp.check_output(['ps','-axo','comm='],text=True).splitlines()
    if not names or any(p.endswith(('/trial','/Gawai24Lab','/GawaiNative','/vmware-vmx','/VirtualBoxVM','/VBoxHeadless','/prl_vm_app')) or 'Virtualization.VirtualMachine' in p or 'qemu-system-' in p for p in names):
        raise SystemExit('other VM or unknown state')
    w=HERE/'run-once'
    w.mkdir(mode=0o700)
    log=w/'serial.log'
    with log.open('xb') as serial,(w/'host.log').open('xb') as host:
        start=time.monotonic()
        p=sp.Popen([TRIAL,'--live-enforcing'],stdin=sp.DEVNULL,stdout=serial,stderr=host)
        reason='runner exit'
        try:
            while p.poll() is None:
                if time.monotonic()-start>=71 or log.stat().st_size>16*1024*1024:
                    reason='bound'; break
                data=log.read_bytes()
                if fail(data):reason='fatal/reboot guard'; break
                if data.count(b'received SIGABRT')>=2 or data.count(b"starting service 'surfaceflinger'")>=4:
                    reason='recurring crash';break
                time.sleep(.1)
        finally:
            if p.poll() is None:p.kill()
            p.wait()
    data=log.read_bytes()
    print(reason,round(time.monotonic()-start,2),p.returncode,len(data),flush=True)
    if p.returncode or fail(data) or b'enforcing=1 old_enforcing=0' not in data or b'processing action (sys.boot_completed=1)' not in data:raise SystemExit(2)

if __name__=='__main__':
    os.umask(0o077)
    parser=argparse.ArgumentParser()
    parser.add_argument('mode',choices=['build','check','once'])
    mode=parser.parse_args().mode
    if mode=='build':build()
    check()
    if mode=='once':once()
