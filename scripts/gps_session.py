#!/usr/bin/env python3
"""Check a recorded GPS Monitor session against the item 10 done-when rule.

Each fix: {"mock": true, "age_s": 1.2, "lat": ..., "lon": ..., "t": ...}
Need at least three ordered mock fixes, each at most five seconds old, with
visible movement, ending near the chosen destination.
"""
import argparse
import json
import math
from pathlib import Path


def metres(a, b):
    dlat = (a['lat'] - b['lat']) * 111_320
    dlon = (a['lon'] - b['lon']) * 111_320 * math.cos(math.radians(a['lat']))
    return math.hypot(dlat, dlon)


def assess(fixes, dest, max_age=5.0, dest_m=25.0):
    findings = []
    if len(fixes) < 3:
        findings.append('need at least three fixes')
        return findings
    last_t = None
    for fix in fixes:
        if not fix.get('mock'):
            findings.append('non-mock fix')
        if fix.get('age_s', 99) > max_age:
            findings.append('stale fix')
        if last_t is not None and fix['t'] <= last_t:
            findings.append('fixes out of order')
        last_t = fix['t']
    if metres(fixes[0], fixes[-1]) < 5:
        findings.append('no visible movement')
    if metres(fixes[-1], dest) > dest_m:
        findings.append('did not end near destination')
    return findings


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('session', type=Path)
    args = parser.parse_args()
    data = json.loads(args.session.read_text())
    findings = assess(data['fixes'], data['destination'])
    print(json.dumps({'ok': not findings, 'findings': findings}, indent=2))
    raise SystemExit(1 if findings else 0)
