@interface FFInlineCamera : NSObject <AVCaptureMetadataOutputObjectsDelegate>
@property(nonatomic, strong) AVCaptureSession *session;
@property(nonatomic, strong) AVCaptureVideoPreviewLayer *preview;
@property(nonatomic, strong) FFVideoClip *clipView;
@property(nonatomic, copy) NSArray<NSString *> *results;
@property(nonatomic, copy) NSArray<NSString *> *formats;
@property(nonatomic) NSTimeInterval sampledAt;
@property(nonatomic) uint64_t window;
@end

static NSMutableDictionary<NSString *, FFInlineCamera *> *inlineCameras;

static NSDictionary<NSString *, AVMetadataObjectType> *FFBarcodeTypes(void) {
    NSMutableDictionary *formats = [@{@"qr_code":AVMetadataObjectTypeQRCode, @"code_39":AVMetadataObjectTypeCode39Code,
        @"code_93":AVMetadataObjectTypeCode93Code, @"code_128":AVMetadataObjectTypeCode128Code,
        @"ean_8":AVMetadataObjectTypeEAN8Code, @"ean_13":AVMetadataObjectTypeEAN13Code,
        @"upc_e":AVMetadataObjectTypeUPCECode, @"aztec":AVMetadataObjectTypeAztecCode,
        @"data_matrix":AVMetadataObjectTypeDataMatrixCode, @"pdf417":AVMetadataObjectTypePDF417Code,
        @"itf":AVMetadataObjectTypeInterleaved2of5Code} mutableCopy];
#if !TARGET_OS_OSX
    if (@available(iOS 15.4, *)) formats[@"codabar"] = AVMetadataObjectTypeCodabarCode;
#endif
    return formats;
}

@implementation FFInlineCamera
- (void)captureOutput:(AVCaptureOutput *)output didOutputMetadataObjects:(NSArray<__kindof AVMetadataObject *> *)objects
    fromConnection:(AVCaptureConnection *)connection {
    NSDictionary *formats = FFBarcodeTypes();
    NSMutableArray *results = [NSMutableArray new];
    for (AVMetadataObject *object in objects) {
        if (![object isKindOfClass:AVMetadataMachineReadableCodeObject.class]) continue;
        NSString *text = [(AVMetadataMachineReadableCodeObject *)object stringValue];
        NSString *kind = [formats allKeysForObject:object.type].firstObject;
        if (!kind || !text.length) continue;
        if ([kind isEqual:@"ean_13"] && text.length == 13 && [text hasPrefix:@"0"]) {
            [results addObjectsFromArray:@[@"upc_a", [text substringFromIndex:1]]];
        }
        [results addObjectsFromArray:@[kind, [text substringToIndex:MIN(text.length, 4096)]]];
        if (results.count >= 32) break;
    }
    self.results = results;
    self.sampledAt = NSProcessInfo.processInfo.systemUptime;
}
@end

static dispatch_queue_t FFCameraQueue(void) {
    static dispatch_queue_t queue;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ queue = dispatch_queue_create("dev.ffcrate.camera", DISPATCH_QUEUE_SERIAL); });
    return queue;
}

static void FFInlineCameraClose(NSString *key) {
    FFInlineCamera *camera = inlineCameras[key];
    if (!camera) return;
    [inlineCameras removeObjectForKey:key];
    [camera.clipView removeFromSuperview];
    dispatch_async(FFCameraQueue(), ^{ [camera.session stopRunning]; });
}

