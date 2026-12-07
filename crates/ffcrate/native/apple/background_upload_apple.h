// The OS owns the current tus PATCH. Each completed task can schedule its successor
// on the serial session delegate queue, including after an iOS background wake.
@interface FFBackgroundUploader : NSObject <NSURLSessionDataDelegate>
@end

static NSURLSession *ffUploadSession;
static NSOperationQueue *ffUploadQueue;
static void (^ffUploadCompletion)(void);

static NSString *FFUploadIdentifier(void) {
    return [(NSBundle.mainBundle.bundleIdentifier ?: @"dev.ffcrate") stringByAppendingString:@".ffcrate.uploads"];
}

static NSURL *FFUploadFile(NSString *token, NSString *extension) {
    if (!FFBackgroundToken(token)) return nil;
    NSURL *directory = [NSFileManager.defaultManager URLForDirectory:NSApplicationSupportDirectory inDomain:NSUserDomainMask
                                                  appropriateForURL:nil create:YES error:nil];
    directory = [directory URLByAppendingPathComponent:FFUploadIdentifier() isDirectory:YES];
    if (!directory || ![NSFileManager.defaultManager createDirectoryAtURL:directory withIntermediateDirectories:YES attributes:nil error:nil]) return nil;
    [directory setResourceValue:@YES forKey:NSURLIsExcludedFromBackupKey error:nil];
    return [directory URLByAppendingPathComponent:[token stringByAppendingPathExtension:extension]];
}

static NSMutableDictionary *FFUploadRead(NSString *token) {
    NSURL *file = FFUploadFile(token, @"plist");
    return file ? [[NSDictionary dictionaryWithContentsOfURL:file] mutableCopy] : nil;
}

static BOOL FFUploadSave(NSString *token, NSDictionary *job) {
    NSURL *file = FFUploadFile(token, @"plist");
    return file && [job writeToURL:file atomically:YES];
}

static void FFUploadReport(NSMutableDictionary *job, NSString *token, NSString *message) {
    job[@"state"] = @"failed";
    job[@"error"] = message ?: @"Background upload failed";
    FFUploadSave(token, job);
}

static NSURLSession *FFUploadSession(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        NSURLSessionConfiguration *configuration = [NSURLSessionConfiguration backgroundSessionConfigurationWithIdentifier:FFUploadIdentifier()];
        configuration.discretionary = NO;
        configuration.HTTPCookieStorage = nil;
        configuration.URLCredentialStorage = nil;
        configuration.HTTPShouldSetCookies = NO;
        configuration.timeoutIntervalForResource = 36 * 3600;
#if !TARGET_OS_OSX
        configuration.sessionSendsLaunchEvents = YES;
#endif
        ffUploadQueue = [NSOperationQueue new];
        ffUploadQueue.name = @"dev.ffcrate.background-uploads";
        ffUploadQueue.maxConcurrentOperationCount = 1;
        ffUploadSession = [NSURLSession sessionWithConfiguration:configuration delegate:[FFBackgroundUploader new] delegateQueue:ffUploadQueue];
    });
    return ffUploadSession;
}

bool ff_apple_background_upload_events(NSString *identifier, void (^completion)(void)) {
    if (![identifier isEqual:FFUploadIdentifier()]) return false;
    @synchronized (FFBackgroundUploader.class) {
        void (^previous)(void) = ffUploadCompletion;
        if (previous) ffUploadCompletion = ^{ previous(); completion(); };
        else ffUploadCompletion = completion;
    }
    FFUploadSession();
    return true;
}

static BOOL FFUploadNumber(NSString *text, uint64_t *value) {
    if (!text.length || text.length > 20 || [text rangeOfCharacterFromSet:
        [NSCharacterSet characterSetWithCharactersInString:@"0123456789"].invertedSet].location != NSNotFound) return NO;
    NSScanner *scanner = [NSScanner scannerWithString:text];
    unsigned long long parsed = 0;
    if (![scanner scanUnsignedLongLong:&parsed] || !scanner.isAtEnd) return NO;
    *value = parsed;
    return YES;
}

