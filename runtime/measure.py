"""Host-only, macOS. Use after test.sh and cargo build --release --locked."""
import ctypes as ct
import json
import os
import statistics
import subprocess
import time
from pathlib import Path


class Usage(ct.Structure):
    _fields_ = [('uuid', ct.c_uint8 * 16), ('values', ct.c_uint64 * 10)]


usage = ct.CDLL('/usr/lib/libproc.dylib', use_errno=True).proc_pid_rusage
usage.argtypes = (ct.c_int, ct.c_int, ct.POINTER(Usage))
usage.restype = ct.c_int
os.chdir(Path(__file__).resolve().parent)
fixtures = ['target/hello.apk', 'target/other.apk']
expected = [b'Hello from API 37\n', b'A second greeting\n']
for trial in range(3):
    for n in [(trial+i) % 3 for i in range(3)]:
        with subprocess.Popen(['target/release/phone-runtime', '--hold', *fixtures[:n]],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
            try:
                for line in expected[:n] + [f'READY {n}\n'.encode()]:
                    if child.stdout.readline() != line:
                        raise RuntimeError('unexpected activity result')
                samples = []
                for _ in range(10):
                    time.sleep(0.2)
                    info = Usage()
                    if usage(child.pid, 0, ct.byref(info)) or child.poll() is not None:
                        raise RuntimeError('sample unavailable')
                    samples.append(list(info.values[6:8]))
                print(json.dumps(dict(trial=trial, count=n, pid=child.pid,
                                      rss_footprint_bytes=samples,
                                      median_MiB=[statistics.median(x)/1048576
                                                  for x in zip(*samples)])))
            finally:
                child.stdin.close()
            if child.wait(timeout=5):
                raise RuntimeError('runtime failed')
