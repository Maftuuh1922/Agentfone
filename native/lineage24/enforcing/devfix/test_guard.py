"""Test exact patch guard on host; optional read-only upstream fetch for git apply --check."""
import os, tempfile, hashlib, subprocess as sp, unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
PATCH = HERE/'defer.patch'


class Guard(unittest.TestCase):
    def test_guard(self):
        guard = '\n'.join(line[1:] for line in PATCH.read_text().splitlines() if line.startswith('+') and not line.startswith('+++'))
        code = '''#include <string>
#include <cassert>
struct Event { int major; std::string action; };
bool StartsWith(const std::string& s, const char* p){return s.rfind(p,0)==0;}
void handle(Event uevent, std::string devpath, bool& made) {
''' + guard + '''
    made=true;
}
int main(){
 for(int id=0;id<128;id++) {
    auto path="/dev/block/loop"+std::to_string(id);
    bool made=false;
    handle({7,"add"},path,made);
#ifdef GAWAI_LIVE_DEFER_IDLE_LOOPS
    assert(made==(id<5));
#else
    assert(made);
#endif
    made=false; handle({7,"remove"},path,made); assert(made);
    made=false; handle({7,"add"},path+"p1",made); assert(made);
    made=false; handle({8,"add"},path,made); assert(made);
    made=false; handle({7,"add"},"/dev/block/zram0",made); assert(made);
 }
}'''
        with tempfile.TemporaryDirectory(dir=HERE) as td:
            for flags in ([],['-DGAWAI_LIVE_DEFER_IDLE_LOOPS']):
                sp.run(['clang++','-std=c++17','-Wall','-Werror','-x','c++','-','-o','guard']+flags,input=code,text=True,env=dict(os.environ,TMPDIR=td,CLANG_MODULE_CACHE_PATH=td),cwd=td,check=True)
                sp.run(['./guard'],cwd=td,check=True)

    @unittest.skipUnless(os.getenv('CHECK_UPSTREAM')=='1','optional read-only GitHub check')
    def test_check_patch(self):
        with tempfile.TemporaryDirectory(dir=HERE) as td:
            path=Path(td)/'services/generic_init/devices.cpp'
            path.parent.mkdir(parents=True)
            raw=sp.check_output(['curl','-qfsSL','--retry','1','--max-time','12','https://raw.githubusercontent.com/LineageOS/android_vendor_mainline/a3baa61e40ab74294ca0063b81155f259c855e6b/services/generic_init/devices.cpp'])
            self.assertEqual(hashlib.sha1(b'blob %d\0'%len(raw)+raw).hexdigest(),'d199406c2469d6d6b26ebc090c63fa66557a45cc')
            path.write_bytes(raw)
            sp.run(['git','apply','--check','--no-index',PATCH],cwd=td,check=True)
