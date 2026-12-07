#import <CoreImage/CoreImage.h>
#import <CoreMedia/CoreMedia.h>
#import <QuartzCore/QuartzCore.h>
#if !TARGET_OS_OSX
#import <ReplayKit/ReplayKit.h>
#import <VideoToolbox/VideoToolbox.h>
#endif

@interface FFSharedMedia : NSObject <AVCaptureVideoDataOutputSampleBufferDelegate,
    AVCaptureAudioDataOutputSampleBufferDelegate, AVCaptureFileOutputRecordingDelegate>
@property(nonatomic) AVCaptureSession *session;
@property(nonatomic) AVCaptureVideoDataOutput *video;
@property(nonatomic) AVCaptureAudioDataOutput *audio;
@property(nonatomic) AVAudioConverter *converter;
@property(nonatomic) AVCaptureMovieFileOutput *movie;
@property(nonatomic) dispatch_queue_t work;
@property(nonatomic) NSString *identifier;
@property(nonatomic) BOOL hasVideo;
@property(nonatomic) BOOL hasAudio;
@property(atomic) BOOL closed;
@property(atomic) BOOL started;
@property(nonatomic, copy) FFSystemReply pcm;
@property(nonatomic, copy) FFSystemReply timestamps;
@property(nonatomic, copy) FFSystemReply finished;
@property(nonatomic) NSURL *recording;
@property(nonatomic) NSString *recordError;
@property(nonatomic) BOOL recordEnded;
@property(nonatomic) BOOL recordAbandoned;
@property(nonatomic) CFTimeInterval nextVideo;
@property(nonatomic) CFTimeInterval videoInterval;
@property(nonatomic) uint64_t audioSequence;
@property(nonatomic) uint64_t videoSequence;
@property(nonatomic) double firstVideoTime;
@property(nonatomic) BOOL hasFirstVideoTime;
@property(nonatomic) CVPixelBufferRef frame;
#if TARGET_OS_OSX
@property(nonatomic) NSPanel *preview;
#else
@property(nonatomic) UIViewController *preview;
@property(nonatomic) BOOL appDisplay;
@property(nonatomic) BOOL screenAudioMuted;
@property(nonatomic) AVAssetWriter *screenWriter;
@property(nonatomic) AVAssetWriterInput *screenVideo;
@property(nonatomic) AVAssetWriterInput *screenAudio;
@property(atomic) AVSampleBufferDisplayLayer *screenPreview;
@property(nonatomic) CFTimeInterval nextRecordingCheck;
- (BOOL)canEncodeScreen;
- (void)screenSample:(CMSampleBufferRef)sample kind:(RPSampleBufferType)kind;
- (void)finishScreen;
#endif
- (void)finishRecordReply;
- (void)closePreview;
@end

#if !TARGET_OS_OSX
@interface FFSharedMediaPreview : UIViewController
@property(nonatomic) CALayer *capture;
@end

@implementation FFSharedMediaPreview
- (void)viewDidLoad {
    [super viewDidLoad];
    self.view.backgroundColor = UIColor.blackColor;
    [self.view.layer addSublayer:self.capture];
    UIButton *close = [UIButton buttonWithType:UIButtonTypeSystem];
    [close setTitle:@"Close" forState:UIControlStateNormal];
    close.tintColor = UIColor.whiteColor;
    close.translatesAutoresizingMaskIntoConstraints = NO;
    [close addTarget:self action:@selector(dismissPreview) forControlEvents:UIControlEventTouchUpInside];
    [self.view addSubview:close];
    [NSLayoutConstraint activateConstraints:@[
        [close.topAnchor constraintEqualToAnchor:self.view.safeAreaLayoutGuide.topAnchor constant:12],
        [close.trailingAnchor constraintEqualToAnchor:self.view.trailingAnchor constant:-16],
        [close.heightAnchor constraintGreaterThanOrEqualToConstant:44],
    ]];
}
- (void)viewDidLayoutSubviews {
    [super viewDidLayoutSubviews];
    self.capture.frame = self.view.bounds;
}
- (void)dismissPreview { [self dismissViewControllerAnimated:YES completion:nil]; }
@end
#endif

static NSMutableDictionary<NSString *, FFSharedMedia *> *FFMediaStreams;

