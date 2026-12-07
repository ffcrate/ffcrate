#ifdef FFCRATE_WEBVIEW
#import <WebKit/WebKit.h>
#include <TargetConditionals.h>

typedef struct { const uint8_t *bytes; size_t len; } FFWebText;
typedef struct {
    uint64_t key, message;
    FFRect frame, clip;
    FFWebText source, origins, title;
    uint32_t options;
} FFWebPlacement;

extern void ffcrate_web_message(void *, uint64_t, uint64_t, uint64_t, FFWebText);

static NSString *ffWebString(FFWebText text) {
    return [[NSString alloc] initWithBytes:text.bytes length:text.len encoding:NSUTF8StringEncoding] ?: @"";
}

static NSString *ffWebOrigin(NSURL *url) {
    NSString *scheme = url.scheme.lowercaseString;
    NSString *host = url.host.lowercaseString;
    if (!host.length || url.user || url.password) return nil;
    BOOL secure = [scheme isEqualToString:@"https"];
    if (!secure && !([scheme isEqualToString:@"http"]
        && ([@[@"localhost", @"127.0.0.1", @"[::1]", @"::1"] containsObject:host]))) return nil;
    if ([host containsString:@":"] && ![host hasPrefix:@"["]) host = [NSString stringWithFormat:@"[%@]", host];
    NSInteger port = url.port.integerValue;
    if (!port || port == (secure ? 443 : 80)) return [NSString stringWithFormat:@"%@://%@", scheme, host];
    return [NSString stringWithFormat:@"%@://%@:%ld", scheme, host, (long)port];
}

#if TARGET_OS_IPHONE
@interface FFWebClip : UIView @end
@implementation FFWebClip @end
#else
@interface FFWebClip : NSView @end
@implementation FFWebClip
- (BOOL)isFlipped { return YES; }
@end
#endif

@class FFWebPage;
@interface FFWebReceiver : NSObject <WKScriptMessageHandler>
@property(nonatomic, weak) FFWebPage *page;
@end

@interface FFWebPage : NSObject <WKNavigationDelegate>
@property(nonatomic, strong) FFWebClip *clip;
@property(nonatomic, strong) WKWebView *browser;
@property(nonatomic, copy) NSString *source;
@property(nonatomic, copy) NSArray<NSString *> *origins;
@property(nonatomic) void *context;
@property(nonatomic) uint64_t window, key, message;
@property(nonatomic) uint32_t options;
- (void)receive:(WKScriptMessage *)message;
@end

@implementation FFWebReceiver
- (void)userContentController:(WKUserContentController *)controller didReceiveScriptMessage:(WKScriptMessage *)message {
    [self.page receive:message];
}
@end

