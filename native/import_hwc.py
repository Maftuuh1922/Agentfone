"""Collect only the AVD API30 compositor's linked libraries into a local cache."""
from pathlib import Path
import re, subprocess, hashlib, tempfile, os
os.umask(0o077)
sdk=Path.home()/'Library/Android/sdk'
readelf=next(sdk.glob('ndk/*/toolchains/llvm/prebuilt/darwin-x86_64/bin/llvm-readelf'))
cache=Path.home()/'Library/Application Support/Gawai/native/api30-x86_64'
# Only for the installed API 30 Google APIs image. Read partitions, never mount them.
from dissect.extfs import ExtFS
from dissect.util.stream import RangeStream
from zipfile import ZipFile
from io import BytesIO
root=sdk/'system-images/android-30/google_apis/x86_64'
def disk(name,pos):
    f=(root/(name+'.img')).open('rb')
    return ExtFS(RangeStream(f,pos,f.seek(0,2)-pos))
v=disk('vendor',1048576)
s=disk('system',3145728)
with ZipFile(s.get('/system/apex/com.android.vndk.current.apex').open()) as z:
    vndk=ExtFS(BytesIO(z.read('apex_payload.img')))
files={}
for fs,path in [(v,'/lib64/hw'),(v,'/lib64'),(vndk,'/lib64'),(s,'/system/lib64')]:
    for name in fs.get(path).listdir():files.setdefault(name,(fs,path+'/'+name))
queue=['gralloc.default.so','hwcomposer.ranchu.so','android.hardware.graphics.mapper@3.0-impl-ranchu.so'];seen=set();manifest=[]
with tempfile.TemporaryDirectory(dir=cache) as tmp:
    while queue:
        lib=queue.pop()
        if lib in seen or (cache/lib).exists():continue
        if not re.fullmatch(r'[A-Za-z0-9_@.+-]+\.so',lib):raise SystemExit('invalid name')
        seen.add(lib)
        fs,path=files[lib]; data=fs.get(path).open().read()
        if data[:5]!=b'\x7fELF\x02' or data[18:20]!=b'\x3e\x00':raise SystemExit('Not x86_64 ELF: '+lib)
        sha=hashlib.sha256(data).hexdigest()
        dst=Path(tmp)/lib; dst.write_bytes(data)
        out=subprocess.check_output([readelf,'-d',dst],text=True)
        queue+=re.findall(r'NEEDED.*?\[(.*?)\]',out)
        manifest.append(sha+'  '+lib)
    if not manifest: raise SystemExit('No HWC dependencies')
    (Path(tmp)/'hwc.sha256').write_text('\n'.join(sorted(manifest))+'\n')
    print('HWC files:',len(manifest),'bytes:',sum(p.stat().st_size for p in Path(tmp).glob('*.so')))
    (cache/'hwc').mkdir(exist_ok=True)
    for p in Path(tmp).iterdir(): p.replace(cache/'hwc'/p.name)
