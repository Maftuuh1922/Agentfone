"""Read-only inventory of the local Android 11 emulator system and vendor."""
from pathlib import Path
from dissect.extfs import ExtFS
from dissect.util.stream import RangeStream
import re

root = Path.home()/'Library/Android/sdk/system-images/android-30/google_apis/x86_64'
for name, offset, targets in [
    ('system', 3145728, ['/system/build.prop','/system/etc/prop.default','/system/etc/init/hw/init.rc','/system/etc/ueventd.rc','/system/etc/selinux/plat_file_contexts','/system/lib64/hw']),
    ('vendor', 1048576, ['/build.prop','/etc/init/hw/init.ranchu.rc','/ueventd.rc','/etc/selinux/vendor_file_contexts','/lib64/hw','/lib64/egl','/bin/hw'])]:
    with (root/(name+'.img')).open('rb') as disk:
        fs = ExtFS(RangeStream(disk,offset,disk.seek(0,2)-offset))
        for target in targets:
            print(name,target)
            try:
                node=fs.get(target)
            except FileNotFoundError:
                print('absent')
                continue
            if target.endswith(('/hw','/egl')):
                print(' '.join(sorted(n for n in node.listdir() if re.search(r'gralloc|composer|mapper|allocator|EGL|GLES|drm|gbm',n))))
                continue
            for line in node.open().read().decode().splitlines():
                if re.search(r'ro\.hardware\.egl |ro\.hardware\.vulkan |ro\.(debuggable|build.type|kernel.qemu|hardware\.(egl|gralloc))=|hvc|ttyS|/dev/console|service console|start console|goldfish-logcat|logcat -Q|tombstones .*encryption=',line):
                    print(line[:150])
