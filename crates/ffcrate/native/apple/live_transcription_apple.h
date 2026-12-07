// Capture audio once. The writer and recognizer receive the same input buffers.
@interface FFLiveRecording : NSObject
@property uint64_t window;
@property(nonatomic, copy) NSString *identifier;
@property(nonatomic, copy) FFSystemReply reply;
@property(nonatomic, strong) AVAudioEngine *engine;
@property(nonatomic, strong) AVAudioFile *file;
@property(nonatomic, strong) NSURL *recordedURL;
@property(nonatomic, strong) dispatch_queue_t writer;
@property(nonatomic, strong) dispatch_semaphore_t buffers;
@property(nonatomic, strong) SFSpeechRecognizer *recognizer;
@property(nonatomic, strong) SFSpeechAudioBufferRecognitionRequest *request;
@property(nonatomic, strong) SFSpeechRecognitionTask *recognition;
#if TARGET_OS_OSX && defined(FFCRATE_TINYASR_DEMO)
@property(nonatomic, strong) NSTask *decoder;
@property(nonatomic, strong) NSFileHandle *input;
#endif
@property BOOL tapped, stopping, drained, decoderEnded;
@end
@implementation FFLiveRecording
@end

static NSMutableDictionary<NSNumber *, FFLiveRecording *> *ffLiveRecordings;

static BOOL FFLiveCurrent(FFLiveRecording *recording) {
    return recording && ffLiveRecordings[@(recording.window)] == recording;
}

static void FFLiveStopEngine(FFLiveRecording *recording) {
    if (!recording.engine) return;
    if (recording.tapped) [recording.engine.inputNode removeTapOnBus:0];
    [recording.engine stop];
    recording.engine = nil;
}

static void FFLiveClose(uint64_t window) {
    FFLiveRecording *recording = ffLiveRecordings[@(window)];
    if (!recording) return;
    [ffLiveRecordings removeObjectForKey:@(window)];
    FFLiveStopEngine(recording);
    [recording.recognition cancel];
#if TARGET_OS_OSX && defined(FFCRATE_TINYASR_DEMO)
    if (recording.decoder.running) [recording.decoder terminate];
#endif
    dispatch_async(recording.writer, ^{
        recording.file = nil;
        if (recording.recordedURL) [NSFileManager.defaultManager removeItemAtURL:recording.recordedURL error:NULL];
    });
}

static void FFLiveFail(FFLiveRecording *recording, NSString *status, NSString *message) {
    if (!FFLiveCurrent(recording)) return;
    FFLiveClose(recording.window);
    recording.reply(status, @[message ?: @"Live recording failed"]);
}

static void FFLiveMaybeComplete(FFLiveRecording *recording) {
    if (!FFLiveCurrent(recording) || !recording.drained || !recording.decoderEnded) return;
    [ffLiveRecordings removeObjectForKey:@(recording.window)];
    if (recording.recordedURL) {
        recording.reply(@"ready", @[@"saved", recording.identifier, recording.recordedURL.path, @"audio/x-caf"]);
    }
    recording.reply(@"ready", @[@"ended", recording.identifier]);
}

static void FFLiveFinish(FFLiveRecording *recording) {
    if (!FFLiveCurrent(recording) || recording.stopping) return;
    recording.stopping = YES;
    if (!recording.request
#if TARGET_OS_OSX && defined(FFCRATE_TINYASR_DEMO)
        && !recording.decoder
#endif
    ) recording.decoderEnded = YES;
    FFLiveStopEngine(recording);
    __weak FFLiveRecording *weak = recording;
    dispatch_async(recording.writer, ^{
        recording.file = nil;
        [recording.request endAudio];
#if TARGET_OS_OSX && defined(FFCRATE_TINYASR_DEMO)
        [recording.input closeAndReturnError:NULL];
#endif
        dispatch_async(dispatch_get_main_queue(), ^{
            recording.drained = YES;
            FFLiveMaybeComplete(recording);
        });
    });
    int64_t finishSeconds = 12;
#if TARGET_OS_OSX && defined(FFCRATE_TINYASR_DEMO)
    if (recording.decoder) finishSeconds = 180;
#endif
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, finishSeconds * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        FFLiveFail(weak, @"failed", @"The recognizer did not finish");
    });
}

static void FFLiveDecoderEnded(FFLiveRecording *recording) {
    recording.decoderEnded = YES;
    FFLiveFinish(recording);
    FFLiveMaybeComplete(recording);
}

