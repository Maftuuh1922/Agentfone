import concurrent.futures, pathlib, subprocess
size=732954624
url='https://ftp.iij.ad.jp/pub/osdn.jp/android-x86/68670/cm-x86_64-14.1-r5-k419.iso'
start=pathlib.Path('download.part').stat().st_size
step=(size-start+7)//8
def part(i):
    end=min(size,i+step)
    dest=pathlib.Path(str(i)+'.part')
    subprocess.run(['curl','-fsS','--max-time','1250','--range',f'{i}-{end-1}','--max-filesize',str(end-i),'-o',str(dest),url],check=True)
    assert dest.stat().st_size==end-i
    return dest
with concurrent.futures.ThreadPoolExecutor(8) as executor:
    files=list(executor.map(part,range(start,size,step)))
with open('download.part','ab') as out:
    for f in files: out.write(f.read_bytes())
