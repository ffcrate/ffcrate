#import <Network/Network.h>
#if TARGET_OS_OSX
#import <PDFKit/PDFKit.h>
#else
#import <AppTrackingTransparency/AppTrackingTransparency.h>
#import <CoreTelephony/CTTelephonyNetworkInfo.h>
#import <DeviceCheck/DeviceCheck.h>
#endif

static NSMutableDictionary<NSNumber *, FFSystemReply> *FFNetworkObservers;
static NSArray<NSString *> *FFNetworkValue;
static NSMutableArray<FFSystemReply> *FFNetworkReaders;

static void FFMonitorNetwork(void) {
    static nw_path_monitor_t monitor;
    if (monitor) return;
    monitor = nw_path_monitor_create();
    nw_path_monitor_set_queue(monitor, dispatch_get_main_queue());
    nw_path_monitor_set_update_handler(monitor, ^(nw_path_t path) {
        BOOL up = nw_path_get_status(path) == nw_path_status_satisfied;
        NSString *kind = nw_path_uses_interface_type(path, nw_interface_type_wifi) ? @"wifi"
            : nw_path_uses_interface_type(path, nw_interface_type_wired) ? @"ethernet"
            : nw_path_uses_interface_type(path, nw_interface_type_cellular) ? @"cellular"
            : up ? @"other" : @"";
        NSArray *value = @[up ? @"1" : @"0", up ? @"" : @"0",
            nw_path_is_expensive(path) ? @"1" : @"0", nw_path_is_constrained(path) ? @"1" : @"0", kind];
        BOOL changed = ![value isEqual:FFNetworkValue];
        FFNetworkValue = value;
        for (FFSystemReply reply in FFNetworkReaders) reply(@"ready", value);
        [FFNetworkReaders removeAllObjects];
        if (changed) for (FFSystemReply reply in FFNetworkObservers.allValues) reply(@"ready", value);
    });
    nw_path_monitor_start(monitor);
}

@interface FFConnectionProbe : NSObject <NSURLSessionDataDelegate>
@property(nonatomic, copy) FFSystemReply reply;
@property(nonatomic, strong) NSMutableData *body;
@property(nonatomic) NSInteger status;
@property(nonatomic) NSTimeInterval started;
@property(nonatomic) BOOL graphql;
@property(nonatomic) BOOL oversized;
@end
@implementation FFConnectionProbe
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request
    completionHandler:(void (^)(NSURLRequest *))completionHandler {
    completionHandler(nil);
}
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task
    didReceiveResponse:(NSURLResponse *)response completionHandler:(void (^)(NSURLSessionResponseDisposition))reply {
    self.status = [(NSHTTPURLResponse *)response statusCode];
    reply(NSURLSessionResponseAllow);
}
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveData:(NSData *)data {
    if (!self.graphql) return;
    if (data.length > 16384 - self.body.length) {
        self.oversized = YES;
        [task cancel];
    } else [self.body appendData:data];
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    if (self.status < 100) FFFailed(self.reply, error.localizedDescription);
    else {
        NSString *valid = @"";
        if (self.graphql) {
            valid = @"0";
            if (!error && !self.oversized && self.status >= 200 && self.status < 300) {
                id root = [NSJSONSerialization JSONObjectWithData:self.body options:0 error:nil];
                NSDictionary *object = [root isKindOfClass:NSDictionary.class] ? root : nil;
                id data = object[@"data"], errors = object[@"errors"];
                if ([data isKindOfClass:NSDictionary.class] && [((NSDictionary *)data)[@"__typename"] isKindOfClass:NSString.class]
                    && (!errors || ([errors isKindOfClass:NSArray.class] && [errors count] == 0))) valid = @"1";
            }
        }
        uint64_t elapsed = (uint64_t)fmax(0, (NSProcessInfo.processInfo.systemUptime - self.started) * 1000);
        self.reply(@"ready", @[FFUInt(self.status), FFUInt(elapsed), valid]);
    }
    [session finishTasksAndInvalidate];
}
@end

