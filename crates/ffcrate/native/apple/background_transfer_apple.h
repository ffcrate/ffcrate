// Downloads are owned by the system's background URLSession process.
@interface FFBackgroundDownloads : NSObject <NSURLSessionDownloadDelegate>
@end

static NSURLSession *ffBackgroundSession;
static NSOperationQueue *ffBackgroundEvents;
static void (^ffBackgroundCompletion)(void);

static NSString *FFBackgroundIdentifier(void) {
    return [(NSBundle.mainBundle.bundleIdentifier ?: @"dev.ffcrate") stringByAppendingString:@".ffcrate.downloads"];
}

static BOOL FFBackgroundToken(NSString *token) {
    return token.length == 64 && [token rangeOfCharacterFromSet:
        [NSCharacterSet characterSetWithCharactersInString:@"0123456789abcdef"].invertedSet].location == NSNotFound;
}

static NSURL *FFBackgroundFile(NSString *token, NSString *extension, NSError **error) {
    if (!FFBackgroundToken(token)) return nil;
    NSFileManager *files = NSFileManager.defaultManager;
    NSURL *support = [files URLForDirectory:NSApplicationSupportDirectory inDomain:NSUserDomainMask
                              appropriateForURL:nil create:YES error:error];
    if (!support) return nil;
    NSURL *root = [support URLByAppendingPathComponent:FFBackgroundIdentifier() isDirectory:YES];
    if (![files createDirectoryAtURL:root withIntermediateDirectories:YES attributes:nil error:error]) return nil;
    [root setResourceValue:@YES forKey:NSURLIsExcludedFromBackupKey error:nil];
    return [root URLByAppendingPathComponent:[token stringByAppendingPathExtension:extension]];
}

static NSArray<NSString *> *FFBackgroundTaskFields(NSURLSessionTask *task) {
    NSArray<NSString *> *fields = [task.taskDescription componentsSeparatedByString:@":"];
    if (fields.count != 2 || !FFBackgroundToken(fields[0]) || fields[1].longLongValue <= 0) return nil;
    return fields;
}

static void FFBackgroundFailure(NSString *token, NSString *reason) {
    NSURL *destination = FFBackgroundFile(token, @"error", nil);
    if (destination) [reason writeToURL:destination atomically:YES encoding:NSUTF8StringEncoding error:nil];
}

@implementation FFBackgroundDownloads
- (void)URLSession:(NSURLSession *)session downloadTask:(NSURLSessionDownloadTask *)task didWriteData:(int64_t)bytes
    totalBytesWritten:(int64_t)received totalBytesExpectedToWrite:(int64_t)total {
    NSArray<NSString *> *fields = FFBackgroundTaskFields(task);
    if (fields && (received > fields[1].longLongValue || total > fields[1].longLongValue)) {
        FFBackgroundFailure(fields[0], @"Background download exceeds its limit");
        [task cancel];
    }
}

- (void)URLSession:(NSURLSession *)session downloadTask:(NSURLSessionDownloadTask *)task didFinishDownloadingToURL:(NSURL *)location {
    NSArray<NSString *> *fields = FFBackgroundTaskFields(task);
    if (!fields) return;
    NSString *token = fields[0];
    NSHTTPURLResponse *http = [task.response isKindOfClass:NSHTTPURLResponse.class] ? (NSHTTPURLResponse *)task.response : nil;
    NSNumber *size = nil;
    NSError *error = nil;
    if (!http || http.statusCode != 200 || ![http.URL.scheme isEqual:@"https"] || http.URL.user || http.URL.password) {
        FFBackgroundFailure(token, [NSString stringWithFormat:@"Invalid HTTPS background response (%ld)", (long)http.statusCode]);
        return;
    }
    if (![location getResourceValue:&size forKey:NSURLFileSizeKey error:&error] || !size || size.longLongValue > fields[1].longLongValue) {
        FFBackgroundFailure(token, error.localizedDescription ?: @"Background download exceeds its limit");
        return;
    }
    NSURL *destination = FFBackgroundFile(token, @"download", &error);
    NSFileManager *files = NSFileManager.defaultManager;
    // The URLSession temporary URL expires when this delegate callback returns.
    if (!destination || (![files fileExistsAtPath:destination.path] && ![files moveItemAtURL:location toURL:destination error:&error])) {
        FFBackgroundFailure(token, error.localizedDescription ?: @"Could not save the background download");
    }
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    NSArray<NSString *> *fields = FFBackgroundTaskFields(task);
    if (fields && error && !([error.domain isEqual:NSURLErrorDomain] && error.code == NSURLErrorCancelled)) {
        FFBackgroundFailure(fields[0], [NSString stringWithFormat:@"%@ (%@ %ld)",
            error.localizedDescription ?: @"Background download failed", error.domain, (long)error.code]);
    }
}

- (void)URLSessionDidFinishEventsForBackgroundURLSession:(NSURLSession *)session {
    void (^completion)(void);
    @synchronized (FFBackgroundDownloads.class) {
        completion = ffBackgroundCompletion;
        ffBackgroundCompletion = nil;
    }
    if (completion) dispatch_async(dispatch_get_main_queue(), completion);
}
@end

