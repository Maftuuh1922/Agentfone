// AOSP hardware.h ABI, API 30 LP64 only. Run inside the temporary guest.
#include <dlfcn.h>
#include <stdio.h>
#include <android/log.h>
static void logmsg(const struct __android_log_message *m){
    if(m->priority>=ANDROID_LOG_WARN)dprintf(2,"<3>GW-PIPE %.30s %.165s\n",m->tag,m->message);
}
#include <stdint.h>
#include <stdio.h>
#include <unistd.h>
#include <stddef.h>
#include <stdlib.h>
// Test-only direct passthrough discovery for API 30 LP64, where no Android
// service manager is running. Use the actual vendor mapper and RefBase.
void *mapper_service(void **result, const void *name, int stub) __asm__("_ZN7android8hardware8graphics6mapper4V3_07IMapper10getServiceERKNSt3__112basic_stringIcNS5_11char_traitsIcEENS5_9allocatorIcEEEEb");
void *mapper_service(void **result,const void *name,int stub){
    *result=NULL;
    void *hal=dlopen("/avd/android.hardware.graphics.mapper@3.0-impl-ranchu.so",RTLD_NOW);
    void *utils=dlopen("libutils.so",RTLD_NOW);
    if(!hal||!utils){dprintf(2,"<3>GW-PIPE mapper load error %s\n",dlerror());return result;}
    void *(*factory)(const char*)=dlsym(hal,"HIDL_FETCH_IMapper");
    void (*inc)(void*,const void*)=dlsym(utils,"_ZNK7android7RefBase9incStrongEPKv");
    if(!factory||!inc)return result;
    void *obj=factory("default");
    if(!obj)return result;
    // IMapper inherits virtual RefBase, LP64 Itanium vbase slot -3.
    ptrdiff_t offset=(*(ptrdiff_t**)obj)[-3];
    if(offset<0||offset>4096)return result;
    inc((char*)obj+offset,result);
    *result=obj;
    dprintf(2,"<3>GW-PIPE mapper 3.0 passthrough loaded\n");
    return result;
}
// This disk is dedicated to the isolated probe. Do not use as a PCI address.
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/ioctl.h>
#include <linux/fs.h>
#include <string.h>
void provider(int *out,int type) __asm__("_ZN33GoldfishAddressSpaceBlockProviderC2E33GoldfishAddressSpaceSubdeviceType");
void provider(int *out,int type){
    *out=-1;
    if(type!=5 && type!=6)return;
    int fd=open("/dev/gwstage",O_CLOEXEC|O_RDWR);
    uint64_t size=0;
    if(fd<0||ioctl(fd,BLKGETSIZE64,&size)<0||size!=16*1024*1024){if(fd>=0)close(fd);return;}
    void *mem=mmap(NULL,4096,PROT_READ|PROT_WRITE,MAP_SHARED,fd,0);
    if(mem==MAP_FAILED){close(fd);return;}
    memcpy(mem,"GAWAI-STAGE",11);
    int ok=msync(mem,4096,MS_SYNC)==0 && fsync(fd)==0;
    munmap(mem,4096);
    if(!ok){close(fd);return;}
    dprintf(2,"<3>GW-PIPE staging mapped type=%d\n",type);
    *out=fd;
}
// The isolated mapper uses offsets into a file-backed arena, not DMA addresses.
#include <errno.h>
struct block {int fd;int pad;void *ptr;uint64_t token;uint64_t reserved;uint64_t offset;uint64_t size;};
static void *arena;
long allocate(int *provider,struct block *b,uint64_t length) __asm__("_ZN39GoldfishAddressSpaceHostMemoryAllocator10hostMallocEP25GoldfishAddressSpaceBlockm");
long release(int *provider,struct block *b) __asm__("_ZN39GoldfishAddressSpaceHostMemoryAllocator8hostFreeEP25GoldfishAddressSpaceBlock");
long allocate(int *provider,struct block *b,uint64_t length){
#ifdef GW_FRAME
    if(length>(8u<<20)-4096)return -EINVAL; // Upper half reserved for posted frames.
#endif
    if(!length||length>16*1024*1024-4096||arena||*provider<0)return -EINVAL;
    void *p=mmap(NULL,length,PROT_READ|PROT_WRITE,MAP_SHARED,*provider,4096);
    if(p==MAP_FAILED)return -errno;
    arena=p;*b=(struct block){.fd=*provider,.ptr=p,.offset=4096,.token=4096,.size=length};
    dprintf(2,"<3>GW-PIPE mapped %lu bytes\n",length);
    return 0;
}
long release(int *provider,struct block *b){
    if(!arena||b->ptr!=arena||b->fd!=*provider)return -EINVAL;
    if(msync(arena,b->size,MS_SYNC)||munmap(arena,b->size))return -errno;
    arena=NULL;*b=(struct block){.fd=-1};return 0;
}
struct module;
struct methods {int (*open)(const struct module*,const char*,void**);};
struct module {uint32_t tag; uint16_t api,hal; const char *id,*name,*author;struct methods *methods;void *dso;uint64_t reserved[25];};
_Static_assert(sizeof(struct module)==248,"wrong ABI");
struct device {uint32_t tag,version;void *module;uint64_t reserved[12];void *close;};
struct gralloc {struct device common;int (*alloc)(void*,int,int,int,int,const void**,int*);int (*free)(void*,const void*);};
struct composer {struct device common;void *caps;void *(*get)(void*,int);};
static struct gralloc *allocator;
static int allocated;
#ifdef GW_FRAME
#include "guest_frame.h"
#endif
// Use Android's software gralloc for display buffers in the isolated HAL runner.
const void *display_alloc(void *self,int w,int h) __asm__("_ZN7android7EmuHWC226allocateDisplayColorBufferEii");
void display_free(void *self,const void *handle) __asm__("_ZN7android7EmuHWC222freeDisplayColorBufferEPK13native_handle");
const void *display_alloc(void *self,int w,int h){
    if(w<1||h<1||w>4096||h>4096)return NULL;
    if(!allocator){
        void *so=dlopen("/avd/gralloc.default.so",RTLD_NOW);
        struct module *m=so?dlsym(so,"HMI"):NULL;
        if(!m||m->methods->open(m,"gpu0",(void**)&allocator)||!allocator){dprintf(2,"<3>GW-PIPE gralloc open failed\n");return NULL;}
    }
    const void *handle=NULL;int stride=0;
    int rc=allocator->alloc(allocator,w,h,1,0x33,&handle,&stride);
    dprintf(2,"<3>GW-PIPE gralloc %dx%d stride=%d rc=%d\n",w,h,stride,rc);
    if(rc||!handle||stride<w)return NULL;
#ifdef GW_FRAME
    if(allocated>=3 || w!=540 || h!=960 || stride>4096)return NULL;
    slots[allocated]=(struct slot){handle,stride};
#endif
    allocated++;return handle;
}
void display_free(void *self,const void *handle){if(handle&&allocator&&!allocator->free(allocator,handle))allocated--;}
int main(void){
    __android_log_set_logger(logmsg);
    void *so=dlopen("/avd/hwcomposer.ranchu.so",RTLD_NOW|RTLD_LOCAL);
    if(!so){dprintf(2,"<3>GW-PIPE dlopen %s\n",dlerror());return 1;}
    struct module *m=dlsym(so,"HMI");
    if(!m||!m->methods||!m->methods->open)return 2;
    dprintf(2,"<3>GW-PIPE HMI loaded %s\n",m->id);
    m->dso=so;
    void *mapper=NULL;
    if(!mapper_service(&mapper,NULL,0)||!mapper)return 5;
    void *dev=NULL;
    int result=m->methods->open(m,"composer",&dev);
    dprintf(2,"<3>GW-PIPE HWC open=%d device=%d\n",result,dev!=NULL);
    if(result||!dev||allocated!=3)return 3;
    struct composer *c=dev;
    int (*active)(void*,uint64_t,uint32_t*)=c->get(c,7);
    int (*attr)(void*,uint64_t,uint32_t,int,int32_t*)=c->get(c,11);
    uint32_t config=0;int32_t w=0,h=0;
    if(!active||!attr||active(c,0,&config)||attr(c,0,config,1,&w)||attr(c,0,config,2,&h))return 4;
    dprintf(2,"<3>GW-PIPE HWC display=%dx%d buffers=%d\n",w,h,allocated);
#ifdef GW_FRAME
    if(w!=540 || h!=960 || run_frames(c))return 6;
#endif
    for(;;)pause();
}
