// Run only inside the temporary API 30 ramdisk. Use the real Ranchu pipe client.
#include <stdio.h>
#include <unistd.h>
#include <errno.h>
#include <string.h>
extern int qemu_pipe_open(const char*);
extern int qemu_pipe_write_fully(int,const void*,int);
extern int qemu_pipe_read_fully(int,void*,int);
extern void qemu_pipe_close(int);
int main(void){
    int fd=qemu_pipe_open("opengles");
    if(fd<0){dprintf(2,"<3>GW-PIPE client open: %s\n",strerror(errno));return 1;}
    dprintf(2,"<3>GW-PIPE AVD library connected\n");
    unsigned cmd[]={0,10000,8},v=0;
    if(qemu_pipe_write_fully(fd,cmd,sizeof(cmd))<0||qemu_pipe_read_fully(fd,&v,sizeof(v))<0){
        dprintf(2,"<3>GW-PIPE client transfer: %s\n",strerror(errno));return 2;}
    dprintf(2,"<3>GW-PIPE reply=%u\n",v);
    qemu_pipe_close(fd);
    for(;;)pause();
}
