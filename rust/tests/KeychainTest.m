// Standalone native smoke test. Never query the application's service.
#import <Foundation/Foundation.h>
#import <Security/Security.h>
static NSString *testService;
static NSString *legacyService;
#define JX_SERVICE testService
#define JX_LEGACY_SERVICE legacyService
#import "../src/keychain.m"
#include <stdio.h>

typedef struct {
    const unsigned char *expected;
    size_t length;
    int calls;
    BOOL match;
} CheckRead;

static void checkBytes(const unsigned char *data, size_t length, void *context) {
    CheckRead *check = context;
    check->calls++;
    check->match = length == check->length && !memcmp(check->expected, data, length);
}

static BOOL fileKeyTest(void) {
    unsigned char key[32] = {0, 1, 0xff}, other[32] = {9}, output[32] = {0};
    NSMutableDictionary *q = [@{(__bridge id)kSecClass:(__bridge id)kSecClassGenericPassword,
        (__bridge id)kSecAttrService:testService, (__bridge id)kSecAttrAccount:@"file-key-v1",
        (__bridge id)kSecAttrSynchronizable:@NO} mutableCopy];
    if (jx_file_key_read(output, sizeof output) != 1 ||
        jx_file_key_add(key, sizeof key) != errSecSuccess) return NO;
    BOOL ok = jx_file_key_add(other, sizeof other) == errSecDuplicateItem &&
              jx_file_key_read(output, sizeof output) == 0 &&
              !memcmp(output, key, sizeof key);
    if (SecItemDelete((__bridge CFDictionaryRef)q) != errSecSuccess || !ok) return NO;

    // An invalid existing item must be reported as an error, never as missing.
    NSMutableDictionary *bad = [q mutableCopy];
    bad[(__bridge id)kSecValueData] = [NSData dataWithBytes:key length:sizeof key - 1];
    if (SecItemAdd((__bridge CFDictionaryRef)bad, NULL) != errSecSuccess) return NO;
    ok = jx_file_key_read(output, sizeof output) == -1;
    return SecItemDelete((__bridge CFDictionaryRef)q) == errSecSuccess && ok;
}

int main(void) {
    @autoreleasepool {
        NSString *name = [@"com.vabavia.jauthx.rust.tests." stringByAppendingString:NSUUID.UUID.UUIDString];
        testService = name;
        legacyService = [name stringByAppendingString:@".legacy"];
        const unsigned char first[] = "jAuthX/3\n\nAccount: synthetic";
        const unsigned char next[] = "jAuthX/3\n\nAccount: second";
        CheckRead check = {first, sizeof(first) - 1, 0, NO};
        // Simulate a Java client using the generic password API directly.
        NSDictionary *java = @{(__bridge id)kSecClass:(__bridge id)kSecClassGenericPassword,
            (__bridge id)kSecAttrService:name, (__bridge id)kSecAttrAccount:@"accounts-v3",
            (__bridge id)kSecAttrSynchronizable:@NO};
        NSMutableDictionary *entry = [java mutableCopy];
        entry[(__bridge id)kSecValueData] = [NSData dataWithBytes:first length:sizeof(first)-1];
        if (jx_read(0, check.length, checkBytes, &check) != 1 || check.calls) return 1;
        if (SecItemAdd((__bridge CFDictionaryRef)entry, NULL) != errSecSuccess) return 2;
        BOOL ok = fileKeyTest() &&
                  jx_read(0, check.length - 1, checkBytes, &check) == -1 && check.calls == 0 &&
                  jx_read(0, check.length, checkBytes, &check) == 0 && check.match &&
                  jx_read(1, check.length, checkBytes, &check) == 1 && check.calls == 1 &&
                  jx_write(0, next, sizeof(next) - 1, 0) == 0;
        NSMutableDictionary *read = [java mutableCopy];
        read[(__bridge id)kSecReturnData] = @YES;
        CFTypeRef raw = NULL;
        OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)read, &raw);
        NSData *result = CFBridgingRelease(raw);
        ok = ok && status == errSecSuccess && result.length == sizeof(next) - 1 &&
             !memcmp(next, result.bytes, result.length);
        if (SecItemDelete((__bridge CFDictionaryRef)java) != errSecSuccess) return 3;
        if (!ok || jx_read(0, check.length, checkBytes, &check) != 1 || check.calls != 1) return 4;
        puts("Shared Keychain query, file key, legacy separation and update verified.");
    }
    return 0;
}
