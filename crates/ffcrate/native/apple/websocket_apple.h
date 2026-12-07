// URLSession negotiates TLS, validates the peer and implements WebSocket framing.
@interface FFSocket : NSObject <NSURLSessionWebSocketDelegate>
@property(nonatomic, strong) NSURLSession *session;
@property(nonatomic, strong) NSURLSessionWebSocketTask *task;
@property(nonatomic, copy) FFSystemReply receive;
@property(nonatomic, copy) NSString *key;
@property(nonatomic, copy) NSString *identifier;
@property NSUInteger pending;
@property BOOL open;
- (void)end:(NSInteger)code reason:(NSString *)reason;
@end

static NSMutableDictionary<NSString *, FFSocket *> *ffSockets;
static const NSUInteger ffSocketLimit = 48 * 1024;

@implementation FFSocket
- (void)end:(NSInteger)code reason:(NSString *)reason {
    if (ffSockets[self.key] != self) return;
    [ffSockets removeObjectForKey:self.key];
    self.open = NO;
    if (self.receive) self.receive(@"ready", @[@"closed", self.identifier, [@(code) stringValue], reason ?: @""]);
    [self.session invalidateAndCancel];
}
- (void)nextMessage {
    __weak FFSocket *weak = self;
    [self.task receiveMessageWithCompletionHandler:^(NSURLSessionWebSocketMessage *value, NSError *error) {
        dispatch_async(dispatch_get_main_queue(), ^{
            FFSocket *socket = weak;
            if (!socket.open || ffSockets[socket.key] != socket) return;
            if (error) { [socket end:1006 reason:error.localizedDescription]; return; }
            BOOL binary = value.type == NSURLSessionWebSocketMessageTypeData;
            NSData *data = binary ? value.data : [value.string dataUsingEncoding:NSUTF8StringEncoding];
            if (data.length > ffSocketLimit) {
                [socket.task cancelWithCloseCode:NSURLSessionWebSocketCloseCodeMessageTooBig reason:nil];
                [socket end:1009 reason:@"Message too large"];
                return;
            }
            NSMutableString *hex = binary ? [NSMutableString stringWithCapacity:data.length * 2] : nil;
            const uint8_t *bytes = data.bytes;
            for (NSUInteger i = 0; binary && i < data.length; i++) [hex appendFormat:@"%02x", bytes[i]];
            socket.receive(@"ready", @[binary ? @"binary" : @"text", socket.identifier, binary ? hex : (value.string ?: @"")]);
            [socket nextMessage];
        });
    }];
}
- (void)URLSession:(NSURLSession *)session webSocketTask:(NSURLSessionWebSocketTask *)task didOpenWithProtocol:(NSString *)protocol {
    if (ffSockets[self.key] != self) return;
    self.open = YES;
    self.receive(@"ready", @[@"open", self.identifier]);
    [self nextMessage];
}
- (void)URLSession:(NSURLSession *)session webSocketTask:(NSURLSessionWebSocketTask *)task didCloseWithCode:(NSURLSessionWebSocketCloseCode)code reason:(NSData *)reason {
    [self end:code reason:[[NSString alloc] initWithData:reason ?: [NSData data] encoding:NSUTF8StringEncoding]];
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request
    completionHandler:(void (^)(NSURLRequest *))completion {
    completion(nil);
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    [self end:error ? 1006 : 1000 reason:error.localizedDescription];
}
@end

static void FFSocketCloseWindow(uint64_t window) {
    NSString *prefix = [FFUInt(window) stringByAppendingString:@":"];
    for (NSString *key in ffSockets.allKeys) if ([key hasPrefix:prefix]) {
        FFSocket *socket = ffSockets[key];
        socket.receive = nil;
        [socket end:1000 reason:@""];
    }
}

static void FFSocketCommand(uint64_t window, NSArray<NSString *> *args, FFSystemReply reply) {
    NSString *verb = FFField(args, 1), *identifier = FFField(args, 2), *value = FFField(args, 3);
    if (!identifier.length || identifier.length > 20 || [identifier isEqual:@"0"] ||
        [identifier rangeOfCharacterFromSet:NSCharacterSet.decimalDigitCharacterSet.invertedSet].location != NSNotFound) {
        FFFailed(reply, @"Invalid WebSocket identity"); return;
    }
    NSString *key = [NSString stringWithFormat:@"%llu:%@", (unsigned long long)window, identifier];
    FFSocket *socket = ffSockets[key];
    if ([verb isEqual:@"open"]) {
        NSURL *url = [NSURL URLWithString:value];
        BOOL local = [@[@"localhost", @"127.0.0.1", @"[::1]", @"::1"] containsObject:url.host ?: @""];
        if (socket || ffSockets.count >= 32 || value.length > 4096 || !url.host.length || url.user || url.password || url.fragment ||
            !([url.scheme isEqual:@"wss"] || (local && [url.scheme isEqual:@"ws"]))) {
            FFFailed(reply, @"Invalid or duplicate WebSocket endpoint"); return;
        }
        socket = [FFSocket new];
        socket.key = key; socket.identifier = identifier; socket.receive = reply;
        socket.session = [NSURLSession sessionWithConfiguration:NSURLSessionConfiguration.ephemeralSessionConfiguration
                                                    delegate:socket delegateQueue:NSOperationQueue.mainQueue];
        socket.task = [socket.session webSocketTaskWithURL:url];
        socket.task.maximumMessageSize = ffSocketLimit;
        if (!ffSockets) ffSockets = [NSMutableDictionary new];
        ffSockets[key] = socket;
        [socket.task resume];
        return;
    }
    if ([verb isEqual:@"close"]) {
        [socket.task cancelWithCloseCode:NSURLSessionWebSocketCloseCodeNormalClosure reason:nil];
        [socket end:1000 reason:@""];
        FFReady(reply); return;
    }
    if (!socket.open || socket.pending >= 16) { FFFailed(reply, @"WebSocket is closed or its send queue is full"); return; }
    NSURLSessionWebSocketMessage *message;
    if ([verb isEqual:@"text"] && [value lengthOfBytesUsingEncoding:NSUTF8StringEncoding] <= ffSocketLimit) {
        message = [[NSURLSessionWebSocketMessage alloc] initWithString:value];
    } else if ([verb isEqual:@"binary"] && value.length <= ffSocketLimit * 2 && value.length % 2 == 0) {
        NSMutableData *data = [NSMutableData dataWithLength:value.length / 2];
        uint8_t *bytes = data.mutableBytes;
        for (NSUInteger i = 0; i < value.length; i++) {
            unichar c = [value characterAtIndex:i];
            int digit = c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : -1;
            if (digit < 0) { FFFailed(reply, @"Invalid binary WebSocket message"); return; }
            bytes[i / 2] |= digit << (i % 2 ? 0 : 4);
        }
        message = [[NSURLSessionWebSocketMessage alloc] initWithData:data];
    } else { FFFailed(reply, @"Invalid WebSocket message"); return; }
    socket.pending++;
    [socket.task sendMessage:message completionHandler:^(NSError *error) {
        dispatch_async(dispatch_get_main_queue(), ^{
            socket.pending--;
            if (error) FFFailed(reply, error.localizedDescription); else FFReady(reply);
        });
    }];
}