static NSString *FFSharedMediaHex(NSData *data) {
    static const char digits[] = "0123456789abcdef";
    const uint8_t *input = data.bytes;
    NSMutableData *encoded = [NSMutableData dataWithLength:data.length * 2];
    char *bytes = encoded.mutableBytes;
    for (NSUInteger index = 0; index < data.length; index++) {
        bytes[index * 2] = digits[input[index] >> 4];
        bytes[index * 2 + 1] = digits[input[index] & 15];
    }
    return [[NSString alloc] initWithData:encoded encoding:NSASCIIStringEncoding];
}

@implementation FFSharedMedia
- (void)captureOutput:(AVCaptureOutput *)output didOutputSampleBuffer:(CMSampleBufferRef)sample
    fromConnection:(AVCaptureConnection *)connection {
    if (self.closed) return;
    if (output == self.audio) [self publishPcm:sample];
    else if (output == self.video) [self publishVideo:sample];
}

- (void)publishPcm:(CMSampleBufferRef)sample {
        if (!self.pcm) return;
        const AudioStreamBasicDescription *format = CMAudioFormatDescriptionGetStreamBasicDescription(CMSampleBufferGetFormatDescription(sample));
        CMItemCount count = CMSampleBufferGetNumSamples(sample);
        if (!format || count < 1 || count > 8192 || format->mSampleRate < 1000 || format->mSampleRate > 384000) return;
        AVAudioFormat *source = [[AVAudioFormat alloc] initWithStreamDescription:format];
        if (!source) return;
        if (![self.converter.inputFormat isEqual:source]) {
            AVAudioFormat *target = [[AVAudioFormat alloc] initWithCommonFormat:AVAudioPCMFormatInt16
                sampleRate:format->mSampleRate channels:1 interleaved:YES];
            self.converter = [[AVAudioConverter alloc] initFromFormat:source toFormat:target];
        }
        if (!self.converter) return;
        AVAudioPCMBuffer *original = [[AVAudioPCMBuffer alloc] initWithPCMFormat:source frameCapacity:(AVAudioFrameCount)count];
        AVAudioPCMBuffer *pcm = [[AVAudioPCMBuffer alloc] initWithPCMFormat:self.converter.outputFormat frameCapacity:(AVAudioFrameCount)count];
        if (!original || !pcm) return;
        original.frameLength = (AVAudioFrameCount)count;
        if (CMSampleBufferCopyPCMDataIntoAudioBufferList(sample, 0, (int32_t)count, original.mutableAudioBufferList) != noErr
            || ![self.converter convertToBuffer:pcm fromBuffer:original error:nil] || !pcm.int16ChannelData || !pcm.frameLength) return;
        NSData *bytes = [NSData dataWithBytes:pcm.int16ChannelData[0] length:pcm.frameLength * 2];
        self.pcm(@"ready", @[@"pcm", self.identifier, FFUInt((uint64_t)format->mSampleRate),
            FFUInt(++self.audioSequence), FFSharedMediaHex(bytes)]);
}

- (void)publishVideo:(CMSampleBufferRef)sample {
        CVImageBufferRef input = CMSampleBufferGetImageBuffer(sample);
        if (!input) return;
        if (_frame) CVPixelBufferRelease(_frame);
        _frame = CVPixelBufferRetain(input);
        self.videoSequence++;
        if (self.timestamps && CACurrentMediaTime() >= self.nextVideo) {
            double frameTime = CMTimeGetSeconds(CMSampleBufferGetPresentationTimeStamp(sample));
            if (!self.hasFirstVideoTime) { self.firstVideoTime = frameTime; self.hasFirstVideoTime = YES; }
            self.nextVideo = CACurrentMediaTime() + self.videoInterval;
            self.timestamps(@"ready", @[@"video_frame", self.identifier, FFUInt(self.videoSequence),
                FFNumber(MAX(0, frameTime - self.firstVideoTime)), FFUInt(CVPixelBufferGetWidth(input)), FFUInt(CVPixelBufferGetHeight(input))]);
        }
}

