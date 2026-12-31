from build import c,HERE
from pathlib import Path
import struct
PIN='557138d139de6697ee141bfae4ea5f787903d3aaffc32742b648967863ffee3d'
ARCHIVE='fa0c5aa6d9d1eeb4a53a4e8b6eb256cc4415e095658d2b6a97a7ff6c4c962985'

def mount(block):
    row=b'#'+b' '*149+b'\n'
    if block.count(row)!=1: raise ValueError('unexpected mount table')
    line=b'/dev/block/vdb /vendor/lib64/egl ext4 ro,nodev,nosuid defaults'
    return block.replace(row,line.ljust(150)+b'\n')

def prepare_images():
    data=(c.check.CACHE/'softpipe-a87cc233/hal5.img').read_bytes()
    if c.digest(data)!=ARCHIVE:raise ValueError('driver checksum')
    Path('driver.img').write_bytes(data)
    Path('driver.img').chmod(0o400)
    original=(HERE/'nodes-out/gpu.img').read_bytes()
    if c.digest(original)!=PIN:raise ValueError('base changed')
    block,tail=c.split(original); block=mount(block);packed=c.codec(block,True)
    image=c.MAGIC+struct.pack('<I',len(packed))+packed+tail
    if c.split(image)!=(block,tail):raise ValueError('round trip')
    Path('mesa.img').write_bytes(image);Path('mesa.img').chmod(0o400)
    return image

def prepare(src):
    image=prepare_images()
    src=src.replace('../nodes-out/gpu.img','mesa.img').replace(PIN,c.digest(image))
    attachment='NSURL *gfx=[NSBundle.mainBundle.executableURL.URLByDeletingLastPathComponent URLByAppendingPathComponent:@"driver.img"]; if(!matches(gfx,@"'+c.digest(Path('driver.img').read_bytes())+'"))return 9; VZDiskImageStorageDeviceAttachment *driver=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:gfx readOnly:YES error:&err];if(!driver.readOnly)return 10; '
    src=src.replace('c.storageDevices=@[',attachment+'c.storageDevices=@[').replace('initWithAttachment:data]];', 'initWithAttachment:driver],[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:data]];').replace('storageDevices.count!=2','storageDevices.count!=3')
    if not all(x in src for x in ['storageDevices.count!=3','initWithAttachment:driver','mesa.img','androidboot.hw_egl=2','androidboot.selinux=enforcing']):raise ValueError('runner')
    return src