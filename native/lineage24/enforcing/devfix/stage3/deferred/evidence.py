"""Pinned live media only. No mounts, guest execution, or writes."""
import sys,mmap,struct,hashlib,re
from pathlib import Path
HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parents[2]))
import candidate as c,probe
from probe import require,num


def ramdisk():
    img=(HERE.parents[1]/'ro-out/ro.img').read_bytes()
    require(c.digest(img)=='7674697ce0bd4a602c0b57a65908741162c494912df63d287fa6efffd9e2e493','ramdisk')
    files={}; i=0
    while i<len(img):
        require(img[i:i+4]==c.MAGIC,'legacy LZ4')
        i+=4; buf=bytearray()
        while i<len(img) and img[i:i+4]!=c.MAGIC:
            n=num(img,i);i+=4
            require(0<n<9000000,'block')
            buf.extend(raw(img[i:i+n]));i+=n
        p=0
        while p<len(buf):
            while p<len(buf) and buf[p]==0:p+=1
            if p==len(buf):break
            h=buf[p:p+110];require(h[:6]==b'070701',('cpio',p,h[:8]))
            ln=int(h[94:102],16);size=int(h[54:62],16)
            name=buf[p+110:p+109+ln].decode().removeprefix('./')
            q=(p+110+ln+3)&~3
            require(q+size<=len(buf),'newc size')
            if name.endswith(('generic_init','ueventd.ramdisk.rc','modules.load','modules.alias','modules.blocklist','modules.options','modules.dep')):
                files[name]=bytes(buf[q:q+size])
            else:files[name]=None
            p=(q+size+3)&~3
    return files


def raw(data):
    import ctypes as ct
    fn=c.LIB.compression_decode_buffer
    fn.argtypes=[ct.c_void_p,ct.c_size_t,ct.c_char_p,ct.c_size_t,ct.c_void_p,ct.c_int]
    fn.restype=ct.c_size_t
    out=ct.create_string_buffer(8388609)
    n=fn(out,len(out),data,len(data),None,0x101)
    require(0<n<len(out),'LZ4 size')
    return out.raw[:n]


def dlkm(m,name=b'vendor_dlkm.img'):
    # ISO Rock Ridge entry: NM length header + dual-endian record fields.
    pos=m.find(name,0,65536)
    require(pos>0,'vendor_dlkm')
    rec=next(i for i in range(pos-200,pos) if i+m[i] in (pos+15,pos+16) and m[i+1]==0 and m[i+2:i+6]==m[i+6:i+10][::-1])
    fs=probe.FS.__new__(probe.FS)
    fs.base=num(m,rec+2)*2048;fs.size=num(m,rec+10);fs.iso=m
    sb=fs.get(1024,128)
    require(num(sb,0)==0xe0f5e1e2 and sb[12]==12,'EROFS')
    fs.root=num(sb,14,'H');fs.meta=num(sb,40)*4096;fs.xattrs=num(sb,44)*4096
    return fs


def inspect():
    files=ramdisk()
    print('ramdisk entries',len(files))
    for p,b in files.items():
        if b and 'modules.' in p:print(p,len(b),[x[:100] for x in b.splitlines() if re.search(rb'virtio[-_]gpu',x)][:3])
    print('gpu in ramdisk:',[x for x in files if re.search('virtio[-_]gpu',x)])
    print([x for x in files['system/bin/generic_init'].split(b'\0') if len(x)<110 and any(k in x for k in (b'blocklist',b'blacklist',b'modalias_handling',b'modules.load'))][:25])
    with (c.check.CACHE/'live.iso').open('rb') as f,mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ) as m:
        require(hashlib.sha256(m).hexdigest()==probe.ISO,'ISO')
        for name,rel in [('system','system/lib/modules'),('vendor','lib/modules'),('system','system_dlkm')]:
            try:
                node=probe.FS(m,name).lookup(rel)
                print(name,rel,oct(node.mode),node.data()[:85])
            except ValueError as e: print(name,rel,str(e)[:180])
        sysfs=dlkm(m,b'system_dlkm.img')
        print('system_dlkm',sysfs.size,probe.Node(sysfs,sysfs.root).data()[:160])
        fs=dlkm(m)
        print('dlkm',fs.base,fs.size)
        for p in ('modules.load','modules.alias','modules.dep','modules.blocklist','modules.softdep','modules.options','virtio-gpu.ko'):
            try:
                node=fs.lookup('lib/modules/'+p)
                b=node.data()
                print(p,len(b),[l[:220] for l in b.splitlines() if re.search(rb'virtio[-_]gpu|virtio:d00000010',l,re.I)][:4] if p!='virtio-gpu.ko' else re.findall(rb'parm=[ -~]{1,100}',b)[:5])
            except ValueError as e:print(p,str(e)[:120])

if __name__=='__main__':inspect()
