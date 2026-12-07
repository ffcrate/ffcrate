#import <Foundation/Foundation.h>
#include <stdbool.h>

@interface FFHttpDownload : NSObject <NSURLSessionDataDelegate>
@property(nonatomic) FILE *file;
@property(nonatomic) uint64_t limit;
@property(nonatomic) uint64_t received;
@property(nonatomic) BOOL accepted;
@property(nonatomic) BOOL byteRange;
@property(nonatomic) uint16_t status;
@property(nonatomic, copy) NSString *contentRange;
@property(nonatomic, copy) NSString *etag;
@property(nonatomic, copy) NSString *failure;
@property(nonatomic, strong) dispatch_semaphore_t completed;
@end

@implementation FFHttpDownload
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request
    completionHandler:(void (^)(NSURLRequest *))completion {
    NSURL *url = request.URL;
    completion([url.scheme isEqualToString:@"https"] && !url.user && !url.password ? request : nil);
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task
    didReceiveResponse:(NSURLResponse *)response completionHandler:(void (^)(NSURLSessionResponseDisposition))completion {
    if (![response isKindOfClass:NSHTTPURLResponse.class] || ![response.URL.scheme isEqualToString:@"https"]) {
        self.failure = @"response was not HTTPS";
    } else if ([(NSHTTPURLResponse *)response statusCode] != 200
        && !(self.byteRange && [(NSHTTPURLResponse *)response statusCode] == 206)) {
        self.failure = [NSString stringWithFormat:@"HTTP %ld", (long)[(NSHTTPURLResponse *)response statusCode]];
    } else if (response.expectedContentLength > 0 && (uint64_t)response.expectedContentLength > self.limit) {
        self.failure = @"response exceeds the size limit";
    }
    if (self.byteRange && !self.failure) {
        NSHTTPURLResponse *http = (NSHTTPURLResponse *)response;
        self.status = (uint16_t)http.statusCode;
        self.contentRange = [http valueForHTTPHeaderField:@"Content-Range"];
        self.etag = [http valueForHTTPHeaderField:@"ETag"];
    }
    self.accepted = self.failure == nil;
    completion(self.accepted ? NSURLSessionResponseAllow : NSURLSessionResponseCancel);
}

uint16_t ff_http_range(const uint8_t *url, size_t urlLen, const uint8_t *path, size_t pathLen,
        const uint8_t *range, size_t rangeLen, const uint8_t *validator, size_t validatorLen,
        uint64_t limit, uint8_t *contentRange, uint8_t *etag, uint8_t *error) {
    @autoreleasepool {
        NSString *address = [[NSString alloc] initWithBytes:url length:urlLen encoding:NSUTF8StringEncoding];
        NSURL *remote = address ? [NSURL URLWithString:address] : nil;
        NSString *local = [[NSString alloc] initWithBytes:path length:pathLen encoding:NSUTF8StringEncoding];
        if (![remote.scheme isEqualToString:@"https"] || remote.user || remote.password || !local) {
            strlcpy((char *)error, "invalid HTTPS range source", 513); return 0;
        }
        FILE *file = fopen(local.fileSystemRepresentation, "wb");
        if (!file) { strlcpy((char *)error, "could not open staging file", 513); return 0; }
        FFHttpDownload *receiver = [FFHttpDownload new];
        receiver.byteRange = YES;
        receiver.file = file;
        receiver.limit = limit;
        receiver.completed = dispatch_semaphore_create(0);
        NSURLSessionConfiguration *config = NSURLSessionConfiguration.ephemeralSessionConfiguration;
        config.URLCache = nil;
        config.URLCredentialStorage = nil;
        config.HTTPShouldSetCookies = NO;
        config.timeoutIntervalForRequest = 15;
        config.timeoutIntervalForResource = 120;
        NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:remote];
        [request setValue:@"identity" forHTTPHeaderField:@"Accept-Encoding"];
        [request setValue:[[NSString alloc] initWithBytes:range length:rangeLen encoding:NSUTF8StringEncoding]
                  forHTTPHeaderField:@"Range"];
        if (validatorLen) [request setValue:[[NSString alloc] initWithBytes:validator length:validatorLen encoding:NSUTF8StringEncoding]
                  forHTTPHeaderField:@"If-Range"];
        NSURLSession *session = [NSURLSession sessionWithConfiguration:config delegate:receiver delegateQueue:nil];
        [[session dataTaskWithRequest:request] resume];
        dispatch_semaphore_wait(receiver.completed, DISPATCH_TIME_FOREVER);
        [session finishTasksAndInvalidate];
        bool saved = fclose(file) == 0;
        if (!saved || !receiver.accepted || receiver.failure) {
            strlcpy((char *)error, (receiver.failure ?: @"could not save range response").UTF8String, 513);
            return 0;
        }
        strlcpy((char *)contentRange, receiver.contentRange.UTF8String ?: "", 513);
        strlcpy((char *)etag, receiver.etag.UTF8String ?: "", 513);
        return receiver.status;
    }
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveData:(NSData *)data {
    if (data.length > self.limit - self.received) {
        self.failure = @"response exceeds the size limit";
        [task cancel];
    } else if (fwrite(data.bytes, 1, data.length, self.file) != data.length) {
        self.failure = @"could not write the staged download";
        [task cancel];
    } else {
        self.received += data.length;
    }
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    if (!self.failure) self.failure = error.localizedDescription;
    dispatch_semaphore_signal(self.completed);
}
@end

bool ff_http_get(const uint8_t *url, size_t urlLen, const uint8_t *path, size_t pathLen,
    uint64_t limit, bool quick, uint8_t *error, size_t errorLen) {
    @autoreleasepool {
        NSString *address = [[NSString alloc] initWithBytes:url length:urlLen encoding:NSUTF8StringEncoding];
        NSURL *remote = address ? [NSURL URLWithString:address] : nil;
        NSString *local = [[NSString alloc] initWithBytes:path length:pathLen encoding:NSUTF8StringEncoding];
        if (![remote.scheme isEqualToString:@"https"] || remote.user || remote.password || !local) {
            strlcpy((char *)error, "invalid HTTPS download URL or staging path", errorLen);
            return false;
        }
        FILE *file = fopen(local.fileSystemRepresentation, "wb");
        if (!file) {
            strlcpy((char *)error, "could not open staging file", errorLen);
            return false;
        }
        FFHttpDownload *receiver = [FFHttpDownload new];
        receiver.file = file;
        receiver.limit = limit;
        receiver.completed = dispatch_semaphore_create(0);
        NSURLSessionConfiguration *config = NSURLSessionConfiguration.ephemeralSessionConfiguration;
        config.URLCache = nil;
        config.URLCredentialStorage = nil;
        config.HTTPShouldSetCookies = NO;
        config.requestCachePolicy = NSURLRequestReloadIgnoringLocalCacheData;
        config.timeoutIntervalForRequest = quick ? 6 : 30;
        config.timeoutIntervalForResource = quick ? 10 : 600;
        NSURLSession *session = [NSURLSession sessionWithConfiguration:config delegate:receiver delegateQueue:nil];
        [[session dataTaskWithURL:remote] resume];
        dispatch_semaphore_wait(receiver.completed, DISPATCH_TIME_FOREVER);
        [session finishTasksAndInvalidate];
        bool saved = fclose(file) == 0;
        if (!saved || !receiver.accepted || receiver.failure) {
            NSString *reason = receiver.failure ?: @"could not complete staged download";
            strlcpy((char *)error, reason.UTF8String, errorLen);
            return false;
        }
        return true;
    }
}

@interface FFHttpTus : NSObject <NSURLSessionDataDelegate>
@property(nonatomic, strong) NSHTTPURLResponse *response;
@property(nonatomic, strong) dispatch_semaphore_t completed;
@property(nonatomic, copy) NSString *failure;
@end
@implementation FFHttpTus
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request
    completionHandler:(void (^)(NSURLRequest *))completion { completion(nil); }
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveResponse:(NSURLResponse *)response
    completionHandler:(void (^)(NSURLSessionResponseDisposition))completion {
    if ([response isKindOfClass:NSHTTPURLResponse.class]) self.response = (NSHTTPURLResponse *)response;
    completion(NSURLSessionResponseCancel);
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    self.failure = error.localizedDescription;
    dispatch_semaphore_signal(self.completed);
}
@end

uint16_t ff_http_tus(const uint8_t *url, size_t urlLen, bool patch, uint64_t at, const uint8_t *body, size_t size,
                    uint8_t *version, uint8_t *offset, uint8_t *length, uint8_t *error) {
    @autoreleasepool {
        NSString *address = [[NSString alloc] initWithBytes:url length:urlLen encoding:NSUTF8StringEncoding];
        NSURL *remote = address ? [NSURL URLWithString:address] : nil;
        if (![remote.scheme isEqual:@"https"] || !remote.host.length || remote.user || remote.password) {
            strlcpy((char *)error, "invalid tus URL", 513); return 0;
        }
        NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:remote];
        request.HTTPMethod = patch ? @"PATCH" : @"HEAD";
        [request setValue:@"1.0.0" forHTTPHeaderField:@"Tus-Resumable"];
        if (patch) {
            [request setValue:@"application/offset+octet-stream" forHTTPHeaderField:@"Content-Type"];
            [request setValue:[@(at) stringValue] forHTTPHeaderField:@"Upload-Offset"];
            request.HTTPBody = [NSData dataWithBytes:body length:size];
        }
        FFHttpTus *receiver = [FFHttpTus new];
        receiver.completed = dispatch_semaphore_create(0);
        NSURLSessionConfiguration *config = NSURLSessionConfiguration.ephemeralSessionConfiguration;
        config.HTTPShouldSetCookies = NO;
        config.URLCredentialStorage = nil;
        config.timeoutIntervalForRequest = 20;
        config.timeoutIntervalForResource = 90;
        NSURLSession *session = [NSURLSession sessionWithConfiguration:config delegate:receiver delegateQueue:nil];
        [[session dataTaskWithRequest:request] resume];
        dispatch_semaphore_wait(receiver.completed, DISPATCH_TIME_FOREVER);
        [session finishTasksAndInvalidate];
        if (!receiver.response) {
            strlcpy((char *)error, (receiver.failure ?: @"invalid tus response").UTF8String, 513); return 0;
        }
        NSHTTPURLResponse *response = receiver.response;
        strlcpy((char *)version, [response valueForHTTPHeaderField:@"Tus-Resumable"].UTF8String ?: "", 513);
        strlcpy((char *)offset, [response valueForHTTPHeaderField:@"Upload-Offset"].UTF8String ?: "", 513);
        strlcpy((char *)length, [response valueForHTTPHeaderField:@"Upload-Length"].UTF8String ?: "", 513);
        return (uint16_t)response.statusCode;
    }
}