static void FFProbeEndpoint(NSArray<NSString *> *args, FFSystemReply reply) {
    NSURL *url = [NSURL URLWithString:FFField(args, 1)];
    if (![url.scheme isEqual:@"https"] || !url.host.length || url.user || url.password || url.fragment) {
        FFFailed(reply, @"Expected an HTTPS endpoint"); return;
    }
    NSTimeInterval timeout = fmin(30., fmax(0.25, FFField(args, 2).doubleValue / 1000.));
    FFConnectionProbe *probe = [FFConnectionProbe new];
    probe.graphql = [FFField(args, 3) isEqual:@"graphql"];
    probe.reply = reply; probe.body = [NSMutableData new]; probe.started = NSProcessInfo.processInfo.systemUptime;
    NSURLSessionConfiguration *configuration = NSURLSessionConfiguration.ephemeralSessionConfiguration;
    configuration.URLCredentialStorage = nil;
    configuration.HTTPCookieStorage = nil;
    configuration.timeoutIntervalForResource = timeout;
    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url
        cachePolicy:NSURLRequestReloadIgnoringLocalCacheData timeoutInterval:timeout];
    request.HTTPMethod = probe.graphql ? @"POST" : @"HEAD";
    if (probe.graphql) {
        [request setValue:@"application/json" forHTTPHeaderField:@"Content-Type"];
        [request setValue:@"application/graphql-response+json, application/json" forHTTPHeaderField:@"Accept"];
        request.HTTPBody = [@"{\"query\":\"query FFCrateConnectionProbe { __typename }\"}" dataUsingEncoding:NSUTF8StringEncoding];
    }
    NSURLSession *session = [NSURLSession sessionWithConfiguration:configuration delegate:probe delegateQueue:nil];
    [[session dataTaskWithRequest:request] resume];
}

static void FFPdf(NSArray<NSString *> *args, FFSystemReply reply) {
    NSURL *source = FFMediaURL(FFField(args, 2));
    if (!source.isFileURL) { FFFailed(reply, @"Expected a local PDF"); return; }
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        CGPDFDocumentRef pdf = CGPDFDocumentCreateWithURL((__bridge CFURLRef)source);
        if (!pdf) { FFFailed(reply, @"Could not open PDF"); return; }
        if ([FFField(args, 1) isEqual:@"info"]) {
            reply(@"ready", @[FFUInt(CGPDFDocumentGetNumberOfPages(pdf))]);
            CGPDFDocumentRelease(pdf); return;
        }
        NSInteger index = FFField(args, 3).integerValue;
        CGPDFPageRef page = index < 0 || (NSUInteger)index >= CGPDFDocumentGetNumberOfPages(pdf) ? NULL
            : CGPDFDocumentGetPage(pdf, (NSUInteger)index + 1);
        if (!page) { CGPDFDocumentRelease(pdf); FFFailed(reply, @"PDF page is out of range"); return; }
        CGRect box = CGPDFPageGetBoxRect(page, kCGPDFCropBox);
        if (CGPDFPageGetRotationAngle(page) % 180) box.size = CGSizeMake(box.size.height, box.size.width);
        if (CGRectIsEmpty(box) || !isfinite(box.size.width) || !isfinite(box.size.height)) {
            CGPDFDocumentRelease(pdf); FFFailed(reply, @"Invalid PDF page bounds"); return;
        }
        double width = fmin(4096, fmax(1, FFField(args, 4).doubleValue));
        double height = fmin(4096, fmax(1, FFField(args, 5).doubleValue));
        double scale = fmin(width / box.size.width, height / box.size.height);
        size_t w = (size_t)fmax(1, round(box.size.width * scale)), h = (size_t)fmax(1, round(box.size.height * scale));
        CGColorSpaceRef colors = CGColorSpaceCreateDeviceRGB();
        CGContextRef context = CGBitmapContextCreate(NULL, w, h, 8, 0, colors, kCGImageAlphaPremultipliedLast);
        CGColorSpaceRelease(colors);
        if (!context) { CGPDFDocumentRelease(pdf); FFFailed(reply, @"Could not allocate the PDF raster"); return; }
        CGRect bounds = CGRectMake(0, 0, w, h);
        CGContextSetRGBFillColor(context, 1, 1, 1, 1);
        CGContextFillRect(context, bounds);
        CGContextConcatCTM(context, CGPDFPageGetDrawingTransform(page, kCGPDFCropBox, bounds, 0, true));
        CGContextDrawPDFPage(context, page);
        CGImageRef image = CGBitmapContextCreateImage(context);
        NSURL *destination = FFSystemFile(@"png");
        CGImageDestinationRef encoder = image ? CGImageDestinationCreateWithURL((__bridge CFURLRef)destination, CFSTR("public.png"), 1, NULL) : NULL;
        BOOL saved = NO;
        if (encoder) {
            CGImageDestinationAddImage(encoder, image, NULL);
            saved = CGImageDestinationFinalize(encoder);
            CFRelease(encoder);
        }
        if (image) CGImageRelease(image);
        CGContextRelease(context);
        CGPDFDocumentRelease(pdf);
        if (saved) reply(@"ready", @[destination.path, @"image/png"]);
        else FFFailed(reply, @"Could not encode the PDF page");
    });
}

