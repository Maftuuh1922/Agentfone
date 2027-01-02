"""Sample a known Gawai runner and its dedicated VZ helper. No device identifiers in JSON.

Run: python3 scripts/lineage_metrics.py RUNNER_PID VM_PID --phase idle
Use matching phases and hardware. RSS is summed, not unique memory; ps CPU may exceed 100%.
"""
import argparse
import ctypes as ct
from functools import lru_cache
import json
import os
import statistics
import subprocess
import time


class UsageV0(ct.Structure):
    # macOS sys/resource.h, RUSAGE_INFO_V0 (fixed ABI).
    _fields_ = [('uuid', ct.c_uint8 * 16)] + [(name, ct.c_uint64) for name in
               'user system idle interrupt pageins wired resident phys_footprint start exit'.split()]


@lru_cache(maxsize=1)
def usage_fn():
    fn = ct.CDLL('/usr/lib/libproc.dylib', use_errno=True).proc_pid_rusage
    fn.argtypes = [ct.c_int, ct.c_int, ct.c_void_p]
    fn.restype = ct.c_int
    return fn


def footprint(pid):
    if not 0 < pid <= 2147483647:
        raise ValueError('Invalid PID')
    usage = UsageV0()
    if usage_fn()(pid, 0, ct.byref(usage)) != 0:
        error = ct.get_errno()
        raise OSError(error, os.strerror(error))
    return usage.phys_footprint / (1024 * 1024)


def sample(text, pids):
    if len(set(pids)) != 2 or min(pids) <= 0:
        raise ValueError('Need two distinct positive PIDs')
    values = {}
    for row in text.splitlines():
        if not row.strip():
            continue
        pid, cpu, rss = row.split()
        if int(pid) in pids:
            values[int(pid)] = (float(cpu), int(rss))
    if set(values) != set(pids):
        raise ValueError('Missing runner or VM; discard partial run')
    return sum(v[0] for v in values.values()), sum(v[1] for v in values.values()) / 1024


LAB = os.path.expanduser('~/Applications/Gawai 24 Lab.app/Contents/MacOS/Gawai24Lab')
ISO = os.path.expanduser('~/Library/Application Support/Gawai/native/lineage24/live.iso')
HELPER = 'com.apple.Virtualization.VirtualMachine'


PHONE = os.path.expanduser('~/Applications/Agentfone Phone.app/Contents/MacOS/AgentfonePreview')
PHONE_ROOT = os.path.join(os.path.dirname(ISO), 'preview5')
PHONE_ISO = os.path.join(PHONE_ROOT, 'phone-vz-v4.iso')
PHONE_DATA = os.path.join(PHONE_ROOT, 'phone-v1', 'data.img')


def isolated(text, pids, files, *, phone=False):
    records = []
    names = {}
    for line in text.splitlines():
        if not line.strip():
            continue
        pid, cpu, rss, path = line.split(None, 3)
        name = os.path.basename(path)
        if name in (HELPER, 'Gawai24Lab', 'GawaiNative', 'emulator', 'trial', 'AgentfonePreview', 'GawaiPreview', 'vmware-vmx', 'VirtualBoxVM') or name.startswith('qemu-system-'):
            names[int(pid)] = path
            records.append(f'{pid} {cpu} {rss}')
    expected = PHONE if phone else LAB
    disks = {PHONE_ISO, PHONE_DATA} if phone else {ISO}
    if (set(names) != set(pids) or names.get(pids[0]) != expected or
            os.path.basename(names.get(pids[1], '')) != HELPER or not disks.issubset(files)):
        raise ValueError('Wrong runner/VM/disks or another emulator is running; discard run')
    return sample('\n'.join(records), pids)


def summary(samples):
    cpu, rss = zip(*samples)
    return {'samples': len(samples), 'cpu_median_pct': statistics.median(cpu),
            'cpu_mean_pct': round(statistics.mean(cpu), 2),
            'rss_median_mib': statistics.median(rss), 'rss_peak_mib': max(rss)}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('pids', type=int, nargs=2)
    parser.add_argument('--phase', required=True, choices=['boot', 'idle', 'interaction'])
    parser.add_argument('--samples', type=int, default=30)
    target = parser.add_mutually_exclusive_group()
    target.add_argument('--phone-only', action='store_true', help='Require installed Phone, pinned ISO path and phone-v1 disk on every sample')
    target.add_argument('--lab-only', action='store_true', help='Reject other VMs and verify installed Lab and ISO on every sample')
    args = parser.parse_args()
    if not 2 <= args.samples <= 600 or min(args.pids) <= 0:
        parser.error('Use 2–600 samples and positive process IDs')
    costs = []
    rows = []
    start = time.monotonic()
    for i in range(args.samples):
        time.sleep(max(0, start + i - time.monotonic()))
        if args.lab_only or args.phone_only:
            raw = subprocess.check_output(['ps','-ax','-o','pid=,pcpu=,rss=,comm='],
                                          text=True, env=dict(os.environ,LC_ALL='C'),timeout=5)
            files = subprocess.check_output(['lsof','-nP','-a','-p',str(args.pids[1]),'-Fn'],
                                            text=True,timeout=5)
            try:
                costs.append(sum(footprint(pid) for pid in args.pids))
                rows.append(isolated(raw, args.pids, [s[1:] for s in files.splitlines() if s.startswith('n')], phone=args.phone_only))
            except ValueError as error:
                parser.error(str(error))
            continue
        raw = subprocess.check_output(['ps', '-p', ','.join(map(str, args.pids)),
                                       '-o', 'pid=,pcpu=,rss='], text=True,
                                      env=dict(os.environ, LC_ALL='C'), timeout=5)
        rows.append(sample(raw, args.pids))
    result = dict(summary(rows), phase=args.phase, lab_only=args.lab_only, phone_only=args.phone_only,
                  duration_s=round(time.monotonic()-start, 2))
    if costs:
        result.update(footprint_median_mib=statistics.median(costs), footprint_peak_mib=max(costs))
    print(json.dumps(result))
