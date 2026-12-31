#import <AppKit/AppKit.h>

// A single fixed-size view. Retain only a copied image, never Rust memory.
@interface PhoneCanvas : NSView
@property(strong) NSImage *frameImage;
@property BOOL pending;
@property NSPoint press;
@end
@implementation PhoneCanvas
- (BOOL)isFlipped { return YES; }
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (void)drawRect:(NSRect)dirty {
    [self.frameImage drawInRect:self.bounds fromRect:NSZeroRect
                     operation:NSCompositingOperationCopy fraction:1
                respectFlipped:YES hints:nil];
}
- (void)mouseDown:(NSEvent *)event {
    NSPoint point = [self convertPoint:event.locationInWindow fromView:nil];
    if (NSPointInRect(point, self.bounds)) {
        self.press = point;
        self.pending = YES;
    }
}
@end

// Called from main only. Return on each down event, before dequeuing mouse-up.
int phone_next(const uint32_t *pixels, size_t w, size_t h, size_t *x, size_t *y) {
    static NSWindow *window;
    static PhoneCanvas *view;
    @autoreleasepool {
        if (!window) {
            [NSApplication sharedApplication];
            [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
            [NSApp finishLaunching];
            NSRect rect = NSMakeRect(0, 0, w, h);
            window = [[NSWindow alloc] initWithContentRect:rect
                styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable
                backing:NSBackingStoreBuffered defer:NO];
            window.releasedWhenClosed = NO;
            window.title = @"Phone | API 37";
            view = [[PhoneCanvas alloc] initWithFrame:rect];
            window.contentView = view;
            [window center];
            [window makeKeyAndOrderFront:nil];
        }
        NSBitmapImageRep *bitmap = [[NSBitmapImageRep alloc]
            initWithBitmapDataPlanes:NULL pixelsWide:w pixelsHigh:h bitsPerSample:8
            samplesPerPixel:3 hasAlpha:NO isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace
            bytesPerRow:w * 3 bitsPerPixel:24];
        unsigned char *dst = bitmap.bitmapData;
        if (!dst) return -1;
        for (size_t i = 0; i < w * h; i++) {
            *dst++ = pixels[i] >> 16;
            *dst++ = pixels[i] >> 8;
            *dst++ = pixels[i];
        }
        view.frameImage = [[NSImage alloc] initWithSize:view.bounds.size];
        [view.frameImage addRepresentation:bitmap];
        view.needsDisplay = YES;
        [NSApp updateWindows];
        while (window.visible) {
            @autoreleasepool {
                NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny
                    untilDate:NSDate.distantFuture inMode:NSDefaultRunLoopMode dequeue:YES];
                if (event) [NSApp sendEvent:event];
                [NSApp updateWindows];
                if (view.pending) {
                    view.pending = NO;
                    *x = (size_t)view.press.x;
                    *y = (size_t)view.press.y;
                    return 1;
                }
            }
        }
        return 0;
    }
}
