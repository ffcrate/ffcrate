#if TARGET_OS_OSX
extern NSView *ff_macos_video_parent(uint64_t);
@interface FFVideoClip : NSView
@end
@implementation FFVideoClip
- (BOOL)isFlipped { return YES; }
- (NSView *)hitTest:(NSPoint)point { return nil; }
@end
#else
@interface FFVideoClip : UIView
@end
@implementation FFVideoClip
@end
#endif

@interface FFSystemPlayer : NSObject
#if !TARGET_OS_OSX
<UIAdaptivePresentationControllerDelegate>
#endif
@property(nonatomic,strong) AVPlayer *player;
@property(nonatomic,strong) id endNotice;
@property(nonatomic,strong) id closeNotice;
@property(nonatomic,copy) NSString *key;
@property(nonatomic) uint64_t window;
@property(nonatomic) BOOL ended;
@property(nonatomic) BOOL loop;
@property(nonatomic) BOOL wantsPlay;
@property(nonatomic) float rate;
@property(nonatomic) BOOL inlineVideo;
@property(nonatomic, strong) FFVideoClip *clipView;
@property(nonatomic, strong) AVPlayerLayer *videoLayer;
@property(nonatomic, strong) AVPictureInPictureController *pip;
#if TARGET_OS_OSX
@property(nonatomic,strong) NSWindow *panel;
#else
@property(nonatomic,strong) AVPlayerViewController *controller;
#endif
@end

static NSMutableDictionary<NSString *, FFSystemPlayer *> *players;
static NSMutableDictionary<NSString *, AVAudioRecorder *> *recorders;
static NSMutableSet<NSString *> *pendingRecorders;

static NSString *FFMediaKey(uint64_t window, NSString *tag) {
    return [NSString stringWithFormat:@"%@:%@", FFUInt(window), tag];
}

#include "camera_apple.h"
#include "media_session_apple.h"
#include "gl_apple.h"

static void FFPlayerClose(NSString *key) {
    FFSystemPlayer *entry = players[key];
    if (!entry) return;
    [players removeObjectForKey:key];
    FFMediaClear(entry);
    [entry.pip stopPictureInPicture];
    if (entry.endNotice) [NSNotificationCenter.defaultCenter removeObserver:entry.endNotice];
    if (entry.closeNotice) [NSNotificationCenter.defaultCenter removeObserver:entry.closeNotice];
    [entry.player pause];
    [entry.clipView removeFromSuperview];
    entry.videoLayer.player = nil;
    [entry.player replaceCurrentItemWithPlayerItem:nil];
#if TARGET_OS_OSX
    [entry.panel close];
#else
    if (entry.controller.presentingViewController && !entry.controller.isBeingDismissed) {
        [entry.controller dismissViewControllerAnimated:YES completion:nil];
    }
#endif
}

@implementation FFSystemPlayer
#if !TARGET_OS_OSX
- (void)presentationControllerDidDismiss:(UIPresentationController *)controller {
    if (self.inlineVideo) { self.controller = nil; self.clipView.hidden = NO; }
    else FFPlayerClose(self.key);
}
#endif
@end

static void FFPlayerOpen(uint64_t window, NSArray<NSString *> *args, FFSystemReply reply) {
    NSString *key = FFMediaKey(window, FFField(args, 1));
    NSURL *url = FFMediaURL(FFField(args, 3));
    BOOL video = [FFField(args, 2) isEqualToString:@"video"];
    if (!url || (!video && ![FFField(args, 2) isEqualToString:@"audio"])) {
        FFFailed(reply, @"Invalid media source"); return;
    }
    if (!players) players = [NSMutableDictionary dictionary];
    FFPlayerClose(key);
    FFSystemPlayer *entry = [FFSystemPlayer new];
    entry.key = key; entry.window = window; entry.rate = 1;
    entry.loop = [FFField(args, 5) isEqualToString:@"1"];
    entry.wantsPlay = [FFField(args, 4) isEqualToString:@"1"];
    AVPlayerItem *item = [AVPlayerItem playerItemWithURL:url];
    entry.player = [AVPlayer playerWithPlayerItem:item];
    entry.player.muted = [FFField(args, 6) isEqualToString:@"1"];
    __weak FFSystemPlayer *weak = entry;
    entry.endNotice = [NSNotificationCenter.defaultCenter addObserverForName:AVPlayerItemDidPlayToEndTimeNotification
        object:item queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *notice) {
            FFSystemPlayer *current = weak;
            if (current.loop) {
                [current.player seekToTime:kCMTimeZero completionHandler:^(BOOL finished) {
                    dispatch_async(dispatch_get_main_queue(), ^{
                        if (finished && players[key] == current && current.wantsPlay) [current.player playImmediatelyAtRate:current.rate];
                    });
                }];
            } else current.ended = YES;
        }];
    players[key] = entry;
    entry.inlineVideo = video && [FFField(args, 8) isEqualToString:@"inline"];
    if (video && !entry.inlineVideo) {
#if TARGET_OS_OSX
        NSWindow *parent = NSApp.keyWindow;
        NSWindow *panel = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 680, 420)
            styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable
            backing:NSBackingStoreBuffered defer:NO];
        panel.releasedWhenClosed = NO;
        panel.title = @"Video playback";
        AVPlayerView *view = [[AVPlayerView alloc] initWithFrame:panel.contentView.bounds];
        view.player = entry.player;
        panel.contentView = view;
        entry.panel = panel;
        entry.closeNotice = [NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification
            object:panel queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *notice) {
                FFSystemPlayer *current = weak;
                current.panel = nil;
                if (players[key] == current) FFPlayerClose(key);
            }];
        if (parent) [parent addChildWindow:panel ordered:NSWindowAbove];
        [panel center];
        [panel makeKeyAndOrderFront:nil];
