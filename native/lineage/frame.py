import base64,gzip,pathlib,sys,struct,zlib
folder=pathlib.Path(sys.argv[1])
raw=(folder/'serial.log').read_bytes().replace(b'\r',b'').split(b'\nRAWSTART\n')[-1].split(b'\nRAWEND')[0]
pix=gzip.decompress(base64.b64decode(raw))
assert len(pix)==1024*768*4
def chunk(name,data):
    return struct.pack('>I',len(data))+name+data+struct.pack('>I',zlib.crc32(name+data))
rgb=bytearray(1024*768*3)
for i in range(3): rgb[i::3]=pix[2-i::4]
rows=b''.join(b'\0'+rgb[i:i+3072] for i in range(0,len(rgb),3072))
(folder/'fb.png').write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',1024,768,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(rows))+chunk(b'IEND',b''))
