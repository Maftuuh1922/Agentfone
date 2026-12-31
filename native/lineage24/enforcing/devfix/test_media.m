#define main gw_main
#import "preview.m"
#undef main
int main(int argc,char **argv){@autoreleasepool{
    if(argc!=2)return 2;
    NSURL *url=[NSURL fileURLWithPath:[NSString stringWithUTF8String:argv[1]]];
    if(!matchesPartList(url,8,4,@[@"88d4266fd4e6338d13b845fcf289579d209c897823b9217da3e161936f031589",@"e5e088a0b66163a0a26a5e053d2a4496dc16ab6e0e3dd1adf2d16aa84a078c9d"]))return 3;
    if(matchesPartList(url,8,4,@[@"wrong",@"wrong"])||matchesPartList(url,8,0,@[])||matchesPartList(url,9,4,@[])||matchesPartList(url,8,4,@[]))return 4;
    if(!matchesPartList(url,8,5,@[@"36bbe50ed96841d10443bcb670d6554f0a34b761be67ec9c4a8ad2c0c44ca42c",@"36e0fd847d927d68475f32a94efff30812ee3ce87c7752973f4dd7476aa2e97e"]))return 5;
    if(matchesPartList(url,8,5,@[@"36bbe50ed96841d10443bcb670d6554f0a34b761be67ec9c4a8ad2c0c44ca42c",@"wrong"]))return 6;
    puts("parts: exact, partial tail, corruption, bounds OK");return 0;
}}
