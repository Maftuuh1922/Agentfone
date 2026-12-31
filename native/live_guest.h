#include "live_wire.h"
#include <termios.h>
#include <poll.h>

// Publish only after post flushed the entire slot and present returned.
// No slot is written again until a matching acknowledgment comes back.
static int notify_host(uint32_t seq,uint32_t slot,uint32_t crc){
    static int fd=-1;
    if(fd<0){
        fd=open("/dev/hvc2",O_RDWR|O_NOCTTY|O_CLOEXEC);
        struct termios t;
        if(fd<0 || tcgetattr(fd,&t))return -1;
        cfmakeraw(&t);
        if(tcsetattr(fd,TCSANOW,&t))return -1;
    }
    struct notification ready={FRAME_READY,seq,slot,crc},reply;
    if(write(fd,&ready,sizeof ready)!=sizeof ready)return -1;
    struct pollfd p={.fd=fd,.events=POLLIN};
    for(size_t off=0;off<sizeof reply;){
        if(poll(&p,1,2000)!=1 || !(p.revents&POLLIN))return -1;
        ssize_t n=read(fd,(char*)&reply+off,sizeof reply-off);
        if(n<=0)return -1;
        off+=n;
    }
    ready.kind=FRAME_ACK;
    if(memcmp(&ready,&reply,sizeof ready))return -1;
    dprintf(2,"<3>GW-PIPE ack seq=%u crc=%08x\n",seq,crc);
    return 0;
}
