"""Bounded live boot; commands only through the private hvc0 pipe."""
import pathlib, re, subprocess, sys, time, os
os.umask(0o077)
work=pathlib.Path(sys.argv[1]).resolve()
seconds=int(sys.argv[2])
if not 10<=seconds<=900: sys.exit(64)
out=work/sys.argv[3]; out.mkdir(mode=0o700)
serial=out/'serial.log'
start=time.monotonic()
def elapsed(): return time.monotonic()-start
def note(msg):
    line=f'{elapsed():.1f}s {msg}'
    print(line,flush=True)
    with (out/'timeline.log').open('a') as f: print(line,file=f)
def send(cmd):
    vm.stdin.write(('\n'+cmd+'\n').encode()); vm.stdin.flush()
def read_since(offset):
    with serial.open('rb') as f:
        f.seek(offset); return f.read().replace(b'\r',b'')
def query(cmd,limit=10):
    offset=serial.stat().st_size
    send('echo BEGINQ; '+cmd+'; echo ENDQ')
    until=min(seconds-1,elapsed()+limit)
    while elapsed()<until and vm.poll() is None:
        data=read_since(offset)
        if b'\nENDQ\n' in data: return data.split(b'\nBEGINQ\n')[-1].split(b'\nENDQ')[0]
        time.sleep(.3)
    return b''
def capture(label):
    note('frame '+label)
    data=query('echo RAWSTART; dd if=/dev/graphics/fb0 bs=4096 count=768 2>/dev/null | gzip | base64; echo RAWEND',45)
    dest=out/label;dest.mkdir(exist_ok=True)
    (dest/'serial.log').write_bytes(b'\n'+data+b'\n')
    ok=subprocess.run([sys.executable,str(pathlib.Path(__file__).with_name('frame.py')),str(dest)],timeout=8).returncode==0
    note(label+' decoded='+str(ok)); return ok
status='echo boot=$(getprop sys.boot_completed) sf=$(getprop init.svc.surfaceflinger) zygote=$(getprop init.svc.zygote); dumpsys window windows | grep mCurrentFocus; logcat -d -s PackageManager.DexOptimizer | tail -1'
with serial.open('wb') as log,(out/'host.log').open('wb') as host:
    vm=subprocess.Popen(['./lineage',str(seconds),*sys.argv[4:]],cwd=work,stdin=subprocess.PIPE,stdout=log,stderr=host)
    note('start '+time.strftime('%F %T %Z'))
    phase='boot'; seen=set()
    checked=False
    try:
        while elapsed()<seconds-5 and vm.poll() is None:
            try: vm.wait(timeout=10 if phase=='boot' else 4);break
            except subprocess.TimeoutExpired: pass
            state=query(status).decode(errors='replace'); note(state[:450])
            focus=next((x for x in state.splitlines() if 'mCurrentFocus=' in x),'')
            if 'boot=1 sf=running zygote=running' not in state: continue
            home=re.search(r'launcher|trebuchet',focus,re.I)
            if not checked and os.getenv('GW_LINEAGE_DATA')=='1':
                note(query("grep ' /data ' /proc/mounts; ls -l /data/local/tmp/gawai-test-v1; pm list packages | grep -i trebuchet").decode(errors='replace')[:500]);checked=True
                send("if grep -q 'vdb /data ext4' /proc/mounts; then touch /data/local/tmp/gawai-test-v1; sync; fi")
            if os.getenv('GW_TEST_HOME')=='1' and 'ResolverActivity' in focus and phase in ('boot','return') and phase not in seen:
                seen.add(phase)
                note(query('for p in org.lineageos.trebuchet com.cyanogenmod.trebuchet com.android.launcher3; do if pm path "$p" | grep -q ^package:; then am start -a android.intent.action.MAIN -c android.intent.category.HOME -p "$p"; break; fi; done').decode(errors='replace')[:500]);continue
            if phase=='boot' and home:
                if capture('launcher'):
                    note('am start Settings');send('am start -a android.settings.SETTINGS');phase='settings'
            elif phase=='settings' and 'com.android.settings/' in focus:
                if capture('settings'):
                    note('input keyevent HOME');send('input keyevent KEYCODE_HOME');phase='return'
            elif phase=='return' and home:
                if capture('returned'): note('HOME transition complete');phase='done'
            elif phase=='boot' and focus and focus not in seen and len(seen)<3:
                seen.add(focus);capture('focus'+str(len(seen)))
            action=out/'action'
            if action.exists():
                key=action.read_text().strip(); action.unlink()
                if key in ('HOME','WAKEUP'):
                    note('input '+key);send('input keyevent KEYCODE_'+key)
                elif key=='frame': capture('manual')
            if phase=='done':
                send('sync');break
        vm.wait(timeout=max(1,start+seconds+12-time.monotonic()))
    finally:
        if vm.poll() is None: vm.kill(); vm.wait()
note('exit '+str(vm.returncode)+' phase='+phase)
sys.exit(vm.returncode)
