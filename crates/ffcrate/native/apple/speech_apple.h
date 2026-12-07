#import <Speech/Speech.h>

@interface FFSpeechSession : NSObject
@property(nonatomic, strong) SFSpeechRecognizer *recognizer;
@property(nonatomic, strong) SFSpeechRecognitionRequest *request;
@property(nonatomic, strong) SFSpeechRecognitionTask *task;
@property(nonatomic, strong) AVAudioEngine *engine;
@end
@implementation FFSpeechSession
@end

static NSMutableDictionary<NSNumber *, FFSpeechSession *> *ffSpeechSessions;
static NSMutableDictionary<NSNumber *, AVSpeechSynthesizer *> *ffVoices;

static void FFSpeechStopInput(FFSpeechSession *session) {
    if (!session.engine) return;
    [session.engine.inputNode removeTapOnBus:0];
    [session.engine stop];
    session.engine = nil;
    if ([session.request isKindOfClass:SFSpeechAudioBufferRecognitionRequest.class])
        [(SFSpeechAudioBufferRecognitionRequest *)session.request endAudio];
}

static void FFSpeechCancel(uint64_t window) {
    FFSpeechSession *current = ffSpeechSessions[@(window)];
    [ffSpeechSessions removeObjectForKey:@(window)];
    FFSpeechStopInput(current);
    [current.task cancel];
}

static void FFSpeechClose(uint64_t window) {
    FFSpeechCancel(window);
    [ffVoices[@(window)] stopSpeakingAtBoundary:AVSpeechBoundaryImmediate];
    [ffVoices removeObjectForKey:@(window)];
}

static void FFRecognize(uint64_t window, NSArray<NSString *> *args, BOOL file, FFSystemReply reply) {
    if (![NSBundle.mainBundle objectForInfoDictionaryKey:@"NSSpeechRecognitionUsageDescription"]) {
        FFFailed(reply, @"NSSpeechRecognitionUsageDescription is required"); return;
    }
    if (!file && ![NSBundle.mainBundle objectForInfoDictionaryKey:@"NSMicrophoneUsageDescription"]) {
        FFFailed(reply, @"NSMicrophoneUsageDescription is required"); return;
    }
    NSString *locale = FFField(args, 2);
    SFSpeechRecognizer *recognizer = [[SFSpeechRecognizer alloc] initWithLocale:[NSLocale localeWithLocaleIdentifier:locale]];
    if (!recognizer || !recognizer.supportsOnDeviceRecognition) { FFUnavailable(reply, @"On-device speech"); return; }
    NSURL *asset = file ? FFMediaURL(FFField(args, 3)) : nil;
    if (file && !asset.isFileURL) { FFFailed(reply, @"Expected a local audio file"); return; }
    FFSpeechCancel(window);
    if (!ffSpeechSessions) ffSpeechSessions = [NSMutableDictionary new];
    FFSpeechSession *session = [FFSpeechSession new];
    ffSpeechSessions[@(window)] = session;
    session.recognizer = recognizer;
    __weak FFSpeechSession *weakSession = session;
    void (^start)(void) = ^{
        FFSpeechSession *live = weakSession;
        if (!live || ffSpeechSessions[@(window)] != live) return;
        SFSpeechRecognitionRequest *request;
        if (file) request = [[SFSpeechURLRecognitionRequest alloc] initWithURL:asset];
        else request = [[SFSpeechAudioBufferRecognitionRequest alloc] init];
        request.requiresOnDeviceRecognition = YES;
        request.shouldReportPartialResults = YES;
        request.taskHint = SFSpeechRecognitionTaskHintDictation;
        live.request = request;
        if (!file) {
#if !TARGET_OS_OSX
            AVAudioSession *audio = AVAudioSession.sharedInstance;
            NSError *audioError;
            if (![audio setCategory:AVAudioSessionCategoryPlayAndRecord mode:AVAudioSessionModeMeasurement options:0 error:&audioError]
                || ![audio setActive:YES error:&audioError]) {
                FFSpeechCancel(window); FFFailed(reply, audioError.localizedDescription); return;
            }
#endif
            AVAudioEngine *engine = [AVAudioEngine new];
            AVAudioInputNode *input = engine.inputNode;
            AVAudioFormat *format = [input outputFormatForBus:0];
            if (!format.sampleRate || !format.channelCount) {
                FFSpeechCancel(window); FFFailed(reply, @"The microphone has no audio channel"); return;
            }
            [input installTapOnBus:0 bufferSize:1024 format:format block:^(AVAudioPCMBuffer *buffer, AVAudioTime *time) {
                [(SFSpeechAudioBufferRecognitionRequest *)request appendAudioPCMBuffer:buffer];
            }];
            live.engine = engine;
            NSError *error;
            if (![engine startAndReturnError:&error]) {
                FFSpeechCancel(window); FFFailed(reply, error.localizedDescription); return;
            }
        }
        live.task = [live.recognizer recognitionTaskWithRequest:request resultHandler:^(SFSpeechRecognitionResult *value, NSError *error) {
            dispatch_async(dispatch_get_main_queue(), ^{
                if (!weakSession || ffSpeechSessions[@(window)] != weakSession) return;
                if (value) {
                    NSString *text = value.bestTranscription.formattedString;
                    if (text.length > 12000) text = [text substringToIndex:12000];
                    reply(@"ready", @[value.isFinal ? @"final" : @"partial", text ?: @"", @""]);
                }
                if (error || value.isFinal) {
                    FFSpeechStopInput(weakSession);
                    [ffSpeechSessions removeObjectForKey:@(window)];
                    if (error && !value.isFinal) FFFailed(reply, error.localizedDescription);
                    else reply(@"ready", @[@"ended"]);
                }
            });
        }];
        reply(@"ready", @[@"listening"]);
    };
    [SFSpeechRecognizer requestAuthorization:^(SFSpeechRecognizerAuthorizationStatus status) {
        dispatch_async(dispatch_get_main_queue(), ^{
            if (!weakSession || ffSpeechSessions[@(window)] != weakSession) return;
            if (status != SFSpeechRecognizerAuthorizationStatusAuthorized) {
                FFSpeechCancel(window); reply(@"denied", @[@"Speech recognition permission was denied"]); return;
            }
            if (file) { start(); return; }
            [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
                dispatch_async(dispatch_get_main_queue(), ^{
                    if (!weakSession || ffSpeechSessions[@(window)] != weakSession) return;
                    if (granted) start();
                    else { FFSpeechCancel(window); reply(@"denied", @[@"Microphone permission was denied"]); }
                });
            }];
        });
    }];
}

