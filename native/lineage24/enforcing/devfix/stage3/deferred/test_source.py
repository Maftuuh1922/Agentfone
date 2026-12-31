import unittest,subprocess as sp,os,tempfile,hashlib
from pathlib import Path
HERE=Path(__file__).resolve().parent
PATCH=HERE/'gpu-only.patch'

class Upstream(unittest.TestCase):
    def test_dispatch(self):
        guards=[x[1:] for x in PATCH.read_text().splitlines() if x.startswith('+    if (uevent.modalias')]
        self.assertEqual(len(guards),2)
        self.assertEqual(guards[0],guards[1])
        code='''#include <cassert>
#include <string>
struct Uevent { std::string modalias; };
void handle(Uevent uevent,bool& dispatched){
'''+guards[0]+'''
 dispatched=true;
}
int main(){
 bool gpu=false;handle({"virtio:d00000010v00001AF4"},gpu);assert(!gpu);
 for(auto other:{"virtio:d00000002v00001AF4","virtio:d00000003v00001AF4","virtio:d00000010v00000000","pci:v00001AF4d00001050","virtio_gpu","virtio:d00000010v00001AF40"}){
 bool ok=false;handle({other},ok);assert(ok);
 }
}'''
        with tempfile.TemporaryDirectory(dir=HERE) as td:
            sp.run([os.getenv('CXX') or 'clang++','-std=c++17','-Wall','-Werror','-x','c++','-','-o','test'],cwd=td,env=dict(os.environ,TMPDIR=td,CLANG_MODULE_CACHE_PATH=td),input=code,text=True,check=True)
            sp.run(['./test'],cwd=td,check=True)

    @unittest.skipUnless(os.getenv('UPSTREAM')=='1','read-only host GitHub verification')
    def test_apply(self):
        with tempfile.TemporaryDirectory(dir=HERE) as td:
            for name,digest in [('modalias_handler.cpp','0d901949b7cfa5144de0cd92d72d22686bc12489'),('Android.bp','cabf01d80680b7f46c7290f3544c2058126b63a2')]:
                path=Path('services/generic_init')/name
                data=sp.check_output(['curl','-qfsSL','--retry','1','--max-time','12','https://raw.githubusercontent.com/LineageOS/android_vendor_mainline/a3baa61e40ab74294ca0063b81155f259c855e6b/'+str(path)])
                self.assertEqual(hashlib.sha1(b'blob %d\0'%len(data)+data).hexdigest(),digest)
                p=Path(td)/path;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(data)
            sp.run(['git','apply','--check','--no-index',PATCH],cwd=td,check=True)
            sp.run(['git','apply','--no-index',PATCH],cwd=td,check=True)
            self.assertEqual(p.read_text().count('-DGAWAI_DEFER_VZ_GPU'),1)
            self.assertEqual((p.parent/'modalias_handler.cpp').read_text().count('#ifdef GAWAI_DEFER_VZ_GPU'),2)
