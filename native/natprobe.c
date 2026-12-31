// Disposable initramfs only. No Android filesystem or persistent network changes.
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <net/if.h>
#include <linux/route.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/sysmacros.h>
#include <unistd.h>
static int logfd;
#define CHECK(expr) do { if ((expr)<0) {dprintf(logfd,"<3>GW-NAT %s: %s\n",#expr,strerror(errno));for(;;)pause();} } while(0)
static void load(const char *file){
    int fd=open(file,O_RDONLY);
    CHECK(fd); CHECK(syscall(SYS_finit_module,fd,"",0));close(fd);
}
static struct sockaddr_in addr(unsigned ip,int port){
    return (struct sockaddr_in){.sin_family=AF_INET,.sin_port=htons(port),.sin_addr.s_addr=ip};
}
static int reply(int fd,unsigned char *q,int type,unsigned *ip,unsigned *server,unsigned *router,unsigned *mask){
    unsigned char p[1500];
    for(int k=0;k<5;k++){
        int n=recv(fd,p,sizeof(p),0);
        if(n<0)return -1;
        if(n<243 || p[0]!=2 || memcmp(p+4,q+4,4) || memcmp(p+28,q+28,6) || memcmp(p+236,q+236,4))continue;
        int msg=0;
        for(int i=240;i<n;){
            int code=p[i++]; if(code==255 || i==n)break; if(!code)continue;
            int len=p[i++]; if(i+len>n)break;
            if(code==53 && len==1)msg=p[i];
            if(len>=4){
                if(code==54)memcpy(server,p+i,4);
                if(code==3)memcpy(router,p+i,4);
                if(code==1)memcpy(mask,p+i,4);
            }
            i+=len;
        }
        if(msg==type){ memcpy(ip,p+16,4);return 0; }
    }
    errno=EPROTO;return -1;
}
int main(void){
    mkdir("/dev",0755);mknod("/dev/kmsg",S_IFCHR|0600,makedev(1,11));
    logfd=open("/dev/kmsg",O_WRONLY);
    load("/lib/modules/virtio_pci.ko");load("/lib/modules/virtio_console.ko");
    dprintf(logfd,"<3>GW-NAT begin\n");
    load("/lib/modules/failover.ko");load("/lib/modules/net_failover.ko");load("/lib/modules/virtio_net.ko");
    int fd=socket(AF_INET,SOCK_DGRAM,0),one=1;CHECK(fd);
    struct ifreq nic={.ifr_name="eth0"};
    CHECK(ioctl(fd,SIOCGIFFLAGS,&nic));nic.ifr_flags|=IFF_UP;CHECK(ioctl(fd,SIOCSIFFLAGS,&nic));
    CHECK(ioctl(fd,SIOCGIFHWADDR,&nic));
    struct timeval timeout={7,0};
    CHECK(setsockopt(fd,SOL_SOCKET,SO_RCVTIMEO,&timeout,sizeof(timeout)));
    CHECK(setsockopt(fd,SOL_SOCKET,SO_BROADCAST,&one,sizeof(one)));
    CHECK(setsockopt(fd,SOL_SOCKET,SO_BINDTODEVICE,"eth0",5));
    struct sockaddr_in local=addr(0,68),dst=addr(INADDR_BROADCAST,67);
    CHECK(bind(fd,(void*)&local,sizeof(local)));
    unsigned char q[300]={1,1,6,0,23,17,34,99,0,0,128,[236]=99,130,83,99,53,1,1,55,2,1,3,255};
    memcpy(q+28,nic.ifr_hwaddr.sa_data,6);memcpy(q+4,q+30,4);
    unsigned ip=0,server=0,router=0,mask=0;
    CHECK(sendto(fd,q,sizeof(q),0,(void*)&dst,sizeof(dst)));
    CHECK(reply(fd,q,2,&ip,&server,&router,&mask));
    q[242]=3;q[247]=50;q[248]=4;memcpy(q+249,&ip,4);q[253]=54;q[254]=4;memcpy(q+255,&server,4);q[259]=255;
    CHECK(sendto(fd,q,sizeof(q),0,(void*)&dst,sizeof(dst)));
    CHECK(reply(fd,q,5,&ip,&server,&router,&mask));
    if(!ip||!router||!mask){errno=EINVAL;CHECK(-1);}
    local=addr(ip,0); memcpy(&nic.ifr_addr,&local,sizeof(local)); CHECK(ioctl(fd,SIOCSIFADDR,&nic));
    local=addr(mask,0); memcpy(&nic.ifr_netmask,&local,sizeof(local)); CHECK(ioctl(fd,SIOCSIFNETMASK,&nic));
    struct rtentry rt={.rt_flags=RTF_UP|RTF_GATEWAY,.rt_dev="eth0"};
    rt.rt_dst.sa_family=rt.rt_genmask.sa_family=AF_INET;
    local=addr(router,0);memcpy(&rt.rt_gateway,&local,sizeof(local));CHECK(ioctl(fd,SIOCADDRT,&rt));
    dprintf(logfd,"<3>GW-NAT DHCP and route OK\n");
    int tcp=socket(AF_INET,SOCK_STREAM,0);CHECK(tcp);
    CHECK(setsockopt(tcp,SOL_SOCKET,SO_SNDTIMEO,&timeout,sizeof(timeout)));
    dst=addr(inet_addr("1.1.1.1"),443); int ret=connect(tcp,(void*)&dst,sizeof(dst));
    if(ret<0){
        mkdir("/proc",0755);CHECK(mount("proc","/proc","proc",0,NULL));
        const char *files[]={"/proc/net/route","/proc/net/arp","/proc/net/dev","/proc/net/tcp"};
        for(int i=0;i<4;i++){
            FILE *f=fopen(files[i],"r");if(!f)continue;
            char line[512];while(fgets(line,sizeof(line),f)) dprintf(logfd,"<3>GW-NAT %s",line);
            fclose(f);
        }
        for(;;)pause();
    }
    close(tcp);
    dprintf(logfd,"<3>GW-NAT TCP OK 1.1.1.1:443\n");for(;;)pause();
}
