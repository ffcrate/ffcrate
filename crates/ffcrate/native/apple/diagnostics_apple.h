#import <MetricKit/MetricKit.h>

static NSURL *FFMetricsFolder(void) {
    NSURL *cache = [NSFileManager.defaultManager URLsForDirectory:NSCachesDirectory inDomains:NSUserDomainMask].firstObject;
    NSString *bundle = NSBundle.mainBundle.bundleIdentifier ?: @"ffcrate";
    return [[cache URLByAppendingPathComponent:bundle] URLByAppendingPathComponent:@"exit-diagnostics" isDirectory:YES];
}

API_AVAILABLE(ios(14.0), macos(12.0))
@interface FFMetricReceiver : NSObject <MXMetricManagerSubscriber>
@end

static NSArray<NSURL *> *FFMetricsFiles(void) {
    NSArray<NSURL *> *files = [NSFileManager.defaultManager contentsOfDirectoryAtURL:FFMetricsFolder()
        includingPropertiesForKeys:nil options:NSDirectoryEnumerationSkipsHiddenFiles error:nil];
    NSPredicate *report = [NSPredicate predicateWithBlock:^BOOL(NSURL *file, NSDictionary *bindings) {
        return [file.pathExtension isEqual:@"json"] && [[file.lastPathComponent componentsSeparatedByString:@"-"] count] >= 3;
    }];
    return [[files filteredArrayUsingPredicate:report] sortedArrayUsingComparator:^NSComparisonResult(NSURL *a, NSURL *b) {
        return [b.lastPathComponent compare:a.lastPathComponent options:NSNumericSearch];
    }];
}

@implementation FFMetricReceiver
- (void)didReceiveDiagnosticPayloads:(NSArray<MXDiagnosticPayload *> *)reports {
    @synchronized(FFMetricReceiver.class) {
        NSURL *folder = FFMetricsFolder();
        [NSFileManager.defaultManager createDirectoryAtURL:folder withIntermediateDirectories:YES
            attributes:@{NSFilePosixPermissions:@0700} error:nil];
        for (MXDiagnosticPayload *report in reports) {
            NSData *json = report.JSONRepresentation;
            if (!json.length || json.length > 8 * 1024 * 1024) continue;
            NSString *filename = [NSString stringWithFormat:@"%@-%@-%@.json",
                FFUInt((uint64_t)(1000 * report.timeStampEnd.timeIntervalSince1970)),
                FFUInt((uint64_t)(1000 * report.timeStampBegin.timeIntervalSince1970)), NSUUID.UUID.UUIDString];
            [json writeToURL:[folder URLByAppendingPathComponent:filename] options:NSDataWritingAtomic error:nil];
        }
        NSArray<NSURL *> *files = FFMetricsFiles();
        for (NSUInteger i = 16; i < files.count; ++i) [NSFileManager.defaultManager removeItemAtURL:files[i] error:nil];
    }
}
@end

void ff_start_exit_diagnostics(void) {
    if (@available(iOS 14.0, macOS 12.0, *)) {
        static FFMetricReceiver *receiver;
        static dispatch_once_t once;
        dispatch_once(&once, ^{
            receiver = [FFMetricReceiver new];
            [MXMetricManager.sharedManager addSubscriber:receiver];
        });
    }
}

static void FFExitDiagnostics(NSArray<NSString *> *args, FFSystemReply reply) {
    if (@available(iOS 14.0, macOS 12.0, *)) {
        NSUInteger limit = MIN(16, MAX(1, FFField(args, 1).integerValue));
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
            NSMutableArray<NSString *> *fields = [NSMutableArray new];
            @synchronized(FFMetricReceiver.class) {
                for (NSURL *url in FFMetricsFiles()) {
                    NSArray<NSString *> *parts = [url.lastPathComponent componentsSeparatedByString:@"-"];
                    [fields addObjectsFromArray:@[@"apple", parts[1], parts[0], url.path]];
                    if (fields.count >= limit * 4) break;
                }
            }
            reply(@"ready", fields);
        });
    } else FFUnavailable(reply, @"MetricKit diagnostics");
}
