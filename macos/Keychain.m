#import <Foundation/Foundation.h>
#import <Security/Security.h>
#import <LocalAuthentication/LocalAuthentication.h>
#include <jni.h>

static NSString *stringFromJava(JNIEnv *env, jstring value) {
    if (!value) return nil;
    jsize n = (*env)->GetStringLength(env,value);
    const jchar *chars = (*env)->GetStringChars(env,value,NULL);
    if (!chars) return nil;
    NSString *s = [NSString stringWithCharacters:chars length:n];
    (*env)->ReleaseStringChars(env,value,chars);
    return s;
}

static NSDictionary *query(JNIEnv *env, jstring service, jstring account) {
    NSString *s = stringFromJava(env,service);
    NSString *a = stringFromJava(env,account);
    if (!s.length || !a.length) return nil;
    return @{(__bridge id)kSecClass: (__bridge id)kSecClassGenericPassword,
             (__bridge id)kSecAttrService: s,
             (__bridge id)kSecAttrAccount: a,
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
JNIEXPORT jbyteArray JNICALL Java_JAuth_Keychain_readItem(JNIEnv *env, jclass cls, jstring service, jstring account) {
    @autoreleasepool {
        NSMutableDictionary *q = [query(env,service,account) mutableCopy];
        if (!q) { fail(env); return NULL; }
        q[(__bridge id)kSecReturnData] = @YES;
        CFTypeRef result = NULL;
        OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)q, &result);
        if (status == errSecItemNotFound) return NULL;
        if (status != errSecSuccess) { fail(env); return NULL; }
        NSData *data = CFBridgingRelease(result);
        jbyteArray out = (*env)->NewByteArray(env, (jsize)data.length);
        if (out) (*env)->SetByteArrayRegion(env,out,0,(jsize)data.length,data.bytes);
        return out;
    }
}
JNIEXPORT void JNICALL Java_JAuth_Keychain_writeItem(JNIEnv *env, jclass cls, jstring service, jstring account, jbyteArray input, jboolean create) {
    @autoreleasepool {
        NSDictionary *item = query(env,service,account);
        if (!item) { fail(env); return; }
        jsize n = (*env)->GetArrayLength(env,input);
        NSMutableData *data = [NSMutableData dataWithLength:n];
        (*env)->GetByteArrayRegion(env,input,0,n,data.mutableBytes);
        if ((*env)->ExceptionCheck(env)) return;
        NSDictionary *changes = @{(__bridge id)kSecValueData: data};
        OSStatus status;
        if (create) {
            NSMutableDictionary *q = [item mutableCopy];
            q[(__bridge id)kSecAttrLabel] = [NSString stringWithFormat:@"jAuthX — %@",
                    item[(__bridge id)kSecAttrAccount]];
            [q addEntriesFromDictionary:changes];
            status = SecItemAdd((__bridge CFDictionaryRef)q,NULL);
        } else {
            status = SecItemUpdate((__bridge CFDictionaryRef)item,(__bridge CFDictionaryRef)changes);
        }
        if (create && status == errSecDuplicateItem) {
            (*env)->ThrowNew(env, (*env)->FindClass(env,"java/nio/file/FileAlreadyExistsException"), "Keychain item");
        } else if (status != errSecSuccess) fail(env);
    }
}

JNIEXPORT void JNICALL Java_JAuth_Keychain_deleteItem(JNIEnv *env, jclass cls, jstring service, jstring account) {
    @autoreleasepool {
        NSMutableDictionary *q = [query(env,service,account) mutableCopy];
        if (!q) { fail(env); return; }
        q[(__bridge id)kSecMatchLimit] = (__bridge id)kSecMatchLimitOne;
        OSStatus status = SecItemDelete((__bridge CFDictionaryRef)q);
        if (status != errSecSuccess && status != errSecItemNotFound) fail(env);
    }
}
