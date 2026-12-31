import os,tempfile,subprocess as sp,unittest,hashlib
from pathlib import Path
HERE=Path(__file__).resolve().parent
PATCH=HERE/'defer-display.patch'
class Patch(unittest.TestCase):
    def test_cpp(self):
        lines=PATCH.read_text().splitlines()
        code='''#include <string>
#include <cassert>
bool StartsWith(const std::string& s,const char* p){return s.rfind(p,0)==0;}
void handle(bool block,std::string devpath,bool& made){
'''+ '\n'.join(x[1:] for x in lines if x.startswith('+') and not x.startswith('+++'))+'''
 made=true;
}
int main(){
 for(auto p:{"/dev/dri/card0","/dev/dri/renderD128","/dev/graphics/fb0","/dev/input/event1","/dev/dma_heap/system"}) {
   bool made=false;handle(false,p,made);
#ifdef GAWAI_DEFER_DISPLAY_NODES
   assert(!made);
#else
   assert(made);
#endif
   made=false;handle(true,p,made);assert(made);
 }
 for(auto p:{"/dev/block/loop1","/dev/hvc0","/dev/kmsg","/dev/drivers/foo","/dev/tty0"}){bool made=false;handle(false,p,made);assert(made);}
}'''
        with tempfile.TemporaryDirectory(dir=HERE) as tmp:
            for opts in ([],['-DGAWAI_DEFER_DISPLAY_NODES']):
                sp.run(['clang++','-std=c++17','-x','c++','-','-o','guard']+opts,input=code,text=True,cwd=tmp,env=dict(os.environ,TMPDIR=tmp,CLANG_MODULE_CACHE_PATH=tmp),check=True)
                sp.run(['./guard'],cwd=tmp,check=True)
    @unittest.skipUnless(os.getenv('UPSTREAM')=='1','optional read-only host fetch')
    def test_upstream(self):
        raw=sp.check_output(['curl','-qfsSL','--max-time','15','--retry','1','https://raw.githubusercontent.com/LineageOS/android_vendor_mainline/a3baa61e40ab74294ca0063b81155f259c855e6b/services/generic_init/devices.cpp'])
        self.assertEqual(hashlib.sha1(b'blob %d\0'%len(raw)+raw).hexdigest(),'d199406c2469d6d6b26ebc090c63fa66557a45cc')
        with tempfile.TemporaryDirectory(dir=HERE) as tmp:
            p=Path(tmp)/'services/generic_init/devices.cpp';p.parent.mkdir(parents=True);p.write_bytes(raw)
            sp.run(['git','apply','--check','--no-index',PATCH],cwd=tmp,check=True)
