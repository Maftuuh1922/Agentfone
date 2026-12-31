"""Monitor one bounded live boot. No guest input or full-desktop capture."""
import os
import re
import subprocess as sp
import tempfile
import time
from prepare import CACHE


def workers():
    rows = sp.check_output(['ps', '-axo', 'pid=,pcpu=,rss=,comm='], text=True)
    return {int(p): (cpu, rss) for p, cpu, rss, cmd in
            (line.split(None, 3) for line in rows.splitlines())
            if cmd.endswith('/com.apple.Virtualization.VirtualMachine') or cmd == str(CACHE / 'trial')}


def overlay_denial(data):
    fields = {b'pid=1', b'comm="init"', b'path="/system/xbin/overlay_remounter"',
              b'scontext=u:r:kernel:s0', b'tcontext=u:object_r:vendor_file:s0',
              b'tclass=file', b'permissive=0'}
    return any(fields.issubset(line.split()) and
               re.search(rb'avc:\s+denied\s+\{\s*getattr\s*\}', line)
               for line in data.splitlines() if b'overlay_remounter' in line)


def failure(data):
    if b'InitFatalReboot: signal' in data:
        if re.search(rb'Failed to copy .*overlay_remounter.*Permission denied', data):
            return 'overlay_remounter: permission denied'
        return 'Android init fatal'
    if data.count(b'generic init first stage started!') > 1:
        return 'boot loop'
    return None


def ready(data):
    return not failure(data) and b'init: processing action (sys.boot_completed=1) from (' in data


def expired(elapsed, started):
    # Bound preflight separately; the trial timer starts after ISO hashing.
    return elapsed >= 415 or (elapsed > 60 if started is None else elapsed - started > 370)


def main():
    os.umask(0o077)
    path = tempfile.mkdtemp(dir=CACHE, prefix='run-')
    os.chdir(path)
    print(path, flush=True)
    before = workers()
    print('preexisting PIDs', list(before), flush=True)
    sp.run(['memory_pressure', '-Q'], check=True)
    sp.run(['vm_stat'], check=True)
    with open('host.log', 'xb') as host, open('serial.log', 'xb') as serial, open('samples.csv', 'x', buffering=1) as samples:
        print('seconds,pid,cpu_pct,rss_KiB', file=samples)
        start = time.monotonic()
        vm = sp.Popen([CACHE / 'trial', '--live'], stdin=sp.DEVNULL, stderr=host, stdout=serial)
        capture = 0
        started = None
        try:
            while vm.poll() is None:
                elapsed = time.monotonic() - start
                with open('serial.log','rb') as stream:
                    data = stream.read(8*1024*1024)
                    reason = failure(data)
                    if reason and overlay_denial(data):
                        print('SELinux enforcing: PID 1 kernel denied getattr on overlay_remounter (vendor_file)', flush=True)
                if reason:
                    print('Android boot failed:',reason,flush=True)
                    raise SystemExit(3)
                if expired(elapsed, started):
                    raise TimeoutError('host watchdog')
                for pid, (cpu, rss) in workers().items():
                    if pid not in before:
                        print(f'{elapsed:.2f},{pid},{cpu},{rss}', file=samples)
                with open('host.log', 'rb') as log:
                    win = re.search(rb'^started window=(\d+)', log.read(), re.M)
                if win and started is None:
                    started = elapsed
                if win and elapsed >= capture:
                    sp.run(['/usr/sbin/screencapture', '-x', '-o', '-l' + win[1].decode(), f'frame-{elapsed:06.1f}.png'], timeout=8)
                    capture = elapsed + 15
                time.sleep(2)
        finally:
            if vm.poll() is None:
                vm.kill()
            vm.wait()
        with open('serial.log','rb') as stream:
            if ready(stream.read(8*1024*1024)) and vm.returncode == 0:
                print('Android boot complete; verify launcher visually')
                return
        print('Trial ended without verified launcher',flush=True)
        raise SystemExit(vm.returncode or 2)


if __name__ == '__main__':
    main()
