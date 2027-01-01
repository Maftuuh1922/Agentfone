#ifndef HOST_TEST
#include <linux/uinput.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static int ui;
static void emit(int type, int code, int value) {
    struct input_event ev = {.type=type, .code=code, .value=value};
    if (write(ui, &ev, sizeof ev) != sizeof ev) exit(1);
}
#endif

static void key(int code, int value) {
    emit(EV_KEY, code, value);
    emit(EV_SYN, SYN_REPORT, 0);
}

static int x, y, down;
static void feed(int type, int code, int value) {
    if (type == EV_ABS && code == ABS_X) x = value;
    if (type == EV_ABS && code == ABS_Y) y = value;
    if (type == EV_KEY && code == BTN_LEFT) down = !!value;
    if (type == EV_KEY && code == BTN_MIDDLE) key(KEY_MENU, value);
    if (type == EV_KEY && code == BTN_RIGHT) key(KEY_BACK, value);
    if (type == EV_REL && code == REL_WHEEL && value) {
        int k = value > 0 ? KEY_VOLUMEUP : KEY_VOLUMEDOWN;
        key(k, 1);
        key(k, 0);
    }
    if (type != EV_SYN || code != SYN_REPORT) return;
    static unsigned short id;
    static int active;
    if (!active && !down) return;
    if (active != down) emit(EV_KEY, BTN_TOUCH, down);
    emit(EV_ABS, ABS_MT_SLOT, 0);
    if (active != down) emit(EV_ABS, ABS_MT_TRACKING_ID, down ? ++id : -1);
    if (down) {
        emit(EV_ABS, ABS_MT_POSITION_X, x);
        emit(EV_ABS, ABS_MT_POSITION_Y, y);
    }
    active = down;
    emit(EV_SYN, SYN_REPORT, 0);
}

#ifndef HOST_TEST
static struct uinput_user_dev dev = {
    .name = "tablet2multitouch",
    .id = { BUS_VIRTUAL, 0xcafe, 1, 1 },
    .absmax = { [ABS_MT_SLOT]=1, [ABS_MT_TRACKING_ID]=65535 }
};

static int match(int fd) {
    struct input_id id;
    char name[256] = {0};
    unsigned char keys[KEY_CNT/8] = {0};
    struct input_absinfo ax, ay;
    if (ioctl(fd, EVIOCGID, &id) || id.bustype != BUS_USB ||
        id.vendor != 0x05ac || id.product != 0x8106 ||
        ioctl(fd, EVIOCGNAME(sizeof name), name) < 0 ||
        strcmp(name, "Apple Inc. Virtual USB Digitizer") ||
        ioctl(fd, EVIOCGBIT(EV_KEY, sizeof keys), keys) < 0 ||
        !(keys[BTN_LEFT/8] & (1 << (BTN_LEFT%8))) ||
        ioctl(fd, EVIOCGABS(ABS_X), &ax) || ioctl(fd, EVIOCGABS(ABS_Y), &ay) ||
        ax.maximum <= ax.minimum || ay.maximum <= ay.minimum) return 0;
    x = ax.value; y = ay.value;
    dev.absmin[ABS_MT_POSITION_X] = ax.minimum;
    dev.absmax[ABS_MT_POSITION_X] = ax.maximum;
    dev.absmin[ABS_MT_POSITION_Y] = ay.minimum;
    dev.absmax[ABS_MT_POSITION_Y] = ay.maximum;
    return 1;
}

static void setup(void) {
    static const unsigned short keys[] = {BTN_TOUCH, KEY_MENU, KEY_BACK, KEY_VOLUMEUP, KEY_VOLUMEDOWN};
    static const unsigned char axes[] = {ABS_MT_SLOT, ABS_MT_TRACKING_ID, ABS_MT_POSITION_X, ABS_MT_POSITION_Y};
    ui = open("/dev/uinput", O_WRONLY);
    if (ioctl(ui, UI_SET_PROPBIT, INPUT_PROP_DIRECT) ||
        ioctl(ui, UI_SET_EVBIT, EV_ABS) || ioctl(ui, UI_SET_EVBIT, EV_KEY)) exit(1);
    for (unsigned i=0; i<sizeof keys/sizeof *keys; i++)
        if (ioctl(ui, UI_SET_KEYBIT, keys[i])) exit(1);
    for (unsigned i=0; i<sizeof axes; i++)
        if (ioctl(ui, UI_SET_ABSBIT, axes[i])) exit(1);
    if (write(ui, &dev, sizeof dev) != sizeof dev || ioctl(ui, UI_DEV_CREATE)) exit(1);
}

int main(void) {
    for (;;) {
        for (int i=0; i<32; i++) {
            char path[32];
            snprintf(path, sizeof path, "/dev/input/event%d", i);
            int fd = open(path, O_RDONLY);
            if (fd < 0) continue;
            if (match(fd)) {
                setup();
                if (ioctl(fd, EVIOCGRAB, 1)) return 1;
                struct input_event ev;
                while (read(fd, &ev, sizeof ev) == sizeof ev) {
                    if (ev.type == EV_SYN && ev.code == SYN_DROPPED) break;
                    feed(ev.type, ev.code, ev.value);
                }
                return 1; // close both fds; end the session on disconnect or event loss
            }
            close(fd);
        }
        sleep(1);
    }
}
#endif