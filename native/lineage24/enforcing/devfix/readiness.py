"""Smoke-test triage only. Never infer interactive results from a boot flag."""
import argparse
import re
from pathlib import Path
from disk_probe import boot_ok

REQUIRED = ('launcher','input','gps','stability','storage','adb','network')

def assess(data, exit_code, verified):
    findings = []
    if not boot_ok(data,exit_code) or data.count(b'generic init first stage started!') != 1:
        findings.append('boot')
    signals = re.findall(rb"Service '([\w.:-]+)' [^\n]*received SIG(?:ABRT|SEGV|BUS|ILL|FPE)\b",data)
    findings.extend('crash:'+name.decode('ascii') for name in sorted(set(signals)))
    findings.extend(feature for feature in REQUIRED if feature not in verified)
    return findings

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('log',type=Path)
    parser.add_argument('--exit-code',type=int,required=True)
    parser.add_argument('--verified',choices=REQUIRED,nargs='*',default=[],help='Same-run checks with separately recorded evidence')
    args=parser.parse_args()
    with args.log.open('rb') as stream:
        data=stream.read(16*1024*1024+1)
    if len(data)>16*1024*1024: parser.error('log exceeds diagnostic cap')
    failures=assess(data,args.exit_code,args.verified)
    print('BLOCKED: '+', '.join(failures) if failures else 'Smoke checks complete; manual release review required')
    raise SystemExit(1 if failures else 0)
