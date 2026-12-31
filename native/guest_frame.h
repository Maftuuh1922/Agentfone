// Isolated API 30 LP64 only. See AOSP libhardware gralloc.h, hwcomposer2.h
// and goldfish-opengl/system/hwc2/EmuHWC2.cpp (android-11.0.0_r1).
#include <time.h>
#include <zlib.h>
#include <sys/sysinfo.h>

enum { WIDTH=540, HEIGHT=960, ROW=WIDTH*4 };
static struct slot {const void *handle; int stride;} slots[3];
struct sw_module {
    struct module common;
    void *register_buffer, *unregister_buffer;
    int (*lock)(const void*,const void*,int,int,int,int,int,void**);
    int (*unlock)(const void*,const void*);
};
struct region {size_t count; const void *rects;};
static int pending=-1, posted;

// A small guest telemetry panel. All drawing goes straight into locked ashmem.
static void box(uint32_t *p,int pitch,int x,int y,int w,int h,uint32_t rgb){
    uint32_t rgba=0xff000000 | (rgb>>16) | (rgb&0xff00) | ((rgb&255)<<16);
    for(int j=y;j<y+h;j++)for(int i=x;i<x+w;i++)p[j*pitch+i]=rgba;
}
static void text(uint32_t *p,int pitch,int x,int y,int scale,const char *s,uint32_t color){
    // Three columns by five rows, high bit first.
    static const char keys[]="0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    static const uint16_t glyph[]={075557,026227,071747,071717,055711,074717,074757,071111,075757,075717,
        025755,065656,074447,065556,074647,074644,074557,055755,072227,011152,055655,044447,057755,
        057775,075557,075744,075573,075765,074717,072222,055557,055552,055775,055255,055222,071247};
    for(;*s && x+3*scale<=WIDTH;s++,x+=4*scale){
        const char *k=strchr(keys,*s);
        if(!k)continue;
        for(int n=0;n<15;n++)if(glyph[k-keys] & (1<<(14-n)))
            box(p,pitch,x+n%3*scale,y+n/3*scale,scale,scale,color);
    }
}
static int draw(int i,uint32_t *crc){
    struct timespec ts;
    struct sysinfo info;
    if(clock_gettime(CLOCK_BOOTTIME,&ts)||sysinfo(&info))return -1;
    unsigned long ms=ts.tv_sec*1000UL+ts.tv_nsec/1000000;
    unsigned long free_mb=(info.freeram*info.mem_unit)>>20;
    struct sw_module *m=allocator->common.module;
    const struct slot *s=&slots[i];
    void *addr=NULL;
    if(!m || !m->lock || !m->unlock || m->lock(m,s->handle,0x33,0,0,WIDTH,HEIGHT,&addr))return -1;
    if(!addr){m->unlock(m,s->handle);return -1;}
    uint32_t *p=addr; int pitch=s->stride;
    char label[40];
    box(p,pitch,0,0,WIDTH,HEIGHT,0x0c1621);
    box(p,pitch,40,52,26,26,0x46e2b4);
    text(p,pitch,84,55,5,"GAWAI   API 30",0xc1d6e4);
    text(p,pitch,40,140,14,"GUEST",0xffffff);
    text(p,pitch,42,240,6,"HWC2   RGBA",0x46e2b4);
    box(p,pitch,32,328,476,344,0x192c3c);
    text(p,pitch,60,364,5,"UPTIME",0xa6bdd1);
    snprintf(label,sizeof label,"%lu MS",ms);
    text(p,pitch,60,420,10,label,0xffffff);
    text(p,pitch,60,522,5,"FREE RAM",0xa6bdd1);
    snprintf(label,sizeof label,"%lu MB",free_mb);
    text(p,pitch,60,578,10,label,0xffffff);
    snprintf(label,sizeof label,"BUFFER 0%d",i);
    text(p,pitch,40,766,8,label,0xc1d6e4);
    for(int n=0;n<3;n++)box(p,pitch,40+n*158,850,144,26,n==i?0x46e2b4:0x365167);
    *crc=0;
    for(int y=0;y<HEIGHT;y++)*crc=crc32(*crc,(const Bytef*)(p+y*pitch),ROW);
    dprintf(2,"<3>GW-PIPE rendered slot=%d uptime=%lu free_mb=%lu crc=%08x\n",i,ms,free_mb,*crc);
    return m->unlock(m,s->handle);
}

// Only replace the final Goldfish-specific post: software gralloc handles
// have no rcFBPost host ID. HWC itself must select our exact client target.
void stage_post(void*,void*,void*,const void*) __asm__("_ZN7android7EmuHWC27Display4postEP14HostConnectionP24ExtendedRCEncoderContextPK13native_handle");
void stage_post(void *self,void *connection,void *encoder,const void *handle){
    int i=pending;
    if(i<0 || i>=3 || handle!=slots[i].handle || ++posted!=1)return;
    struct sw_module *m=allocator->common.module;
    void *src=NULL;
    if(m->lock(m,handle,3,0,0,WIDTH,HEIGHT,&src))return;
    int fd=open("/dev/gwstage",O_RDWR|O_CLOEXEC);
    uint64_t size=0;
    if(src && fd>=0 && !ioctl(fd,BLKGETSIZE64,&size) && size==(16u<<20)){
        size_t len=ROW*HEIGHT;
        char *dst=mmap(NULL,len,PROT_READ|PROT_WRITE,MAP_SHARED,fd,(8+2*i)<<20);
        if(dst!=MAP_FAILED){
            for(int y=0;y<HEIGHT;y++)memcpy(dst+y*ROW,(uint32_t*)src+y*slots[i].stride,ROW);
            int ok=!msync(dst,len,MS_SYNC) && !fsync(fd);
            if(!munmap(dst,len) && ok)pending=-1;
        }
    }
    if(fd>=0)close(fd);
    if(m->unlock(m,handle))pending=i;
}
#ifdef GW_LIVE
#include "live_guest.h"
#else
enum { FRAME_COUNT=3 };
#endif
static int run_frames(struct composer *c){
    int (*validate)(void*,uint64_t,uint32_t*,uint32_t*)=c->get(c,43);
    int (*target)(void*,uint64_t,const void*,int,int,struct region)=c->get(c,23);
    int (*present)(void*,uint64_t,int*)=c->get(c,20);
    if(!validate || !target || !present)return -1;
    for(int n=0;n<FRAME_COUNT;n++){
        int i=n%3;
        uint32_t types=0,requests=0,crc=0;
        int fence=-1;
        int rc=validate(c,0,&types,&requests);
        if(rc || types || requests || draw(i,&crc)){
            dprintf(2,"<3>GW-PIPE validate=%d changes=%u requests=%u or draw failed\n",rc,types,requests);return -1;
        }
        if(target(c,0,slots[i].handle,-1,0,(struct region){0}))return -1;
        pending=i;posted=0;
        rc=present(c,0,&fence);
        if(fence>=0)close(fence);
        if(rc || pending!=-1 || posted!=1 || fence!=-1){
            dprintf(2,"<3>GW-PIPE present=%d pending=%d posts=%d fence=%d\n",rc,pending,posted,fence);return -1;
        }
        dprintf(2,"<3>GW-PIPE presented slot=%d crc=%08x\n",i,crc);
#ifdef GW_LIVE
        if(notify_host(n+1,i,crc)){
            dprintf(2,"<3>GW-PIPE handshake failed seq=%d errno=%d\n",n+1,errno);
            return -1;
        }
        usleep(250000);
#endif
    }
    return 0;
}
