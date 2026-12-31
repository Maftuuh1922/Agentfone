#import <Cocoa/Cocoa.h>
#include <unistd.h>
#include "touch.h"
@interface Flipped : NSView
@end
@implementation Flipped
- (BOOL)isFlipped{return YES;}
@end
int main(void){@autoreleasepool{
    [NSApplication sharedApplication];
    for(Class cls in @[NSView.class,Flipped.class]){
        NSWindow *w=[[NSWindow alloc]initWithContentRect:NSMakeRect(0,0,768,576) styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
        NSView *v=[[cls alloc]initWithFrame:NSMakeRect(0,0,768,576)];w.contentView=v;
        for(int i=0;i<3;i++){
            NSEvent *e=[NSEvent mouseEventWithType:NSEventTypeLeftMouseDown location:NSMakePoint(i*384,576-i*288) modifierFlags:0 timestamp:1 windowNumber:w.windowNumber context:nil eventNumber:1 clickCount:1 pressure:1];
            NSPoint p=pixel(v,e); assert(p.x==MIN(799,i*400)&&p.y==MIN(599,i*300));
        }
    }
    assert(swipeDuration(80)==350 && swipeDuration(500)==500);
    commands=[NSPipe pipe];sendInput(@"input tap 512 384");
    NSData *line=[commands.fileHandleForReading availableData];
    assert([line isEqualToData:[@"input tap 512 384\n" dataUsingEncoding:NSASCIIStringEncoding]]);
    puts("coordinates and pipe OK");return 0;
}}