#if !TARGET_OS_OSX
- (void)screenSample:(CMSampleBufferRef)sample kind:(RPSampleBufferType)kind {
    if (self.closed || !self.started || !CMSampleBufferDataIsReady(sample)) return;
    BOOL video = kind == RPSampleBufferTypeVideo;
    if (!video && (kind != RPSampleBufferTypeAudioApp || !self.hasAudio || self.screenAudioMuted)) return;
    if (video) {
        [self publishVideo:sample];
        AVSampleBufferDisplayLayer *preview = self.screenPreview;
        if (preview.readyForMoreMediaData) {
            CMSampleBufferRef copy = NULL;
            if (CMSampleBufferCreateCopy(kCFAllocatorDefault, sample, &copy) == noErr) {
                CFArrayRef attachments = CMSampleBufferGetSampleAttachmentsArray(copy, true);
                if (attachments && CFArrayGetCount(attachments)) {
                    CFMutableDictionaryRef first = (CFMutableDictionaryRef)CFArrayGetValueAtIndex(attachments, 0);
                    CFDictionarySetValue(first, kCMSampleAttachmentKey_DisplayImmediately, kCFBooleanTrue);
                }
                [preview enqueueSampleBuffer:copy];
                CFRelease(copy);
            }
        }
    } else [self publishPcm:sample];
    if (!self.recording || self.recordEnded || self.finished) return;
    if (!self.screenWriter && video) [self beginScreen:sample];
    CFTimeInterval now = CACurrentMediaTime();
    if (now >= self.nextRecordingCheck) {
        self.nextRecordingCheck = now + 0.5;
        NSNumber *size = nil;
        [self.recording getResourceValue:&size forKey:NSURLFileSizeKey error:nil];
        if (size.unsignedLongLongValue >= 96 * 1024 * 1024) {
            [self.screenWriter cancelWriting];
            self.recordError = @"Recording reached its size limit";
            self.recordEnded = YES;
            return;
        }
    }
    AVAssetWriterInput *target = video ? self.screenVideo : self.screenAudio;
    if (self.screenWriter.status == AVAssetWriterStatusWriting && target.readyForMoreMediaData
        && ![target appendSampleBuffer:sample] && self.screenWriter.status == AVAssetWriterStatusFailed) {
        self.recordError = self.screenWriter.error.localizedDescription ?: @"Screen encoding failed";
        self.recordEnded = YES;
    }
}

- (BOOL)canEncodeScreen {
    if (!_frame) return NO;
    VTCompressionSessionRef session = NULL;
    OSStatus status = VTCompressionSessionCreate(kCFAllocatorDefault,
        (int32_t)CVPixelBufferGetWidth(_frame), (int32_t)CVPixelBufferGetHeight(_frame),
        kCMVideoCodecType_H264, NULL, NULL, NULL, NULL, NULL, &session);
    if (session) { VTCompressionSessionInvalidate(session); CFRelease(session); }
    return status == noErr;
}

- (void)beginScreen:(CMSampleBufferRef)sample {
    CVImageBufferRef pixels = CMSampleBufferGetImageBuffer(sample);
    if (!pixels) return;
    NSError *error = nil;
    AVAssetWriter *writer = [[AVAssetWriter alloc] initWithURL:self.recording fileType:AVFileTypeQuickTimeMovie error:&error];
    NSDictionary *settings = @{AVVideoCodecKey: AVVideoCodecTypeH264,
        AVVideoWidthKey: @(CVPixelBufferGetWidth(pixels)), AVVideoHeightKey: @(CVPixelBufferGetHeight(pixels))};
    if (!writer || ![writer canApplyOutputSettings:settings forMediaType:AVMediaTypeVideo]) {
        self.recordError = error.localizedDescription ?: @"H.264 is unavailable for this display size";
        self.recordEnded = YES; return;
    }
    AVAssetWriterInput *video = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo outputSettings:settings];
    video.expectsMediaDataInRealTime = YES;
    if (![writer canAddInput:video]) { self.recordError = @"Could not attach the screen encoder"; self.recordEnded = YES; return; }
    [writer addInput:video];
    AVAssetWriterInput *audio = nil;
    if (self.hasAudio) {
        NSDictionary *settings = @{AVFormatIDKey: @(kAudioFormatMPEG4AAC), AVSampleRateKey: @48000,
            AVNumberOfChannelsKey: @2, AVEncoderBitRateKey: @128000};
        if ([writer canApplyOutputSettings:settings forMediaType:AVMediaTypeAudio]) {
            audio = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeAudio outputSettings:settings];
            audio.expectsMediaDataInRealTime = YES;
        }
        if (!audio || ![writer canAddInput:audio]) { self.recordError = @"Could not attach the app audio encoder"; self.recordEnded = YES; return; }
        [writer addInput:audio];
    }
    if (![writer startWriting]) { self.recordError = writer.error.localizedDescription ?: @"Could not start screen encoding"; self.recordEnded = YES; return; }
    [writer startSessionAtSourceTime:CMSampleBufferGetPresentationTimeStamp(sample)];
    self.screenWriter = writer;
    self.screenVideo = video;
    self.screenAudio = audio;
}

