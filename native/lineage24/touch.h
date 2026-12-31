// Private, one-way host input. Never forward raw keyboard text or pasteboard data.
enum { GWWidth=800, GWHeight=600 };
static NSPipe *commands;
// Short gestures can finish before the software renderer sees a MOVE.
static int swipeDuration(int ms){return MAX(350,ms);}
static void sendInput(NSString *line) {
    NSData *bytes=[[line stringByAppendingString:@"\n"] dataUsingEncoding:NSASCIIStringEncoding];
    if(write(commands.fileHandleForWriting.fileDescriptor,bytes.bytes,bytes.length)!=(ssize_t)bytes.length) NSLog(@"Input unavailable");
}
static NSPoint pixel(NSView *view, NSEvent *event) {
    NSPoint p=[view convertPoint:event.locationInWindow fromView:nil];
    CGFloat y=p.y/view.bounds.size.height;
    return NSMakePoint(fmin(GWWidth-1,fmax(0,floor(GWWidth*p.x/view.bounds.size.width))),
        fmin(GWHeight-1,fmax(0,floor(GWHeight*(view.isFlipped?y:1-y)))));
}
static void installTouch(NSView *view) {
    __block NSPoint down;
    __block double start=-1;
    [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskLeftMouseDown|NSEventMaskLeftMouseDragged|NSEventMaskLeftMouseUp|NSEventMaskRightMouseDown|NSEventMaskScrollWheel|NSEventMaskKeyDown handler:^NSEvent *(NSEvent *e){
        if(e.window!=view.window)return e;
        if(e.type==NSEventTypeKeyDown){
            if(e.modifierFlags & NSEventModifierFlagCommand){
                if(e.keyCode==20)sendInput(@"echo GW_STATE $(getprop sys.boot_completed) $(getprop init.svc.surfaceflinger) $(getprop init.svc.zygote); wm size; dumpsys window | grep mCurrentFocus");
                else if(e.keyCode==21)sendInput(@"input keyevent WAKEUP");
                else if(e.keyCode==19)sendInput(@"input keyevent ALL_APPS");
                else if(e.keyCode==18)sendInput(@"input keyevent HOME");
                else if(e.keyCode==33)sendInput(@"input keyevent BACK");
                else if(e.keyCode==43)sendInput(@"am start -a android.settings.SETTINGS");
                else return e;
                return nil;
            }
            return e;
        }
        if(e.type==NSEventTypeLeftMouseDown)start=-1;
        if(start<0 && !NSPointInRect([view convertPoint:e.locationInWindow fromView:nil],view.bounds))return e;
        NSPoint p=pixel(view,e);
        if(e.type==NSEventTypeRightMouseDown)sendInput(@"input keyevent BACK");
        else if(e.type==NSEventTypeScrollWheel){
            static double last;
            if(e.timestamp-last>0.3 && e.scrollingDeltaY!=0){
                last=e.timestamp;
                sendInput([NSString stringWithFormat:@"input swipe %.0f 300 %.0f %d 350",p.x,p.x,e.scrollingDeltaY>0?500:100]);
            }
        }else if(e.type==NSEventTypeLeftMouseDown){down=p;start=e.timestamp;}
        else if(start<0)return e;
        else if(e.type==NSEventTypeLeftMouseUp){
            int ms=(int)fmin(2000,fmax(80,(e.timestamp-start)*1000));start=-1;
            if(hypot(p.x-down.x,p.y-down.y)<7 && ms<450)
                sendInput([NSString stringWithFormat:@"input tap %.0f %.0f",down.x,down.y]);
            else sendInput([NSString stringWithFormat:@"input swipe %.0f %.0f %.0f %.0f %d",down.x,down.y,p.x,p.y,swipeDuration(ms)]);
        }
        return nil;
    }];
}
