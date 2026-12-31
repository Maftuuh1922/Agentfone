import sys,mmap,re,hashlib
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[2]))
import probe,check
with (check.CACHE/'live.iso').open('rb') as f,mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ) as m:
    assert hashlib.sha256(m).hexdigest()==probe.ISO
    for part,path in [('vendor','build.prop'),('vendor','etc/build.prop'),('system','system/build.prop'),('system','system/lib64/libsurfaceflinger.so'),('system','system/bin/surfaceflinger'),('system','system/etc/init/surfaceflinger.rc'),('vendor','etc/init/init.logcat-to-serial.rc')]:
        try:b=probe.FS(m,part).lookup(path).data()
        except ValueError as e:print(path,str(e)[:60]);continue
        print(path,len(b))
        if path.endswith('.rc'):print(b.decode());continue
        print([x[:145] for x in (b.splitlines() if path.endswith('prop') else b.split(b'\0')) if re.search(rb'(ro.hardware.(egl|vulkan)|renderengine.backend|ro.surface_flinger.*(render|vulkan)|[Ff]ailed to (initialize|create).*(EGL|Vulkan|RenderEngine)|[Ff]ailed to (initialize|create).*context)',x)][:18])
