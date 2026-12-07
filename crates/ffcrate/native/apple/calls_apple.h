#if !TARGET_OS_OSX
#import <CallKit/CallKit.h>
#import <PushKit/PushKit.h>

static NSString *const FFCallInboxKey = @"ffcrate.system.call-inbox.v1";

@interface FFCallBridge : NSObject <CXProviderDelegate, PKPushRegistryDelegate>
@property(nonatomic) CXProvider *provider;
@property(nonatomic) CXCallController *controller;
@property(nonatomic) PKPushRegistry *push;
@property(nonatomic) NSMutableSet<NSUUID *> *outgoing;
@property(nonatomic) uint64_t window;
@property(nonatomic, copy) FFSystemReply receiver;
- (void)event:(NSString *)name values:(NSArray<NSString *> *)values durable:(BOOL)durable;
- (void)incoming:(NSUUID *)call name:(NSString *)name video:(BOOL)video complete:(void (^)(NSError *))completion;
@end

static NSMutableArray<NSArray<NSString *> *> *FFCallInbox(void) {
    return [[NSUserDefaults.standardUserDefaults arrayForKey:FFCallInboxKey] mutableCopy] ?: [NSMutableArray array];
}

@implementation FFCallBridge
- (instancetype)init {
    if (!(self = [super init])) return nil;
    CXProviderConfiguration *config = [CXProviderConfiguration new];
    config.supportsVideo = YES;
    config.maximumCallGroups = 2;
    config.maximumCallsPerCallGroup = 1;
    config.supportedHandleTypes = [NSSet setWithObject:@(CXHandleTypeGeneric)];
    _provider = [[CXProvider alloc] initWithConfiguration:config];
    [_provider setDelegate:self queue:dispatch_get_main_queue()];
    _controller = [CXCallController new];
    _outgoing = [NSMutableSet set];
    return self;
}
- (void)event:(NSString *)name values:(NSArray<NSString *> *)values durable:(BOOL)durable {
    NSArray *event = [@[name, durable ? NSUUID.UUID.UUIDString.lowercaseString : @""] arrayByAddingObjectsFromArray:values];
    if (durable) {
        NSMutableArray *inbox = FFCallInbox();
        while (inbox.count >= 48) [inbox removeObjectAtIndex:0];
        [inbox addObject:event];
        [NSUserDefaults.standardUserDefaults setObject:inbox forKey:FFCallInboxKey];
    }
    if (self.receiver) self.receiver(@"ready", event);
}
- (void)incoming:(NSUUID *)call name:(NSString *)name video:(BOOL)video complete:(void (^)(NSError *))completion {
    CXCallUpdate *update = [CXCallUpdate new];
    update.remoteHandle = [[CXHandle alloc] initWithType:CXHandleTypeGeneric value:name];
    update.localizedCallerName = name;
    update.hasVideo = video;
    update.supportsHolding = YES;
    [self.provider reportNewIncomingCallWithUUID:call update:update completion:^(NSError *error) {
        dispatch_async(dispatch_get_main_queue(), ^{
            if (!error) [self event:@"incoming" values:@[call.UUIDString.lowercaseString] durable:YES];
            if (completion) completion(error);
        });
    }];
}
- (void)providerDidReset:(CXProvider *)provider {
    for (CXCall *call in self.controller.callObserver.calls) {
        [self event:@"end" values:@[call.UUID.UUIDString.lowercaseString] durable:YES];
    }
    [self.outgoing removeAllObjects];
    [self event:@"audio" values:@[@"0"] durable:NO];
}
- (void)provider:(CXProvider *)provider performStartCallAction:(CXStartCallAction *)action {
    CXCallUpdate *update = [CXCallUpdate new];
    update.remoteHandle = action.handle;
    update.hasVideo = action.isVideo;
    update.supportsHolding = YES;
    [provider reportCallWithUUID:action.callUUID updated:update];
    [self.outgoing addObject:action.callUUID];
    [provider reportOutgoingCallWithUUID:action.callUUID startedConnectingAtDate:nil];
    [self event:@"start" values:@[action.callUUID.UUIDString.lowercaseString] durable:YES];
    [action fulfill];
}
- (void)provider:(CXProvider *)provider performAnswerCallAction:(CXAnswerCallAction *)action {
    [self event:@"answer" values:@[action.callUUID.UUIDString.lowercaseString] durable:YES];
    [action fulfill];
}
- (void)provider:(CXProvider *)provider performEndCallAction:(CXEndCallAction *)action {
    [self.outgoing removeObject:action.callUUID];
    [self event:@"end" values:@[action.callUUID.UUIDString.lowercaseString] durable:YES];
    [action fulfill];
}
- (void)provider:(CXProvider *)provider performSetMutedCallAction:(CXSetMutedCallAction *)action {
    [self event:@"mute" values:@[action.callUUID.UUIDString.lowercaseString, action.muted ? @"1" : @"0"] durable:NO];
    [action fulfill];
}
- (void)provider:(CXProvider *)provider performSetHeldCallAction:(CXSetHeldCallAction *)action {
    [self event:@"hold" values:@[action.callUUID.UUIDString.lowercaseString, action.onHold ? @"1" : @"0"] durable:NO];
    [action fulfill];
}
- (void)provider:(CXProvider *)provider didActivateAudioSession:(AVAudioSession *)audioSession {
    [self event:@"audio" values:@[@"1"] durable:NO];
}
- (void)provider:(CXProvider *)provider didDeactivateAudioSession:(AVAudioSession *)audioSession {
    [self event:@"audio" values:@[@"0"] durable:NO];
}
- (void)pushRegistry:(PKPushRegistry *)registry didUpdatePushCredentials:(PKPushCredentials *)credentials forType:(PKPushType)type {
    const uint8_t *bytes = credentials.token.bytes;
    NSMutableString *token = [NSMutableString stringWithCapacity:credentials.token.length * 2];
    for (NSUInteger index = 0; index < credentials.token.length; ++index) [token appendFormat:@"%02x", bytes[index]];
    [NSUserDefaults.standardUserDefaults setObject:token forKey:@"ffcrate.system.voip-token"];
    [self event:@"voip_token" values:@[token] durable:NO];
}
- (void)pushRegistry:(PKPushRegistry *)registry didInvalidatePushTokenForType:(PKPushType)type {
    [NSUserDefaults.standardUserDefaults removeObjectForKey:@"ffcrate.system.voip-token"];
    [self event:@"voip_invalidated" values:@[] durable:NO];
}
- (void)pushRegistry:(PKPushRegistry *)registry didReceiveIncomingPushWithPayload:(PKPushPayload *)payload forType:(PKPushType)type withCompletionHandler:(void (^)(void))completion {
    if (![type isEqualToString:PKPushTypeVoIP]) { completion(); return; }
    NSDictionary *data = payload.dictionaryPayload;
    NSString *id = [data[@"call_id"] isKindOfClass:NSString.class] ? data[@"call_id"] : nil;
    NSUUID *call = id ? [[NSUUID alloc] initWithUUIDString:id] : nil;
    NSString *name = [data[@"caller"] isKindOfClass:NSString.class] ? data[@"caller"] : nil;
    BOOL valid = call && name.length && [name lengthOfBytesUsingEncoding:NSUTF8StringEncoding] <= 256;
    // PushKit expects a CallKit report for every VoIP push. Terminate malformed calls
    // immediately after reporting, without sending their content to the application.
    if (!valid) {
        NSUUID *invalid = NSUUID.UUID;
        CXCallUpdate *update = [CXCallUpdate new];
        update.localizedCallerName = @"Incoming call";
        [self.provider reportNewIncomingCallWithUUID:invalid update:update completion:^(NSError *error) {
            if (!error) [self.provider reportCallWithUUID:invalid endedAtDate:nil reason:CXCallEndedReasonFailed];
            completion();
        }];
        return;
    }
    BOOL video = [data[@"video"] isKindOfClass:NSNumber.class] && [data[@"video"] boolValue];
    [self incoming:call name:name video:video complete:^(NSError *error) { completion(); }];
}
@end

