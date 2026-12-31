import sys, mmap, hashlib
from pathlib import Path
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parents[1]))
import probe, check
with (check.CACHE/'live.iso').open('rb') as f,mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ) as m:
    probe.require(hashlib.sha256(m).hexdigest()==probe.ISO,'iso')
    for arg in sys.argv[1:]:
        name,rel=arg.split('/',1)
        try:
            b=probe.FS(m,name).lookup(rel).data().decode()
            print(arg, '\n'.join(x for x in b.splitlines() if not x.startswith('#'))[:1800])
        except Exception as e:print(str(e)[:180])
