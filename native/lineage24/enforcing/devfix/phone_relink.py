from pathlib import Path
import subprocess as sp
base="out/soong/.intermediates/vendor/mainline/services/generic_init/generic_init_first_stage/android_ramdisk_x86_64_sandybridge/"
targets=[base+'obj/vendor/mainline/services/generic_init/devices.o',base+'unstripped/generic_init',base+'generic_init','out/target/product/Generic_x86_64/ramdisk/system/bin/generic_init']
cmd=['prebuilts/build-tools/linux-x86/bin/ninja','-f','out/combined-lineage_Generic_x86_64.ninja','-t','commands','-s']+targets
work=Path('../phone1');work.mkdir(mode=0o700,exist_ok=False)
z=sp.run(cmd,check=True,stdout=sp.PIPE,text=True,timeout=130)
(work/'commands').write_text(z.stdout)
import shlex,os
from hashlib import sha256
os.umask(0o077)
w=Path('../phone1')
c=(w/'commands').read_text().splitlines();assert len(c)==4 and '-DGAWAI_DEFER_VZ_GPU' in c[0]
r=Path(targets[1]+'.rsp').read_text();assert r.count(targets[0])==1
(w/'unstripped').mkdir(exist_ok=True)
(w/'unstripped/generic_init.rsp').write_text(r.replace(targets[0],'../phone1/devices.o'))
for cmd in [c[0].replace(targets[0],'../phone1/devices.o'),c[1].replace(base,'../phone1/'),c[2].replace(base,'../phone1/')]:
 args=shlex.split(cmd);env=os.environ.copy()
 while '=' in args[0]:
  k,v=args.pop(0).split('=',1);assert k in ['PWD','CLANG_BIN','XZ','CREATE_MINIDEBUGINFO'];env[k]=v
 print(args[0],args[-1],flush=True)
 res=sp.run(args,env=env,capture_output=True,text=True)
 if res.returncode:print(res.stderr[-900:]);exit(2)
sp.run(['file',str(w/'generic_init')]);print(sha256((w/'generic_init').read_bytes()).hexdigest())
