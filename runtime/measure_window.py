"""Sample CourtCounter with its X11 window open.

Run in runtime/ after a release build, on an X server without other windows,
with FRAMEWORK set and the APK path as the only argument. Needs xdotool.
Prints one JSON line per sample, then medians in MiB on stderr, which xvfb-run
merges into stdout.
"""
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import time

LAUNCHES, SAMPLES = 3, 10


def kib(path, *names):
    values = {}
    for line in Path(path).read_text().splitlines():
        name, _, rest = line.partition(':')
        if name in names:
            values[name] = int(rest.split()[0])
    if len(values) != len(names):
        raise RuntimeError('missing observation')
    return values


def xdotool(*args):
    return subprocess.check_output(['xdotool', *args], text=True, timeout=30).split()


def score(child, a, b):
    line = child.stdout.readline().strip()
    if line != f'Team A | {a} | Team B | {b}':
        raise RuntimeError(line)


def visible(pid, window):
    """Only count a window that is mapped at the expected size."""
    shape = xdotool('getwindowgeometry', '--shell', window)
    if not {'WIDTH=360', 'HEIGHT=640'} <= set(shape):
        raise RuntimeError(shape)
    if window not in xdotool('search', '--onlyvisible', '--name', '^Phone . API 37$'):
        raise RuntimeError(f'window of {pid} is not visible')


def sample(child, window, launch, phase):
    time.sleep(2)
    visible(child.pid, window)
    rows = []
    for i in range(SAMPLES):
        row = kib(f'/proc/{child.pid}/smaps_rollup', 'Rss', 'Pss')
        rows.append(row)
        print(json.dumps(dict(launch=launch, pid=child.pid, phase=phase, i=i, KiB=row)),
              flush=True)
        time.sleep(0.2)
    visible(child.pid, window)
    return {name: statistics.median(row[name] for row in rows) for name in rows[0]}


def main():
    command = ['target/release/phone-runtime', '--window', os.environ['FRAMEWORK'], sys.argv[1]]
    medians = {'idle': [], 'after': []}
    peaks = []
    for launch in range(LAUNCHES):
        with subprocess.Popen(command, text=True, stdout=subprocess.PIPE) as child:
            try:
                score(child, 0, 0)
                window = xdotool('search', '--sync', '--onlyvisible', '--name',
                                 '^Phone . API 37$')[0]
                medians['idle'].append(sample(child, window, launch, 'idle'))
                for x, y, a, b in [(32, 382, 0, 0), (90, 148, 3, 0), (90, 204, 5, 0),
                                   (270, 260, 5, 1)]:
                    xdotool('mousemove', '--window', window, str(x), str(y), 'click', '1')
                    score(child, a, b)
                medians['after'].append(sample(child, window, launch, 'after'))
                peak = kib(f'/proc/{child.pid}/status', 'VmHWM')['VmHWM']
                peaks.append(peak)
                print(json.dumps(dict(launch=launch, pid=child.pid, phase='peak',
                                      KiB={'VmHWM': peak})), flush=True)
            finally:
                child.kill()
    for phase, runs in medians.items():
        for name in ('Rss', 'Pss'):
            values = [run[name] / 1024 for run in runs]
            print(f'{phase} {name}: {statistics.median(values):.3f} MiB '
                  f'({min(values):.3f}-{max(values):.3f})', file=sys.stderr)
    print(f'peak VmHWM: {max(peaks) / 1024:.3f} MiB', file=sys.stderr)


main()