#else
        UIViewController *presenter = FFPresenter();
        if (!presenter) { FFPlayerClose(key); FFFailed(reply, @"No active video window"); return; }
        AVPlayerViewController *controller = [AVPlayerViewController new];
        controller.player = entry.player;
        controller.allowsPictureInPicturePlayback = YES;
        controller.modalPresentationStyle = UIModalPresentationPageSheet;
        entry.controller = controller;
        [presenter presentViewController:controller animated:YES completion:nil];
        controller.presentationController.delegate = entry;
#endif
    }
    int64_t resume = MAX(0, FFField(args, 7).longLongValue);
    if (resume > 0) {
        [entry.player seekToTime:CMTimeMake(resume, 1000) completionHandler:^(BOOL finished) {
            dispatch_async(dispatch_get_main_queue(), ^{
                FFSystemPlayer *current = weak;
                if (finished && players[key] == current && current.wantsPlay) [current.player playImmediatelyAtRate:current.rate];
            });
        }];
    } else if (entry.wantsPlay) [entry.player playImmediatelyAtRate:entry.rate];
    FFReady(reply);
}

void ff_video_layout(uint64_t window, const FFVideoPlacement *items, size_t count) {
#if TARGET_OS_OSX
    NSView *parent = ff_macos_video_parent(window);
#else
    UIView *parent = ff_mobile_system_window().rootViewController.view;
#endif
    for (FFSystemPlayer *entry in players.allValues) {
        if (entry.window == window && entry.inlineVideo) entry.clipView.hidden = YES;
    }
    for (FFInlineCamera *camera in inlineCameras.allValues)
        if (camera.window == window) camera.clipView.hidden = YES;
    for (FFGLPlacement *surface in ffGLSurfaces.allValues)
        if (surface.window == window) surface.clipView.hidden = YES;
    if (!parent) return;
    for (size_t i = 0; i < count; ++i) {
        FFVideoPlacement item = items[i];
        NSString *key = FFMediaKey(window, FFUInt(item.player));
        FFGLPlacement *gl = ffGLSurfaces[key];
        if (gl && item.clip.width > 0 && item.clip.height > 0) { FFGLPlace(gl, item, (FFVideoClip *)parent); continue; }
        FFInlineCamera *camera = inlineCameras[key];
        if (camera.preview && item.clip.width > 0 && item.clip.height > 0) {
            if (!camera.clipView) {
                camera.clipView = [FFVideoClip new];
#if TARGET_OS_OSX
                camera.clipView.wantsLayer = YES;
#else
                camera.clipView.userInteractionEnabled = NO;
#endif
                camera.clipView.layer.masksToBounds = YES;
                [camera.clipView.layer addSublayer:camera.preview];
                [parent addSubview:camera.clipView];
            }
            [CATransaction begin]; [CATransaction setDisableActions:YES];
            camera.clipView.frame = CGRectMake(item.clip.x, item.clip.y, item.clip.width, item.clip.height);
            camera.preview.frame = CGRectMake(item.frame.x - item.clip.x, item.frame.y - item.clip.y, item.frame.width, item.frame.height);
            camera.clipView.hidden = NO;
            [CATransaction commit];
            continue;
        }
        FFSystemPlayer *entry = players[key];
        if (!entry.inlineVideo || item.clip.width <= 0 || item.clip.height <= 0) continue;
        if (!entry.clipView) {
            entry.clipView = [FFVideoClip new];
#if TARGET_OS_OSX
            entry.clipView.wantsLayer = YES;
#else
            entry.clipView.userInteractionEnabled = NO;
#endif
            entry.clipView.layer.masksToBounds = YES;
            entry.videoLayer = [AVPlayerLayer playerLayerWithPlayer:entry.player];
            [entry.clipView.layer addSublayer:entry.videoLayer];
            [parent addSubview:entry.clipView];
        }
        CGRect clip = CGRectMake(item.clip.x, item.clip.y, item.clip.width, item.clip.height);
        [CATransaction begin];
        [CATransaction setDisableActions:YES];
        entry.clipView.frame = clip;
        entry.videoLayer.frame = CGRectMake(item.frame.x - item.clip.x, item.frame.y - item.clip.y,
            item.frame.width, item.frame.height);
#if TARGET_OS_OSX
        entry.clipView.hidden = entry.panel != nil;
#else
        entry.clipView.hidden = entry.controller != nil;
#endif
        [CATransaction commit];
    }
}

