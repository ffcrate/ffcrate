#import <Foundation/Foundation.h>
#import <Security/Security.h>
#include <CommonCrypto/CommonDigest.h>
#include <errno.h>
#include <stdbool.h>
#include <unistd.h>

bool ff_ota_sha256(int file, uint8_t *output) {
    CC_SHA256_CTX state;
    CC_SHA256_Init(&state);
    uint8_t bytes[32768];
    for (;;) {
        ssize_t received = read(file, bytes, sizeof bytes);
        if (received == 0) break;
        if (received < 0) {
            if (errno == EINTR) continue;
            return false;
        }
        CC_SHA256_Update(&state, bytes, (CC_LONG)received);
    }
    return CC_SHA256_Final(output, &state) == 1;
}

bool ff_ota_verify(const uint8_t *key, size_t keyLen, const uint8_t *message, size_t messageLen,
    const uint8_t *signature, size_t signatureLen) {
    @autoreleasepool {
        NSDictionary *attributes = @{
            (__bridge id)kSecAttrKeyType:(__bridge id)kSecAttrKeyTypeRSA,
            (__bridge id)kSecAttrKeyClass:(__bridge id)kSecAttrKeyClassPublic,
        };
        SecKeyRef publicKey = SecKeyCreateWithData((__bridge CFDataRef)[NSData dataWithBytes:key length:keyLen],
            (__bridge CFDictionaryRef)attributes, NULL);
        if (!publicKey) return false;
        bool valid = SecKeyVerifySignature(publicKey, kSecKeyAlgorithmRSASignatureMessagePKCS1v15SHA256,
            (__bridge CFDataRef)[NSData dataWithBytes:message length:messageLen],
            (__bridge CFDataRef)[NSData dataWithBytes:signature length:signatureLen], NULL);
        CFRelease(publicKey);
        return valid;
    }
}
