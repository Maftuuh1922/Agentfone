from pathlib import Path
base=Path('../gpu-out/runner.m').read_text()
s=Path('runner.m').read_text() if Path('runner.m').exists() else base
def args(src):return src.split('boot.commandLine=@"')[1].split('"')[0].split()
assert args(s)==args(base)+['trace_event=signal:signal_generate,signal:signal_deliver','tp_printk','print-fatal-signals=1','drm.debug=0x07']
assert 'initWithFileHandleForReading:nil' in s and 'c.networkDevices=@[];c.directorySharingDevices=@[]' in s and 'readOnly:YES' in s
assert 'c.keyboards=@[]' in s and 'c.pointingDevices=@[]' in s and '60LL*NSEC_PER_SEC' in s
print('logging-only cmdline, no input, offline, 60s')