static void FFFullscreenVideo(FFSystemPlayer *entry, BOOL enabled, FFSystemReply reply) {
#if TARGET_OS_OSX
    if (!entry.inlineVideo && entry.panel) {
        if (((entry.panel.styleMask & NSWindowStyleMaskFullScreen) != 0) != enabled) [entry.panel toggleFullScreen:nil];
    } else if (enabled && !entry.panel) {
        NSWindow *panel = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 680, 420)
            styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable
            backing:NSBackingStoreBuffered defer:NO];
        panel.releasedWhenClosed = NO;
        AVPlayerView *view = [AVPlayerView new];
        view.player = entry.player; panel.contentView = view; entry.panel = panel;
        entry.clipView.hidden = YES;
        __weak FFSystemPlayer *weak = entry;
        entry.closeNotice = [NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification
            object:panel queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *notice) {
                FFSystemPlayer *current = weak;
                if (current.closeNotice) [NSNotificationCenter.defaultCenter removeObserver:current.closeNotice];
                current.closeNotice = nil; current.panel = nil; current.clipView.hidden = NO;
            }];
        [panel center]; [panel makeKeyAndOrderFront:nil]; [panel toggleFullScreen:nil];
    } else if (!enabled) [entry.panel close];
#else
    if (enabled && !entry.controller) {
        UIViewController *presenter = FFPresenter();
        if (!presenter) { FFFailed(reply, @"No active video window"); return; }
        AVPlayerViewController *controller = [AVPlayerViewController new];
        controller.player = entry.player; controller.modalPresentationStyle = UIModalPresentationFullScreen;
        entry.controller = controller; entry.clipView.hidden = YES;
        [presenter presentViewController:controller animated:YES completion:nil];
        controller.presentationController.delegate = entry;
    } else if (!enabled && entry.inlineVideo && entry.controller) {
        [entry.controller dismissViewControllerAnimated:YES completion:^{
            entry.controller = nil; entry.clipView.hidden = NO;
        }];
    }
#endif
    FFReady(reply);
}

static NSString *FFMilliseconds(CMTime time) {
    double seconds = CMTimeGetSeconds(time);
    return isfinite(seconds) && seconds >= 0 ? FFUInt((uint64_t)llround(seconds * 1000)) : @"";
}

static void FFPlayerStatus(FFSystemPlayer *entry, FFSystemReply reply) {
    AVPlayer *player = entry.player;
    AVPlayerItem *item = player.currentItem;
    NSString *phase = item.status == AVPlayerItemStatusFailed ? @"failed" : entry.ended ? @"ended"
        : item.status != AVPlayerItemStatusReadyToPlay ? @"loading"
        : player.timeControlStatus == AVPlayerTimeControlStatusPlaying ? @"playing" : @"paused";
    NSValue *buffer = item.loadedTimeRanges.lastObject;
    NSString *position = FFMilliseconds(player.currentTime);
    reply(@"ready", @[phase, position.length ? position : @"0", FFMilliseconds(item.duration),
        buffer ? FFMilliseconds(CMTimeRangeGetEnd(buffer.CMTimeRangeValue)) : @""]);
}

static void FFPlayerControl(FFSystemPlayer *entry, NSArray<NSString *> *args, FFSystemReply reply) {
    NSString *op = FFField(args, 2), *value = FFField(args, 3);
    AVPlayer *player = entry.player;
    if ([op isEqualToString:@"play"]) {
        entry.wantsPlay = YES;
        if (entry.ended) [player seekToTime:kCMTimeZero];
        entry.ended = NO;
        [player playImmediatelyAtRate:entry.rate];
    } else if ([op isEqualToString:@"pause"]) { entry.wantsPlay = NO; [player pause]; }
    else if ([op isEqualToString:@"seek"]) {
        int64_t ms = MAX(0, value.longLongValue);
        entry.ended = NO;
        [player seekToTime:CMTimeMake(ms, 1000) toleranceBefore:kCMTimeZero toleranceAfter:kCMTimeZero
            completionHandler:^(BOOL finished) {
                if (finished) FFReady(reply); else reply(@"cancelled", @[@"Seek was superseded"]);
            }];
        return;
    } else if ([op isEqualToString:@"volume"]) player.volume = MIN(1, MAX(0, value.floatValue));
    else if ([op isEqualToString:@"mute"]) player.muted = [value isEqualToString:@"1"];
    else if ([op isEqualToString:@"loop"]) entry.loop = [value isEqualToString:@"1"];
    else if ([op isEqualToString:@"rate"]) {
        entry.rate = MIN(4, MAX(0.25, value.floatValue));
        if (player.rate != 0) player.rate = entry.rate;
    } else if ([op isEqualToString:@"fullscreen"]) { FFFullscreenVideo(entry, [value isEqualToString:@"1"], reply); return; }
    else if ([op isEqualToString:@"media_session"]) { FFMediaSession(entry, args, reply); return; }
    else if ([op isEqualToString:@"pip"]) { FFPictureInPicture(entry, [value isEqualToString:@"1"], reply); return; }
    else if ([op isEqualToString:@"subtitle_language"]) { FFSubtitleLanguage(entry, value, reply); return; }
    else if ([op isEqualToString:@"web_vtt"]) { FFUnavailable(reply, @"Attaching external WebVTT tracks"); return; }
    else { FFFailed(reply, @"Unknown player control"); return; }
    if (ffSystemMediaOwner == entry) FFMediaNowPlaying(entry);
    FFReady(reply);
}