static void FFInlineCameraCommand(uint64_t window, NSArray<NSString *> *args, FFSystemReply reply) {
    NSString *id = FFField(args, 3);
    if (!id.length) { FFFailed(reply, @"Missing camera surface ID"); return; }
    NSString *key = FFMediaKey(window, id);
    FFInlineCameraClose(key);
    if ([FFField(args, 1) isEqual:@"close_inline"]) { FFReady(reply); return; }
    if (![NSBundle.mainBundle.infoDictionary[@"NSCameraUsageDescription"] length]) {
        FFFailed(reply, @"Declare NSCameraUsageDescription for inline camera access"); return;
    }
    AVCaptureDevicePosition position = [FFField(args, 2) isEqual:@"front"] ? AVCaptureDevicePositionFront : AVCaptureDevicePositionBack;
    AVCaptureDevice *device = [AVCaptureDevice defaultDeviceWithDeviceType:AVCaptureDeviceTypeBuiltInWideAngleCamera
        mediaType:AVMediaTypeVideo position:position];
#if TARGET_OS_OSX
    if (!device) device = [AVCaptureDevice defaultDeviceWithMediaType:AVMediaTypeVideo];
#endif
    if (!device) { FFUnavailable(reply, @"The requested camera"); return; }
    if (!inlineCameras) inlineCameras = [NSMutableDictionary new];
    for (NSString *existing in inlineCameras.allKeys) FFInlineCameraClose(existing);
    FFInlineCamera *camera = [FFInlineCamera new]; camera.window = window;
    inlineCameras[key] = camera;
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeVideo completionHandler:^(BOOL granted) {
        dispatch_async(FFCameraQueue(), ^{
            AVCaptureSession *session = [AVCaptureSession new];
            NSError *error;
            AVCaptureDeviceInput *input = granted ? [AVCaptureDeviceInput deviceInputWithDevice:device error:&error] : nil;
            BOOL ready = input && [session canAddInput:input];
            NSMutableArray<NSString *> *formats = [NSMutableArray new];
            if (ready) {
                [session addInput:input];
                AVCaptureMetadataOutput *output = [AVCaptureMetadataOutput new];
                if ([session canAddOutput:output]) {
                    [session addOutput:output];
                    NSDictionary *types = FFBarcodeTypes();
                    NSMutableArray *selected = [NSMutableArray new];
                    for (NSString *format in types) if ([output.availableMetadataObjectTypes containsObject:types[format]]) {
                        [selected addObject:types[format]]; [formats addObject:format];
                    }
                    if ([formats containsObject:@"ean_13"]) [formats addObject:@"upc_a"];
                    [output setMetadataObjectsDelegate:camera queue:dispatch_get_main_queue()];
                    output.metadataObjectTypes = selected;
                }
                [session startRunning];
            }
            dispatch_async(dispatch_get_main_queue(), ^{
                if (inlineCameras[key] != camera) {
                    if (ready) dispatch_async(FFCameraQueue(), ^{ [session stopRunning]; });
                    reply(@"cancelled", @[@"Camera was released"]); return;
                }
                if (!ready || !session.isRunning) {
                    [inlineCameras removeObjectForKey:key];
                    if (!granted) reply(@"denied", @[@"Camera permission was denied"]);
                    else FFFailed(reply, error.localizedDescription ?: @"Could not start the camera");
                    return;
                }
                camera.session = session;
                camera.formats = formats;
                camera.preview = [AVCaptureVideoPreviewLayer layerWithSession:session];
                camera.preview.videoGravity = AVLayerVideoGravityResizeAspectFill;
                FFReady(reply);
            });
        });
    }];
}

static void FFScanBarcodes(uint64_t window, NSArray<NSString *> *args, FFSystemReply reply) {
    FFInlineCamera *camera = inlineCameras[FFMediaKey(window, FFField(args, 1))];
    if (!camera.session) { FFFailed(reply, @"This camera preview is inactive"); return; }
    NSArray *requested = args.count > 2 ? [args subarrayWithRange:NSMakeRange(2, args.count - 2)] : camera.formats;
    if (![camera.formats filteredArrayUsingPredicate:[NSPredicate predicateWithFormat:@"SELF IN %@", requested]].count) {
        FFUnavailable(reply, @"Requested barcode formats"); return;
    }
    NSMutableArray *fields = [NSMutableArray new];
    if (NSProcessInfo.processInfo.systemUptime - camera.sampledAt < 1.0) {
        for (NSUInteger i = 0; i + 1 < camera.results.count; i += 2)
            if ([requested containsObject:camera.results[i]]) [fields addObjectsFromArray:@[camera.results[i], camera.results[i + 1]]];
    }
    reply(@"ready", fields);
}
