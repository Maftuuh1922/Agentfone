import os,struct,subprocess as sp
from build import HERE,c,require
out=HERE/'nodes-out'
BASE='7674697ce0bd4a602c0b57a65908741162c494912df63d287fa6efffd9e2e493'
PIN='4004d85aa12ae3a8fc5492134edc2f3ddcbbdcb8af9263ac5a8b77b788de7dad'
def replace(buf,elf):
    p=0; hits=[]
    while p<len(buf):
        while p<len(buf) and not buf[p]: p+=1
        if p==len(buf):break
        h=buf[p:p+110];require(h[:6]==b'070701','cpio')
        n=int(h[94:102],16); size=int(h[54:62],16)
        q=(p+110+n+3)&~3; end=(q+size+3)&~3
        name=buf[p+110:p+109+n].removeprefix(b'./')
        require(end<=len(buf) and n>0,'bounds')
        if name==b'system/bin/generic_init':
            require(buf[q:q+4]==b'\x7fELF' and int(h[38:46],16)==1,'original')
            hits.append((p,q,end))
        p=end
    require(len(hits)==1,'generic_init not unique in first stream')
    p,q,end=hits[0]; print('offset',p,'old',end-q,'new',len(elf))
    return buf[:p+54]+b'%08x'%len(elf)+buf[p+62:q]+elf+b'\0'*(-len(elf)%4)+buf[end:]

def main():
    os.umask(0o077)
    elf=(out/'generic_init').read_bytes(); require(c.digest(elf)==PIN,'artifact')
    img=(HERE/'ro-out/ro.img').read_bytes(); require(c.digest(img)==BASE,'base')
    b,tail=c.split(img); edited=replace(b,elf); require(replace(edited,elf)==edited,'idempotence')
    packed=c.codec(edited,True); new=c.MAGIC+struct.pack('<I',len(packed))+packed+tail
    require(c.split(new)==(edited,tail),'roundtrip')
    src=(HERE/'ro-out/runner.m').read_bytes(); require(c.digest(src)=='51a3b0233a74b83aa3fbd2079168116eb53eb4d7338f8a0e05ccc7a45f5af2ed','source')
    with (out/'gpu.img').open('xb') as f:f.write(new)
    (out/'gpu.img').chmod(0o400)
    (out/'runner.m').write_text(src.decode().replace('ro.img','gpu.img').replace(BASE,c.digest(new)))
    print('image',c.digest(new))
    for cmd in [['clang','-arch','x86_64','-fobjc-arc','-Wall','-Wextra','-Werror','-framework','Cocoa','-framework','Virtualization','runner.m','-o','trial'],['codesign','-s','-','--entitlements',HERE.parent.parent/'vz.plist','trial'],['codesign','--verify','--strict','trial'],['./trial','--check']]:sp.run(cmd,cwd=out,check=True)
if __name__=='__main__':main()