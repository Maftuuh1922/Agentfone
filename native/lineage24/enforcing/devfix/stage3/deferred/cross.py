#!/usr/bin/env python3
from pathlib import Path
import subprocess as sp, os,sys
w=Path(__file__).resolve().parent
a=w.parent/'android'; clang=a/'prebuilts/clang/host/linux-x86/clang-r596125'; tools=a/'prebuilts/build-tools/linux-x86/bin'; mesa=a/'external/mesa'; lib=w/'lib'
os.chdir(w)
os.environ.update(M4=str(tools/'m4'),PATH=f"{a}/prebuilts/mesa-build-dep/bin:/usr/bin:/bin:{tools}",PYTHONPATH=':'.join(str(a/'external/python'/x) for x in ['mako','markupsafe/src','pyyaml/lib']),BISON_PKGDATADIR=str(a/'prebuilts/build-tools/common/bison'),NINJA=str(w/'tools/usr/bin/ninja'))
incs='bionic/libc/include bionic/libc/kernel/uapi/asm-x86 bionic/libc/kernel/uapi bionic/libc/kernel/android/uapi external/libdrm external/libdrm/include/drm system/core/libcutils/include system/core/libsystem/include system/logging/liblog/include system/core/libutils/include system/libbase/include system/core/libsystem/include system/core/libsync/include frameworks/native/libs/nativewindow/include frameworks/native/libs/nativebase/include frameworks/native/libs/arect/include frameworks/native/libs/binder/ndk/include_ndk hardware/libhardware/include hardware/libhardware/include_all external/expat/lib external/zlib external/elfutils/libelf external/zstd/lib system/core/libprocessgroup/include system/core/libcutils/include_outside_system system/core/libutils/binder/include'.split()
args=['-D__ANDROID_VENDOR__','-DANDROID','-fPIC','-march=sandybridge','-Wno-error','-Wno-unused-command-line-argument']+['-isystem'+str(a/i) for i in dict.fromkeys(incs) if (a/i).is_dir()]
link=['-nostdlib','-fuse-ld=lld','-L'+str(lib),str(lib/'crtbegin_so.o'),'-Wl,--as-needed','-lc++','-lc','-lm','-ldl','-llog','-larect',str(clang/'lib/clang/22/lib/linux/libclang_rt.builtins-x86_64-android.a'),str(lib/'crtend_so.o')]
cf="""[host_machine]
system = 'android'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
[properties]
needs_exe_wrapper = true
pkg_config_libdir = ['%s/pc']
[binaries]
"""%w
for tag,bin in [('c','clang'),('cpp','clang++')]:cf+=f"{tag} = ['{clang}/bin/{bin}', '--target=x86_64-linux-android37','--sysroot={a}/bionic/libc','-isystem{a}/bionic/libc/kernel/uapi/asm-x86','-isystem{a}/bionic/libc/kernel/uapi','-isystem{a}/bionic/libc/kernel/android/uapi']\n"
cf+=f"ar = '{clang}/bin/llvm-ar'\nstrip = '{clang}/bin/llvm-strip'\npkg-config = '/usr/bin/pkg-config'\n[built-in options]\n"
for tag in ['c','cpp']:
    extra=['-nostdinc++','-isystem'+str(clang/'android_libc++/platform/x86_64/include/c++/v1'),'-isystem'+str(clang/'include/c++/v1')] if tag=='cpp' else []
    cf+=f"{tag}_args = {extra+args!r}\n{tag}_link_args = {link!r}\n"
if not Path('android.ini').exists() or Path('android.ini').read_text()!=cf:Path('android.ini').write_text(cf)
Path('pc').mkdir(exist_ok=True)
for name in 'cutils hardware log sync nativewindow libdrm expat zlib libelf libzstd'.split():
    key={'zlib':'z'}.get(name,name.removeprefix('lib')); ver={'libdrm':'2.4.124','zlib':'1.2.11','libzstd':'1.5.0'}.get(name,'1.0')
    if not any(lib.glob('lib'+key+'.*')):raise SystemExit('dependency absent: '+key)
    Path('pc/'+name+'.pc').write_text(f'Name: {name}\nDescription: Android tree {name}\nVersion: {ver}\nLibs: -L{lib} -l{key}\n')
options='-Dplatforms=android -Dplatform-sdk-version=37 -Dgallium-drivers=softpipe -Dvulkan-drivers= -Dgbm=enabled -Degl=enabled -Dllvm=disabled -Dcpp_rtti=false -Dlmsensors=disabled -Dandroid-libbacktrace=disabled -Dspirv-tools=disabled -Dprecomp-compiler=system -Dmesa-clc=system -Dglx=disabled -Dopengl=false -Dgles1=enabled -Dgles2=enabled -Dzstd=disabled -Dbuild-tests=false'.split()
if 'build' in sys.argv:
    sp.run([w/'tools/usr/bin/ninja','-C','obj','-j2'],check=True)
else:
    sp.run(['meson','setup','obj',mesa,'--cross-file','android.ini','--clearcache','--wrap-mode=nofallback','--buildtype=release',*options],check=True)
