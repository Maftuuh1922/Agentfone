"""Bounded, receive-only VZ boot; Play Store user image has no userdebug shell."""
import argparse,os,re,subprocess,time,signal
from pathlib import Path
os.chdir(Path(__file__).resolve().parent)
os.umask(0o077)
parser=argparse.ArgumentParser()
parser.add_argument('--virtio-pipe',action='store_true')
pipe=parser.parse_args().virtio_pipe
os.environ['GW33_PIPE']=str(int(pipe))
log=Path(('pipe-' if pipe else 'stock-')+str(time.time_ns())+'.log')
print(log,flush=True)
with log.open('xb') as out:
    with subprocess.Popen(['sh','vz.sh'],stdin=subprocess.DEVNULL,stdout=out,stderr=subprocess.STDOUT,start_new_session=True) as vm:
        try: vm.wait(timeout=115)
        except BaseException:
            os.killpg(vm.pid,signal.SIGTERM)
            raise
text=log.read_text(errors='replace')
for line in text.splitlines():
    if re.search(r"VZ started|Kernel panic|init second stage|Initialized virtio_gpu|Service '(vendor.hwcomposer[^']*|surfaceflinger|zygote)' .*(?:received signal|exited with status)|sys.boot_completed=1|Displayed .*Launcher|state [0-9]$",line): print(line[:400])
if vm.returncode: raise SystemExit(vm.returncode)
if not ('sys.boot_completed=1' in text and re.search(r'mCurrentFocus=.*[Ll]auncher',text)):
    raise SystemExit(f'Launcher not verified; inspect {log}')