- (void)finishScreen {
    AVAssetWriter *writer = self.screenWriter;
    if (!writer || self.recordEnded || writer.status != AVAssetWriterStatusWriting) {
        self.recordError = self.recordError ?: writer.error.localizedDescription ?: @"No screen frames were recorded";
        self.recordEnded = YES;
        [self finishRecordReply];
        return;
    }
    [self.screenVideo markAsFinished];
    [self.screenAudio markAsFinished];
    [writer finishWritingWithCompletionHandler:^{
        dispatch_async(self.work, ^{
            self.recordEnded = YES;
            if (writer.status != AVAssetWriterStatusCompleted) self.recordError = writer.error.localizedDescription ?: @"Screen encoding failed";
            [self finishRecordReply];
        });
    }];
}
#endif

- (void)captureOutput:(AVCaptureFileOutput *)output didStartRecordingToOutputFileAtURL:(NSURL *)file
    fromConnections:(NSArray<AVCaptureConnection *> *)connections {
    dispatch_async(self.work, ^{
        if ((self.finished || self.closed) && self.movie.isRecording) [self.movie stopRecording];
    });
}

- (void)captureOutput:(AVCaptureFileOutput *)output didFinishRecordingToOutputFileAtURL:(NSURL *)file
    fromConnections:(NSArray<AVCaptureConnection *> *)connections error:(NSError *)error {
    dispatch_async(self.work, ^{
        self.recordEnded = YES;
        if (error && ![error.userInfo[AVErrorRecordingSuccessfullyFinishedKey] boolValue]) self.recordError = error.localizedDescription;
        if (self.recordAbandoned || self.closed || self.recordError) [NSFileManager.defaultManager removeItemAtURL:file error:nil];
        [self finishRecordReply];
    });
}

- (void)finishRecordReply {
    if (!self.finished || !self.recordEnded) return;
    FFSystemReply result = self.finished;
    NSURL *file = self.recording;
    self.finished = nil;
    self.recording = nil;
    if (self.closed) result(@"cancelled", @[@"Media stream closed"]);
    else if (self.recordError) {
        if (file) [NSFileManager.defaultManager removeItemAtURL:file error:nil];
        FFFailed(result, self.recordError);
    }
    else result(@"ready", @[file.path, self.hasVideo ? @"video/quicktime" : @"audio/quicktime"]);
    self.recordError = nil;
#if !TARGET_OS_OSX
    self.screenWriter = nil;
    self.screenVideo = nil;
    self.screenAudio = nil;
#endif
}

- (void)closePreview {
#if TARGET_OS_OSX
    [self.preview orderOut:nil];
#else
    [self.preview dismissViewControllerAnimated:NO completion:nil];
    self.screenPreview = nil;
#endif
    self.preview = nil;
}
- (void)dealloc {
    if (_frame) CVPixelBufferRelease(_frame);
}
@end

static void FFMediaStreamClose(FFSharedMedia *media) {
    if (!media || media.closed) return;
    media.closed = YES;
    [media closePreview];
#if !TARGET_OS_OSX
    if (media.appDisplay && media.started) [RPScreenRecorder.sharedRecorder stopCaptureWithHandler:^(NSError *error) {}];
#endif
    dispatch_async(media.work, ^{
        media.pcm = nil;
        media.timestamps = nil;
        media.recordAbandoned = YES;
#if !TARGET_OS_OSX
        if (media.screenWriter.status == AVAssetWriterStatusWriting && !media.finished) [media.screenWriter cancelWriting];
#endif
        if (media.movie.isRecording) [media.movie stopRecording];
        else if (media.recording) [NSFileManager.defaultManager removeItemAtURL:media.recording error:nil];
        [media.session stopRunning];
        if (media.finished) { media.recordEnded = YES; [media finishRecordReply]; }
    });
}

static void FFMediaStreamWindowClosed(uint64_t window) {
    NSString *prefix = [[FFUInt(window) stringByAppendingString:@":"] copy];
    for (NSString *key in FFMediaStreams.allKeys) if ([key hasPrefix:prefix]) {
        FFMediaStreamClose(FFMediaStreams[key]);
        [FFMediaStreams removeObjectForKey:key];
    }
}