static void FFPrint(NSArray<NSString *> *args, FFSystemReply reply) {
    NSURL *source = FFMediaURL(FFField(args, 1));
    if (!source.isFileURL) { FFFailed(reply, @"Expected a local PDF"); return; }
#if TARGET_OS_OSX
    PDFDocument *document = [[PDFDocument alloc] initWithURL:source];
    NSPrintOperation *operation = [document printOperationForPrintInfo:NSPrintInfo.sharedPrintInfo
        scalingMode:kPDFPrintPageScaleToFit autoRotate:YES];
    if (!operation) { FFFailed(reply, @"Could not open PDF for print"); return; }
    operation.jobTitle = FFField(args, 2);
    if ([operation runOperation]) FFReady(reply);
    else reply(@"cancelled", @[@"Printing was cancelled"]);
#else
    if (![UIPrintInteractionController canPrintURL:source]) { FFFailed(reply, @"Could not open PDF for print"); return; }
    UIPrintInteractionController *controller = UIPrintInteractionController.sharedPrintController;
    UIPrintInfo *info = UIPrintInfo.printInfo;
    info.jobName = FFField(args, 2);
    controller.printInfo = info;
    controller.printingItem = source;
    if (![controller presentAnimated:YES completionHandler:^(UIPrintInteractionController *printer, BOOL completed, NSError *error) {
        if (completed) FFReady(reply);
        else if (error) FFFailed(reply, error.localizedDescription);
        else reply(@"cancelled", @[@"Printing was cancelled"]);
    }]) FFFailed(reply, @"Could not present the print dialog");
#endif
}

