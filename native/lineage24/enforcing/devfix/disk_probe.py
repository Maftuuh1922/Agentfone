from pathlib import Path
import os, subprocess as sp, tempfile, time, re, hashlib, struct, uuid,zlib,mmap
M=2048

def parts(n):return [('userdata',M,n-130*M),('metadata',n-130*M,n-66*M),('cache',n-66*M,n-2*M)]
def table(n):
    if n<512*M:raise ValueError('size')
    entries=bytearray(16384); guid=uuid.uuid4().bytes_le
    for i,(name,start,end) in enumerate(parts(n)):
        struct.pack_into('<16s16sQQQ72s',entries,i*128,uuid.UUID('0fc63daf-8483-4772-8e79-3d69d8477de4').bytes_le,uuid.uuid4().bytes_le,start,end-1,0,name.encode('utf-16le'))
    def header(pos,alt,off):
        h=bytearray(512);struct.pack_into('<8sIIIIQQQQ16sQIII',h,0,b'EFI PART',65536,92,0,0,pos,alt,34,n-34,guid,off,128,128,zlib.crc32(entries));struct.pack_into('<I',h,16,zlib.crc32(h[:92]));return h
    m=bytearray(512);m[450]=238;struct.pack_into('<II',m,454,1,n-1);m[510:]=bytes.fromhex('55aa')
    return m+header(1,n-1,2)+entries,entries+header(n-1,1,n-33)

def egl_property(driver=b'angle'):
    if driver not in (b'angle',b'mesa'):raise ValueError('driver')
    def field(tag,data):return bytes([tag,len(data)])+data
    return field(10,field(10,b'persist.graphics.egl')+field(18,driver))