static void FFLiveAttachTap(FFLiveRecording *recording, BOOL useSystem) {
    if (!FFLiveCurrent(recording) || recording.stopping) return;
    AVAudioInputNode *input = recording.engine.inputNode;
    AVAudioFormat *format = [input outputFormatForBus:0];
    if (format.sampleRate < 16000 || !format.channelCount || format.commonFormat != AVAudioPCMFormatFloat32 || format.interleaved) {
        FFLiveFail(recording, @"unsupported", @"The microphone has no usable PCM stream"); return;
    }
    NSError *error = nil;
    recording.recordedURL = FFSystemFile(@"caf");
    recording.file = [[AVAudioFile alloc] initForWriting:recording.recordedURL settings:format.settings
                                          commonFormat:AVAudioPCMFormatFloat32 interleaved:NO error:&error];
    if (!recording.file) { FFLiveFail(recording, @"failed", error.localizedDescription); return; }
    __weak FFLiveRecording *weak = recording;
    [input installTapOnBus:0 bufferSize:2048 format:format block:^(AVAudioPCMBuffer *buffer, AVAudioTime *time) {
        FFLiveRecording *live = weak;
        if (!live || !buffer.frameLength) return;
        if (dispatch_semaphore_wait(live.buffers, DISPATCH_TIME_NOW)) {
            dispatch_async(dispatch_get_main_queue(), ^{ FFLiveFail(weak, @"failed", @"Live processing fell behind the audio capture"); });
            return;
        }
        AVAudioPCMBuffer *copy = [[AVAudioPCMBuffer alloc] initWithPCMFormat:format frameCapacity:buffer.frameLength];
        if (!copy) { dispatch_semaphore_signal(live.buffers); return; }
        copy.frameLength = buffer.frameLength;
        for (AVAudioChannelCount channel = 0; channel < format.channelCount; channel++) {
            memcpy(copy.floatChannelData[channel], buffer.floatChannelData[channel], copy.frameLength * sizeof(float));
        }
        dispatch_async(live.writer, ^{
            NSError *failure = nil;
            if ([live.file writeFromBuffer:copy error:&failure]) {
                if (useSystem) [live.request appendAudioPCMBuffer:copy];
#if TARGET_OS_OSX && defined(FFCRATE_TINYASR_DEMO)
                else {
                    NSData *samples = [NSData dataWithBytes:copy.floatChannelData[0] length:copy.frameLength * sizeof(float)];
                    [live.input writeData:samples error:&failure];
                }
#endif
            }
            dispatch_semaphore_signal(live.buffers);
            if (failure) dispatch_async(dispatch_get_main_queue(), ^{ FFLiveFail(weak, @"failed", failure.localizedDescription); });
        });
    }];
    recording.tapped = YES;
    if (![recording.engine startAndReturnError:&error]) { FFLiveFail(recording, @"failed", error.localizedDescription); return; }
    recording.reply(@"ready", @[@"started", recording.identifier]);
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 600 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{ FFLiveFinish(weak); });
}

#if TARGET_OS_OSX && defined(FFCRATE_TINYASR_DEMO)
static NSString *FFLiveDevRoot(void) {
    NSString *root = NSProcessInfo.processInfo.environment[@"FFCRATE_TINYASR_DEMO_DIR"];
    return [root hasPrefix:@"/"] ? root : nil;
}

