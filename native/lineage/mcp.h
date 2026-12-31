// Desktop only. One ASCII line (<=96 bytes including LF), one JSON line, close.
// Never pass client strings to hvc0. All arguments are rebuilt as decimal.
#import <AppKit/AppKit.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/stat.h>
#include <fcntl.h>
#include <unistd.h>
#include <poll.h>

static uint64_t mcpMemory(BOOL desktop, BOOL low) {
    return (desktop && low ? 1536ULL : 3072ULL)<<20;
}

static NSString *mcpCommand(NSString *line) {
    NSDictionary *fixed=@{
        @"status": @"b=$(getprop sys.boot_completed) && echo boot=$b && (dumpsys window windows | grep mCurrentFocus || [ \"$b\" != 1 ])",
        @"screenshot": @"dd if=/dev/graphics/fb0 bs=4096 count=768 2>/dev/null | base64",
        @"home": @"am start -a android.intent.action.MAIN -c android.intent.category.HOME -p com.cyanogenmod.trebuchet",
        @"settings": @"am start -a android.settings.SETTINGS",
        @"back": @"input keyevent KEYCODE_BACK",
        @"wake": @"input keyevent KEYCODE_WAKEUP"
    };
    if (fixed[line]) return fixed[line];
    NSArray<NSString *> *a=[line componentsSeparatedByString:@" "];
    BOOL tap=[a.firstObject isEqual:@"tap"];
    if ((!tap && ![a.firstObject isEqual:@"swipe"]) || a.count!=(tap?3:6)) return nil;
    NSMutableString *cmd=[NSMutableString stringWithString:tap?@"input tap":@"input swipe"];
    int max[]={0,1023,767,1023,767,2000};
    for (NSUInteger i=1;i<a.count;i++) {
        NSString *s=a[i];
        if (!s.length) return nil;
        int n=0;
        for (NSUInteger j=0;j<s.length;j++) {
            unichar c=[s characterAtIndex:j];
            if (c<'0' || c>'9') return nil;
            n=n*10+c-'0';
            if (n>max[i]) return nil;
        }
        if (i==5 && n<50) return nil;
        [cmd appendFormat:@" %d",n];
    }
    return cmd;
}

static NSDictionary *mcpError(NSString *reason) {
    return @{@"ok":@NO,@"error":reason};
}

