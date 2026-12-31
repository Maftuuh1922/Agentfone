"""Pinned ISO9660 / EROFS reader. No mount or guest execution."""
import hashlib
import mmap
import stat
import struct
import check

ISO = '7480ef70a3f424082538abe5fc9ef5fd63d9a0e5659c7788e5bf7750f6adb75d'
B = 4096


def require(ok, why):
    if not ok:
        raise ValueError(why)


def num(buf, pos, fmt='I'):
    return struct.unpack_from('<'+fmt, buf, pos)[0]


class FS:
    def __init__(self, iso, name):
        # Pinned Rock Ridge name offsets in android-Generic_x86_64 directory.
        pos = {'system': 43697, 'vendor': 43951}[name]
        require(iso[pos:pos+10] == (name+'.img').encode(), 'ISO name')
        rec = next(i for i in range(pos-200,pos) if i+iso[i]==pos+11 and iso[i+1]==0 and iso[i+2:i+6]==iso[i+6:i+10][::-1])
        self.base = num(iso, rec+2)*2048
        self.size = num(iso, rec+10)
        self.iso = iso
        sb = self.get(1024, 128)
        require(num(sb,0)==0xe0f5e1e2 and sb[12]==12, ('superblock', self.base, self.size, iso[pos-120:pos-90]))
        self.root = num(sb,14,'H')
        self.meta = num(sb,40)*B
        self.xattrs = num(sb,44)*B

    def get(self, p, size):
        require(0 <= p <= p+size <= self.size, ('range',p,size,self.size))
        return self.iso[self.base+p:self.base+p+size]

    def lookup(self,path):
        nid = self.root
        for part in path.split('/'):
            node = Node(self,nid)
            require(stat.S_ISDIR(node.mode),'not directory')
            raw = node.data()
            entries = {}
            for pos in range(0,len(raw),B):
                block = raw[pos:pos+B]
                first = num(block,8,'H')
                require(first%12==0 and 12<=first<len(block),'directory')
                for i in range(0,first,12):
                    start = num(block,i+8,'H')
                    end = num(block,i+20,'H') if i+12<first else len(block)
                    require(first<=start<end<=len(block),'entry')
                    entries[block[start:end].rstrip(b'\0')] = num(block,i,'Q')
            require(part.encode() in entries,list(entries)[:40])
            nid = entries[part.encode()]
        return Node(self,nid)