static NSTask *FFLiveDevTask(NSString *command, NSString *language, NSArray<NSString *> *extra,
                            NSPipe *input, void (^message)(NSArray<NSString *> *), NSString **failure) {
    NSString *root = FFLiveDevRoot();
    if (!root) { *failure = @"The TinyASR development bundle is unavailable"; return nil; }
    NSURL *executable = [NSURL fileURLWithPath:[root stringByAppendingPathComponent:@"runner/target/release/ffcrate-tinyasr-demo"]];
    NSTask *task = [NSTask new];
    task.executableURL = executable;
    task.arguments = [@[[command copy], root, language] arrayByAddingObjectsFromArray:extra];
    NSPipe *result = [NSPipe pipe];
    task.standardOutput = result;
    task.standardInput = input ?: NSFileHandle.fileHandleWithNullDevice;
    NSError *error = nil;
    if (![task launchAndReturnError:&error]) { *failure = error.localizedDescription; return nil; }
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        NSFileHandle *reader = result.fileHandleForReading;
        NSMutableData *buffer = [NSMutableData new];
        BOOL reported = NO;
        for (;;) @autoreleasepool {
            NSData *chunk = [reader readDataUpToLength:16384 error:NULL];
            if (!chunk.length) break;
            [buffer appendData:chunk];
            for (;;) {
                const uint8_t *start = buffer.bytes;
                const uint8_t *end = buffer.length ? memchr(start, '\n', buffer.length) : NULL;
                if (!end) break;
                NSUInteger length = (NSUInteger)(end - start);
                NSString *packet = [[NSString alloc] initWithBytes:start length:length encoding:NSASCIIStringEncoding];
                [buffer replaceBytesInRange:NSMakeRange(0, length + 1) withBytes:NULL length:0];
                NSArray<NSString *> *fields = FFDecodeSystem(packet);
                if (!fields.count) continue;
                if ([fields.firstObject isEqual:@"failed"]) reported = YES;
                dispatch_async(dispatch_get_main_queue(), ^{ message(fields); });
            }
            if (buffer.length > 256 * 1024) { if (task.running) [task terminate]; break; }
        }
        [task waitUntilExit];
        if (!reported && task.terminationStatus != 0) {
            dispatch_async(dispatch_get_main_queue(), ^{ message(@[@"failed", @"The TinyASR development runner stopped"]); });
        }
    });
    return task;
}
#endif