static void FFSnapshot(uint64_t window, NSArray<NSString *> *args, FFSystemReply reply) {
    CGRect area = CGRectMake(FFField(args, 1).doubleValue, FFField(args, 2).doubleValue,
        FFField(args, 3).doubleValue, FFField(args, 4).doubleValue);
    NSData *image = nil;
    size_t width = 0, height = 0;
#if TARGET_OS_OSX
    NSView *view = ff_macos_video_parent(window);
    area = CGRectIntersection(area, view.bounds);
    CGFloat scale = view.window.backingScaleFactor;
    if (!view.window || CGRectIsEmpty(area) || area.size.width * area.size.height * scale * scale > 16000000) {
        FFFailed(reply, @"Snapshot area is unavailable or too large"); return;
    }
    NSBitmapImageRep *bitmap = [view bitmapImageRepForCachingDisplayInRect:area];
    if (bitmap) {
        [view cacheDisplayInRect:area toBitmapImageRep:bitmap];
        image = [bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        width = bitmap.pixelsWide; height = bitmap.pixelsHigh;
    }
#else
    UIView *view = ff_mobile_system_window().rootViewController.view;
    area = CGRectIntersection(area, view.bounds);
    CGFloat scale = view.window.windowScene.screen.scale;
    if (!view.window || CGRectIsEmpty(area) || area.size.width * area.size.height * scale * scale > 16000000) {
        FFFailed(reply, @"Snapshot area is unavailable or too large"); return;
    }
    UIGraphicsImageRendererFormat *format = UIGraphicsImageRendererFormat.defaultFormat;
    format.scale = scale;
    UIGraphicsImageRenderer *renderer = [[UIGraphicsImageRenderer alloc] initWithSize:area.size format:format];
    __block BOOL drawn;
    UIImage *snapshot = [renderer imageWithActions:^(UIGraphicsImageRendererContext *context) {
        CGRect frame = CGRectOffset(view.bounds, -area.origin.x, -area.origin.y);
        drawn = [view drawViewHierarchyInRect:frame afterScreenUpdates:NO];
    }];
    if (drawn) {
        image = UIImagePNGRepresentation(snapshot);
        width = CGImageGetWidth(snapshot.CGImage); height = CGImageGetHeight(snapshot.CGImage);
    }
#endif
    NSURL *output = FFSystemFile(@"png");
    if (image && [image writeToURL:output atomically:YES]) reply(@"ready", @[output.path, FFUInt(width), FFUInt(height)]);
    else FFFailed(reply, @"Could not capture the component");
}

#if !TARGET_OS_OSX
static NSString *FFTrackingValue(ATTrackingManagerAuthorizationStatus status) {
    switch (status) {
        case ATTrackingManagerAuthorizationStatusRestricted: return @"restricted";
        case ATTrackingManagerAuthorizationStatusDenied: return @"denied";
        case ATTrackingManagerAuthorizationStatusAuthorized: return @"authorized";
        default: return @"not-determined";
    }
}

static void FFAttest(NSArray<NSString *> *args, FFSystemReply reply) {
    DCAppAttestService *service = DCAppAttestService.sharedService;
    if (!service.supported) { FFUnavailable(reply, @"App Attest"); return; }
    NSString *verb = FFField(args, 1);
    if ([verb isEqual:@"key"]) {
        [service generateKeyWithCompletionHandler:^(NSString *key, NSError *error) {
            if (key) reply(@"ready", @[key]); else FFFailed(reply, error.localizedDescription);
        }];
        return;
    }
    NSData *hash = nil;
    // Hashes may contain arbitrary bytes, so decode them as binary rather than UTF-8.
    NSString *hex = FFField(args, 3);
    if (hex.length == 64 && FFField(args, 2).length) {
        uint8_t bytes[32];
        BOOL valid = YES;
        for (NSUInteger i = 0; i < 32; ++i) {
            NSString *pair = [hex substringWithRange:NSMakeRange(i * 2, 2)];
            unsigned int byte;
            NSScanner *scanner = [NSScanner scannerWithString:pair];
            if (![scanner scanHexInt:&byte] || !scanner.isAtEnd || byte > 255) { valid = NO; break; }
            bytes[i] = (uint8_t)byte;
        }
        if (valid) hash = [NSData dataWithBytes:bytes length:sizeof(bytes)];
    }
    if (hash.length != 32) { FFFailed(reply, @"Expected a SHA-256 challenge hash"); return; }
    void (^done)(NSData *, NSError *) = ^(NSData *value, NSError *error) {
        if (value) reply(@"ready", @[[value base64EncodedStringWithOptions:0]]);
        else FFFailed(reply, error.localizedDescription);
    };
    if ([verb isEqual:@"attest"]) [service attestKey:args[2] clientDataHash:hash completionHandler:done];
    else if ([verb isEqual:@"assertion"]) [service generateAssertion:args[2] clientDataHash:hash completionHandler:done];
    else FFFailed(reply, @"Unknown App Attest operation");
}
#ifdef FFCRATE_AGE_RANGE
extern void ff_request_age_range(void *, int32_t, int32_t, int32_t, void *, void (*)(void *, int32_t, int32_t, int32_t));
static BOOL FFAgeRangeActive;
static void FFAgeRangeResult(void *context, int32_t status, int32_t lower, int32_t upper) {
    FFSystemReply reply = CFBridgingRelease(context);
    FFAgeRangeActive = NO;
    if (status == 0) reply(@"ready", @[@"shared", lower < 0 ? @"" : FFUInt(lower), upper < 0 ? @"" : FFUInt(upper)]);
    else if (status == 1) reply(@"ready", @[@"declined"]);
    else if (status == 2) FFUnavailable(reply, @"Declared Age Range");
    else FFFailed(reply, @"Could not request an age range");
}
#endif
#endif

static void FFPlatformCapabilities(NSMutableArray<NSString *> *names) {
    [names addObjectsFromArray:@[@"application", @"network", @"network_watch", @"network_stop", @"network_probe", @"pdf", @"print", @"haptics", @"snapshot"]];
#if !TARGET_OS_OSX
    [names addObjectsFromArray:@[@"brightness", @"cellular", @"tracking_transparency"]];
    if (CMPedometer.isStepCountingAvailable) [names addObject:@"pedometer"];
    if (DCAppAttestService.sharedService.supported) [names addObject:@"app_integrity"];
#ifdef FFCRATE_AGE_RANGE
    if (@available(iOS 26.0, *)) [names addObject:@"age_range"];
#endif
#endif
}

static BOOL FFPlatformDispatch(uint64_t window, NSString *op, NSArray<NSString *> *args, FFSystemReply reply) {
    if ([op isEqual:@"application"]) {
        NSBundle *bundle = NSBundle.mainBundle;
        reply(@"ready", @[bundle.bundleIdentifier ?: @"", [bundle objectForInfoDictionaryKey:@"CFBundleDisplayName"]
            ?: [bundle objectForInfoDictionaryKey:@"CFBundleName"] ?: NSProcessInfo.processInfo.processName,
            [bundle objectForInfoDictionaryKey:@"CFBundleShortVersionString"] ?: @"",
            [bundle objectForInfoDictionaryKey:@"CFBundleVersion"] ?: @""]);
    } else if ([op isEqual:@"network"] || [op isEqual:@"network_watch"]) {
        FFMonitorNetwork();
        if ([op isEqual:@"network_watch"]) {
            if (!FFNetworkObservers) FFNetworkObservers = [NSMutableDictionary new];
            FFNetworkObservers[@(window)] = reply;
        }
        if (FFNetworkValue) reply(@"ready", FFNetworkValue);
        else if ([op isEqual:@"network"]) {
            if (!FFNetworkReaders) FFNetworkReaders = [NSMutableArray new];
            [FFNetworkReaders addObject:reply];
        }
    } else if ([op isEqual:@"network_stop"]) { [FFNetworkObservers removeObjectForKey:@(window)]; FFReady(reply); }
    else if ([op isEqual:@"network_probe"]) FFProbeEndpoint(args, reply);
    else if ([op isEqual:@"pdf"]) FFPdf(args, reply);
    else if ([op isEqual:@"print"]) FFPrint(args, reply);
    else if ([op isEqual:@"snapshot"]) FFSnapshot(window, args, reply);
    else if ([op isEqual:@"haptics"]) {
        NSString *effect = FFField(args, 1);
#if TARGET_OS_OSX
        NSHapticFeedbackPattern pattern = [effect isEqual:@"selection"] ? NSHapticFeedbackPatternAlignment
            : [effect isEqual:@"success"] ? NSHapticFeedbackPatternLevelChange : NSHapticFeedbackPatternGeneric;
        [NSHapticFeedbackManager.defaultPerformer performFeedbackPattern:pattern performanceTime:NSHapticFeedbackPerformanceTimeNow];
#else
        if ([effect isEqual:@"selection"]) [[UISelectionFeedbackGenerator new] selectionChanged];
        else if ([@[@"light", @"medium", @"heavy"] containsObject:effect]) {
            UIImpactFeedbackStyle style = [effect isEqual:@"light"] ? UIImpactFeedbackStyleLight
                : [effect isEqual:@"heavy"] ? UIImpactFeedbackStyleHeavy : UIImpactFeedbackStyleMedium;
            [[[UIImpactFeedbackGenerator alloc] initWithStyle:style] impactOccurred];
        } else {
            UINotificationFeedbackType type = [effect isEqual:@"success"] ? UINotificationFeedbackTypeSuccess
                : [effect isEqual:@"warning"] ? UINotificationFeedbackTypeWarning : UINotificationFeedbackTypeError;
            [[UINotificationFeedbackGenerator new] notificationOccurred:type];
        }
#endif
        FFReady(reply);
    }
#if !TARGET_OS_OSX
    else if ([op isEqual:@"brightness"]) {
        static NSNumber *previous;
        UIScreen *screen = ff_mobile_system_window().windowScene.screen;
        if (!screen) { FFUnavailable(reply, @"Screen brightness"); return YES; }
        if ([FFField(args, 1) isEqual:@"set"]) {
            double value = FFField(args, 2).doubleValue;
            if (value < 0 || value > 1 || !isfinite(value)) { FFFailed(reply, @"Invalid brightness"); return YES; }
            if (!previous) previous = @(screen.brightness);
            screen.brightness = value;
        } else if ([FFField(args, 1) isEqual:@"restore"] && previous) { screen.brightness = previous.doubleValue; previous = nil; }
        reply(@"ready", @[FFNumber(screen.brightness)]);
    } else if ([op isEqual:@"cellular"]) {
        CTTelephonyNetworkInfo *radio = [CTTelephonyNetworkInfo new];
        NSDictionary *types = radio.serviceCurrentRadioAccessTechnology;
        NSString *technology = types[radio.dataServiceIdentifier ?: @""] ?: types.allValues.firstObject;
        if (!technology) FFUnavailable(reply, @"Cellular service");
        else reply(@"ready", @[technology, @"", @""]);
    } else if ([op isEqual:@"pedometer"]) {
        if (!CMPedometer.isStepCountingAvailable) { FFUnavailable(reply, @"Pedometer"); return YES; }
        NSDate *end = NSDate.date;
        NSTimeInterval instant = FFField(args, 1).doubleValue / 1000;
        if (instant <= 0 || instant > end.timeIntervalSince1970) { FFFailed(reply, @"Expected a past start date"); return YES; }
        NSDate *start = [NSDate dateWithTimeIntervalSince1970:instant];
        CMPedometer *steps = [CMPedometer new];
        [steps queryPedometerDataFromDate:start toDate:end withHandler:^(CMPedometerData *data, NSError *error) {
            (void)steps;
            if (data) reply(@"ready", @[data.numberOfSteps.stringValue, FFNumber(data.startDate.timeIntervalSince1970 * 1000)]);
            else if (CMPedometer.authorizationStatus == CMAuthorizationStatusDenied) reply(@"denied", @[@"Motion permission was denied"]);
            else FFFailed(reply, error.localizedDescription);
        }];
    } else if ([op isEqual:@"tracking_transparency"]) {
        if (![FFField(args, 1) isEqual:@"request"]) reply(@"ready", @[FFTrackingValue(ATTrackingManager.trackingAuthorizationStatus)]);
        else if (![NSBundle.mainBundle objectForInfoDictionaryKey:@"NSUserTrackingUsageDescription"])
            FFFailed(reply, @"Set NSUserTrackingUsageDescription before requesting tracking authorization");
        else [ATTrackingManager requestTrackingAuthorizationWithCompletionHandler:^(ATTrackingManagerAuthorizationStatus status) {
            reply(@"ready", @[FFTrackingValue(status)]);
        }];
    } else if ([op isEqual:@"app_integrity"]) FFAttest(args, reply);
#ifdef FFCRATE_AGE_RANGE
    else if ([op isEqual:@"age_range"]) {
        UIViewController *presenter = FFPresenter();
        int32_t first = FFField(args, 1).intValue, second = FFField(args, 2).intValue, third = FFField(args, 3).intValue;
        if (!presenter || FFAgeRangeActive || first < 1 || first > 255 || second > 255 || third > 255
            || (args.count > 2 && second <= first) || (args.count > 3 && third <= second) || args.count > 4) {
            FFFailed(reply, @"Invalid age-range request"); return YES;
        }
        FFAgeRangeActive = YES;
        ff_request_age_range((__bridge void *)presenter, first, second, third,
            (__bridge_retained void *)[reply copy], FFAgeRangeResult);
    }
#endif
#endif
    else return NO;
    return YES;
}