// Same fixed BGRX framebuffer as probe.py. Send raw base64 over hvc0 to
// avoid decompressing untrusted guest data or linking a new host library.
static NSDictionary *mcpResult(NSString *line, NSString *body) {
    if (!body) return mcpError(@"invalid guest response");
    if ([line isEqual:@"screenshot"]) {
        NSString *flat=[[body stringByReplacingOccurrencesOfString:@"\r" withString:@""]
                        stringByReplacingOccurrencesOfString:@"\n" withString:@""];
        NSData *raw=[[NSData alloc] initWithBase64EncodedString:flat options:0];
        if (raw.length!=1024*768*4) return mcpError(@"invalid framebuffer");
        NSBitmapImageRep *rep=[[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL
            pixelsWide:1024 pixelsHigh:768 bitsPerSample:8 samplesPerPixel:3 hasAlpha:NO
            isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:3072 bitsPerPixel:24];
        const unsigned char *src=raw.bytes;
        unsigned char *dst=rep.bitmapData;
        if (!dst) return mcpError(@"bitmap allocation failed");
        for (int i=0;i<1024*768;i++,src+=4,dst+=3) {
            dst[0]=src[2]; dst[1]=src[1]; dst[2]=src[0];
        }
        NSData *png=[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        if (!png.length) return mcpError(@"PNG encoding failed");
        return @{@"ok":@YES,@"png":[png base64EncodedStringWithOptions:0]};
    }
    if ([line isEqual:@"status"]) {
        NSNumber *boot=nil;
        NSString *focus=@"";
        for (NSString *row in [body componentsSeparatedByString:@"\n"]) {
            NSString *field=[row stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceCharacterSet];
            if ([field isEqual:@"boot=1"]) boot=@YES;
            if ([field isEqual:@"boot=0"] || [field isEqual:@"boot="]) boot=@NO;
            if ([field hasPrefix:@"mCurrentFocus="]) focus=[field substringFromIndex:@"mCurrentFocus=".length];
        }
        if (!boot || (boot.boolValue && !focus.length) || focus.length>2048) return mcpError(@"incomplete status");
        return @{@"ok":@YES,@"boot":boot,@"focus":focus};
    }
    if ([body containsString:@"Error:"] || [body containsString:@"Exception"]) return mcpError(@"guest rejected command");
    return @{@"ok":@YES};
}

// A dedicated reader drains boot logs even without a listener or client.
// One socket worker at a time owns the bounded request buffer. Desktop menu
// writes share the pipe; each write fits PIPE_BUF and never waits for space.
static NSPipe *mcpOutput, *mcpInput;
static NSCondition *mcpLock;
static NSMutableData *mcpBuffer;
static NSUInteger mcpLimit;
static BOOL mcpClosed;
static BOOL mcpNonblocking(int fd) {
    int flags=fcntl(fd,F_GETFL);
    return flags>=0 && fcntl(fd,F_SETFL,flags|O_NONBLOCK)==0;
}
static BOOL mcpDrain(NSPipe *output, NSPipe *input) {
    int writer=input.fileHandleForWriting.fileDescriptor;
    if (!mcpNonblocking(writer) || fcntl(writer,F_SETNOSIGPIPE,1)<0) return NO;
    mcpOutput=output; mcpInput=input;
    mcpLock=[NSCondition new];
    [NSThread detachNewThreadWithBlock:^{ @autoreleasepool {
        int fd=mcpOutput.fileHandleForReading.fileDescriptor;
        char buf[32768];
        for (;;) {
            ssize_t n=read(fd,buf,sizeof buf);
            if (n<0 && errno==EINTR) continue;
            [mcpLock lock];
            if (n<=0) mcpClosed=YES;
            else if (mcpBuffer) {
                if (mcpBuffer.length+n>mcpLimit) mcpBuffer=nil;
                else {
                    size_t used=0;
                    for (ssize_t i=0;i<n;i++) if (buf[i]!='\r') buf[used++]=buf[i];
                    [mcpBuffer appendBytes:buf length:used];
                }
            }
            [mcpLock signal];
            [mcpLock unlock];
            if (n<=0) break;
        }
    }}];
    return YES;
}

static NSDictionary *mcpQuery(NSString *line, double timeout) {
    NSString *cmd=mcpCommand(line);
    if (!cmd) return mcpError(@"invalid command");
    NSString *tag=NSUUID.UUID.UUIDString;
    // Full lines only: hvc0 can echo the shell input. A fresh tag also
    // separates late output after a timeout from the next transaction.
    NSString *wire=[NSString stringWithFormat:@"\necho %@; (%@); r=$?; echo; echo %@:$r\n",tag,cmd,tag];
    NSData *send=[wire dataUsingEncoding:NSASCIIStringEncoding];
    NSData *begin=[[NSString stringWithFormat:@"\n%@\n",tag] dataUsingEncoding:NSASCIIStringEncoding];
    NSData *end=[[NSString stringWithFormat:@"\n%@:",tag] dataUsingEncoding:NSASCIIStringEncoding];
    NSDate *deadline=[NSDate dateWithTimeIntervalSinceNow:timeout];
    NSString *failure=@"guest timeout";
    NSData *body=nil;
    [mcpLock lock];
    mcpLimit=[line isEqual:@"screenshot"] ? 5*1024*1024 : 65536;
    mcpBuffer=[NSMutableData data];
    NSUInteger scan=0;
    if (mcpClosed || send.length>PIPE_BUF || write(mcpInput.fileHandleForWriting.fileDescriptor,send.bytes,send.length)!=(ssize_t)send.length) {
        failure=@"console unavailable";
    } else while (deadline.timeIntervalSinceNow>0) {
        if (!mcpBuffer || mcpClosed) { failure=@"console overflow or closed"; break; }
        NSUInteger len=mcpBuffer.length;
        NSRange tail=[mcpBuffer rangeOfData:end options:0 range:NSMakeRange(scan,len-scan)];
        if (tail.location!=NSNotFound) {
            NSUInteger rc=NSMaxRange(tail);
            const char *bytes=mcpBuffer.bytes;
            if (len>=rc+2) {
                NSRange head=[mcpBuffer rangeOfData:begin options:0 range:NSMakeRange(0,tail.location)];
                if (bytes[rc]!='0' || bytes[rc+1]!='\n' || head.location==NSNotFound) failure=@"guest command failed";
                else body=[mcpBuffer subdataWithRange:NSMakeRange(NSMaxRange(head),tail.location-NSMaxRange(head))];
                break;
            }
            scan=tail.location;
        } else scan=len>end.length ? len-end.length : 0;
        if (![mcpLock waitUntilDate:deadline]) break;
    }
    mcpBuffer=nil;
    [mcpLock unlock];
    if (!body) return mcpError(failure);
    return mcpResult(line,[[NSString alloc] initWithData:body encoding:NSUTF8StringEncoding]);
}

// Deadlines are per operation, not per byte. A single worker serializes
// transactions, including replies. Never touch VZ or NSWindow from it.
static double mcpNow(void) {
    return NSProcessInfo.processInfo.systemUptime;
}
static BOOL mcpWait(int fd, short events, double until) {
    struct pollfd p={.fd=fd,.events=events};
    for (;;) {
        double remaining=until-mcpNow();
        if (remaining<=0) return NO;
        int n=poll(&p,1,(int)(remaining*1000)+1);
        if (n<0 && errno==EINTR) continue;
        return n>0 && (p.revents&events);
    }
}
static NSDictionary *mcpRequest(int fd) {
    unsigned char buf[96];
    size_t used=0;
    double until=mcpNow()+2;
    while (used<sizeof buf && mcpWait(fd,POLLIN,until)) {
        ssize_t n=recv(fd,buf+used,sizeof buf-used,0);
        if (n<0 && (errno==EINTR || errno==EAGAIN)) continue;
        if (n<=0) break;
        size_t last=used+n;
        for (;used<last;used++) {
            unsigned char c=buf[used];
            if (c=='\n' && used && used+1==last) {
                NSString *line=[[NSString alloc] initWithBytes:buf length:used encoding:NSASCIIStringEncoding];
                return mcpQuery(line,[line isEqual:@"screenshot"] ? 45 : 10);
            }
            if (c<32 || c>126) return mcpError(@"invalid ASCII line");
        }
    }
    return mcpError(@"missing or oversized line");
}
static void mcpServe(int fd) {
    uid_t uid;
    gid_t gid;
    int one=1;
    if (getpeereid(fd,&uid,&gid) || uid!=getuid() || !mcpNonblocking(fd) ||
        setsockopt(fd,SOL_SOCKET,SO_NOSIGPIPE,&one,sizeof one)) return;
    NSDictionary *reply=mcpRequest(fd);
    NSMutableData *out=[[NSJSONSerialization dataWithJSONObject:reply options:NSJSONWritingWithoutEscapingSlashes error:NULL] mutableCopy];
    [out appendBytes:"\n" length:1];
    const char *bytes=out.bytes;
    double until=mcpNow()+5;
    size_t pos=0;
    while (pos<out.length && mcpWait(fd,POLLOUT,until)) {
        ssize_t n=send(fd,bytes+pos,out.length-pos,0);
        if (n<0 && (errno==EINTR || errno==EAGAIN)) continue;
        if (n<=0) break;
        pos+=n;
    }
}

static struct sockaddr_un mcpAddress;
static struct stat mcpBound;
static void mcpCleanup(void) {
    struct stat st;
    if (!lstat(mcpAddress.sun_path,&st) && S_ISSOCK(st.st_mode) &&
        st.st_dev==mcpBound.st_dev && st.st_ino==mcpBound.st_ino) unlink(mcpAddress.sun_path);
}

// Called only after the exclusive data-v1.img.lock and successful VZ start.
// The existing private disk cache is the socket directory. Fail closed if
// permissions drift, rather than changing permissions on user data.
static BOOL mcpStart(NSString *dir) {
    struct stat st;
    if (lstat(dir.fileSystemRepresentation,&st) || !S_ISDIR(st.st_mode) ||
        st.st_uid!=getuid() || (st.st_mode&0777)!=0700) return NO;
    const char *path=[dir stringByAppendingPathComponent:@"mcp.sock"].fileSystemRepresentation;
    if (!path || strlen(path)>=sizeof mcpAddress.sun_path) return NO;
    if (!lstat(path,&st)) {
        if (!S_ISSOCK(st.st_mode) || st.st_uid!=getuid() || st.st_nlink!=1 || unlink(path)) return NO;
    } else if (errno!=ENOENT) return NO;
    mcpAddress.sun_family=AF_UNIX;
    mcpAddress.sun_len=sizeof mcpAddress;
    strcpy(mcpAddress.sun_path,path);
    int listener=socket(AF_UNIX,SOCK_STREAM,0);
    if (listener<0) return NO;
    if (fcntl(listener,F_SETFD,FD_CLOEXEC)<0 || bind(listener,(void *)&mcpAddress,sizeof mcpAddress) ||
        lstat(path,&mcpBound) || !S_ISSOCK(mcpBound.st_mode) || mcpBound.st_uid!=getuid() ||
        chmod(path,0600) || listen(listener,4)) {
        close(listener); mcpCleanup(); return NO;
    }
    atexit(mcpCleanup);
    [NSThread detachNewThreadWithBlock:^{
        for (;;) @autoreleasepool {
            int fd=accept(listener,NULL,NULL);
            if (fd<0 && (errno==EINTR || errno==ECONNABORTED)) continue;
            if (fd<0) break;
            if (fcntl(fd,F_SETFD,FD_CLOEXEC)==0) mcpServe(fd);
            close(fd);
        }
        close(listener);
    }];
    return YES;
}
