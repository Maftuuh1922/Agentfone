#import <AppKit/AppKit.h>

#import <QuartzCore/QuartzCore.h>
#import <malloc/malloc.h>

typedef void (*ReleaseFrame)(void *);
typedef struct { void *token; ReleaseFrame release; } Lease;
static void releasePixels(void *info, const void *data, size_t size) {
    (void)data;
    (void)size;
    Lease *lease = info;
    lease->release(lease->token);
    free(lease);
}

@interface PhoneCanvas : NSView

@property BOOL pending;
@property NSPoint press;
@property NSInteger wheel;
@end
@implementation PhoneCanvas
- (BOOL)isFlipped { return YES; }
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (void)scrollWheel:(NSEvent *)event {
    NSPoint point = [self convertPoint:event.locationInWindow fromView:nil];
    if (NSPointInRect(point, self.bounds)) {
        self.press = point;
        self.pending = YES;
        self.wheel = event.scrollingDeltaY > 0 ? -48 : 48;
    }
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
int phone_next(void *token, ReleaseFrame release, const uint32_t *pixels, size_t w, size_t h, size_t *x, size_t *y) {
    static NSWindow *window;
    static PhoneCanvas *view;
    @autoreleasepool {
        if (!window) {
            // Return transient DEX and font allocations before loading AppKit.
            malloc_zone_pressure_relief(NULL, 0);
            [NSApplication sharedApplication];
            [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
            [NSApp finishLaunching];
            NSRect rect = NSMakeRect(0, 0, w, h);
            window = [[NSWindow alloc] initWithContentRect:rect
                styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable
                backing:NSBackingStoreBuffered defer:NO];
            window.releasedWhenClosed = NO;
            window.title = @"Phone | API 37";
            view = [[PhoneCanvas alloc] initWithFrame:rect];
            view.layer = [CALayer layer];
            view.wantsLayer = YES;
            window.contentView = view;
            [window center];
            [window makeKeyAndOrderFront:nil];
        }
        if (token) {
            Lease *lease = malloc(sizeof(*lease));
            if (!lease) { release(token); return -1; }
            *lease = (Lease){token, release};
            CGDataProviderRef provider = CGDataProviderCreateWithData(lease, pixels,
                w * h * sizeof(uint32_t), releasePixels);
            if (!provider) { releasePixels(lease, pixels, 0); return -1; }
            CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
            CGImageRef image = rgb ? CGImageCreate(w, h, 8, 32, w * sizeof(uint32_t), rgb,
                kCGBitmapByteOrder32Little | kCGImageAlphaNoneSkipFirst,
                provider, NULL, false, kCGRenderingIntentDefault) : NULL;
            CGDataProviderRelease(provider);
            if (rgb) CGColorSpaceRelease(rgb);
            if (!image) return -1;
            [CATransaction begin];
            [CATransaction setDisableActions:YES];
            const char *scale = getenv("PHONE_SCALE");
            view.layer.contentsScale = scale && strcmp(scale, "2") == 0 ? 2 : 1;
            view.layer.contentsGravity = kCAGravityResize;
            view.layer.contents = (__bridge id)image;
            [CATransaction commit];
            CGImageRelease(image);
            [NSApp updateWindows];
            static BOOL trimmed;
            if (!trimmed) {
                trimmed = YES;
                fprintf(stderr, "layer %.0fx display %.0fx\n", view.layer.contentsScale, window.backingScaleFactor);
                malloc_zone_pressure_relief(NULL, 0);
            }
        }
        while (window.visible) {
            @autoreleasepool {
                NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny
                    untilDate:NSDate.distantFuture inMode:NSDefaultRunLoopMode dequeue:YES];
                if (event && event.type == NSEventTypeKeyDown && event.window == window &&
                    !(event.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagControl)) &&
                    event.characters.length >= 1) {
                    unichar unit = [event.characters characterAtIndex:0];
                    *x = unit == '\r' ? 13 : unit;
                    return 2;
                }
                if (event) [NSApp sendEvent:event];
                [NSApp updateWindows];
                if (view.pending) {
                    view.pending = NO;
                    *x = (size_t)view.press.x;
                    *y = (size_t)view.press.y;
                    if (view.wheel != 0) {
                        NSInteger delta = view.wheel;
                        view.wheel = 0;
                        *x = (size_t)delta;
                        return 3;
                    }
                    return 1;
                }
            }
        }
        return 0;
    }
}