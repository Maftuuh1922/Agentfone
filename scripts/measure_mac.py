#!/usr/bin/env python3
"""Mac Phone measurement helpers. Does not boot Virtualization.framework.

Done-when coverage:
  01/24  compare Home vs Files CPU from a session JSON written by measure_session.py
  04     scan a capped serial log for fatal, ANR, vold, and enforcing markers
  17     require a shutdown request before process exit in a host event log
  33     summarise host vs guest fields without mixing sessions
"""
import argparse
import json
import re
from pathlib import Path

FATAL = re.compile(r'InitFatalReboot|Kernel panic|Fatal signal|ANR in |enforcing=0')
VOLD = re.compile(r'vold|avc: denied', re.I)


def scan_serial(text):
    lines = text.splitlines()
    return {
        'lines': len(lines),
        'boot_completed': any('sys.boot_completed=1' in line or 'Boot is finished' in line for line in lines),
        'fatal': [line for line in lines if FATAL.search(line)][:20],
        'vold_or_avc': sum(1 for line in lines if VOLD.search(line)),
        'enforcing_seen': any('enforcing=1' in line or 'SELinux: initialized' in line for line in lines),
    }


def files_cpu_ok(report, home_limit_ratio=3.0, abs_limit=40.0):
    home = report['phases']['home']['cpu_mean_pct']
    idle = report['phases']['files-idle']['cpu_mean_pct']
    scrolled = report['phases'].get('files-scroll', {}).get('cpu_mean_pct', idle)
    high = idle > home * home_limit_ratio and idle > abs_limit
    high = high or (scrolled > home * home_limit_ratio and scrolled > abs_limit)
    return {
        'home_cpu_mean_pct': home,
        'files_idle_cpu_mean_pct': idle,
        'files_scroll_cpu_mean_pct': scrolled,
        'high_files_cpu': high,
    }


def shutdown_ok(events):
    names = [event['name'] for event in events]
    if 'process-exit' not in names:
        raise ValueError('missing process-exit')
    if 'guest-stop-requested' not in names:
        return False
    return names.index('guest-stop-requested') < names.index('process-exit')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='cmd', required=True)
    serial = sub.add_parser('serial')
    serial.add_argument('log', type=Path)
    cpu = sub.add_parser('cpu')
    cpu.add_argument('session', type=Path)
    stop = sub.add_parser('shutdown')
    stop.add_argument('events', type=Path)
    args = parser.parse_args()
    if args.cmd == 'serial':
        print(json.dumps(scan_serial(args.log.read_text(errors='replace')), indent=2))
    elif args.cmd == 'cpu':
        print(json.dumps(files_cpu_ok(json.loads(args.session.read_text())), indent=2))
    else:
        rows = [json.loads(line) for line in args.events.read_text().splitlines() if line.strip()]
        print(json.dumps({'clean_shutdown': shutdown_ok(rows)}, indent=2))