static void FFMediaStreamPermissions(NSArray<AVMediaType> *needed, NSUInteger index, void (^finish)(BOOL)) {
    if (index >= needed.count) { finish(YES); return; }
    AVMediaType type = needed[index];
    AVAuthorizationStatus state = [AVCaptureDevice authorizationStatusForMediaType:type];
    if (state == AVAuthorizationStatusAuthorized) { FFMediaStreamPermissions(needed, index + 1, finish); return; }
    if (state != AVAuthorizationStatusNotDetermined) { finish(NO); return; }
    [AVCaptureDevice requestAccessForMediaType:type completionHandler:^(BOOL granted) {
        dispatch_async(dispatch_get_main_queue(), ^{
            if (granted) FFMediaStreamPermissions(needed, index + 1, finish);
            else finish(NO);
        });
    }];
}

static AVCaptureDevice *FFMediaInput(AVMediaType type, BOOL back) {
    if ([type isEqualToString:AVMediaTypeAudio]) return [AVCaptureDevice defaultDeviceWithMediaType:type];
    AVCaptureDevice *camera = [AVCaptureDevice defaultDeviceWithDeviceType:AVCaptureDeviceTypeBuiltInWideAngleCamera
        mediaType:AVMediaTypeVideo position:back ? AVCaptureDevicePositionBack : AVCaptureDevicePositionFront];
    return camera ?: [AVCaptureDevice defaultDeviceWithMediaType:type];
}

#if !TARGET_OS_OSX
static void FFReplayStart(FFSharedMedia *media, NSString *key, FFSystemReply reply) {
    RPScreenRecorder *recorder = RPScreenRecorder.sharedRecorder;
    if (!recorder.available || recorder.isRecording) {
        [FFMediaStreams removeObjectForKey:key];
        FFUnavailable(reply, @"Screen capture in the current app"); return;
    }
    dispatch_semaphore_t pending = dispatch_semaphore_create(6);
    __weak FFSharedMedia *weakMedia = media;
    [recorder startCaptureWithHandler:^(CMSampleBufferRef sample, RPSampleBufferType kind, NSError *error) {
        FFSharedMedia *media = weakMedia;
        if (!media || media.closed) return;
        if (error) {
            dispatch_async(dispatch_get_main_queue(), ^{
                if (!media.closed && media.started) {
                    reply(@"ready", @[@"track_ended", media.identifier, @"video"]);
                    FFMediaStreamClose(media);
                    if (FFMediaStreams[key] == media) [FFMediaStreams removeObjectForKey:key];
                }
            });
            return;
        }
        if (!sample || dispatch_semaphore_wait(pending, DISPATCH_TIME_NOW)) return;
        CFRetain(sample);
        dispatch_async(media.work, ^{
            [media screenSample:sample kind:kind];
            CFRelease(sample);
            dispatch_semaphore_signal(pending);
        });
    } completionHandler:^(NSError *error) {
        dispatch_async(dispatch_get_main_queue(), ^{
            if (media.closed) {
                if (!error) [recorder stopCaptureWithHandler:^(NSError *error) {}];
                reply(@"cancelled", @[@"Screen capture closed"]); return;
            }
            if (error) {
                [FFMediaStreams removeObjectForKey:key];
                if (error.code == RPRecordingErrorUserDeclined) reply(@"denied", @[@"Screen recording permission was denied"]);
                else FFFailed(reply, error.localizedDescription);
                return;
            }
            media.started = YES;
            reply(@"ready", @[@"stream", media.identifier, media.hasAudio ? @"1" : @"0", @"1"]);
        });
    }];
}
#endif