static BOOL FFUploadSchedule(NSMutableDictionary *job, NSString *token) {
    uint64_t offset = [job[@"offset"] unsignedLongLongValue];
    uint64_t total = [job[@"total"] unsignedLongLongValue];
    if (offset > total) return NO;
    if (offset == total) {
        job[@"state"] = @"complete";
        return FFUploadSave(token, job);
    }

    NSUInteger count = (NSUInteger)MIN([job[@"chunk"] unsignedLongLongValue], total - offset);
    NSURL *part = FFUploadFile(token, @"patch");
    NSFileHandle *handle = [NSFileHandle fileHandleForReadingFromURL:[NSURL fileURLWithPath:job[@"stage"]] error:nil];
    if (!part || !handle || !count || ![handle seekToOffset:offset error:nil]) return NO;
    NSData *data = [handle readDataUpToLength:count error:nil];
    [handle closeFile];
    if (data.length != count || ![data writeToURL:part options:NSDataWritingAtomic error:nil]) return NO;

    NSString *revision = NSUUID.UUID.UUIDString;
    job[@"task"] = revision;
    job[@"expected"] = @(offset + count);
    job[@"state"] = @"pending";
    if (!FFUploadSave(token, job)) return NO;

    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:[NSURL URLWithString:job[@"url"]]];
    request.HTTPMethod = @"PATCH";
    [request setValue:@"1.0.0" forHTTPHeaderField:@"Tus-Resumable"];
    [request setValue:@"application/offset+octet-stream" forHTTPHeaderField:@"Content-Type"];
    [request setValue:FFUInt(offset) forHTTPHeaderField:@"Upload-Offset"];
    NSURLSessionUploadTask *task = [FFUploadSession() uploadTaskWithRequest:request fromFile:part];
    task.taskDescription = [NSString stringWithFormat:@"%@:%@", token, revision];
    [task resume];
    return YES;
}

@implementation FFBackgroundUploader
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    NSArray *fields = [task.taskDescription componentsSeparatedByString:@":"];
    if (fields.count != 2) return;
    NSString *token = fields[0];
    NSMutableDictionary *job = FFUploadRead(token);
    if (!job || ![job[@"task"] isEqual:fields[1]]) return;
    NSURL *file = FFUploadFile(token, @"patch");
    if (file) [NSFileManager.defaultManager removeItemAtURL:file error:nil];
    NSHTTPURLResponse *http = [task.response isKindOfClass:NSHTTPURLResponse.class] ? (NSHTTPURLResponse *)task.response : nil;
    uint64_t received = 0;
    if (error || http.statusCode != 204 || ![[http valueForHTTPHeaderField:@"Tus-Resumable"] isEqual:@"1.0.0"] ||
        !FFUploadNumber([http valueForHTTPHeaderField:@"Upload-Offset"], &received) || received != [job[@"expected"] unsignedLongLongValue]) {
        FFUploadReport(job, token, error.localizedDescription ?: @"Server did not confirm the background upload offset");
        return;
    }
    job[@"offset"] = @(received);
    [job removeObjectForKey:@"task"];
    if (received == [job[@"total"] unsignedLongLongValue]) {
        job[@"state"] = @"complete";
        FFUploadSave(token, job);
    } else if ([job[@"state"] isEqual:@"paused"]) {
        FFUploadSave(token, job);
    } else if (!FFUploadSchedule(job, token)) FFUploadReport(job, token, @"Could not stage the next upload segment");
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task willPerformHTTPRedirection:(NSHTTPURLResponse *)response
    newRequest:(NSURLRequest *)request completionHandler:(void (^)(NSURLRequest *))completion {
    completion(nil);
}
- (void)URLSessionDidFinishEventsForBackgroundURLSession:(NSURLSession *)session {
    void (^completion)(void);
    @synchronized (FFBackgroundUploader.class) {
        completion = ffUploadCompletion;
        ffUploadCompletion = nil;
    }
    if (completion) dispatch_async(dispatch_get_main_queue(), completion);
}
@end

static void FFUploadRespond(NSMutableDictionary *job, FFSystemReply reply) {
    if (!job) reply(@"ready", @[@"missing"]);
    else if ([job[@"state"] isEqual:@"failed"]) reply(@"ready", @[@"failed", [job[@"offset"] stringValue], job[@"error"] ?: @"Background upload failed"]);
    else if ([job[@"state"] isEqual:@"complete"]) reply(@"ready", @[@"complete"]);
    else reply(@"ready", @[@"pending", [job[@"offset"] stringValue]]);
}

