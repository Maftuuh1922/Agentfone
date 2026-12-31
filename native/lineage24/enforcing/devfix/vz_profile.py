"""VZ-only media overlay. No physical HCI or EDID reader; never edit source ISOs."""
import os
from pathlib import Path
import stat
import subprocess
import tempfile
from phone_image import BASE, digest
from media_pins import ISO_SHA

SRC = BASE/'preview5/phone-touch-v1.iso'
DST = BASE/'preview5/phone-vz-v2.iso'
PIN = 'f373c7ebc41e937498c14dcd327d065dfc4fc7a719f334649fa5374324efc95a'
BT = b"""service vendor.bluetooth-default /vendor/bin/hw/android.hardware.bluetooth-service.default
    class hal
    capabilities BLOCK_SUSPEND NET_ADMIN SYS_NICE
    user bluetooth
    group bluetooth
    task_profiles HighPerformance
"""
PPI = b"""service vendor.get_display_ppi /vendor/bin/get_display_ppi
    class core
    user root
    group root graphics
    oneshot

on early-init && property:ro.boot.lcd_density=*
    setprop ro.sf.lcd_density ${ro.boot.lcd_density}

on init
    start vendor.get_display_ppi

on early-boot && property:ro.vendor.get_display_ppi.lcd_density=*
    setprop ro.sf.lcd_density ${ro.vendor.get_display_ppi.lcd_density}

on boot
    setprop ro.sf.lcd_density 160
"""
FEATURE = b'    <feature name="android.hardware.bluetooth" />\n'
HAL = b"""    <hal format="aidl">
        <name>android.hardware.bluetooth</name>
        <fqname>IBluetoothHci/default</fqname>
    </hal>
"""


def edit(offset, old, new):
    if not new.endswith(b'\n') or len(new)>len(old):
        raise ValueError('unsafe length')
    return offset,old,new.ljust(len(old),b'\n')


edits = (
    edit(2546078928, BT, BT.replace(b'    ',b' ')+b' disabled\n'),
    edit(2546094993, PPI, PPI.replace(b'    oneshot',b'    disabled\n    oneshot').replace(
        b'on init\n    start vendor.get_display_ppi\n\n', b'')),
    edit(2546097539, FEATURE, b'    <!-- VZ: no Bluetooth controller -->\n'),
    edit(2546760924, HAL, b'    <!-- VZ: no HCI -->\n'),
)


def adapt(offset, raw):
    for pos,old,new in edits:
        if offset==pos and raw==old:
            return new
    raise ValueError('unexpected guest configuration')


def build():
    if os.path.lexists(DST):
        if not stat.S_ISREG(DST.lstat().st_mode) or DST.stat().st_mode & 0o222 or digest(DST)!=PIN:
            raise ValueError('unexpected VZ media')
        return PIN
    if not stat.S_ISREG(SRC.lstat().st_mode) or SRC.stat().st_size!=2857142272:
        raise ValueError('unexpected input')
    with tempfile.TemporaryDirectory(dir=DST.parent) as work:
        tmp=Path(work)/'vz.iso'
        subprocess.run(['/bin/cp','-c',SRC,tmp],check=True)
        if tmp.samefile(SRC) or digest(tmp)!=ISO_SHA:
            raise ValueError('source integrity')
        tmp.chmod(0o600)
        with tmp.open('r+b') as f:
            for pos,old,_ in edits:
                f.seek(pos)
                new=adapt(pos,f.read(len(old)))
                f.seek(pos)
                f.write(new)
            f.flush()
            os.fsync(f.fileno())
        tmp.chmod(0o400)
        result=digest(tmp)
        if result!=PIN:
            raise ValueError('unexpected digest: '+result)
        os.link(tmp,DST)
        return result


if __name__=='__main__':
    print(build())