static void FFMediaStreamStart(FFSharedMedia *media, NSString *key, NSArray<AVMediaType> *inputs, BOOL back, BOOL display, FFSystemReply reply) {
    dispatch_async(media.work, ^{
        if (media.closed) return;
        AVCaptureSession *session = [AVCaptureSession new];
        [session beginConfiguration];
        if ([session canSetSessionPreset:AVCaptureSessionPresetHigh]) session.sessionPreset = AVCaptureSessionPresetHigh;
        NSString *failure = nil;
#if TARGET_OS_OSX
        if (display) {
            AVCaptureScreenInput *screen = [[AVCaptureScreenInput alloc] initWithDisplayID:CGMainDisplayID()];
            screen.minFrameDuration = CMTimeMake(1, 30);
            screen.capturesCursor = YES;
            if (screen && [session canAddInput:screen]) [session addInput:screen];
            else failure = @"Could not open the primary display";
        }
#endif
        for (AVMediaType type in inputs) {
            AVCaptureDevice *device = FFMediaInput(type, back);
            NSError *error = nil;
            AVCaptureDeviceInput *input = device ? [AVCaptureDeviceInput deviceInputWithDevice:device error:&error] : nil;
            if (!input || ![session canAddInput:input]) { failure = error.localizedDescription ?: @"Could not open media source"; break; }
            [session addInput:input];
        }
        if (!failure && media.hasVideo) {
            media.video = [AVCaptureVideoDataOutput new];
            media.video.videoSettings = @{(id)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_32BGRA)};
            media.video.alwaysDiscardsLateVideoFrames = YES;
            if ([session canAddOutput:media.video]) {
                [session addOutput:media.video];
                [media.video setSampleBufferDelegate:media queue:media.work];
            } else failure = @"Could not add video frames to the capture session";
        }
        if (!failure && media.hasAudio) {
            media.audio = [AVCaptureAudioDataOutput new];
            if ([session canAddOutput:media.audio]) {
                [session addOutput:media.audio];
                [media.audio setSampleBufferDelegate:media queue:media.work];
            } else failure = @"Could not add PCM to the capture session";
        }
        media.movie = [AVCaptureMovieFileOutput new];
        media.movie.maxRecordedFileSize = 96 * 1024 * 1024;
        if (!failure && [session canAddOutput:media.movie]) [session addOutput:media.movie];
        else media.movie = nil;
        [session commitConfiguration];
        if (!failure && !media.closed) {
            media.session = session;
            [session startRunning];
            if (!session.isRunning) failure = @"AVFoundation did not start capture";
        }
        dispatch_async(dispatch_get_main_queue(), ^{
            if (media.closed || FFMediaStreams[key] != media) return;
            if (failure) {
                FFMediaStreamClose(media);
                [FFMediaStreams removeObjectForKey:key];
                FFFailed(reply, failure);
            } else {
                media.started = YES;
                reply(@"ready", @[@"stream", media.identifier, media.hasAudio ? @"1" : @"0", media.hasVideo ? @"1" : @"0"]);
            }
        });
    });
}

static void FFMediaStreamFrame(FFSharedMedia *media, NSString *w, NSString *h, FFSystemReply reply) {
    int width = w.intValue, height = h.intValue;
    if (!media.frame || width < 1 || height < 1 || width > 4096 || height > 4096) {
        FFFailed(reply, @"No video frame or invalid dimensions"); return;
    }
    CIImage *input = [CIImage imageWithCVPixelBuffer:media.frame];
    CGRect size = input.extent;
    if (CGRectIsEmpty(size)) { FFFailed(reply, @"Invalid video dimensions"); return; }
    CIImage *scaled = [input imageByApplyingTransform:CGAffineTransformMakeScale(width / size.size.width, height / size.size.height)];
    static CIContext *images;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ images = [CIContext contextWithOptions:nil]; });
    CGImageRef image = [images createCGImage:scaled fromRect:scaled.extent];
    NSURL *path = FFSystemFile(@"png");
    CGImageDestinationRef file = image ? CGImageDestinationCreateWithURL((__bridge CFURLRef)path, CFSTR("public.png"), 1, NULL) : NULL;
    BOOL saved = NO;
    if (file) { CGImageDestinationAddImage(file, image, NULL); saved = CGImageDestinationFinalize(file); CFRelease(file); }
    if (image) CGImageRelease(image);
    if (saved) reply(@"ready", @[path.path, @"image/png"]);
    else FFFailed(reply, @"Could not save the capture frame");
}

static void FFMediaStreamPreview(FFSharedMedia *media, FFSystemReply reply) {
    if (!media.hasVideo) { FFFailed(reply, @"The stream has no video track"); return; }
#if TARGET_OS_OSX
    if (!media.preview) {
        NSPanel *panel = [[NSPanel alloc] initWithContentRect:NSMakeRect(0, 0, 600, 400)
            styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable
            backing:NSBackingStoreBuffered defer:NO];
        panel.releasedWhenClosed = NO;
        panel.title = @"Live media";
        NSView *view = panel.contentView;
        view.wantsLayer = YES;
        AVCaptureVideoPreviewLayer *preview = [AVCaptureVideoPreviewLayer layerWithSession:media.session];
        preview.frame = view.bounds;
        preview.autoresizingMask = kCALayerWidthSizable | kCALayerHeightSizable;
        preview.videoGravity = AVLayerVideoGravityResizeAspect;
        [view.layer addSublayer:preview];
        [panel center];
        media.preview = panel;
    }
    [media.preview makeKeyAndOrderFront:nil];
#else
    if (!media.preview.presentingViewController) {
        UIViewController *presenter = FFPresenter();
        if (!presenter) { FFFailed(reply, @"No active capture window"); return; }
        FFSharedMediaPreview *preview = [FFSharedMediaPreview new];
        if (media.appDisplay) {
            AVSampleBufferDisplayLayer *frames = [AVSampleBufferDisplayLayer new];
            frames.videoGravity = AVLayerVideoGravityResizeAspect;
            media.screenPreview = frames;
            preview.capture = frames;
        } else {
            AVCaptureVideoPreviewLayer *camera = [AVCaptureVideoPreviewLayer layerWithSession:media.session];
            camera.videoGravity = AVLayerVideoGravityResizeAspect;
            preview.capture = camera;
        }
        [presenter presentViewController:preview animated:YES completion:nil];
        media.preview = preview;
    }
#endif
    FFReady(reply);
}