static void FFSpeech(uint64_t window, NSArray<NSString *> *args, FFSystemReply reply) {
    NSString *verb = FFField(args, 1);
    if ([verb isEqual:@"voices"]) {
        NSMutableArray<NSString *> *fields = [NSMutableArray new];
        for (AVSpeechSynthesisVoice *voice in AVSpeechSynthesisVoice.speechVoices) {
            [fields addObjectsFromArray:@[voice.identifier, voice.name, voice.language]];
            if (fields.count >= 768) break;
        }
        reply(@"ready", fields);
    } else if ([verb isEqual:@"speak"]) {
        if (!ffVoices) ffVoices = [NSMutableDictionary new];
        AVSpeechSynthesizer *engine = ffVoices[@(window)] ?: [AVSpeechSynthesizer new];
        ffVoices[@(window)] = engine;
        AVSpeechUtterance *utterance = [AVSpeechUtterance speechUtteranceWithString:FFField(args, 2)];
        NSString *identifier = FFField(args, 4);
        utterance.voice = identifier.length ? [AVSpeechSynthesisVoice voiceWithIdentifier:identifier]
            : [AVSpeechSynthesisVoice voiceWithLanguage:FFField(args, 3)];
        utterance.rate = fmax(AVSpeechUtteranceMinimumSpeechRate, fmin(AVSpeechUtteranceMaximumSpeechRate,
            FFField(args, 5).floatValue * AVSpeechUtteranceDefaultSpeechRate));
        utterance.pitchMultiplier = fmax(0.5, fmin(2, FFField(args, 6).floatValue));
        [engine speakUtterance:utterance]; FFReady(reply);
    } else if ([verb isEqual:@"silent"]) {
        [ffVoices[@(window)] stopSpeakingAtBoundary:AVSpeechBoundaryImmediate]; FFReady(reply);
    } else if ([verb isEqual:@"model"] || [verb isEqual:@"install"]) {
        SFSpeechRecognizer *recognizer = [[SFSpeechRecognizer alloc]
            initWithLocale:[NSLocale localeWithLocaleIdentifier:FFField(args, 2)]];
        reply(@"ready", @[recognizer.supportsOnDeviceRecognition ? @"available" : @"unavailable"]);
    } else if ([verb isEqual:@"listen"] || [verb isEqual:@"file"]) {
        FFRecognize(window, args, [verb isEqual:@"file"], reply);
    } else if ([verb isEqual:@"finish"]) {
        FFSpeechSession *session = ffSpeechSessions[@(window)];
        FFSpeechStopInput(session); [session.task finish]; FFReady(reply);
    } else if ([verb isEqual:@"cancel"]) {
        FFSpeechCancel(window); FFReady(reply);
    } else FFFailed(reply, @"Unknown speech command");
}