def disk():
    prop=Path('seed/property/persistent_properties');prop.parent.mkdir(parents=True,mode=0o700)
    prop.write_bytes(egl_property(os.getenv('GW_EGL','angle').encode('ascii')));prop.chmod(0o600)
    pt=Path.home()/'Library/Android/sdk/platform-tools'; n=2048*M
    with open('blank.img','xb') as f:
        f.truncate(n*512);a,b=table(n);f.write(a);f.seek(n*512-len(b));f.write(b)
    for label,start,end in parts(n):
        sp.run([pt/'mke2fs',*(['-d','seed'] if label=='userdata' else []),'-q','-F','-t','ext4','-b','4096','-O','encrypt,verity,^quota','-I','256','-L',label,'-E','nodiscard,offset='+str(start*512),'blank.img',str((end-start)//8)],env=dict(os.environ,MKE2FS_CONFIG=str(pt/'mke2fs.conf')),check=True)
    with open('blank.img','rb') as f:
        if f.read(len(a))!=a: raise ValueError('gpt')
        for _,start,end in parts(n):
            f.seek(start*512+1080)
            if f.read(2)!=b'\x53\xef':raise ValueError('superblock')

from trace_boot import Trace, FATAL

def driver_flags(driver):
    if driver not in (b'angle',b'mesa'): raise ValueError('driver')
    return f"androidboot.hw_egl={1 if driver==b'angle' else 2} androidboot.gles_version=196609"

def boot_ok(log,exit_code):
    return (exit_code==0 and b'enforcing=1 old_enforcing=0' in log
            and b'init: processing action (sys.boot_completed=1) from (' in log
            and log.count(b'generic init first stage started!')<=1
            and not re.search(FATAL,log)
            and not re.search(rb"Service '(?:surfaceflinger|zygote)' .*received SIG",log))

def visible_content(bmp):
    # Sample the guest's 4:3 content, never the macOS title bar.
    if len(bmp)<54 or bmp[:2]!=b'BM':return False
    offset=struct.unpack_from('<I',bmp,10)[0]
    w,h,planes,bits=struct.unpack_from('<iiHH',bmp,18)
    if planes!=1 or bits not in (24,32) or not 64<=w<=8192 or not w*3//4<=abs(h)<=8192:return False
    stride=((w*bits+31)//32)*4
    if offset<54 or len(bmp)<offset+stride*abs(h):return False
    values=[]
    for y in range(6,w*3//4-6,5):
        row=offset+stride*(y if h>0 else abs(h)-1-y)
        for x in range(6,w-6,5):
            pos=row+x*(bits//8)
            values.append(max(bmp[pos:pos+3]))
    return max(values)-min(values)>20 and sum(v>24 for v in values)>len(values)//100

def visible_file(path):
    with tempfile.TemporaryDirectory(dir=Path.cwd()) as tmp:
        bmp=Path(tmp)/'capture.bmp'
        result=sp.run(['sips','-s','format','bmp',str(path),'--out',str(bmp)],stdout=sp.DEVNULL,timeout=10)
        return result.returncode==0 and bmp.is_file() and visible_content(bmp.read_bytes())

def frame_change(frames):
    # Frame change does not prove a working launcher.
    return len({hashlib.sha256(frame).digest() for frame in frames if frame})>1

def main():
    base=Path(__file__).resolve().parent
    os.umask(0o077)
    s=(base/'gpu-diag/runner.m').read_text()
    if hashlib.sha256(s.encode()).hexdigest()!='1df75388fbb7608ee3b1ec7687ed3bcbd97af330e527ca8f06b0aef691af11e7':raise ValueError('runner drift')
    s=s.replace('../gpu-out/gpu.img','../nodes-out/gpu.img').replace('88ef4a78bf53bd3115745cb1a051f3b23eab2a6680ea42c9e0f455a366bae78d','557138d139de6697ee141bfae4ea5f787903d3aaffc32742b648967863ffee3d')
    s=s.replace('trace_event=signal:signal_generate,signal:signal_deliver tp_printk print-fatal-signals=1 drm.debug=0x07','').replace('mount_userdata=tmpfs','mount_userdata=std_parts '+driver_flags(os.getenv('GW_EGL','angle').encode('ascii'))+' sysctl.vm.dirty_expire_centisecs=100 sysctl.vm.dirty_writeback_centisecs=100').replace('tmpfs','fresh-GPT')
    s=s.replace('c.storageDevices=@[','VZDiskImageStorageDeviceAttachment *data=[[VZDiskImageStorageDeviceAttachment alloc] initWithURL:[NSBundle.mainBundle.executableURL.URLByDeletingLastPathComponent URLByAppendingPathComponent:@"blank.img"] readOnly:NO error:&err]; if(!data)return 8; c.storageDevices=@[').replace('initWithAttachment:disk]];','initWithAttachment:disk],[[VZVirtioBlockDeviceConfiguration alloc] initWithAttachment:data]];').replace('count!=1','count!=2')
    if not all(k in s for k in ['mount_userdata=std_parts','androidboot.selinux=enforcing','initWithAttachment:data','readOnly:YES','c.networkDevices=@[]','c.directorySharingDevices=@[]']):raise ValueError('guard')
    s=s.replace('check?90:60','check?90:160').replace('60LL*NSEC_PER_SEC','130LL*NSEC_PER_SEC')
    w=Path(tempfile.mkdtemp(dir=base,prefix='run-disk-'));print(w,flush=True);os.chdir(w);disk()
    if os.getenv('GW_SOFTPIPE')=='1':
        from mesa_disk import prepare
        s=prepare(s)
        if os.getenv('GW_SERIAL_ONLY')=='1':
            s=s.replace('console=tty0 console=hvc0','console=hvc0 fbcon=map:1')
    visual=os.getenv('GW_VISUAL')=='1'
    if visual and os.getenv('GW_DRM_TRACE')=='1':
        s=s.replace('loglevel=7','loglevel=8 drm.debug=0x07').replace('c.keyboards=@[];', 'c.keyboards=@[[[VZUSBKeyboardConfiguration alloc]init]];')
    if visual:
        s='#import <Cocoa/Cocoa.h>\n'+s.replace('check?90:160','check?90:340').replace('130LL*NSEC_PER_SEC','260LL*NSEC_PER_SEC')
        s=s.replace('    [vm startWithCompletionHandler:','''    [NSApplication sharedApplication]; [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
    static NSWindow *window;
    NSRect r=NSMakeRect(0,0,768,576);
    window=[[NSWindow alloc]initWithContentRect:r styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
    window.title=@"Gawai 24 • Enforcing • Uji tampilan offline";
    VZVirtualMachineView *view=[[VZVirtualMachineView alloc]initWithFrame:r];view.virtualMachine=vm;window.contentView=view;
    [window center];[window orderFront:nil];
    [vm startWithCompletionHandler:''').replace('"started output-only\\n"','"started window=%ld\\n",(long)window.windowNumber').replace('dispatch_main();','[NSApp run];return 0;')
    Path('runner.m').write_text(s)
    for cmd in [['clang','-arch','x86_64','-Wall','-Wextra','-Werror','-fobjc-arc','-framework','Cocoa','-framework','Virtualization','runner.m','-o','trial'],['codesign','-s','-','--entitlements',base.parents[1]/'vz.plist','trial'],['codesign','--verify','--strict','trial'],['./trial','--check']]:sp.run(cmd,check=True)
    ps=sp.check_output(['ps','-axo','pid,etime,comm'],text=True)
    if not ps or re.search(r'Virtualization.VirtualMachine|qemu-system-|/(trial|Gawai24Lab|GawaiNative|emulator|vmware-vmx|VirtualBoxVM)$',ps,re.M):raise SystemExit('another VM')
    log=Path('serial.log'); err=Path('crash.log')
    trace = Trace()
    capture=30
    with log.open('xb') as serial,err.open('xb') as crash,log.open('rb') as reader:
        p=sp.Popen(['./trial','--live-enforcing'],stdin=sp.DEVNULL,stdout=serial,stderr=crash);start=time.monotonic()
        try:
            while p.poll() is None:
                elapsed=time.monotonic()-start
                if visual and elapsed>=capture:
                    match=re.search(rb'started window=([1-9][0-9]*)',err.read_bytes()[:4096])
                    if match:
                        sp.run(['/usr/sbin/screencapture','-x','-o','-l'+match[1].decode(),f'frame-{capture}.png'],timeout=8)
                    capture+=35
                if elapsed>(320 if visual else 140) or log.stat().st_size+err.stat().st_size>16*1024**2:break
                block = reader.read(65536)
                trace.feed(block)
                if trace.stop:break
                if len(block)==65536:continue
                time.sleep(.15)
        finally:
            if p.poll() is None:p.kill()
            p.wait()
    print('exit',p.returncode,'SurfaceFlinger crashes observed:',trace.crashes)
    with open('blank.img','rb') as f,mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ) as mm:
        for key in (b'Abort message: ', b'backtrace:', b'signal 11 (SIGSEGV)'):
            pos = mm.find(key)
            if pos >= 0: print(repr(mm[pos:pos+380].split(b'\0',1)[0]))
    if not boot_ok(log.read_bytes(),p.returncode):raise SystemExit(2)
    frames=sorted(Path('.').glob('frame-*.png'),key=lambda f:int(f.stem.split('-')[1]))
    if visual and (not frame_change(f.read_bytes() for f in frames) or not visible_file(frames[-1])):
        print('Android booted; missing, unchanged or blank final frame. Display unverified.')
        raise SystemExit(3)

if __name__=='__main__':main()