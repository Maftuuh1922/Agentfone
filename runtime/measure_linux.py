"""Run in runtime/ with FRAMEWORK pointing at an extracted AOSP 37 jar."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time


def read_frame(child, expected):
    line = child.stdout.readline().strip()
    if line != expected:
        raise RuntimeError((line, expected))


def send(child, command, expected):
    print(command, file=child.stdin, flush=True)
    read_frame(child, expected)


def sample(child, phase, trial):
    for index in range(10):
        lines = Path(f'/proc/{child.pid}/smaps_rollup').read_text().splitlines()
        mem = {line.split(':')[0]: int(line.split()[1]) for line in lines
               if line.startswith(('Rss:', 'Pss:'))}
        if len(mem) != 2 or child.poll() is not None:
            raise RuntimeError('missing observation')
        print(json.dumps(dict(trial=trial, pid=child.pid, phase=phase,
                              i=index, t=time.monotonic(), KiB=mem)))
        time.sleep(0.2)


for trial in range(3):
    cmd = ['target/release/phone-runtime', '--ui', os.environ['FRAMEWORK'], 'target/ui.apk']
    with subprocess.Popen(cmd, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
        try:
            read_frame(child, 'Ready to explore')
            time.sleep(1)
            sample(child, 'idle', trial)
            send(child, 'click 180 400', 'Hello, Android 17!')
            sample(child, 'after', trial)
        finally:
            child.stdin.close()
        if child.wait(timeout=5):
            raise RuntimeError('runtime failed')

# Avoid charging PNG encoder allocations to either state.
with tempfile.TemporaryDirectory(dir='.') as folder:
    with subprocess.Popen(cmd, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
        try:
            read_frame(child, 'Ready to explore')
            send(child, f'save {folder}/before.png', 'saved')
            send(child, 'click 10 10', 'Ready to explore')
            send(child, 'click 180 400', 'Hello, Android 17!')
            send(child, f'save {folder}/after.png', 'saved')
        finally:
            child.stdin.close()
        if child.wait(timeout=5):
            raise RuntimeError('capture failed')
    for name in ('before.png', 'after.png'):
        with (Path('target') / name).open('xb') as out:
            out.write((Path(folder) / name).read_bytes())