static void FFRecord(uint64_t window, NSArray<NSString *> *args, FFSystemReply reply) {
    if (!recorders) recorders = [NSMutableDictionary dictionary];
    if (!pendingRecorders) pendingRecorders = [NSMutableSet set];
    NSString *key = FFMediaKey(window, FFField(args, 1)), *op = FFField(args, 2);
    AVAudioRecorder *recorder = recorders[key];
    if ([op isEqualToString:@"start"]) {
        if (recorder || [pendingRecorders containsObject:key]) { FFFailed(reply, @"Recorder is already active"); return; }
        if (![NSBundle.mainBundle.infoDictionary[@"NSMicrophoneUsageDescription"] length]) {
            reply(@"denied", @[@"Declare a microphone usage description in the application bundle"]); return;
        }
        [pendingRecorders addObject:key];
        [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
            dispatch_async(dispatch_get_main_queue(), ^{
                if (![pendingRecorders containsObject:key]) { reply(@"cancelled", @[@"Recorder was released"]); return; }
                [pendingRecorders removeObject:key];
                if (!granted) { reply(@"denied", @[@"Microphone permission was denied"]); return; }
                NSError *error = nil;
#if !TARGET_OS_OSX
                AVAudioSession *session = AVAudioSession.sharedInstance;
                if (![session setCategory:AVAudioSessionCategoryPlayAndRecord error:&error]
                    || ![session setActive:YES error:&error]) { FFFailed(reply, error.localizedDescription); return; }
#endif
                NSURL *file = FFSystemFile(@"m4a");
                NSDictionary *settings = @{ AVFormatIDKey: @(kAudioFormatMPEG4AAC), AVSampleRateKey: @44100,
                    AVNumberOfChannelsKey: @1, AVEncoderBitRateKey: @96000 };
                AVAudioRecorder *active = [[AVAudioRecorder alloc] initWithURL:file settings:settings error:&error];
                if (!active || ![active recordForDuration:60 * 60]) { FFFailed(reply, error.localizedDescription); return; }
                recorders[key] = active;
                reply(@"ready", @[@"recording"]);
            });
        }];
    } else if ([op isEqualToString:@"cancel"]) {
        [pendingRecorders removeObject:key];
        [recorder stop];
        [recorder deleteRecording];
        [recorders removeObjectForKey:key];
        FFReady(reply);
    } else if ([op isEqualToString:@"stop"] && recorder) {
        [recorder stop];
        [recorders removeObjectForKey:key];
        reply(@"ready", @[recorder.url.path, @"audio/mp4"]);
    } else FFFailed(reply, @"Recorder is inactive");
}

#if !TARGET_OS_OSX
@interface FFSystemCapture : NSObject <UIImagePickerControllerDelegate, UINavigationControllerDelegate>
@property(nonatomic,strong) UIImagePickerController *picker;
@property(nonatomic,copy) FFSystemReply reply;
@property(nonatomic) uint64_t window;
@end
static FFSystemCapture *activeCapture;

@implementation FFSystemCapture
- (void)imagePickerControllerDidCancel:(UIImagePickerController *)picker {
    FFSystemReply reply = self.reply;
    [picker dismissViewControllerAnimated:YES completion:nil];
    activeCapture = nil;
    reply(@"cancelled", @[@"Capture cancelled"]);
}
- (void)imagePickerController:(UIImagePickerController *)picker didFinishPickingMediaWithInfo:(NSDictionary<UIImagePickerControllerInfoKey,id> *)info {
    FFSystemReply reply = self.reply;
    NSURL *source = info[UIImagePickerControllerMediaURL];
    UIImage *image = info[UIImagePickerControllerOriginalImage];
    [picker dismissViewControllerAnimated:YES completion:nil];
    activeCapture = nil;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        NSError *error = nil;
        NSURL *file = FFSystemFile(source ? @"mov" : @"jpg");
        BOOL written;
        if (source) written = [NSFileManager.defaultManager copyItemAtURL:source toURL:file error:&error];
        else written = [UIImageJPEGRepresentation(image, 0.9) writeToURL:file options:NSDataWritingAtomic error:&error];
        if (written) reply(@"ready", @[file.path, source ? @"video/quicktime" : @"image/jpeg"]);
        else FFFailed(reply, error.localizedDescription ?: @"Camera returned no file");
    });
}
@end

