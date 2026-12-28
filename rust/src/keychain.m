#import <Foundation/Foundation.h>
#import <Security/Security.h>
#import <LocalAuthentication/LocalAuthentication.h>
#include <string.h>
#ifndef JX_SERVICE
#define JX_SERVICE @"com.vabavia.jauthx"
#endif
#ifndef JX_LEGACY_SERVICE
#define JX_LEGACY_SERVICE @"com.vabavia.jauthx.rust"
#endif
static NSMutableDictionary *item(int legacy, NSString *account) {
 return [@{(__bridge id)kSecClass:(__bridge id)kSecClassGenericPassword,
           (__bridge id)kSecAttrService:(legacy ? JX_LEGACY_SERVICE : JX_SERVICE),
           (__bridge id)kSecAttrAccount:account,
           (__bridge id)kSecAttrSynchronizable:@NO} mutableCopy];
}
typedef void (*JXReceive)(const unsigned char *, size_t, void *);
int jx_read(int legacy, size_t limit, JXReceive receive, void *context) {
 @autoreleasepool {
 NSMutableDictionary *q=item(legacy, @"accounts-v3");q[(__bridge id)kSecReturnData]=@YES;
 CFTypeRef result=NULL;
 OSStatus status=SecItemCopyMatching((__bridge CFDictionaryRef)q,&result);
 if(status==errSecItemNotFound)return 1;
 if(status!=errSecSuccess)return -1;
 NSData *data __attribute__((objc_precise_lifetime))=CFBridgingRelease(result);
 if(!data.length||data.length>limit||!data.bytes)return -1;
 receive(data.bytes,data.length,context);
 return 0;
 }
}
int jx_write(int legacy, const unsigned char *bytes, size_t n, int create){
 @autoreleasepool {
 NSMutableDictionary *q=item(legacy, @"accounts-v3");
 NSDictionary *changes=@{(__bridge id)kSecValueData:[NSData dataWithBytes:bytes length:n]};
 if(create){
 q[(__bridge id)kSecAttrLabel]=legacy ? @"jAuthX Rust — accounts-v3" : @"jAuthX — accounts-v3";
 [q addEntriesFromDictionary:changes];
 return SecItemAdd((__bridge CFDictionaryRef)q,NULL);
 }
 return SecItemUpdate((__bridge CFDictionaryRef)q,(__bridge CFDictionaryRef)changes);
 }
}
// This binary key is separate from both readable account records. Only an
// explicit "item not found" permits creation, and creation never updates.
int jx_file_key_read(unsigned char *out, size_t n) {
    @autoreleasepool {
        if (!out || n != 32) return -1;
        NSMutableDictionary *q = item(0, @"file-key-v1");
        q[(__bridge id)kSecReturnData] = @YES;
        CFTypeRef raw = NULL;
        OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)q, &raw);
        NSData *data = CFBridgingRelease(raw);
        if (status == errSecItemNotFound) return 1;
        if (status != errSecSuccess || data.length != n || !data.bytes) return -1;
        [data getBytes:out length:n];
        return 0;
    }
}
int jx_file_key_add(const unsigned char *bytes, size_t n) {
    @autoreleasepool {
        if (!bytes || n != 32) return -1;
        NSMutableDictionary *q = item(0, @"file-key-v1");
        q[(__bridge id)kSecAttrLabel] = @"jAuthX — file-key-v1";
        q[(__bridge id)kSecValueData] = [NSData dataWithBytes:bytes length:n];
        return SecItemAdd((__bridge CFDictionaryRef)q, NULL);
    }
}
int jx_auth(void){
 @autoreleasepool {
 LAContext *c=[LAContext new];__block BOOL ok=NO;
 if(![c canEvaluatePolicy:LAPolicyDeviceOwnerAuthentication error:NULL])return 0;
 dispatch_semaphore_t done=dispatch_semaphore_create(0);
 [c evaluatePolicy:LAPolicyDeviceOwnerAuthentication localizedReason:@"Unlock the jAuthX Rust account editor"
 reply:^(BOOL success,NSError *err){(void)err;ok=success;dispatch_semaphore_signal(done);}];
 long result=dispatch_semaphore_wait(done,dispatch_time(DISPATCH_TIME_NOW,120*NSEC_PER_SEC));
 [c invalidate];return result==0 && ok;
 }
}
