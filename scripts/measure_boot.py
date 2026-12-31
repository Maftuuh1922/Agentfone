#!/usr/bin/env python3
"""Record host-side boot milestones. Does not start the VM.

Expected JSONL events with monotonic timestamps:
  icon-click, media-check-done, window-visible, guest-boot-completed, first-click-ok

Done-when for item 03: separate media hashing from Android boot, then measure
icon click to first successful tap across cold boots and reboots.
"""
import argparse
import json
from pathlib import Path


ORDER = ('icon-click', 'media-check-done', 'window-visible',
         'guest-boot-completed', 'first-click-ok')


def analyse(events):
    stamps = {}
    for event in events:
        name = event['name']
        if name in ORDER:
            stamps[name] = float(event['t'])
    missing = [name for name in ORDER if name not in stamps]
    if missing:
        raise ValueError('missing events: ' + ', '.join(missing))
    for earlier, later in zip(ORDER, ORDER[1:]):
        if stamps[later] < stamps[earlier]:
            raise ValueError('events out of order')
    return {
        'media_check_s': round(stamps['media-check-done'] - stamps['icon-click'], 3),
        'window_s': round(stamps['window-visible'] - stamps['icon-click'], 3),
        'android_boot_s': round(stamps['guest-boot-completed'] - stamps['media-check-done'], 3),
        'ready_s': round(stamps['first-click-ok'] - stamps['icon-click'], 3),
    }


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('events', type=Path)
    parser.add_argument('--session', required=True)
    parser.add_argument('--revision', required=True)
    args = parser.parse_args()
    rows = [json.loads(line) for line in args.events.read_text().splitlines() if line.strip()]
    result = analyse(rows)
    result['session'] = args.session
    result['revision'] = args.revision
    print(json.dumps(result, indent=2))