class Node:
    def __init__(self, fs, nid):
        self.fs, self.nid = fs,nid
        p = fs.meta + 32*nid
        h = fs.get(p,64)
        fmt,count,self.mode = struct.unpack_from('<HHH',h)
        self.layout = fmt>>1
        self.size = num(h,8,'Q' if fmt&1 else 'I')
        self.block = num(h,16)
        self.attr = p+(64 if fmt&1 else 32)
        self.inline = self.attr+(8+4*count if count else 0)

    def label(self):
        hdr = self.fs.get(self.attr,self.inline-self.attr)
        require(len(hdr)>=12,'missing xattrs')
        refs = [self.fs.xattrs+4*num(hdr,12+4*i) for i in range(hdr[4])]
        p = self.attr+12+4*len(refs)
        while p < self.inline:
            refs.append(p)
            n,_,v = struct.unpack('<BBH',self.fs.get(p,4))
            p += (7+n+v)&~3
        labels = []
        for p in refs:
            n,k,v = struct.unpack('<BBH',self.fs.get(p,4))
            if k==6 and self.fs.get(p+4,n)==b'selinux':
                labels.append(self.fs.get(p+4+n,v).rstrip(b'\0').decode())
        require(len(labels)==1,('security.selinux',refs))
        return labels[0]

    def compressed(self):
        # 4 KiB physical clusters, compact 4/2 byte indices, no big clusters.
        import ctypes as c
        decode = c.CDLL('/usr/lib/libcompression.dylib').compression_decode_buffer
        decode.argtypes = [c.c_void_p,c.c_size_t,c.c_char_p,c.c_size_t,c.c_void_p,c.c_int]
        pos = (self.inline+7)&~7
        require(self.fs.get(pos,8)==bytes.fromhex('0000000001000000'),'compression flags')
        pos += 8
        count = (self.size+B-1)//B
        heads = []
        logical = 0
        while logical < count:
            many = pos%32==0 and count-logical>=16
            n,bits,width = (16,14,32) if many else (2,16,8)
            pack = self.fs.get(pos,width)
            physical = num(pack,width-4)
            values = int.from_bytes(pack[:-4],'little')
            for j in range(min(n,count-logical)):
                val = (values>>(j*bits))&0x3fff
                typ = val>>12
                if typ==2:
                    continue
                physical += 1
                start = (logical+j)*B+(val&4095)
                require(typ in (0,1) and start<=self.size,'extent')
                if start<self.size:
                    heads.append((start,physical,typ))
            logical += n
            pos += width
        result = bytearray()
        for (start,block,typ),end in zip(heads,[x[0] for x in heads[1:]]+[self.size]):
            size = end-start
            require(start==len(result) and 0<size<=1048576,'cluster range')
            raw = self.fs.get(block*B,B)
            if typ:
                raw = raw.lstrip(b'\0')
                dst = c.create_string_buffer(size+1)
                got = decode(dst,len(dst),raw,len(raw),None,0x101)
                require(got==size,('lz4',start,block,size,got))
                raw = dst.raw
            result.extend(raw[:size])
        require(len(result)==self.size,'truncated')
        return bytes(result)

    def data(self):
        if self.layout==3:
            return self.compressed()
        require(self.layout in (0,2),('layout',self.layout,self.size,self.fs.get(self.inline,80).hex()))
        tail = self.size%B if self.layout==2 else 0
        data = self.fs.get(B*self.block,self.size-tail) if self.size>tail else b''
        return data+self.fs.get(self.inline,tail)


def inspect():
    with (check.CACHE/'live.iso').open('rb') as f, mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ) as iso:
        require(hashlib.sha256(iso).hexdigest()==ISO,'ISO digest')
        for path in (check.DST,check.SRC):
            _,name,rel = path.split('/',2)
            node = FS(iso,name).lookup(path[1:] if name=='system' else rel)
            print(path,node.nid,oct(node.mode),node.size,node.label(),node.layout)
            blob = node.data()
            require(stat.S_ISREG(node.mode) and node.mode&0o111 and blob[:6]==b'\x7fELF\x02\x01' and num(blob,18,'H')==62,'ELF')
            interp = [num(blob,num(blob,32,'Q')+i*num(blob,54,'H')) for i in range(num(blob,56,'H'))]
            print('ELF64 x86_64',hashlib.sha256(blob).hexdigest(),'PT_INTERP',3 in interp)
            print([x[:108] for x in blob.split(b'\0') if b'Overlay remounter' in x or b'Invalid overlay mount' in x])
        for filename in ('plat_file_contexts','plat_sepolicy.cil'):
            doc = FS(iso,'system').lookup('system/etc/selinux/'+filename).data()
            for line in doc.splitlines():
                if b'overlay_remounter' in line and b'(file (' in line and b'(allow overlay_remounter ' in line:
                    print(line[:125].decode())
            if filename.endswith('.cil'):
                import re
                sets = {m[1]:set(m[2].split()) for m in re.finditer(rb'^\(typeattributeset (\S+) \(([^()]*)\)\)$',doc,re.M)}
                for m in re.finditer(rb'^\(allow (\S+) (\S+) \(file \(([^()]*)\)\)\)$',doc,re.M):
                    if b'kernel' in sets.get(m[1],{m[1]}) and b'system_file' in sets.get(m[2],{m[2]}):
                        print('kernel -> system_file:',m[0].decode())
            for line in doc.splitlines():
                if (b'/second_stage_resources/overlay_remounter' in line or line.startswith((b'(allow kernel system_file ',b'(allow kernel overlay_remounter',b'(typetransition kernel overlay_remounter'))):
                    print(line[:200].decode())


if __name__=='__main__':
    inspect()