static void FFCamera(uint64_t window, NSArray<NSString *> *args, FFSystemReply reply) {
    NSString *command = FFField(args, 1);
    if ([command isEqualToString:@"close"]) {
        if (activeCapture.window == window) [activeCapture imagePickerControllerDidCancel:activeCapture.picker];
        FFReady(reply);
        return;
    }
    BOOL video = [command isEqualToString:@"video"];
    if (!video && ![command isEqualToString:@"photo"]) { FFUnavailable(reply, @"Inline camera preview"); return; }
    if (activeCapture || ![UIImagePickerController isSourceTypeAvailable:UIImagePickerControllerSourceTypeCamera]) {
        FFUnavailable(reply, @"Camera capture"); return;
    }
    NSDictionary *config = NSBundle.mainBundle.infoDictionary;
    if (![config[@"NSCameraUsageDescription"] length] || (video && ![config[@"NSMicrophoneUsageDescription"] length])) {
        reply(@"denied", @[@"Declare the camera and microphone usage descriptions in the application bundle"]);
        return;
    }
    FFSystemCapture *capture = [FFSystemCapture new];
    capture.window = window; capture.reply = reply; activeCapture = capture;
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeVideo completionHandler:^(BOOL granted) {
        dispatch_async(dispatch_get_main_queue(), ^{
            if (activeCapture != capture) return;
            if (!granted) { activeCapture = nil; reply(@"denied", @[@"Camera permission was denied"]); return; }
            UIViewController *presenter = FFPresenter();
            if (!presenter) { activeCapture = nil; FFFailed(reply, @"No active camera window"); return; }
            UIImagePickerController *picker = [UIImagePickerController new];
            picker.sourceType = UIImagePickerControllerSourceTypeCamera;
            picker.mediaTypes = @[video ? @"public.movie" : @"public.image"];
            UIImagePickerControllerCameraDevice facing = [FFField(args, 2) isEqualToString:@"front"]
                ? UIImagePickerControllerCameraDeviceFront : UIImagePickerControllerCameraDeviceRear;
            if ([UIImagePickerController isCameraDeviceAvailable:facing]) picker.cameraDevice = facing;
            picker.delegate = capture;
            picker.modalPresentationStyle = UIModalPresentationFullScreen;
            capture.picker = picker;
            [presenter presentViewController:picker animated:YES completion:nil];
        });
    }];
}
#endif

static void FFSavePNG(CGImageRef image, FFSystemReply reply) {
    NSURL *file = FFSystemFile(@"png");
    CGImageDestinationRef destination = CGImageDestinationCreateWithURL((__bridge CFURLRef)file, CFSTR("public.png"), 1, NULL);
    if (!destination) { FFFailed(reply, @"Could not create a PNG file"); return; }
    CGImageDestinationAddImage(destination, image, NULL);
    BOOL written = CGImageDestinationFinalize(destination);
    CFRelease(destination);
    if (written) reply(@"ready", @[file.path, @"image/png"]);
    else { [NSFileManager.defaultManager removeItemAtURL:file error:nil]; FFFailed(reply, @"PNG encoding failed"); }
}

static void FFThumbnail(NSArray<NSString *> *args, FFSystemReply reply) {
    NSURL *url = FFMediaURL(FFField(args, 1));
    if (!url) { FFFailed(reply, @"Invalid video source"); return; }
    AVAssetImageGenerator *generator = [AVAssetImageGenerator assetImageGeneratorWithAsset:[AVURLAsset URLAssetWithURL:url options:nil]];
    generator.appliesPreferredTrackTransform = YES;
    generator.maximumSize = CGSizeMake(MIN(4096, MAX(1, [FFField(args, 3) intValue])), MIN(4096, MAX(1, [FFField(args, 4) intValue])));
    CMTime time = CMTimeMake(MAX(0, [FFField(args, 2) longLongValue]), 1000);
    [generator generateCGImagesAsynchronouslyForTimes:@[[NSValue valueWithCMTime:time]]
        completionHandler:^(CMTime requested, CGImageRef image, CMTime actual, AVAssetImageGeneratorResult result, NSError *error) {
            // Retain the generator until the asynchronous request is delivered.
            (void)generator;
            if (image && result == AVAssetImageGeneratorSucceeded) FFSavePNG(image, reply);
            else FFFailed(reply, error.localizedDescription ?: @"No video frame is available at this time");
        }];
}

