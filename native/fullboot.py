"""Bounded read-only diagnostics using init's stock Android userdebug shell."""
import os, subprocess, time, re, selectors, argparse
from pathlib import Path

os.chdir(Path(__file__).resolve().parent)
env = os.environ.copy()
for key in ('GW_NAT_IMAGE','GW_PIPE_TEST','GW_PIPE_STAGE','GW_LIVE'):
    env.pop(key,None)
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--transport',choices=['default','virtio-gpu-pipe','virtio-gpu'],default='default')
transport=parser.parse_args().transport
env['GW_FULL_LOG']='1'
env['GW_FULL_TRANSPORT']=transport
# Never connect an interactive host terminal, TCP port, or external commands.
queries = [
    'id', 'getenforce',
    'for p in ro.build.type ro.hardware ro.boot.hardware.egl ro.hardware.egl ro.boot.hardware.gralloc ro.hardware.gralloc ro.kernel.qemu.gltransport ro.boot.hardware.gltransport init.svc.surfaceflinger init.svc.vendor.hwcomposer-2-3 init.svc.adbd sys.boot_completed; do echo PROP:$p=$(getprop $p); done',
    'ls -l /dev/goldfish_pipe /dev/goldfish_sync /dev/goldfish_address_space /dev/dri/card0 /dev/dri/renderD128',
    'service check SurfaceFlinger',
    'logcat -d -b crash -v brief | grep -E "Abort message:|>>> .*composer|>>> .*surfaceflinger|HIDL_FETCH_IMapper|allocateDisplayColorBuffer|GoldfishAddress|hostMalloc|#01 pc .*mapper|eglQueryString" | tail -45',
    'logcat -d -b main -b system -b crash -v brief | grep -iE "GoldfishAddress|hostMalloc|QemuPipeStream|virtgpu|virtiogpu|EGL_emulation|EmuHWC2|HostConnection|eglQueryString|lcd_density|goldfish_address|failed to open.*(render|dri)" | tail -35',
    'for p in service.adb.tcp.port persist.adb.tcp.port ro.adb.secure init.svc.netd; do echo PROP:$p=$(getprop $p); done',
    "ip -o link 2>&1 | sed 's/^/NET:link:/'",
    "ip -4 rule show 2>&1 | sed 's/^/NET:rule:/'",
    "ip -4 route get 1.1.1.1 2>&1 | sed 's/^/NET:egress:/'",
    "ip -o -4 addr 2>&1 | sed 's/^/NET:addr:/'",
    "ip -4 route show table all 2>&1 | sed 's/^/NET:route:/'",
    "(ss -lnt || netstat -lnt) 2>&1 | sed 's/^/NET:listen:/'",
    'echo END-ANDROID-LOG'
]
with subprocess.Popen(['sh','vz.sh'],env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.STDOUT) as vm:
    sel=selectors.DefaultSelector()
    sel.register(vm.stdout,selectors.EVENT_READ)
    start=time.monotonic()
    buf=bytearray()
    sent=0
    next_send=None
    while time.monotonic()-start < 65:
        if sel.select(0.25):
            part=os.read(vm.stdout.fileno(),65536)
            if not part: break
            buf.extend(part)
        if next_send is None and (re.search(rb"Service 'vendor.hwcomposer[^']*' .*?received signal",buf) or time.monotonic()>start+33):
            next_send=time.monotonic()+1
        if next_send and sent<len(queries) and time.monotonic()>=next_send and b"starting service 'console'" in buf:
            try:
                vm.stdin.write(('\n'+queries[sent]+'\n').encode())
                vm.stdin.flush()
                sent+=1
                next_send=time.monotonic()+0.65
                if sent==5: next_send+=2
            except BrokenPipeError: break
    sel.close()
    vm.wait(timeout=5)
    text=buf.decode(errors='replace').replace('\r','')
    for l in text.splitlines():
        if l.startswith('NET:'): print(l[:400])
        if re.search(r"Couldn't open console|starting service 'console'|init second stage started|Service '(vendor.hwcomposer[^']*|surfaceflinger|zygote|netd)' .*received signal|Initialized virtio_gpu|number of cap sets|uid=2000\(shell\)|^Enforcing|^PROP:|^ls: /dev/|^crw.* /dev/|^Service SurfaceFlinger|^END-ANDROID-LOG|^[FEW]/|^.*error:",l): print(l[:400])
    if vm.returncode or 'uid=2000(shell)' not in text or '\nEnforcing' not in text or '\nEND-ANDROID-LOG' not in text:
        raise SystemExit('Full boot shell evidence incomplete')
    if transport!='default' and f'\nPROP:ro.boot.hardware.gltransport={transport}\n' not in text:
        raise SystemExit('Requested GL transport not seen in normal Android')