static FFCallBridge *FFCalls;
static FFCallBridge *FFGetCalls(void) {
    if (!FFCalls) FFCalls = [FFCallBridge new];
    return FFCalls;
}

static void FFCallBoot(void) {
    if (![NSUserDefaults.standardUserDefaults boolForKey:@"ffcrate.system.voip-enabled"]) return;
    FFCallBridge *bridge = FFGetCalls();
    if (bridge.push) return;
    bridge.push = [[PKPushRegistry alloc] initWithQueue:dispatch_get_main_queue()];
    bridge.push.delegate = bridge;
    bridge.push.desiredPushTypes = [NSSet setWithObject:PKPushTypeVoIP];
}

static void FFCallClose(uint64_t window) {
    if (FFCalls.window == window) { FFCalls.receiver = nil; FFCalls.window = 0; }
}

static void FFCallCommand(uint64_t window, NSArray<NSString *> *parts, FFSystemReply reply) {
    NSString *verb = FFField(parts, 1);
    FFCallBridge *bridge = FFGetCalls();
    if ([verb isEqualToString:@"watch"]) {
        bridge.window = window;
        bridge.receiver = reply;
        reply(@"ready", @[@"registered", @""]);
        for (NSArray *event in FFCallInbox()) reply(@"ready", event);
        NSString *token = [NSUserDefaults.standardUserDefaults stringForKey:@"ffcrate.system.voip-token"];
        if (token) [bridge event:@"voip_token" values:@[token] durable:NO];
        return;
    }
    if ([verb isEqualToString:@"stop"]) { FFCallClose(window); FFReady(reply); return; }
    if ([verb isEqualToString:@"register"]) { FFReady(reply); return; }
    if ([verb isEqualToString:@"voip"]) {
        BOOL enabled = [FFField(parts, 2) isEqualToString:@"1"];
        NSArray *modes = [NSBundle.mainBundle objectForInfoDictionaryKey:@"UIBackgroundModes"];
        if (enabled && ![modes containsObject:@"voip"]) { FFFailed(reply, @"UIBackgroundModes must include voip"); return; }
        [NSUserDefaults.standardUserDefaults setBool:enabled forKey:@"ffcrate.system.voip-enabled"];
        if (enabled) FFCallBoot();
        else {
            bridge.push.desiredPushTypes = [NSSet set];
            bridge.push.delegate = nil;
            bridge.push = nil;
            [NSUserDefaults.standardUserDefaults removeObjectForKey:@"ffcrate.system.voip-token"];
        }
        FFReady(reply); return;
    }
    NSString *textId = FFField(parts, 2);
    NSUUID *id = [[NSUUID alloc] initWithUUIDString:textId];
    if (!id) { FFFailed(reply, @"Invalid call identifier"); return; }
    if ([verb isEqualToString:@"ack"]) {
        NSMutableArray *inbox = FFCallInbox();
        NSIndexSet *matches = [inbox indexesOfObjectsPassingTest:^BOOL(NSArray<NSString *> *event, NSUInteger index, BOOL *stop) {
            return [event[1] caseInsensitiveCompare:textId] == NSOrderedSame;
        }];
        [inbox removeObjectsAtIndexes:matches];
        [NSUserDefaults.standardUserDefaults setObject:inbox forKey:FFCallInboxKey];
        FFReady(reply); return;
    }
    NSString *value = FFField(parts, 3);
    CXAction *action;
    if ([verb isEqualToString:@"incoming"] || [verb isEqualToString:@"outgoing"]) {
        if (!value.length || [value lengthOfBytesUsingEncoding:NSUTF8StringEncoding] > 256) { FFFailed(reply, @"Invalid call name"); return; }
        BOOL video = [FFField(parts, 4) isEqualToString:@"1"];
        if ([verb isEqualToString:@"incoming"]) {
            [bridge incoming:id name:value video:video complete:^(NSError *error) {
                if (error) FFFailed(reply, error.localizedDescription); else FFReady(reply);
            }];
            return;
        }
        CXHandle *handle = [[CXHandle alloc] initWithType:CXHandleTypeGeneric value:value];
        CXStartCallAction *start = [[CXStartCallAction alloc] initWithCallUUID:id handle:handle];
        start.video = video;
        action = start;
    } else if ([verb isEqualToString:@"accept"]) action = [[CXAnswerCallAction alloc] initWithCallUUID:id];
    else if ([verb isEqualToString:@"end"] || [verb isEqualToString:@"decline"]) action = [[CXEndCallAction alloc] initWithCallUUID:id];
    else if ([verb isEqualToString:@"hold"]) action = [[CXSetHeldCallAction alloc] initWithCallUUID:id onHold:[value isEqualToString:@"1"]];
    else if ([verb isEqualToString:@"mute"]) action = [[CXSetMutedCallAction alloc] initWithCallUUID:id muted:[value isEqualToString:@"1"]];
    else if ([verb isEqualToString:@"connected"]) {
        if ([bridge.outgoing containsObject:id]) [bridge.provider reportOutgoingCallWithUUID:id connectedAtDate:nil];
        FFReady(reply); return;
    } else if ([verb isEqualToString:@"route"]) {
        if (![value isEqualToString:@"speaker"] && ![value isEqualToString:@"system"]) { FFUnavailable(reply, @"Requested audio route"); return; }
        NSError *error;
        AVAudioSessionPortOverride route = [value isEqualToString:@"speaker"] ? AVAudioSessionPortOverrideSpeaker : AVAudioSessionPortOverrideNone;
        if ([AVAudioSession.sharedInstance overrideOutputAudioPort:route error:&error]) FFReady(reply);
        else FFFailed(reply, error.localizedDescription);
        return;
    } else { FFFailed(reply, @"Unknown call operation"); return; }
    [bridge.controller requestTransaction:[[CXTransaction alloc] initWithAction:action] completion:^(NSError *error) {
        if (error) FFFailed(reply, error.localizedDescription); else FFReady(reply);
    }];
}

void ff_apple_boot_voip(void) { FFCallBoot(); }
#endif