static void FFTransformImage(NSArray<NSString *> *args, FFSystemReply reply) {
    NSURL *url = FFMediaURL(FFField(args, 1));
    if (!url.isFileURL) { FFFailed(reply, @"Materialize the image as a local file first"); return; }
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        CGImageSourceRef input = CGImageSourceCreateWithURL((__bridge CFURLRef)url, NULL);
        if (!input) { FFFailed(reply, @"Could not decode the image"); return; }
        NSDictionary *meta = CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(input, 0, NULL));
        uint64_t w = [meta[(__bridge NSString *)kCGImagePropertyPixelWidth] unsignedLongLongValue];
        uint64_t h = [meta[(__bridge NSString *)kCGImagePropertyPixelHeight] unsignedLongLongValue];
        if (!w || !h || w > 16777216 / h) {
            CFRelease(input); FFFailed(reply, @"Image exceeds its pixel limit"); return;
        }
        NSDictionary *options = @{ (__bridge NSString *)kCGImageSourceCreateThumbnailFromImageAlways: @YES,
            (__bridge NSString *)kCGImageSourceCreateThumbnailWithTransform: @YES,
            (__bridge NSString *)kCGImageSourceThumbnailMaxPixelSize: @(MAX(w, h)) };
        CGImageRef image = CGImageSourceCreateThumbnailAtIndex(input, 0, (__bridge CFDictionaryRef)options);
        CFRelease(input);
        if (!image) { FFFailed(reply, @"Could not decode the image"); return; }
        NSInteger x = [FFField(args, 6) integerValue], y = [FFField(args, 7) integerValue];
        NSInteger sw = FFField(args, 8).length ? [FFField(args, 8) integerValue] : (NSInteger)CGImageGetWidth(image);
        NSInteger sh = FFField(args, 9).length ? [FFField(args, 9) integerValue] : (NSInteger)CGImageGetHeight(image);
        if (x < 0 || y < 0 || sw < 1 || sh < 1 || x > (NSInteger)CGImageGetWidth(image) - sw || y > (NSInteger)CGImageGetHeight(image) - sh) {
            CGImageRelease(image); FFFailed(reply, @"Crop is outside the image"); return;
        }
        CGImageRef crop = CGImageCreateWithImageInRect(image, CGRectMake(x, y, sw, sh));
        CGImageRelease(image);
        NSInteger rotation = [FFField(args, 2) integerValue];
        NSInteger maxWidth = [FFField(args, 4) integerValue], maxHeight = [FFField(args, 5) integerValue];
        if (!crop || rotation < 0 || rotation > 270 || rotation % 90 || maxWidth < 1 || maxHeight < 1) {
            if (crop) CGImageRelease(crop);
            FFFailed(reply, @"Invalid image transform"); return;
        }
        BOOL vertical = rotation % 180 != 0;
        double width = vertical ? sh : sw, height = vertical ? sw : sh;
        double scale = MIN(1, MIN(maxWidth / width, maxHeight / height));
        size_t dw = (size_t)MAX(1, round(width * scale)), dh = (size_t)MAX(1, round(height * scale));
        CGColorSpaceRef colors = CGColorSpaceCreateDeviceRGB();
        CGContextRef context = CGBitmapContextCreate(NULL, dw, dh, 8, 0, colors, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
        CGColorSpaceRelease(colors);
        if (!context) { CGImageRelease(crop); FFFailed(reply, @"Could not allocate an image"); return; }
        CGContextTranslateCTM(context, dw / 2.0, dh / 2.0);
        NSString *flip = FFField(args, 3);
        CGContextScaleCTM(context, [flip containsString:@"x"] ? -1 : 1, [flip containsString:@"y"] ? -1 : 1);
        CGContextRotateCTM(context, -rotation * M_PI / 180);
        double paintWidth = vertical ? dh : dw, paintHeight = vertical ? dw : dh;
        CGContextDrawImage(context, CGRectMake(-paintWidth / 2, -paintHeight / 2, paintWidth, paintHeight), crop);
        CGImageRelease(crop);
        CGImageRef result = CGBitmapContextCreateImage(context);
        CGContextRelease(context);
        if (result) { FFSavePNG(result, reply); CGImageRelease(result); }
        else FFFailed(reply, @"Could not transform the image");
    });
}

static void FFLivePhoto(NSString *identifier, BOOL network, FFSystemReply reply) {
    if (!identifier.length) { FFFailed(reply, @"A Photos asset identifier is required"); return; }
    if (![NSBundle.mainBundle.infoDictionary[@"NSPhotoLibraryUsageDescription"] length]) {
        reply(@"denied", @[@"Declare a photo library usage description in the application bundle"]); return;
    }
    void (^load)(PHAuthorizationStatus) = ^(PHAuthorizationStatus status) {
        if (status != PHAuthorizationStatusAuthorized && status != PHAuthorizationStatusLimited) {
            reply(@"denied", @[@"Photo library permission was denied"]); return;
        }
        PHAsset *asset = [PHAsset fetchAssetsWithLocalIdentifiers:@[identifier] options:nil].firstObject;
        if (!asset || !(asset.mediaSubtypes & PHAssetMediaSubtypePhotoLive)) {
            FFFailed(reply, @"The asset is not an accessible Live Photo"); return;
        }
        PHAssetResource *still = nil, *video = nil;
        for (PHAssetResource *resource in [PHAssetResource assetResourcesForAsset:asset]) {
            if (resource.type == PHAssetResourceTypePhoto) still = resource;
            if (resource.type == PHAssetResourceTypePairedVideo) video = resource;
        }
        if (!still || !video) { FFFailed(reply, @"The Live Photo companion resources are unavailable"); return; }
        NSString *extension = still.originalFilename.pathExtension.lowercaseString;
        if (![@[@"heic", @"jpeg", @"jpg", @"png"] containsObject:extension]) extension = @"image";
        NSURL *photoURL = FFSystemFile(extension);
        NSURL *videoURL = FFSystemFile(@"mov");
        PHAssetResourceManager *manager = PHAssetResourceManager.defaultManager;
        PHAssetResourceRequestOptions *options = [PHAssetResourceRequestOptions new];
        options.networkAccessAllowed = network;
        [manager writeDataForAssetResource:still toFile:photoURL options:options completionHandler:^(NSError *error) {
            if (error) {
                [NSFileManager.defaultManager removeItemAtURL:photoURL error:nil];
                FFFailed(reply, error.localizedDescription); return;
            }
            [manager writeDataForAssetResource:video toFile:videoURL options:options completionHandler:^(NSError *failure) {
                if (failure) {
                    [NSFileManager.defaultManager removeItemAtURL:photoURL error:nil];
                    [NSFileManager.defaultManager removeItemAtURL:videoURL error:nil];
                    FFFailed(reply, failure.localizedDescription);
                } else reply(@"ready", @[photoURL.path, videoURL.path]);
            }];
        }];
    };
    PHAuthorizationStatus status = [PHPhotoLibrary authorizationStatusForAccessLevel:PHAccessLevelReadWrite];
    if (status == PHAuthorizationStatusNotDetermined) [PHPhotoLibrary requestAuthorizationForAccessLevel:PHAccessLevelReadWrite handler:load];
    else load(status);
}