@implementation FFWebPage
- (void)receive:(WKScriptMessage *)message {
    if (!self.message || self.clip.hidden || message.webView != self.browser || !message.frameInfo.mainFrame
        || ![ffWebOrigin(message.frameInfo.request.URL) isEqualToString:self.origins.firstObject]
        || ![message.body isKindOfClass:NSString.class]) return;
    NSData *payload = [message.body dataUsingEncoding:NSUTF8StringEncoding];
    if (!payload || payload.length > 16384) return;
    ffcrate_web_message(self.context, self.window, self.key, self.message,
        (FFWebText){payload.bytes, payload.length});
}
- (void)webView:(WKWebView *)view decidePolicyForNavigationAction:(WKNavigationAction *)action
    decisionHandler:(void (^)(WKNavigationActionPolicy))decide {
    NSURL *url = action.request.URL;
    NSString *origin = ffWebOrigin(url);
    BOOL allowed = NO;
    if (action.targetFrame) {
        if (action.targetFrame.mainFrame) {
            allowed = (self.options & 1) ? [url.absoluteString isEqualToString:@"about:blank"]
                : origin && [self.origins containsObject:origin];
        } else {
            allowed = origin != nil || [url.absoluteString isEqualToString:@"about:blank"];
        }
    }
    decide(allowed ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
}
- (void)dealloc {
    [self.browser stopLoading];
    [self.browser.configuration.userContentController removeScriptMessageHandlerForName:@"ffcrate"];
    [self.clip removeFromSuperview];
}
@end

static FFWebPage *ffWebPage(void *context, uint64_t window, FFWebPlacement placement,
    NSString *source, NSArray<NSString *> *origins) {
    FFWebPage *page = [FFWebPage new];
    page.context = context;
    page.window = window;
    page.key = placement.key;
    page.message = placement.message;
    page.options = placement.options;
    page.source = source;
    page.origins = origins;
    WKWebViewConfiguration *configuration = [WKWebViewConfiguration new];
    configuration.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
    configuration.defaultWebpagePreferences.allowsContentJavaScript = (placement.options & 2) != 0;
    configuration.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeAll;
    if (@available(macOS 12.3, iOS 15.4, *)) configuration.preferences.elementFullscreenEnabled = (placement.options & 4) != 0;
#if TARGET_OS_IPHONE
    configuration.allowsInlineMediaPlayback = YES;
#endif
    if (placement.message && (placement.options & 2)) {
        FFWebReceiver *receiver = [FFWebReceiver new];
        receiver.page = page;
        [configuration.userContentController addScriptMessageHandler:receiver name:@"ffcrate"];
        NSString *script = @"window.addEventListener('message', e => {"
            "if (e.source !== window || e.origin !== location.origin) return;"
            "try { const data = typeof e.data === 'string' ? e.data : JSON.stringify(e.data);"
            "if (typeof data === 'string' && data.length <= 16384) window.webkit.messageHandlers.ffcrate.postMessage(data);"
            "} catch (_) {} });";
        WKUserScript *bridge = [[WKUserScript alloc] initWithSource:script
            injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES];
        [configuration.userContentController addUserScript:bridge];
    }
    page.clip = [[FFWebClip alloc] initWithFrame:CGRectZero];
#if TARGET_OS_IPHONE
    page.clip.clipsToBounds = YES;
#else
    page.clip.wantsLayer = YES;
    page.clip.layer.masksToBounds = YES;
#endif
    page.browser = [[WKWebView alloc] initWithFrame:CGRectZero configuration:configuration];
    page.browser.navigationDelegate = page;
    [page.clip addSubview:page.browser];
    if (placement.options & 1) {
        [page.browser loadHTMLString:source baseURL:nil];
    } else {
        NSURL *url = [NSURL URLWithString:source];
        if (url) [page.browser loadRequest:[NSURLRequest requestWithURL:url]];
    }
    return page;
}

static void ffWebSync(id parent, NSMutableDictionary<NSNumber *, FFWebPage *> *pages,
    void *context, uint64_t window, const FFWebPlacement *placements, size_t count) {
    NSMutableSet<NSNumber *> *live = [NSMutableSet setWithCapacity:count];
    for (size_t index = 0; index < count; index++) {
        FFWebPlacement placement = placements[index];
        NSNumber *key = @(placement.key);
        [live addObject:key];
        FFWebPage *page = pages[key];
        FFRect frame = placement.frame, clip = placement.clip;
        if (clip.width <= 0 || clip.height <= 0) {
            page.clip.hidden = YES;
            continue;
        }
        NSString *source = ffWebString(placement.source);
        NSArray<NSString *> *origins = [ffWebString(placement.origins) componentsSeparatedByString:@"\n"];
        if (!page || page.options != placement.options || (page.message != 0) != (placement.message != 0)
            || ![page.source isEqualToString:source] || ![page.origins isEqualToArray:origins]) {
            page = ffWebPage(context, window, placement, source, origins);
            pages[key] = page;
            [parent addSubview:page.clip];
        }
        page.message = placement.message;
        page.clip.frame = CGRectMake(clip.x, clip.y, clip.width, clip.height);
        page.browser.frame = CGRectMake(frame.x - clip.x, frame.y - clip.y, frame.width, frame.height);
        page.browser.accessibilityLabel = ffWebString(placement.title);
        page.clip.hidden = NO;
    }
    for (NSNumber *key in pages.allKeys) {
        if (![live containsObject:key]) [pages removeObjectForKey:key];
    }
}
#endif
