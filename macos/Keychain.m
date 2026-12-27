#import <Foundation/Foundation.h>
#import <Security/Security.h>
#import <LocalAuthentication/LocalAuthentication.h>
#include <jni.h>

static NSDictionary *query(void) {
    return @{(__bridge id)kSecClass: (__bridge id)kSecClassGenericPassword,
             (__bridge id)kSecAttrService: @"com.vabavia.jauthx",
             (__bridge id)kSecAttrAccount: @"accounts-v1",
             (__bridge id)kSecAttrSynchronizable: @NO};
}
static void fail(JNIEnv *env) {
    (*env)->ThrowNew(env, (*env)->FindClass(env,"java/io/IOException"), "Keychain operation failed");
}

// Called only on a SwingWorker thread. Never reuse a previous editor authorization.
JNIEXPORT jboolean JNICALL Java_JAuth_Keychain_authorizeEditor(JNIEnv *env, jclass cls) {
    @autoreleasepool {
        LAContext *context = [[LAContext alloc] init];
        if (![context canEvaluatePolicy:LAPolicyDeviceOwnerAuthentication error:NULL]) {
            fail(env);
            return JNI_FALSE;
        }
        dispatch_semaphore_t finished = dispatch_semaphore_create(0);
        __block BOOL granted = NO;
        [context evaluatePolicy:LAPolicyDeviceOwnerAuthentication
                localizedReason:@"Unlock the jAuthX account editor"
                          reply:^(BOOL success, NSError *error) {
            granted = success;
            dispatch_semaphore_signal(finished);
        }];
        long timedOut = dispatch_semaphore_wait(finished, dispatch_time(DISPATCH_TIME_NOW, 120 * NSEC_PER_SEC));
        [context invalidate];
        return !timedOut && granted ? JNI_TRUE : JNI_FALSE;
    }
}
JNIEXPORT jbyteArray JNICALL Java_JAuth_Keychain_readItem(JNIEnv *env, jclass cls) {
    @autoreleasepool {
        NSMutableDictionary *q = [query() mutableCopy];
        q[(__bridge id)kSecReturnData] = @YES;
        CFTypeRef result = NULL;
        OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)q, &result);
        if (status != errSecSuccess) { fail(env); return NULL; }
        NSData *data = CFBridgingRelease(result);
        jbyteArray out = (*env)->NewByteArray(env, (jsize)data.length);
        if (out) (*env)->SetByteArrayRegion(env,out,0,(jsize)data.length,data.bytes);
        return out;
    }
}
JNIEXPORT void JNICALL Java_JAuth_Keychain_writeItem(JNIEnv *env, jclass cls, jbyteArray input, jboolean create) {
    @autoreleasepool {
        jsize n = (*env)->GetArrayLength(env,input);
        NSMutableData *data = [NSMutableData dataWithLength:n];
        (*env)->GetByteArrayRegion(env,input,0,n,data.mutableBytes);
        if ((*env)->ExceptionCheck(env)) return;
        NSDictionary *changes = @{(__bridge id)kSecValueData: data};
        OSStatus status;
        if (create) {
            NSMutableDictionary *q = [query() mutableCopy];
            [q addEntriesFromDictionary:changes];
            status = SecItemAdd((__bridge CFDictionaryRef)q,NULL);
        } else {
            status = SecItemUpdate((__bridge CFDictionaryRef)query(),(__bridge CFDictionaryRef)changes);
        }
        if (create && status == errSecDuplicateItem) {
            (*env)->ThrowNew(env, (*env)->FindClass(env,"java/nio/file/FileAlreadyExistsException"), "Keychain item");
        } else if (status != errSecSuccess) fail(env);
    }
}