static void FFLiveTranscription(uint64_t window, NSArray<NSString *> *args, FFSystemReply reply) {
    NSString *command = FFField(args, 1);
    if ([command isEqual:@"finish"] || [command isEqual:@"cancel"]) {
        FFLiveRecording *active = ffLiveRecordings[@(window)];
        if ([active.identifier isEqual:FFField(args, 2)]) {
            if ([command isEqual:@"finish"]) FFLiveFinish(active);
            else FFLiveClose(window);
        }
        FFReady(reply); return;
    }
    NSString *engine = FFField(args, 2), *language = FFField(args, 3);
    BOOL useSystem = [engine isEqual:@"platform"];
    BOOL tiny = [engine isEqual:@"tinyasr"];
    if ((!useSystem && !tiny) || !language.length || language.length > 63) { FFFailed(reply, @"Invalid live recognition settings"); return; }
    if (useSystem && [@[@"auto", @"mul"] containsObject:language]) { FFUnavailable(reply, @"Automatic TinyASR language detection"); return; }
#if TARGET_OS_OSX && defined(FFCRATE_TINYASR_DEMO)
    if (tiny && !FFLiveDevRoot()) { FFUnavailable(reply, @"The TinyASR development bundle"); return; }
#else
    if (tiny) { FFUnavailable(reply, @"The TinyASR development adapter"); return; }
#endif
    SFSpeechRecognizer *recognizer = useSystem ? [[SFSpeechRecognizer alloc] initWithLocale:[NSLocale localeWithLocaleIdentifier:language]] : nil;
    if ([command isEqual:@"model"] || [command isEqual:@"install"]) {
        if (useSystem) { reply(@"ready", @[@"model", recognizer.supportsOnDeviceRecognition ? @"available" : @"unavailable"]); return; }
#if TARGET_OS_OSX && defined(FFCRATE_TINYASR_DEMO)
        NSString *failure = nil;
        if (!FFLiveDevTask(command, language, @[], nil, ^(NSArray<NSString *> *fields) {
            reply(fields[0], [fields subarrayWithRange:NSMakeRange(1, fields.count - 1)]);
        }, &failure)) FFFailed(reply, failure);
#endif
        return;
    }
    BOOL sample = [command isEqual:@"sample"] && tiny;
    NSString *identifier = FFField(args, 4);
    if ((!sample && ![command isEqual:@"record"]) || !identifier.length || ffLiveRecordings[@(window)]) {
        FFFailed(reply, @"The live recorder cannot be opened"); return;
    }
    if (useSystem && (!recognizer.supportsOnDeviceRecognition || ![NSBundle.mainBundle objectForInfoDictionaryKey:@"NSSpeechRecognitionUsageDescription"])) {
        FFUnavailable(reply, @"On-device speech recognition for this language"); return;
    }
    if (!sample && ![NSBundle.mainBundle objectForInfoDictionaryKey:@"NSMicrophoneUsageDescription"]) {
        FFFailed(reply, @"NSMicrophoneUsageDescription is required"); return;
    }
    FFLiveRecording *recording = [FFLiveRecording new];
    recording.window = window;
    recording.identifier = identifier;
    recording.reply = reply;
    recording.writer = dispatch_queue_create("dev.ffcrate.live-recording", DISPATCH_QUEUE_SERIAL);
    recording.buffers = dispatch_semaphore_create(12);
    recording.recognizer = recognizer;
    if (!ffLiveRecordings) ffLiveRecordings = [NSMutableDictionary new];
    ffLiveRecordings[@(window)] = recording;
    __weak FFLiveRecording *weak = recording;

    void (^start)(void) = ^{
        FFLiveRecording *live = weak;
        if (!FFLiveCurrent(live) || live.stopping) return;
        if (!sample) {
#if !TARGET_OS_OSX
            NSError *error = nil;
            AVAudioSession *audio = AVAudioSession.sharedInstance;
            if (![audio setCategory:AVAudioSessionCategoryPlayAndRecord mode:AVAudioSessionModeMeasurement options:0 error:&error]
                || ![audio setActive:YES error:&error]) { FFLiveFail(live, @"failed", error.localizedDescription); return; }
#endif
            live.engine = [AVAudioEngine new];
        }
        if (useSystem) {
            live.request = [SFSpeechAudioBufferRecognitionRequest new];
            live.request.requiresOnDeviceRecognition = YES;
            live.request.shouldReportPartialResults = YES;
            live.request.taskHint = SFSpeechRecognitionTaskHintDictation;
            live.recognition = [live.recognizer recognitionTaskWithRequest:live.request resultHandler:^(SFSpeechRecognitionResult *value, NSError *error) {
                dispatch_async(dispatch_get_main_queue(), ^{
                    FFLiveRecording *current = weak;
                    if (!FFLiveCurrent(current)) return;
                    if (value) {
                        NSString *text = value.bestTranscription.formattedString ?: @"";
                        if (text.length > 24000) text = [text substringToIndex:24000];
                        current.reply(@"ready", @[@"text", current.identifier, value.isFinal ? text : @"", value.isFinal ? @"" : text]);
                    }
                    if (value.isFinal) FFLiveDecoderEnded(current);
                    else if (error) FFLiveFail(current, @"failed", error.localizedDescription);
                });
            }];
            FFLiveAttachTap(live, YES);
        }
#if TARGET_OS_OSX && defined(FFCRATE_TINYASR_DEMO)
        else {
            NSPipe *pipe = sample ? nil : [NSPipe pipe];
            live.input = pipe.fileHandleForWriting;
            NSString *preferred = FFField(args, 5), *clip = FFField(args, 6);
            NSString *input = sample ? (clip.length ? clip : @"en")
                                     : [NSString stringWithFormat:@"%.0f", [live.engine.inputNode outputFormatForBus:0].sampleRate];
            NSArray *extra = @[preferred, input];
            NSString *failure = nil;
            live.decoder = FFLiveDevTask(command, language, extra, pipe, ^(NSArray<NSString *> *wire) {
                FFLiveRecording *current = weak;
                if (!FFLiveCurrent(current)) return;
                if ([wire.firstObject isEqual:@"failed"]) { FFLiveFail(current, @"failed", FFField(wire, 1)); return; }
                NSString *kind = FFField(wire, 1);
                if ([kind isEqual:@"started"]) {
                    if (sample) current.reply(@"ready", @[@"started", identifier]);
                    else FFLiveAttachTap(current, NO);
                } else if (wire.count == 4 && [@[@"text", @"language", @"preparing"] containsObject:kind]) {
                    current.reply(@"ready", @[kind, identifier, wire[2], wire[3]]);
                } else if ([kind isEqual:@"ended"]) FFLiveDecoderEnded(current);
            }, &failure);
            if (!live.decoder) FFLiveFail(live, @"unsupported", failure);
        }
#endif
    };
    void (^checkMicrophone)(void) = ^{
        [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
            dispatch_async(dispatch_get_main_queue(), ^{
                if (granted) start(); else FFLiveFail(weak, @"denied", @"Microphone permission denied");
            });
        }];
    };
    if (sample) start();
    else if (!useSystem) checkMicrophone();
    else [SFSpeechRecognizer requestAuthorization:^(SFSpeechRecognizerAuthorizationStatus status) {
        dispatch_async(dispatch_get_main_queue(), ^{
            if (status == SFSpeechRecognizerAuthorizationStatusAuthorized && FFLiveCurrent(weak)) checkMicrophone();
            else FFLiveFail(weak, @"denied", @"Speech recognition permission denied");
        });
    }];
}