@interface FFLivePreview : NSObject
#if !TARGET_OS_OSX
<UIAdaptivePresentationControllerDelegate>
#endif
@property(nonatomic) uint64_t window;
@property(nonatomic) PHLivePhotoRequestID request;
@property(nonatomic,copy) FFSystemReply pending;
@property(nonatomic,strong) PHLivePhotoView *view;
#if TARGET_OS_OSX
@property(nonatomic,strong) NSWindow *panel;
@property(nonatomic,strong) id notice;
#else
@property(nonatomic,strong) UIViewController *panel;
#endif
- (void)close;
@end

static NSMutableDictionary<NSNumber *, FFLivePreview *> *livePreviews;

@implementation FFLivePreview
- (void)close {
    if (livePreviews[@(self.window)] != self) return;
    [livePreviews removeObjectForKey:@(self.window)];
    FFSystemReply reply = self.pending;
    self.pending = nil;
    if (reply) {
        [PHLivePhoto cancelLivePhotoRequestWithRequestID:self.request];
        reply(@"cancelled", @[@"Live Photo preview closed"]);
    }
    [self.view stopPlayback];
#if TARGET_OS_OSX
    if (self.notice) [NSNotificationCenter.defaultCenter removeObserver:self.notice];
    [self.panel close];
#else
    if (self.panel.presentingViewController && !self.panel.isBeingDismissed) {
        [self.panel dismissViewControllerAnimated:YES completion:nil];
    }
#endif
}
#if !TARGET_OS_OSX
- (void)presentationControllerDidDismiss:(UIPresentationController *)controller { [self close]; }
#endif
@end

static void FFPreviewLivePhoto(uint64_t window, NSArray<NSString *> *args, FFSystemReply reply) {
    NSURL *still = FFMediaURL(FFField(args, 1)), *motion = FFMediaURL(FFField(args, 2));
    if (!still.isFileURL || !motion.isFileURL) { FFFailed(reply, @"Live Photo requires a pair of local files"); return; }
    if (!livePreviews) livePreviews = [NSMutableDictionary dictionary];
    if (livePreviews[@(window)]) { FFFailed(reply, @"Close the active Live Photo preview first"); return; }
    FFLivePreview *entry = [FFLivePreview new];
    entry.window = window; entry.pending = reply;
    livePreviews[@(window)] = entry;
    BOOL muted = [FFField(args, 3) isEqualToString:@"1"];
    __weak FFLivePreview *weak = entry;
    entry.request = [PHLivePhoto requestLivePhotoWithResourceFileURLs:@[still, motion] placeholderImage:nil
        targetSize:CGSizeZero contentMode:PHImageContentModeAspectFit resultHandler:^(PHLivePhoto *photo, NSDictionary *info) {
        if ([info[PHLivePhotoInfoIsDegradedKey] boolValue]) return;
        dispatch_async(dispatch_get_main_queue(), ^{
            FFLivePreview *current = weak;
            if (!current.pending) return;
            current.pending = nil;
            if (!photo) {
                [current close];
                if ([info[PHLivePhotoInfoCancelledKey] boolValue]) reply(@"cancelled", @[@"Live Photo loading cancelled"]);
                else FFFailed(reply, [info[PHLivePhotoInfoErrorKey] localizedDescription] ?: @"The files are not a playable Live Photo pair");
                return;
            }
            PHLivePhotoView *view = [PHLivePhotoView new];
            view.livePhoto = photo; view.muted = muted;
            current.view = view;
#if TARGET_OS_OSX
            NSWindow *panel = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 620, 420)
                styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable
                backing:NSBackingStoreBuffered defer:NO];
            panel.releasedWhenClosed = NO; panel.title = @"Live Photo"; panel.contentView = view;
            current.panel = panel;
            current.notice = [NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification
                object:panel queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *notice) {
                    FFLivePreview *preview = weak;
                    preview.panel = nil;
                    [preview close];
                }];
            [panel center]; [panel makeKeyAndOrderFront:nil];
            [view startPlaybackWithStyle:PHLivePhotoViewPlaybackStyleFull];
#else
            UIViewController *presenter = FFPresenter();
            if (!presenter) { [current close]; FFFailed(reply, @"No active Live Photo window"); return; }
            UIViewController *content = [UIViewController new];
            content.view = view;
            content.title = @"Live Photo";
            content.navigationItem.rightBarButtonItem = [[UIBarButtonItem alloc] initWithBarButtonSystemItem:UIBarButtonSystemItemDone
                target:current action:@selector(close)];
            UINavigationController *panel = [[UINavigationController alloc] initWithRootViewController:content];
            panel.modalPresentationStyle = UIModalPresentationPageSheet;
            current.panel = panel;
            [presenter presentViewController:panel animated:YES completion:^{
                if (weak.view == view) [view startPlaybackWithStyle:PHLivePhotoViewPlaybackStyleFull];
            }];
            panel.presentationController.delegate = current;
#endif
            FFReady(reply);
        });
    }];
}

