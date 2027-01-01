"""Sample CourtCounter in X11 or, with --mcp, headless.

Run in runtime/ after a release build, on an X server without other windows,
with FRAMEWORK set and the APK path as the only argument. Needs xdotool.
Prints one JSON line per sample, then medians in MiB on stderr, which xvfb-run
merges into stdout.
"""
import json
import re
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


def split_rss(text):
    # Classify mappings by VMA, not by page ownership (includes private COW).
    totals = dict(heap=0, file=0, other=0)
    for line in text.splitlines():
        if re.match(r'^[0-9a-f]+-[0-9a-f]+ ', line):
            fields = line.split(None, 5)
            path = fields[5] if len(fields) == 6 else ''
            kind = 'heap' if path == '[heap]' else 'file' if path.startswith('/') else 'other'
        elif line.startswith('Rss:'):
            totals[kind] += int(line.split()[1])
    return totals


def call(child, name, **args):
    params = {'name': name, 'arguments': args, '_meta': {
        'io.modelcontextprotocol/protocolVersion': '2026-07-28',
        'io.modelcontextprotocol/clientCapabilities': {}}}
    print(json.dumps(dict(jsonrpc='2.0', id=1, method='tools/call', params=params)),
          file=child.stdin, flush=True)
    result = json.loads(child.stdout.readline())['result']
    if result['isError']:
        raise RuntimeError(result)
    return result['structuredContent']


def mcp_score(child, a, b):
    nodes = call(child, 'dump_ui')['roots']
    labels = {}
    while nodes:
        node = nodes.pop()
        labels[node['id']] = node['text']
        nodes.extend(node['children'])
    if (labels['team_a_score'], labels['team_b_score']) != (str(a), str(b)):
        raise RuntimeError('unexpected MCP score')


def visible(pid, window):
    if window is None:
        return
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
        row.update(split_rss(Path(f'/proc/{child.pid}/smaps').read_text()))
        rows.append(row)
        print(json.dumps(dict(launch=launch, pid=child.pid, phase=phase, i=i, KiB=row)),
              flush=True)
        time.sleep(0.2)
    visible(child.pid, window)
    return {name: statistics.median(row[name] for row in rows) for name in rows[0]}


def main():
    mcp = sys.argv[2:] == ['--mcp']
    command = ['target/release/phone-runtime', '--mcp' if mcp else '--window', os.environ['FRAMEWORK'], sys.argv[1]]
    medians = {'idle': [], 'after': []}
    peaks = []
    for launch in range(LAUNCHES):
        with subprocess.Popen(command, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
            try:
                window = None
                if mcp:
                    mcp_score(child, 0, 0)
                else:
                    score(child, 0, 0)
                    window = xdotool('search', '--sync', '--onlyvisible', '--name',
                                     '^Phone . API 37$')[0]
                medians['idle'].append(sample(child, window, launch, 'idle'))
                for x, y, a, b in [(32, 382, 0, 0), (90, 148, 3, 0), (90, 204, 5, 0),
                                   (270, 260, 5, 1)]:
                    if mcp:
                        if (x, y) != (32, 382):  # MCP rejects taps outside a control.
                            call(child, 'tap', x=x, y=y)
                        mcp_score(child, a, b)
                    else:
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
        for name in ('Rss', 'Pss', 'heap', 'file', 'other'):
            values = [run[name] / 1024 for run in runs]
            print(f'{phase} {name}: {statistics.median(values):.3f} MiB '
                  f'({min(values):.3f}-{max(values):.3f})', file=sys.stderr)
    print(f'peak VmHWM: {max(peaks) / 1024:.3f} MiB', file=sys.stderr)


if __name__ == '__main__':
    main()
