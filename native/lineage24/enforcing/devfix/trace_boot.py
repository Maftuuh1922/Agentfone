import re

FATAL = rb'InitFatalReboot:|Kernel panic|Reboot start|bootstrap-apexd-failed|Got shutdown_command|failed, shutting down system|Restarting system|enforcing=0 old_enforcing=1'
CRASH = re.compile(rb"Service 'surfaceflinger' [^\n]*received SIG(?:ABRT|SEGV)")
START = b'generic init first stage started!'

class Trace:
    def __init__(self):
        self.pending = b''
        self.crashes = self.starts = 0
        self.stop = False

    def feed(self, block):
        if not block or self.stop:
            return
        data = self.pending + block
        end = data.rfind(b'\n') + 1
        self.pending = data[end:]
        self.crashes += len(CRASH.findall(data, 0, end))
        self.starts += data.count(START, 0, end)
        self.stop = (len(self.pending) > 65536 or bool(re.search(FATAL, data))
                     or self.starts + self.pending.count(START) > 1
                     or self.crashes + len(CRASH.findall(self.pending)) >= 3)
