#include <stdio.h>
#include <input-event-codes.h>
static int n, out[128][3];
static void emit(int t,int c,int v){out[n][0]=t;out[n][1]=c;out[n++][2]=v;}
#define HOST_TEST
#include "finger.c"
#define CHECK(x) do{if(!(x)){puts("FAIL: " #x); return 1;}}while(0)
#define report() feed(EV_SYN,SYN_REPORT,0)
int main(void){
    feed(EV_ABS,ABS_X,120); feed(EV_ABS,ABS_Y,400); report();
    CHECK(n==0); puts("PASS hover");
#define E(i,t,c,v) CHECK(out[i][0]==t && out[i][1]==c && out[i][2]==v)
    feed(EV_KEY,BTN_LEFT,1); report();
    CHECK(n==6); E(0,EV_KEY,BTN_TOUCH,1); E(1,EV_ABS,ABS_MT_SLOT,0);
    E(2,EV_ABS,ABS_MT_TRACKING_ID,1); E(3,EV_ABS,ABS_MT_POSITION_X,120);
    E(4,EV_ABS,ABS_MT_POSITION_Y,400); E(5,EV_SYN,SYN_REPORT,0);
    feed(EV_ABS,ABS_Y,40); report(); CHECK(n==10);
    E(6,EV_ABS,ABS_MT_SLOT,0); E(7,EV_ABS,ABS_MT_POSITION_X,120);
    E(8,EV_ABS,ABS_MT_POSITION_Y,40); E(9,EV_SYN,SYN_REPORT,0);
    feed(EV_KEY,BTN_LEFT,0); report(); CHECK(n==14);
    E(10,EV_KEY,BTN_TOUCH,0); E(11,EV_ABS,ABS_MT_SLOT,0);
    E(12,EV_ABS,ABS_MT_TRACKING_ID,-1); E(13,EV_SYN,SYN_REPORT,0);
    puts("PASS contact swipe release");
    report(); feed(EV_KEY,BTN_LEFT,0); feed(EV_ABS,ABS_X,250); report();
    CHECK(n==14); puts("PASS no repeated lift");
    feed(EV_KEY,BTN_LEFT,1); report(); E(16,EV_ABS,ABS_MT_TRACKING_ID,2);
    E(17,EV_ABS,ABS_MT_POSITION_X,250); puts("PASS fresh contact");
    feed(EV_KEY,BTN_LEFT,0); report(); n=0;
    feed(EV_KEY,BTN_MIDDLE,1); report(); feed(EV_KEY,BTN_RIGHT,0); report();
    feed(EV_REL,REL_WHEEL,-1); report(); feed(EV_REL,REL_WHEEL,1); report();
    E(0,EV_KEY,KEY_MENU,1); E(2,EV_KEY,KEY_BACK,0);
    E(4,EV_KEY,KEY_VOLUMEDOWN,1); E(6,EV_KEY,KEY_VOLUMEDOWN,0);
    E(8,EV_KEY,KEY_VOLUMEUP,1); E(10,EV_KEY,KEY_VOLUMEUP,0);
    CHECK(n==12); puts("PASS menu back volume");
    return 0;
}