static NSURLSession *FFBackgroundSession(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        NSURLSessionConfiguration *configuration = [NSURLSessionConfiguration backgroundSessionConfigurationWithIdentifier:FFBackgroundIdentifier()];
        configuration.discretionary = NO;
#if !TARGET_OS_OSX
        configuration.sessionSendsLaunchEvents = YES;
#endif
        ffBackgroundEvents = [NSOperationQueue new];
        ffBackgroundEvents.name = @"dev.ffcrate.background-downloads";
        ffBackgroundEvents.maxConcurrentOperationCount = 1;
        ffBackgroundSession = [NSURLSession sessionWithConfiguration:configuration delegate:[FFBackgroundDownloads new] delegateQueue:ffBackgroundEvents];
    });
    return ffBackgroundSession;
}

bool ff_apple_background_events(NSString *identifier, void (^completion)(void)) {
    if (![identifier isEqual:FFBackgroundIdentifier()]) return false;
    @synchronized (FFBackgroundDownloads.class) {
        void (^previous)(void) = ffBackgroundCompletion;
        if (previous) ffBackgroundCompletion = ^{ previous(); completion(); };
        else ffBackgroundCompletion = completion;
    }
    FFBackgroundSession();
    return true;
}

static void FFBackgroundCommand(NSArray<NSString *> *fields, FFSystemReply reply) {
    NSString *verb = FFField(fields, 0), *token = FFField(fields, 1);
    NSURL *url = [NSURL URLWithString:FFField(fields, 2)];
    long long limit = FFField(fields, 3).longLongValue;
    if (!FFBackgroundToken(token) || ![url.scheme isEqual:@"https"] || !url.host.length || url.user || url.password || limit <= 0) {
        FFFailed(reply, @"Invalid background download request");
        return;
    }
    NSURLSession *session = FFBackgroundSession();
    [session getAllTasksWithCompletionHandler:^(NSArray<__kindof NSURLSessionTask *> *tasks) {
        [ffBackgroundEvents addOperationWithBlock:^{
            NSError *error = nil;
            NSURL *file = FFBackgroundFile(token, @"download", &error), *failure = FFBackgroundFile(token, @"error", &error);
            if (!file || !failure) { FFFailed(reply, error.localizedDescription); return; }
            NSURLSessionTask *job = nil;
            for (NSURLSessionTask *task in tasks) {
                if ([FFBackgroundTaskFields(task).firstObject isEqual:token]) {
                    if (job) [task cancel];
                    else job = task;
                }
            }
            NSFileManager *files = NSFileManager.defaultManager;
            if ([verb isEqual:@"cancel"]) {
                [job cancel];
                if (([files fileExistsAtPath:file.path] && ![files removeItemAtURL:file error:&error]) ||
                    ([files fileExistsAtPath:failure.path] && ![files removeItemAtURL:failure error:&error])) {
                    FFFailed(reply, error.localizedDescription); return;
                }
                reply(@"ready", @[@"pending", @"0", @""]); return;
            }
            if ([files fileExistsAtPath:file.path]) { reply(@"ready", @[@"file", file.path]); return; }
            if ([files fileExistsAtPath:failure.path]) {
                NSString *message = [NSString stringWithContentsOfURL:failure encoding:NSUTF8StringEncoding error:nil];
                reply(@"ready", @[@"failed", message ?: @"Background download failed"]); return;
            }
            if ([verb isEqual:@"ensure"]) {
                if (!job) {
                    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url];
                    [request setValue:@"identity" forHTTPHeaderField:@"Accept-Encoding"];
                    job = [session downloadTaskWithRequest:request];
                    job.taskDescription = [NSString stringWithFormat:@"%@:%lld", token, limit];
                }
                if (job.state == NSURLSessionTaskStateSuspended) [job resume];
            } else if ([verb isEqual:@"pause"] && job.state == NSURLSessionTaskStateRunning) {
                [job suspend];
            }
            reply(@"ready", @[@"pending", FFUInt(MAX(0, job.countOfBytesReceived)),
                job.countOfBytesExpectedToReceive > 0 ? FFUInt(job.countOfBytesExpectedToReceive) : @""]);
        }];
    }];
}

// Invoked on the Rust file worker. No stack pointer crosses the asynchronous boundary.
bool ff_apple_background_transfer(const uint8_t *input, size_t length, void *target,
                                  void (*receive)(void *, const uint8_t *, size_t)) {
    @autoreleasepool {
        NSString *packet = [[NSString alloc] initWithBytes:input length:length encoding:NSUTF8StringEncoding];
        NSArray<NSString *> *fields = FFDecodeSystem(packet);
        dispatch_semaphore_t ready = dispatch_semaphore_create(0);
        __block NSData *answer;
        FFBackgroundCommand(fields, ^(NSString *status, NSArray<NSString *> *values) {
            answer = FFSystemPacket(status, values);
            dispatch_semaphore_signal(ready);
        });
        if (dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 20 * NSEC_PER_SEC))) return false;
        receive(target, answer.bytes, answer.length);
        return true;
    }
}