static void FFMediaCloseWindow(uint64_t window) {
    [livePreviews[@(window)] close];
    NSString *prefix = [FFUInt(window) stringByAppendingString:@":"];
    for (NSString *key in ffGLSurfaces.allKeys) if ([key hasPrefix:prefix]) FFGLClose(key);
    for (NSString *key in inlineCameras.allKeys) if ([key hasPrefix:prefix]) FFInlineCameraClose(key);
    for (NSString *key in players.allKeys) if ([key hasPrefix:prefix]) FFPlayerClose(key);
    for (NSString *key in recorders.allKeys) if ([key hasPrefix:prefix]) {
        AVAudioRecorder *recording = recorders[key];
        [recording stop]; [recording deleteRecording];
        [recorders removeObjectForKey:key];
    }
    for (NSString *key in pendingRecorders.allObjects) if ([key hasPrefix:prefix]) [pendingRecorders removeObject:key];
#if !TARGET_OS_OSX
    if (activeCapture && activeCapture.window == window) [activeCapture imagePickerControllerDidCancel:activeCapture.picker];
#endif
}

static void FFMediaCapabilities(NSMutableArray<NSString *> *names) {
    [names addObjectsFromArray:@[@"player_open", @"player_control", @"player_status", @"player_close",
        @"record", @"thumbnail", @"image_transform", @"live_photo", @"live_photo_preview", @"live_photo_close", @"gl_surface"]];
    if ([AVCaptureDevice defaultDeviceWithMediaType:AVMediaTypeVideo]) [names addObjectsFromArray:@[@"camera", @"barcodes"]];
}

static BOOL FFMediaDispatch(uint64_t window, NSString *op, NSArray<NSString *> *args, FFSystemReply reply) {
    if ([op isEqualToString:@"player_open"]) FFPlayerOpen(window, args, reply);
    else if ([op hasPrefix:@"player_"]) {
        NSString *key = FFMediaKey(window, FFField(args, 1));
        FFSystemPlayer *player = players[key];
        if ([op isEqualToString:@"player_close"]) { FFPlayerClose(key); FFReady(reply); }
        else if (!player) FFFailed(reply, @"Player is closed");
        else if ([op isEqualToString:@"player_control"]) FFPlayerControl(player, args, reply);
        else if ([op isEqualToString:@"player_status"]) FFPlayerStatus(player, reply);
        else return NO;
    } else if ([op isEqualToString:@"record"]) FFRecord(window, args, reply);
    else if ([op isEqualToString:@"thumbnail"]) FFThumbnail(args, reply);
    else if ([op isEqualToString:@"image_transform"]) FFTransformImage(args, reply);
    else if ([op isEqualToString:@"live_photo"]) FFLivePhoto(FFField(args, 1), [FFField(args, 2) isEqualToString:@"1"], reply);
    else if ([op isEqualToString:@"live_photo_preview"]) FFPreviewLivePhoto(window, args, reply);
    else if ([op isEqualToString:@"live_photo_close"]) { [livePreviews[@(window)] close]; FFReady(reply); }
    else if ([op isEqualToString:@"camera"]) {
        NSString *verb = FFField(args, 1);
        if ([verb isEqual:@"inline"] || [verb isEqual:@"close_inline"]) FFInlineCameraCommand(window, args, reply);
#if !TARGET_OS_OSX
        else FFCamera(window, args, reply);
#else
        else FFUnavailable(reply, @"System camera capture dialog");
#endif
    } else if ([op isEqualToString:@"barcodes"]) FFScanBarcodes(window, args, reply);
    else if ([op isEqualToString:@"gl_surface"]) FFGLCommand(window, args, reply);
    else return NO;
    return YES;
}
