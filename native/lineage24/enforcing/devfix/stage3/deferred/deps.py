from pathlib import Path
import sys,subprocess as sp
base=Path(__file__).resolve().parent
libs={}
for kind,names in [('shared','libc libdl libdrm libm liblog libcutils libz libc++ libnativewindow libsync libhardware'),('static','libexpat libarect libelf libzstd'),('','crtbegin_so crtend_so')]:
    for name in names.split():
        key=name+'-android_vendor_x86_64_sandybridge'+('_'+kind if kind else '')+'-outputs:'
        libs[key]=None
with open('out/soong/build.lineage_Generic_x86_64.phony.ninja') as stream:
    for line in stream:
        if line.startswith('build ') and line.split(' ',2)[1] in libs:
            libs[line.split(' ',2)[1]]=line.split()[3]
missing=[k for k,v in libs.items() if not v]
if missing:raise SystemExit(str(missing))
cmd=['prebuilts/build-tools/linux-x86/bin/ninja','-j2','-f','out/combined-lineage_Generic_x86_64.ninja']
if '--dry' in sys.argv:cmd.append('-n')
sp.run(cmd+list(libs.values()),check=True)
if '--dry' not in sys.argv:
    dest=base/'lib'; dest.mkdir(exist_ok=True)
    for path in map(Path,libs.values()):
        if not path.is_file():raise SystemExit(str(path))
        link=dest/path.name
        if not link.exists():link.symlink_to(path.resolve())
        assert link.samefile(path)
