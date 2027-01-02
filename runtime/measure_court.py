"""Validate XML click dispatch and sample the foreground process (no window)."""
import json
import os
from pathlib import Path
import subprocess
import sys
import time


def memory(pid):
    if sys.platform == 'darwin':
        return {'Rss': int(subprocess.check_output(['ps', '-o', 'rss=', '-p', str(pid)]))}
    lines = Path(f'/proc/{pid}/smaps_rollup').read_text().splitlines()
    values = {s.split(':')[0]: int(s.split()[1]) for s in lines if s.startswith(('Rss:', 'Pss:'))}
    if len(values) != 2:
        raise RuntimeError('missing observation')
    return values


def expect(child, command, expected):
    if command:
        print(command, file=child.stdin, flush=True)
    got = child.stdout.readline().strip()
    if got != expected:
        raise RuntimeError((command, got, expected))


def score(child, command, a, b):
    expect(child, command, f'Team A | {a} | Team B | {b}')


def sample(child, trial, phase):
    for i in range(10):
        values = memory(child.pid)
        if child.poll() is not None:
            raise RuntimeError('process exited')
        print(json.dumps(dict(trial=trial, pid=child.pid, phase=phase,
                              i=i, t=time.monotonic(), KiB=values)), flush=True)
        time.sleep(0.2)


cmd = ['target/release/phone-runtime', '--ui', os.environ['FRAMEWORK'], sys.argv[1]]
for trial in range(3):
    with subprocess.Popen(cmd, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
        try:
            score(child, None, 0, 0)
            time.sleep(1)
            sample(child, trial, 'idle')
            score(child, 'click 5 5', 0, 0)
            score(child, 'click 90 148', 3, 0)
            score(child, 'click 90 204', 5, 0)
            score(child, 'click 270 260', 5, 1)
            sample(child, trial, 'after')
            if trial == 0:
                expect(child, 'save target/court-after.png', 'saved')
            score(child, 'click 270 148', 5, 4)
            score(child, 'click 270 204', 5, 6)
            score(child, 'click 90 260', 6, 6)
            score(child, 'click 180 584', 0, 0)
        finally:
            child.stdin.close()
        if child.wait(timeout=5):
            raise RuntimeError('runtime failed')

# Capture pristine startup separately so PNG allocations never affect sampling.
subprocess.run(cmd, text=True, input='save target/court-before.png\n',
               stdout=subprocess.PIPE, check=True, timeout=30)
