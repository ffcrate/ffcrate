#import <Foundation/Foundation.h>
#import <UserNotifications/UserNotifications.h>

static const NSUInteger FFAttachmentLimit = 8 * 1024 * 1024;

@interface FFCrateNotificationService : UNNotificationServiceExtension <NSURLSessionDataDelegate>
@property(nonatomic, copy) void (^handler)(UNNotificationContent *);
@property(nonatomic) UNMutableNotificationContent *content;
@property(nonatomic) NSURLSession *session;
@property(nonatomic) NSMutableData *bytes;
@property(nonatomic) NSString *suffix;
@end

@implementation FFCrateNotificationService

- (void)didReceiveNotificationRequest:(UNNotificationRequest *)request withContentHandler:(void (^)(UNNotificationContent *))handler {
    self.handler = handler;
    self.content = request.content.mutableCopy;
    NSString *source = self.content.userInfo[@"ffcrate_attachment"];
    NSURLComponents *parts = [source isKindOfClass:NSString.class] && source.length <= 2048 ? [NSURLComponents componentsWithString:source] : nil;
    NSArray *hosts = [NSBundle.mainBundle objectForInfoDictionaryKey:@"FFCrateNotificationAttachmentHosts"];
    if (![parts.scheme.lowercaseString isEqualToString:@"https"] || !parts.host.length || parts.user || parts.password || parts.fragment
        || ![hosts isKindOfClass:NSArray.class] || ![hosts containsObject:parts.host.lowercaseString]) {
        [self finish];
        return;
    }
    self.bytes = [NSMutableData data];
    NSURLSessionConfiguration *configuration = NSURLSessionConfiguration.ephemeralSessionConfiguration;
    configuration.timeoutIntervalForRequest = 8;
    configuration.timeoutIntervalForResource = 10;
    configuration.HTTPCookieStorage = nil;
    configuration.URLCredentialStorage = nil;
    NSOperationQueue *queue = [NSOperationQueue new];
    queue.maxConcurrentOperationCount = 1;
    self.session = [NSURLSession sessionWithConfiguration:configuration delegate:self delegateQueue:queue];
    [[self.session dataTaskWithURL:parts.URL] resume];
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request
    completionHandler:(void (^)(NSURLRequest *))completion {
    completion(nil);
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveResponse:(NSURLResponse *)response
    completionHandler:(void (^)(NSURLSessionResponseDisposition))completion {
    NSDictionary *formats = @{@"image/jpeg": @"jpg", @"image/png": @"png", @"image/gif": @"gif",
        @"audio/mpeg": @"mp3", @"audio/wav": @"wav", @"video/mp4": @"mp4"};
    NSHTTPURLResponse *http = [response isKindOfClass:NSHTTPURLResponse.class] ? (NSHTTPURLResponse *)response : nil;
    self.suffix = formats[response.MIMEType.lowercaseString ?: @""];
    if (http.statusCode != 200 || !self.suffix || response.expectedContentLength > (int64_t)FFAttachmentLimit) {
        completion(NSURLSessionResponseCancel);
        return;
    }
    completion(NSURLSessionResponseAllow);
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveData:(NSData *)data {
    if (data.length > FFAttachmentLimit - self.bytes.length) [task cancel];
    else [self.bytes appendData:data];
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    if (!error && self.suffix && self.bytes.length) {
        NSString *name = [NSUUID.UUID.UUIDString stringByAppendingPathExtension:self.suffix];
        NSURL *file = [NSURL fileURLWithPath:[NSTemporaryDirectory() stringByAppendingPathComponent:name]];
        if ([self.bytes writeToURL:file options:NSDataWritingAtomic error:nil]) {
            UNNotificationAttachment *attachment = [UNNotificationAttachment attachmentWithIdentifier:@"ffcrate.remote"
                URL:file options:nil error:nil];
            if (attachment) {
                @synchronized (self) {
                    if (self.handler) self.content.attachments = @[attachment];
                }
            } else [NSFileManager.defaultManager removeItemAtURL:file error:nil];
        }
    }
    [self finish];
}

- (void)serviceExtensionTimeWillExpire { [self finish]; }

- (void)finish {
    void (^handler)(UNNotificationContent *);
    UNNotificationContent *content;
    @synchronized (self) {
        handler = self.handler;
        self.handler = nil;
        content = self.content.copy;
    }
    if (handler) handler(content);
    [self.session invalidateAndCancel];
}

@end
