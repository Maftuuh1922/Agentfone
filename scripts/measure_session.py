#!/usr/bin/env python3
"""Compare Phone CPU and memory across named phases. Does not boot a VM.

Done-when for items 01 and 24: sample Home, Files idle, and Files scroll on the
same profile, identify the hottest process, and store JSON for one session.
Guest process names need a later on-device pass; this script records host PIDs.
"""
import argparse
import json
import os
import statistics
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from lineage_metrics import sample, summary

PHASES = ('home', 'files-idle', 'files-scroll', 'pause', 'resume', 'idle', 'multi-app')


def hottest(text, pids):
    rows = []
    for row in text.splitlines():
        if not row.strip():
            continue
        pid, cpu, rss = row.split()[:3]
        if int(pid) in pids:
            rows.append({'pid': int(pid), 'cpu_pct': float(cpu), 'rss_kib': int(rss)})
    if len(rows) != len(set(pids)):
        raise ValueError('missing process sample')
    return max(rows, key=lambda item: item['cpu_pct'])


def collect(pids, samples):
    rows = []
    raw_last = ''
    start = time.monotonic()
    for i in range(samples):
        time.sleep(max(0, start + i - time.monotonic()))
        raw_last = subprocess.check_output(
            ['ps', '-p', ','.join(map(str, pids)), '-o', 'pid=,pcpu=,rss='],
            text=True, env=dict(os.environ, LC_ALL='C'), timeout=5)
        rows.append(sample(raw_last, pids))
    result = summary(rows)
    result['hottest'] = hottest(raw_last, pids)
    result['cpu_samples'] = [row[0] for row in rows]
    result['cpu_stdev_pct'] = round(statistics.pstdev(result['cpu_samples']), 2)
    return result


def compare(report):
    home = report['phases'].get('home')
    idle = report['phases'].get('files-idle')
    scrolled = report['phases'].get('files-scroll')
    findings = []
    if home and idle and idle['cpu_mean_pct'] > home['cpu_mean_pct'] * 3 and idle['cpu_mean_pct'] > 40:
        findings.append('files-idle cpu remains far above home')
    if home and scrolled and scrolled['cpu_mean_pct'] > home['cpu_mean_pct'] * 3 and scrolled['cpu_mean_pct'] > 40:
        findings.append('files-scroll cpu remains far above home')
    return findings


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('pids', type=int, nargs=2)
    parser.add_argument('--phase', required=True, choices=PHASES)
    parser.add_argument('--samples', type=int, default=10)
    parser.add_argument('--session', required=True)
    parser.add_argument('--revision', required=True)
    parser.add_argument('--usb', choices=('absent', 'present'), default='absent')
    parser.add_argument('--out', type=Path)
    args = parser.parse_args()
    if not 2 <= args.samples <= 60:
        parser.error('use 2-60 samples')
    payload = dict(collect(args.pids, args.samples), phase=args.phase, usb=args.usb,
                   session=args.session, revision=args.revision, pids=args.pids)
    text = json.dumps(payload, indent=2)
    if args.out:
        previous = json.loads(args.out.read_text()) if args.out.exists() else {
            'session': args.session, 'revision': args.revision, 'phases': {}}
        if previous.get('session') != args.session or previous.get('revision') != args.revision:
            parser.error('refusing to mix sessions or revisions')
        previous['phases'][args.phase] = payload
        previous['findings'] = compare(previous)
        args.out.write_text(json.dumps(previous, indent=2) + '\n')
    print(text)