static NSArray<AVVideoCodecType> *FFMediaStreamRecordingCodecs(AVCaptureMovieFileOutput *movie,
    AVCaptureConnection *video) {
    if (!video) return @[];
#if TARGET_OS_OSX
    // macOS exposes the active output settings but no codec capability list.
    id codec = [movie outputSettingsForConnection:video][AVVideoCodecKey];
    return [codec isKindOfClass:NSString.class] ? @[codec] : @[];
#else
    return movie.availableVideoCodecTypes;
#endif
}

static void FFMediaStreamCommand(uint64_t window, NSArray<NSString *> *parts, FFSystemReply reply) {
    NSString *op = FFField(parts, 1), *identifier = FFField(parts, 2), *input = FFField(parts, 3);
    if (!identifier.length || identifier.length > 20 || [identifier isEqual:@"0"]
        || [identifier rangeOfCharacterFromSet:[NSCharacterSet characterSetWithCharactersInString:@"0123456789"].invertedSet].location != NSNotFound) {
        FFFailed(reply, @"Invalid media stream identity"); return;
    }
    NSString *key = [NSString stringWithFormat:@"%@:%@", FFUInt(window), identifier];
    FFSharedMedia *media = FFMediaStreams[key];
    if ([op isEqual:@"capture"]) {
        BOOL display = [input isEqual:@"display"], camera = [input isEqual:@"camera"];
        BOOL hasVideo = camera || display;
        BOOL hasAudio = [input isEqual:@"microphone"] || (camera && [FFField(parts, 4) isEqual:@"1"]);
        if (display) {
#if TARGET_OS_OSX
            if ([FFField(parts, 4) isEqual:@"1"]) { FFUnavailable(reply, @"System audio with display capture"); return; }
            if (media || FFMediaStreams.count >= 8) { FFFailed(reply, @"Duplicate or excessive media stream"); return; }
            if (@available(macOS 10.15, *)) {
                if (!CGPreflightScreenCaptureAccess() && !CGRequestScreenCaptureAccess()) {
                    reply(@"denied", @[@"Screen recording permission was denied"]); return;
                }
            }
#else
            hasAudio = [FFField(parts, 4) isEqual:@"1"];
#endif
        }
        if (media || FFMediaStreams.count >= 8 || (!hasVideo && !hasAudio)) {
            FFFailed(reply, @"Invalid, duplicate or excessive media stream"); return;
        }
        media = [FFSharedMedia new];
        media.identifier = identifier;
        media.hasVideo = hasVideo;
        media.hasAudio = hasAudio;
        media.work = dispatch_queue_create("dev.ffcrate.capture.samples", DISPATCH_QUEUE_SERIAL);
        if (!FFMediaStreams) FFMediaStreams = [NSMutableDictionary dictionary];
        FFMediaStreams[key] = media;
#if !TARGET_OS_OSX
        if (display) {
            media.appDisplay = YES;
            FFReplayStart(media, key, reply); return;
        }
#endif
        NSMutableArray<AVMediaType> *needed = [NSMutableArray array];
        if (camera) [needed addObject:AVMediaTypeVideo];
        if (hasAudio) [needed addObject:AVMediaTypeAudio];
        BOOL back = [FFField(parts, 5) isEqual:@"back"];
        FFMediaStreamPermissions(needed, 0, ^(BOOL granted) {
            if (media.closed) { reply(@"cancelled", @[@"Media stream closed"]); return; }
            if (granted) FFMediaStreamStart(media, key, needed, back, display, reply);
            else {
                FFMediaStreamClose(media);
                [FFMediaStreams removeObjectForKey:key];
                reply(@"denied", @[@"Camera or microphone permission was denied"]);
            }
        });
        return;
    }
    if ([op isEqual:@"close"]) {
        FFMediaStreamClose(media);
        [FFMediaStreams removeObjectForKey:key];
        FFReady(reply); return;
    }
    if (!media.started || media.closed) { FFFailed(reply, @"Media stream is unavailable"); return; }
    if ([op isEqual:@"preview"]) { FFMediaStreamPreview(media, reply); return; }
    dispatch_async(media.work, ^{
        if (media.closed) { reply(@"cancelled", @[@"Media stream closed"]); return; }
        if ([op isEqual:@"pcm"] && media.hasAudio) { media.pcm = reply; return; }
        if ([op isEqual:@"stop_pcm"]) { media.pcm = nil; FFReady(reply); return; }
        if ([op isEqual:@"video"] && media.hasVideo && input.intValue > 0 && input.intValue <= 60) {
            media.timestamps = reply;
            media.nextVideo = 0;
            media.videoInterval = 1.0 / input.intValue;
            return;
        }
        if ([op isEqual:@"stop_video"]) { media.timestamps = nil; FFReady(reply); return; }
        if ([op isEqual:@"frame"]) { FFMediaStreamFrame(media, input, FFField(parts, 4), reply); return; }
        if ([op isEqual:@"audio"]) {
#if !TARGET_OS_OSX
            if (media.appDisplay) {
                media.screenAudioMuted = ![input isEqual:@"1"];
                FFReady(reply); return;
            }
#endif
            AVCaptureConnection *audio = [media.audio connectionWithMediaType:AVMediaTypeAudio];
            AVCaptureConnection *movie = [media.movie connectionWithMediaType:AVMediaTypeAudio];
            audio.enabled = movie.enabled = [input isEqual:@"1"];
            FFReady(reply); return;
        }
        if ([op isEqual:@"recording_formats"]) {
            NSMutableArray<NSString *> *formats = [NSMutableArray arrayWithObject:@"recording_formats"];
#if !TARGET_OS_OSX
            if (media.appDisplay) {
                if ([media canEncodeScreen]) [formats addObject:@"mov-h264"];
                reply(@"ready", formats); return;
            }
#endif
            AVCaptureConnection *video = [media.movie connectionWithMediaType:AVMediaTypeVideo];
            NSArray<AVVideoCodecType> *codecs = FFMediaStreamRecordingCodecs(media.movie, video);
            if ([codecs containsObject:AVVideoCodecTypeH264]) [formats addObject:@"mov-h264"];
            if ([codecs containsObject:AVVideoCodecTypeHEVC]) [formats addObject:@"mov-hevc"];
            reply(@"ready", formats); return;
        }
        if ([op isEqual:@"record"]) {
            if (media.recording) { FFFailed(reply, @"This stream is already recording"); return; }
#if !TARGET_OS_OSX
            if (media.appDisplay) {
                if (input.length && ![input isEqual:@"mov-h264"]) { FFUnavailable(reply, @"Requested recording format"); return; }
                media.recording = FFSystemFile(@"mov");
                media.nextRecordingCheck = 0;
                media.recordError = nil;
                media.recordEnded = NO;
                FFReady(reply); return;
            }
#endif
            if (!media.movie) { FFUnavailable(reply, @"Concurrent stream recording"); return; }
            if (input.length) {
                AVCaptureConnection *video = [media.movie connectionWithMediaType:AVMediaTypeVideo];
                AVVideoCodecType codec = [input isEqual:@"mov-h264"] ? AVVideoCodecTypeH264
                    : [input isEqual:@"mov-hevc"] ? AVVideoCodecTypeHEVC : nil;
                if (!codec || ![FFMediaStreamRecordingCodecs(media.movie, video) containsObject:codec]) {
                    FFUnavailable(reply, @"Requested recording format"); return;
                }
#if !TARGET_OS_OSX
                [media.movie setOutputSettings:@{AVVideoCodecKey: codec} forConnection:video];
#endif
            }
            media.recording = FFSystemFile(@"mov");
            media.recordError = nil;
            media.recordEnded = NO;
            [media.movie startRecordingToOutputFileURL:media.recording recordingDelegate:media];
            FFReady(reply); return;
        }
        if ([op isEqual:@"finish_recording"]) {
            if (!media.recording || media.finished) { FFFailed(reply, @"There is no recording to finish"); return; }
            media.finished = reply;
#if !TARGET_OS_OSX
            if (media.appDisplay) { [media finishScreen]; return; }
#endif
            if (media.movie.isRecording) [media.movie stopRecording];
            [media finishRecordReply];
            return;
        }
        FFFailed(reply, @"Unknown or unavailable media stream operation");
    });
}
