// Host only: clang -fobjc-arc -Wall -Werror -framework AppKit -x objective-c mcp_test.h -o "$work/mcp-test" && "$work/mcp-test"
#import "mcp.h"
#include <assert.h>
int main(void) { @autoreleasepool {
    assert(mcpMemory(NO, YES)==3072ULL<<20);
    assert(mcpMemory(YES, NO)==3072ULL<<20);
    assert(mcpMemory(YES, YES)==1536ULL<<20);
    for (NSString *key in @[@"home",@"back",@"settings",@"wake",@"status",@"screenshot",@"tap 0 0",@"swipe 1023 767 0 0 2000",@"swipe 0 0 1023 767 50"]) assert(mcpCommand(key));
    assert([mcpCommand(@"tap 010 009") isEqual:@"input tap 10 9"]);
    for (NSString *bad in @[@"",@"home ",@"settings; id",@"tap 1",@"tap 1 2 3",@"tap +1 2",@"tap -1 2",@"tap 1 768",@"tap 1024 1",@"tap 1 1.0",@"tap 0x2 0",@"tap 1  2",@"tap 99999999999999999 0",@"swipe 0 0 0 0 49",@"swipe 0 0 0 0 2001",@"swipe 0 0 1024 1 50",@"tap 1 2\nback"]) assert(!mcpCommand(bad));

    NSDictionary *status=mcpResult(@"status",@"boot=1\n  mCurrentFocus=Window{abcd u0 App/.Main}\n");
    assert([status[@"boot"] boolValue] && [status[@"focus"] isEqual:@"Window{abcd u0 App/.Main}"]);
    assert(![mcpResult(@"status",@"boot=\n")[@"boot"] boolValue]);
    assert(![mcpResult(@"status",@"garbage")[@"ok"] boolValue]);
    assert(![mcpResult(@"settings",@"Error: unable to launch")[@"ok"] boolValue]);
    assert(![mcpResult(@"screenshot",@"AA==")[@"ok"] boolValue]);
    NSMutableData *raw=[NSMutableData dataWithLength:1024*768*4];
    ((unsigned char *)raw.mutableBytes)[2]=255;
    NSString *encoded=[raw base64EncodedStringWithOptions:NSDataBase64Encoding76CharacterLineLength];
    NSData *png=[[NSData alloc] initWithBase64EncodedString:mcpResult(@"screenshot",encoded)[@"png"] options:0];
    NSBitmapImageRep *bitmap=[[NSBitmapImageRep alloc] initWithData:png];
    assert(bitmap.pixelsWide==1024 && bitmap.pixelsHigh==768 && [bitmap colorAtX:0 y:0].redComponent>0.99);

    NSPipe *toVM=[NSPipe pipe], *fromVM=[NSPipe pipe];
    assert(mcpDrain(fromVM,toVM));
    assert(![mcpQuery(@"back",0.05)[@"ok"] boolValue]);
    [toVM.fileHandleForReading availableData]; // discard timed-out command
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_DEFAULT,0),^{ @autoreleasepool {
        for (int code=0;code<2;code++) {
            NSData *sent=[toVM.fileHandleForReading availableData];
            NSString *wire=[[NSString alloc] initWithData:sent encoding:NSASCIIStringEncoding];
            assert([wire containsString:@"input keyevent KEYCODE_BACK"]);
            NSString *tag=[[[wire componentsSeparatedByString:@"echo "][1] componentsSeparatedByString:@";"] firstObject];
            NSString *reply=[NSString stringWithFormat:@"%@\r\n%@\r\n\r\n%@:%d\r\n",wire,tag,tag,code];
            for (NSUInteger i=0;i<reply.length;i++) {
                [fromVM.fileHandleForWriting writeData:[[reply substringWithRange:NSMakeRange(i,1)] dataUsingEncoding:NSASCIIStringEncoding]];
            }
        }
    }});
    assert([mcpQuery(@"back",2)[@"ok"] boolValue]);
    assert(![mcpQuery(@"back",2)[@"ok"] boolValue]);

    NSString *root=[NSProcessInfo.processInfo.environment[@"TMPDIR"] stringByAppendingPathComponent:NSUUID.UUID.UUIDString];
    assert(root && !mkdir(root.fileSystemRepresentation,0700) && !chdir(root.fileSystemRepresentation));
    assert(!mkdir("sock",0755) && !chmod("sock",0755));
    assert(!mcpStart(@"sock"));
    assert(!chmod("sock",0700));
    assert(!symlink("other","sock/mcp.sock") && !mcpStart(@"sock"));
    assert(!unlink("sock/mcp.sock") && mcpStart(@"sock"));
    struct stat st;
    assert(!lstat("sock/mcp.sock",&st) && S_ISSOCK(st.st_mode) && (st.st_mode&0777)==0600);
    for (NSString *s in @[@"home extra\n",@"back\nwake\n",@"home\r\n",@"tap 1\000 2\n",@"á\n",@"back",@"status\n"]) {
        int fd=socket(AF_UNIX,SOCK_STREAM,0);
        struct sockaddr_un addr={.sun_family=AF_UNIX,.sun_path="sock/mcp.sock"};
        assert(!connect(fd,(void*)&addr,sizeof addr));
        NSData *request=[s dataUsingEncoding:NSUTF8StringEncoding];
        assert(write(fd,request.bytes,request.length)==(ssize_t)request.length);
        shutdown(fd,SHUT_WR);
        BOOL good=[s isEqual:@"status\n"];
        if (good) dispatch_async(dispatch_get_global_queue(QOS_CLASS_DEFAULT,0),^{ @autoreleasepool {
            NSString *wire=[[NSString alloc] initWithData:[toVM.fileHandleForReading availableData] encoding:NSASCIIStringEncoding];
            assert([wire containsString:@"getprop sys.boot_completed"] && [wire containsString:@"dumpsys window"]);
            NSString *tag=[[[wire componentsSeparatedByString:@"echo "][1] componentsSeparatedByString:@";"] firstObject];
            NSString *reply=[NSString stringWithFormat:@"\r\n%@\r\nboot=1\r\n  mCurrentFocus=Window{X}\r\n\r\n%@:0\r\n",tag,tag];
            [fromVM.fileHandleForWriting writeData:[reply dataUsingEncoding:NSASCIIStringEncoding]];
        }});
        NSMutableData *response=[NSMutableData data];
        char buf[512]; ssize_t size;
        while ((size=read(fd,buf,sizeof buf))>0) [response appendBytes:buf length:size];
        close(fd);
        assert(response.length && ((const char*)response.bytes)[response.length-1]=='\n');
        NSDictionary *json=[NSJSONSerialization JSONObjectWithData:response options:0 error:NULL];
        assert(json && [json[@"ok"] boolValue]==good && (good?[json[@"focus"] isEqual:@"Window{X}"]:json[@"error"]!=nil));
    }
    mcpCleanup();
    assert(!rmdir("sock") && !chdir("..") && !rmdir(root.fileSystemRepresentation));
    puts("bridge tests passed");
}}
