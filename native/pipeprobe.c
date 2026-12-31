// Temporary kernel test only. No Android disks or network involved.
#include <fcntl.h>
#include <stdio.h>
#include <errno.h>
#include <string.h>
#include <unistd.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/sysmacros.h>
#include <termios.h>
#include <sys/mount.h>
static const char *drivers[]={"goldfish_pipe","goldfish_sync","goldfish_address_space"};
static int logfd;
#define CHECK(call) do { if ((call)<0){dprintf(logfd,"<3>GW-PIPE %s: %s\n",#call,strerror(errno));for(;;)pause();} }while(0)
static void load(const char *path){int f=open(path,O_RDONLY);CHECK(f);CHECK(syscall(SYS_finit_module,f,"",0));close(f);}
int main(void){
    mkdir("/dev",0755);mknod("/dev/kmsg",S_IFCHR|0600,makedev(1,11));
    logfd=open("/dev/kmsg",O_WRONLY);
    load("/lib/modules/virtio_pci.ko");load("/lib/modules/virtio_console.ko");
    dprintf(logfd,"<3>GW-PIPE begin\n");
    mkdir("/sys",0755);
    CHECK(mount("sysfs","/sys","sysfs",0,NULL));
    char path[128];
    for(unsigned i=0;i<3;i++){
        snprintf(path,sizeof(path),"/lib/modules/%s.ko",drivers[i]);
        load(path);
    }
    usleep(400000);
    for(unsigned i=0;i<3;i++){
        snprintf(path,sizeof(path),"/sys/module/%s",drivers[i]);
        int loaded=access(path,F_OK)==0;
        snprintf(path,sizeof(path),"/sys/class/misc/%s/dev",drivers[i]);
        dprintf(logfd,"<3>GW-PIPE %s loaded=%d device=%d\n",drivers[i],loaded,access(path,F_OK)==0);
    }
    mknod("/dev/hvc1",S_IFCHR|0600,makedev(229,1));
    int fd=open("/dev/hvc1",O_RDWR|O_NOCTTY);CHECK(fd);
    struct termios t;CHECK(tcgetattr(fd,&t));cfmakeraw(&t);CHECK(tcsetattr(fd,TCSANOW,&t));
#ifdef GW_LIVE
    CHECK(mknod("/dev/hvc2",S_IFCHR|0600,makedev(229,2)));
#endif
    if(access("/avd/client",X_OK)==0){
        mkdir("/proc",0555);CHECK(mount("proc","/proc","proc",0,NULL));
        mknod("/dev/null",S_IFCHR|0666,makedev(1,3));
        mknod("/dev/urandom",S_IFCHR|0444,makedev(1,9));
        CHECK(symlink("/dev/hvc1","/dev/goldfish_pipe"));
        CHECK(dup2(logfd,2));
        char *args[]={"/avd/client",NULL};char *env[]={"LD_LIBRARY_PATH=/avd",NULL};
        if(access("/avd/hwcomposer.ranchu.so",F_OK)==0){
            FILE *ash=fopen("/sys/class/misc/ashmem/dev","r");
            unsigned am,an;
            if(ash && fscanf(ash,"%u:%u",&am,&an)==2){
                CHECK(mknod("/dev/ashmem",S_IFCHR|0600,makedev(am,an)));
                dprintf(logfd,"<3>GW-PIPE ashmem ready\n");
            }
            if(ash)fclose(ash);
            load("/lib/modules/virtio_blk.ko");
            usleep(200000);
            FILE *f=fopen("/sys/block/vda/dev","r");unsigned maj,min;
            if(!f||fscanf(f,"%u:%u",&maj,&min)!=2)CHECK(-1);
            fclose(f);CHECK(mknod("/dev/gwstage",S_IFBLK|0600,makedev(maj,min)));
        }
        pid_t pid=fork();CHECK(pid);
        if(pid==0){CHECK(execve(args[0],args,env));}
        for(;;)pause();
    }
    const char name[]="pipe:opengles";
    unsigned cmd[]={0,10000,8},v=0;
    if(write(fd,name,sizeof(name))!=sizeof(name)||write(fd,cmd,sizeof(cmd))!=sizeof(cmd))CHECK(-1);
    dprintf(logfd,"<3>GW-PIPE sent rcGetRendererVersion\n");
    for(size_t n=0;n<sizeof(v);){ssize_t got=read(fd,(char*)&v+n,sizeof(v)-n);CHECK(got);if(!got)CHECK(-1);n+=got;}
    dprintf(logfd,"<3>GW-PIPE reply=%u\n",v);for(;;)pause();
}
