"""Read-only SDK inventory. Run with python3 -B image33.py."""
from pathlib import Path
from struct import unpack_from as u
import sys,re
sys.path.insert(0,str(Path(__file__).resolve().parent/'.deps'))
import lz4.block
from dissect.extfs import ExtFS
from dissect.util.stream import RangeStream
root=Path.home()/'Library/Android/sdk/system-images/android-33/google_apis_playstore/x86_64'
def partitions(name):
 f=(root/(name+'.img')).open('rb'); b=f.read(17408);assert b[512:520]==b'EFI PART'
 for i in range(1024,len(b),128):
  if not any(b[i:i+16]):continue
  a,e=u('<QQ',b,i+32); key=b[i+56:i+128].decode('utf-16le').rstrip('\0');print(name,key,a*512,(e-a+1)*512)
  yield key,RangeStream(f,a*512,(e-a+1)*512)
def logical(f):
 f.seek(12288);h=f.read(65536);assert h[:4]==b'0PLA'; base=u('<I',h,8)[0];p,n,s,x,_,t=u('<6I',h,80)
 for i in range(base+p,base+p+n*s,s):
  name,attr,idx,count=u('<36sIII',h,i);name=name.rstrip(b'\0').decode();print('logical',name,count)
  if not count:continue
  length,kind,start,dev=u('<QIQI',h,base+x+idx*t);print('super relative',start*512,length*512);assert count==1 and kind==dev==0
  yield name,RangeStream(f,start*512,length*512)
def ram():
 b=(root/'ramdisk.img').read_bytes();i=0;data=bytearray()
 while i<len(b):
  size=u('<I',b,i)[0];i+=4
  if size in (0,0x184c2102):continue
  data.extend(lz4.block.decompress(b[i:i+size],uncompressed_size=8388608));i+=size
 i=0
 while (i:=data.find(b'070701',i))>=0:
  length=int(data[i+54:i+62],16);n=int(data[i+94:i+102],16);i+=110;name=data[i:i+n-1].decode();i=(i+n+3)&~3
  yield name,bytes(data[i:i+length]);i+=length
if __name__=='__main__':
 for name,b in ram():
  if 'fstab' in name or 'modules.load' in name or 'bootconfig' in name: print(name,b.decode(errors='replace')[:3000])
 meta=dict(partitions('encryptionkey'));system=dict(logical(dict(partitions('system'))['super']));v=ExtFS(system['vendor']);s=ExtFS(system['system'])
 print(s.get('/').listdir().keys())
 for path in ['/lib64/hw','/lib64/egl','/bin/hw','/etc/init','/etc']:
  print(path,' '.join(k for k in v.get(path).listdir() if re.search('hwc|graphics|ranchu|angle|egl|gralloc|swift|composer|fstab|gpu|vulkan',k,re.I)))
 for path in ['/build.prop','/etc/init/hw/init.ranchu.rc']+['/etc/init/'+k for k in v.get('/etc/init').listdir() if k.endswith('.rc')]+['/etc/'+k for k in v.get('/etc').listdir() if 'fstab' in k]:
  for line in v.get(path).open().read().decode().splitlines():
   if 'fstab' in path or re.search('gralloc|hwc|composer|egl|swiftshader|vulkan|minigbm|graphics|gltransport|logcat|ro.boot.',line,re.I):print(path,line)
 import stat
 def walk(node,path):
  for k,child in node.listdir().items():
   if k in ('.','..'): continue
   full=path+'/'+k
   if re.search('swiftshader|gbm|gralloc|mapper@.*impl|vulkan\.|libEGL_|hwcomposer|Launcher.*apk',k,re.I): print('file',full)
   if stat.S_ISDIR(child.filetype):walk(child,full)
   elif stat.S_ISREG(child.filetype) and k.endswith(('.rc','.prop','.sh')):
    for line in child.open().read().splitlines():
     if re.search(rb'hardware\.gralloc|hwcomposer\.mode|hardware\.egl|hardwareegl|swiftshader|minigbm|hardware\.vulkan',line):print('binding',full,line.decode(errors='replace'))
 for name in ('system','vendor','product','system_ext'):
  walk(ExtFS(system[name]).get('/'),name)
 for p in ('/lib64/hw/hwcomposer.ranchu.so','/lib64/libOpenglSystemCommon.so','/lib64/hw/android.hardware.graphics.mapper@3.0-impl-ranchu.so'):
  for val in re.findall(rb'[ -~]{4,}',v.get(p).open().read()):
   if re.search(rb'^(virtio-gpu-pipe$|ro\.|client$|minigbm$|drmModeAtomicCommit|/dev/)|[Mm]inigbm|DrmPresenter|[Ss]wift[Ss]hader',val) and not val.startswith(b'_Z'):print(p,val.decode()[:150])
 for line in s.get('/system/build.prop').open().read().decode().splitlines():
  if re.match('ro.build.type=|ro.debuggable=|ro.build.version.sdk=',line):print(line)