static void FFUploadCommand(NSArray<NSString *> *parts, FFSystemReply reply) {
    NSString *verb = FFField(parts, 0), *token = FFField(parts, 1), *source = FFField(parts, 2), *stage = FFField(parts, 3);
    NSURL *url = [NSURL URLWithString:source];
    uint64_t total = 0, offset = 0, chunk = 0;
    if (!FFBackgroundToken(token) || ![url.scheme isEqual:@"https"] || !url.host.length || url.user || url.password || url.fragment ||
        ![stage hasPrefix:@"/"] || !FFUploadNumber(FFField(parts, 4), &total) || !FFUploadNumber(FFField(parts, 5), &offset) ||
        !FFUploadNumber(FFField(parts, 6), &chunk) || chunk < 1 || chunk > 8 * 1024 * 1024 || offset > total) {
        FFFailed(reply, @"Invalid background upload");
        return;
    }
    NSURLSession *session = FFUploadSession();
    [session getAllTasksWithCompletionHandler:^(NSArray<__kindof NSURLSessionTask *> *tasks) {
        [ffUploadQueue addOperationWithBlock:^{
            NSMutableDictionary *job = FFUploadRead(token);
            NSString *identifier = job[@"task"] ? [NSString stringWithFormat:@"%@:%@", token, job[@"task"]] : nil;
            NSURLSessionTask *active = nil;
            for (NSURLSessionTask *task in tasks) if ([task.taskDescription isEqual:identifier]) active = task;
            if ([verb isEqual:@"inspect"]) { FFUploadRespond(job, reply); return; }
            if ([verb isEqual:@"cancel"]) {
                for (NSString *extension in @[@"plist", @"patch"]) {
                    NSURL *file = FFUploadFile(token, extension);
                    if (file) [NSFileManager.defaultManager removeItemAtURL:file error:nil];
                }
                [active cancel];
                reply(@"ready", @[@"missing"]);
                return;
            }
            if ([verb isEqual:@"pause"]) {
                if ([job[@"state"] isEqual:@"pending"]) {
                    job[@"state"] = @"paused";
                    if (!FFUploadSave(token, job)) { FFFailed(reply, @"Could not save pause checkpoint"); return; }
                    [active suspend];
                }
                FFUploadRespond(job, reply); return;
            }
            if (![verb isEqual:@"ensure"]) { FFFailed(reply, @"Unknown background upload command"); return; }
            if ([job[@"state"] isEqual:@"complete"]) { FFUploadRespond(job, reply); return; }
            if (active && active.state != NSURLSessionTaskStateCompleted && active.state != NSURLSessionTaskStateCanceling) {
                job[@"state"] = @"pending";
                if (!FFUploadSave(token, job)) { FFFailed(reply, @"Could not write background upload checkpoint"); return; }
                if (active.state == NSURLSessionTaskStateSuspended) [active resume];
                FFUploadRespond(job, reply);
                return;
            }
            // Reconcile any ambiguous response with the server before resending bytes.
            NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url cachePolicy:NSURLRequestReloadIgnoringLocalCacheData timeoutInterval:12];
            request.HTTPMethod = @"HEAD";
            [request setValue:@"1.0.0" forHTTPHeaderField:@"Tus-Resumable"];
            NSURLSessionConfiguration *config = NSURLSessionConfiguration.ephemeralSessionConfiguration;
            config.HTTPShouldSetCookies = NO;
            config.HTTPCookieStorage = nil;
            config.URLCredentialStorage = nil;
            NSURLSession *head = [NSURLSession sessionWithConfiguration:config delegate:[FFBackgroundUploader new] delegateQueue:ffUploadQueue];
            [[head dataTaskWithRequest:request completionHandler:^(NSData *data, NSURLResponse *response, NSError *error) {
                [head finishTasksAndInvalidate];
                NSHTTPURLResponse *http = [response isKindOfClass:NSHTTPURLResponse.class] ? (NSHTTPURLResponse *)response : nil;
                uint64_t confirmed = 0, length = 0;
                if (error || !(http.statusCode == 200 || http.statusCode == 204) ||
                    ![[http valueForHTTPHeaderField:@"Tus-Resumable"] isEqual:@"1.0.0"] ||
                    !FFUploadNumber([http valueForHTTPHeaderField:@"Upload-Offset"], &confirmed) ||
                    !FFUploadNumber([http valueForHTTPHeaderField:@"Upload-Length"], &length) ||
                    confirmed < MAX(offset, [job[@"offset"] unsignedLongLongValue]) || confirmed > total || length != total) {
                    FFFailed(reply, error.localizedDescription ?: @"Invalid background upload HEAD response");
                    return;
                }
                NSMutableDictionary *next = [@{@"offset": @(confirmed), @"total": @(total), @"chunk": @(chunk),
                    @"stage": stage, @"url": source, @"state": @"pending"} mutableCopy];
                if (!FFUploadSchedule(next, token)) FFFailed(reply, @"Could not start background upload");
                else FFUploadRespond(next, reply);
            }] resume];
        }];
    }];
}

bool ff_apple_background_upload(const uint8_t *input, size_t length, void *target,
                               void (*receive)(void *, const uint8_t *, size_t)) {
    @autoreleasepool {
        NSString *packet = [[NSString alloc] initWithBytes:input length:length encoding:NSUTF8StringEncoding];
        NSArray<NSString *> *fields = packet ? FFDecodeSystem(packet) : nil;
        if (!fields) return false;
        dispatch_semaphore_t ready = dispatch_semaphore_create(0);
        __block NSData *answer;
        FFUploadCommand(fields, ^(NSString *status, NSArray<NSString *> *values) {
            answer = FFSystemPacket(status, values);
            dispatch_semaphore_signal(ready);
        });
        if (dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 20 * NSEC_PER_SEC))) return false;
        receive(target, answer.bytes, answer.length);
        return true;
    }
}
