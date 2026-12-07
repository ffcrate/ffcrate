#import <Foundation/Foundation.h>
#import <LocalAuthentication/LocalAuthentication.h>
#import <Security/Security.h>
#include <TargetConditionals.h>

typedef struct { const uint8_t *ptr; size_t len; } FFBytes;

static NSString *text(FFBytes bytes) {
    return [[NSString alloc] initWithBytes:bytes.ptr length:bytes.len encoding:NSUTF8StringEncoding];
}

static NSMutableDictionary *query(FFBytes service, FFBytes key, uint8_t protection) {
    NSMutableDictionary *query = [@{
        (__bridge id)kSecClass: (__bridge id)kSecClassGenericPassword,
        (__bridge id)kSecAttrService: text(service),
        (__bridge id)kSecAttrAccount: text(key),
    } mutableCopy];
#if TARGET_OS_OSX
    if (protection) query[(__bridge id)kSecUseDataProtectionKeychain] = @YES;
#endif
    return query;
}

int32_t ff_secret_set(FFBytes service, FFBytes key, uint8_t protection, FFBytes value) {
    @autoreleasepool {
        NSMutableDictionary *lookup = query(service, key, protection);
        NSMutableDictionary *record = [lookup mutableCopy];
        NSData *data = [NSData dataWithBytes:value.ptr length:value.len];
        record[(__bridge id)kSecValueData] = data;
        if (protection) {
            SecAccessControlCreateFlags flags = protection == 2
                ? kSecAccessControlBiometryCurrentSet : kSecAccessControlUserPresence;
            SecAccessControlRef access = SecAccessControlCreateWithFlags(NULL,
                kSecAttrAccessibleWhenUnlockedThisDeviceOnly, flags, NULL);
            if (!access) return errSecUnimplemented;
            record[(__bridge id)kSecAttrAccessControl] = CFBridgingRelease(access);
        }
#if !TARGET_OS_OSX
        else {
            record[(__bridge id)kSecAttrAccessible] = (__bridge id)kSecAttrAccessibleWhenUnlockedThisDeviceOnly;
        }
#endif
        OSStatus code = SecItemAdd((__bridge CFDictionaryRef)record, NULL);
        if (code != errSecDuplicateItem) return code;
        NSDictionary *update = @{(__bridge id)kSecValueData: data};
        return SecItemUpdate((__bridge CFDictionaryRef)lookup, (__bridge CFDictionaryRef)update);
    }
}

int32_t ff_secret_get(FFBytes service, FFBytes key, uint8_t protection, FFBytes reason, uint8_t *out, size_t *len) {
    @autoreleasepool {
        NSMutableDictionary *attributes = query(service, key, protection);
        attributes[(__bridge id)kSecMatchLimit] = (__bridge id)kSecMatchLimitOne;
        attributes[(__bridge id)kSecReturnData] = @YES;
        if (protection) {
            LAContext *context = [LAContext new];
            if (reason.len) context.localizedReason = text(reason);
            attributes[(__bridge id)kSecUseAuthenticationContext] = context;
        }
        CFTypeRef raw = NULL;
        OSStatus code = SecItemCopyMatching((__bridge CFDictionaryRef)attributes, &raw);
        if (code != errSecSuccess) return code;
        NSData *data = CFBridgingRelease(raw);
        if (data.length > *len) return errSecDataTooLarge;
        if (data.length) memcpy(out, data.bytes, data.length);
        *len = data.length;
        return errSecSuccess;
    }
}

int32_t ff_secret_remove(FFBytes service, FFBytes key, uint8_t protection) {
    @autoreleasepool {
        return SecItemDelete((__bridge CFDictionaryRef)query(service, key, protection));
    }
}

#ifdef FFCRATE_LOCAL_AUTH
static LAPolicy local_policy(bool biometric) {
    return biometric ? LAPolicyDeviceOwnerAuthenticationWithBiometrics : LAPolicyDeviceOwnerAuthentication;
}

int32_t ff_auth_available(uint8_t policy, int32_t *method) {
    @autoreleasepool {
        LAContext *context = [LAContext new];
        NSError *error = nil;
        if (![context canEvaluatePolicy:local_policy(policy != 0) error:&error]) return (int32_t)error.code;
        if (policy == 2 && context.biometryType != LABiometryTypeTouchID) return -6;
        *method = (int32_t)context.biometryType;
        return 0;
    }
}

void ff_auth_prompt(const uint8_t *bytes, size_t len, uint8_t policy, void *context,
                    void (*result)(void *, int32_t)) {
    @autoreleasepool {
        NSString *reason = text((FFBytes){ bytes, len });
        LAContext *auth = [LAContext new];
        NSError *error = nil;
        LAPolicy mode = local_policy(policy != 0);
        if (![auth canEvaluatePolicy:mode error:&error]) {
            result(context, (int32_t)error.code);
            return;
        }
        if (policy == 2 && auth.biometryType != LABiometryTypeTouchID) {
            result(context, -6);
            return;
        }
        if (policy != 0) auth.localizedFallbackTitle = @"";
        [auth evaluatePolicy:mode localizedReason:reason reply:^(BOOL success, NSError *failure) {
            result(context, success ? 0 : (int32_t)(failure ? failure.code : -1));
            (void)auth;
        }];
    }
}
#endif
