#!/usr/bin/env python3
"""Summarise frame intervals and input latency from a recorded sample file.

Input JSON: {"frames_ms":[...], "latencies_ms":[...], "session":"...", "revision":"..."}
Done-when for item 02: report slow frames plus median and p95 latency.
This script never claims a hardware pass by itself.
"""
import argparse
import json
import math
from pathlib import Path


def percentile(values, pct):
    if not values:
        raise ValueError('no samples')
    ordered = sorted(values)
    if len(ordered) == 1:
        return ordered[0]
    rank = (len(ordered) - 1) * pct / 100
    low = math.floor(rank)
    high = math.ceil(rank)
    if low == high:
        return ordered[low]
    return ordered[low] * (high - rank) + ordered[high] * (rank - low)


def summarise(frames_ms, latencies_ms, slow_ms=32):
    if not frames_ms or not latencies_ms:
        raise ValueError('need frame and latency samples')
    slow = [value for value in frames_ms if value > slow_ms]
    return {
        'frames': len(frames_ms),
        'frame_median_ms': percentile(frames_ms, 50),
        'frame_p95_ms': percentile(frames_ms, 95),
        'slow_frames': len(slow),
        'latency_median_ms': percentile(latencies_ms, 50),
        'latency_p95_ms': percentile(latencies_ms, 95),
        'slow_frame_threshold_ms': slow_ms,
    }


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('sample', type=Path)
    args = parser.parse_args()
    data = json.loads(args.sample.read_text())
    result = summarise(data['frames_ms'], data['latencies_ms'], data.get('slow_ms', 32))
    result['session'] = data['session']
    result['revision'] = data['revision']
    print(json.dumps(result, indent=2))
