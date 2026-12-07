#import <AuthenticationServices/AuthenticationServices.h>
#import <Contacts/Contacts.h>
#import <EventKit/EventKit.h>
#import <StoreKit/StoreKit.h>
#if !TARGET_OS_OSX
#import <ContactsUI/ContactsUI.h>
#import <EventKitUI/EventKitUI.h>
#import <MessageUI/MessageUI.h>
#endif

static NSMutableDictionary<NSNumber *, FFSystemReply> *ffLifecycle;
static NSMutableDictionary<NSNumber *, FFSystemReply> *ffScreenCapture;

static BOOL FFUsage(NSString *key) {
    id value = [NSBundle.mainBundle objectForInfoDictionaryKey:key];
    return [value isKindOfClass:NSString.class] && [value length];
}

static NSDictionary<NSString *, NSString *> *FFUsageKeys(void) {
    return @{@"camera":@"NSCameraUsageDescription", @"microphone":@"NSMicrophoneUsageDescription",
        @"contacts":@"NSContactsUsageDescription", @"calendar":@"NSCalendarsUsageDescription",
        @"speech":@"NSSpeechRecognitionUsageDescription", @"location":@"NSLocationWhenInUseUsageDescription"};
}

static NSString *FFPermissionValue(NSString *kind) {
    if ([kind isEqual:@"camera"] || [kind isEqual:@"microphone"]) {
        switch ([AVCaptureDevice authorizationStatusForMediaType:[kind isEqual:@"camera"] ? AVMediaTypeVideo : AVMediaTypeAudio]) {
            case AVAuthorizationStatusAuthorized: return @"granted";
            case AVAuthorizationStatusDenied: return @"denied";
            case AVAuthorizationStatusRestricted: return @"restricted";
            default: return @"undetermined";
        }
    }
    if ([kind isEqual:@"speech"]) {
        switch (SFSpeechRecognizer.authorizationStatus) {
            case SFSpeechRecognizerAuthorizationStatusAuthorized: return @"granted";
            case SFSpeechRecognizerAuthorizationStatusDenied: return @"denied";
            case SFSpeechRecognizerAuthorizationStatusRestricted: return @"restricted";
            default: return @"undetermined";
        }
    }
    if ([kind isEqual:@"contacts"] || [kind isEqual:@"calendar"]) {
        BOOL contacts = [kind isEqual:@"contacts"];
        NSInteger status = contacts ? [CNContactStore authorizationStatusForEntityType:CNEntityTypeContacts]
            : [EKEventStore authorizationStatusForEntityType:EKEntityTypeEvent];
        switch (status) {
            case 1: return @"restricted";
            case 2: return @"denied";
            case 3: return @"granted";
            case 4: return @"limited";
            default: return @"undetermined";
        }
    }
    if ([kind isEqual:@"location"]) {
        switch ([CLLocationManager new].authorizationStatus) {
#if !TARGET_OS_OSX
            case kCLAuthorizationStatusAuthorizedWhenInUse:
#endif
            case kCLAuthorizationStatusAuthorizedAlways: return @"granted";
            case kCLAuthorizationStatusDenied: return @"denied";
            case kCLAuthorizationStatusRestricted: return @"restricted";
            default: return @"undetermined";
        }
    }
    return @"unsupported";
}

static void FFPermission(NSArray<NSString *> *args, FFSystemReply reply) {
    NSString *kind = FFField(args, 2), *status = FFPermissionValue(kind);
    BOOL configured = FFUsage(FFUsageKeys()[kind] ?: @"");
    if ([kind isEqual:@"calendar"]) {
        if (@available(iOS 17.0, macOS 14.0, *)) configured = FFUsage(@"NSCalendarsFullAccessUsageDescription");
    }
    if ([kind isEqual:@"notifications"]) {
        UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
        if ([FFField(args, 1) isEqual:@"request"]) {
            [center requestAuthorizationWithOptions:UNAuthorizationOptionAlert | UNAuthorizationOptionBadge | UNAuthorizationOptionSound
                completionHandler:^(BOOL granted, NSError *error) {
                    if (error) FFFailed(reply, error.localizedDescription);
                    else reply(@"ready", @[granted ? @"granted" : @"denied", @"0"]);
                }];
        } else [center getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *settings) {
            NSInteger value = settings.authorizationStatus;
            reply(@"ready", @[value == 0 ? @"undetermined" : value == 1 ? @"denied" : value == 2 ? @"granted" : @"limited",
                value == 0 ? @"1" : @"0"]);
        }];
        return;
    }
    BOOL canAsk = configured && [status isEqual:@"undetermined"] && ![kind isEqual:@"location"];
    if (![FFField(args, 1) isEqual:@"request"] || !canAsk) {
        reply(@"ready", @[status, canAsk ? @"1" : @"0"]); return;
    }
    void (^done)(void) = ^{ NSString *current = FFPermissionValue(kind); reply(@"ready", @[current, @"0"]); };
    if ([kind isEqual:@"camera"] || [kind isEqual:@"microphone"]) {
        [AVCaptureDevice requestAccessForMediaType:[kind isEqual:@"camera"] ? AVMediaTypeVideo : AVMediaTypeAudio
            completionHandler:^(BOOL granted) { done(); }];
    } else if ([kind isEqual:@"speech"]) {
        [SFSpeechRecognizer requestAuthorization:^(SFSpeechRecognizerAuthorizationStatus permission) { done(); }];
    } else if ([kind isEqual:@"contacts"]) {
        CNContactStore *store = [CNContactStore new];
        [store requestAccessForEntityType:CNEntityTypeContacts completionHandler:^(BOOL granted, NSError *error) {
            (void)store; done();
        }];
    } else {
        EKEventStore *store = [EKEventStore new];
        void (^result)(BOOL, NSError *) = ^(BOOL granted, NSError *error) { (void)store; done(); };
        if (@available(iOS 17.0, macOS 14.0, *)) [store requestFullAccessToEventsWithCompletion:result];
        else [store requestAccessToEntityType:EKEntityTypeEvent completion:result];
    }
}

static NSString *FFCurrentLifecycle(void) {
#if TARGET_OS_OSX
    return NSApp.isActive ? @"foreground" : @"inactive";
#else
    switch (UIApplication.sharedApplication.applicationState) {
        case UIApplicationStateActive: return @"foreground";
        case UIApplicationStateBackground: return @"background";
        default: return @"inactive";
    }
#endif
}

static void FFLifecycle(uint64_t window, NSString *verb, FFSystemReply reply) {
    if ([verb isEqual:@"stop"]) { [ffLifecycle removeObjectForKey:@(window)]; FFReady(reply); return; }
    if ([verb isEqual:@"watch"]) {
        if (!ffLifecycle) {
            ffLifecycle = [NSMutableDictionary new];
#if TARGET_OS_OSX
            NSArray *names = @[NSApplicationDidBecomeActiveNotification, NSApplicationDidResignActiveNotification];
#else
            NSArray *names = @[UIApplicationDidBecomeActiveNotification, UIApplicationWillResignActiveNotification,
                UIApplicationDidEnterBackgroundNotification, UIApplicationWillEnterForegroundNotification];
#endif
            for (NSString *name in names) {
                [NSNotificationCenter.defaultCenter addObserverForName:name object:nil queue:NSOperationQueue.mainQueue
                    usingBlock:^(NSNotification *event) {
                        for (FFSystemReply listener in ffLifecycle.allValues) listener(@"ready", @[FFCurrentLifecycle()]);
                    }];
            }
        }
        ffLifecycle[@(window)] = [reply copy];
    }
    reply(@"ready", @[FFCurrentLifecycle()]);
}

#if !TARGET_OS_OSX
@interface FFApplicationComposer : NSObject <MFMailComposeViewControllerDelegate, MFMessageComposeViewControllerDelegate,
    CNContactViewControllerDelegate, EKEventEditViewDelegate>
@property(nonatomic, copy) FFSystemReply reply;
@end
static FFApplicationComposer *ffComposer;

@implementation FFApplicationComposer
- (void)complete:(UIViewController *)controller outcome:(NSString *)outcome error:(NSString *)error {
    FFSystemReply callback = self.reply;
    ffComposer = nil;
    [controller dismissViewControllerAnimated:YES completion:^{
        if (error) FFFailed(callback, error); else callback(@"ready", @[outcome]);
    }];
}
- (void)mailComposeController:(MFMailComposeViewController *)controller didFinishWithResult:(MFMailComposeResult)value error:(NSError *)error {
    [self complete:controller outcome:value == MFMailComposeResultSent ? @"sent" :
        value == MFMailComposeResultSaved ? @"saved" : @"cancelled"
        error:value == MFMailComposeResultFailed ? error.localizedDescription ?: @"Mail composition failed" : nil];
}
- (void)messageComposeViewController:(MFMessageComposeViewController *)controller didFinishWithResult:(MessageComposeResult)value {
    [self complete:controller outcome:value == MessageComposeResultSent ? @"sent" : @"cancelled"
        error:value == MessageComposeResultFailed ? @"SMS composition failed" : nil];
}
- (void)contactViewController:(CNContactViewController *)controller didCompleteWithContact:(CNContact *)contact {
    [self complete:controller.navigationController ?: controller outcome:contact ? @"saved" : @"cancelled" error:nil];
}
- (void)eventEditViewController:(EKEventEditViewController *)controller didCompleteWithAction:(EKEventEditViewAction)action {
    [self complete:controller outcome:action == EKEventEditViewActionSaved ? @"saved" : @"cancelled" error:nil];
}
@end

static FFApplicationComposer *FFStartComposer(FFSystemReply reply) {
    if (ffComposer || !FFPresenter()) { FFFailed(reply, @"A composer is already open or the window is unavailable"); return nil; }
    ffComposer = [FFApplicationComposer new];
    ffComposer.reply = reply;
    return ffComposer;
}
#endif

static void FFContacts(NSArray<NSString *> *args, FFSystemReply reply) {
    if ([FFField(args, 1) isEqual:@"compose"]) {
#if !TARGET_OS_OSX
        FFApplicationComposer *session = FFStartComposer(reply);
        if (!session) return;
        CNMutableContact *record = [CNMutableContact new];
        record.givenName = FFField(args, 2);
        if (FFField(args, 3).length) record.phoneNumbers = @[[CNLabeledValue labeledValueWithLabel:CNLabelPhoneNumberMain
            value:[CNPhoneNumber phoneNumberWithStringValue:FFField(args, 3)]]];
        if (FFField(args, 4).length) record.emailAddresses = @[[CNLabeledValue labeledValueWithLabel:CNLabelHome value:FFField(args, 4)]];
        CNContactViewController *editor = [CNContactViewController viewControllerForNewContact:record];
        editor.delegate = session;
        [FFPresenter() presentViewController:[[UINavigationController alloc] initWithRootViewController:editor] animated:YES completion:nil];
#else
        FFUnavailable(reply, @"Contact editor");
#endif
        return;
    }
    NSString *access = FFPermissionValue(@"contacts");
    if (!([access isEqual:@"granted"] || [access isEqual:@"limited"])) {
        reply(@"denied", @[@"Contacts permission is required"]); return;
    }
    NSUInteger offset = MAX(0, FFField(args, 2).integerValue), limit = MIN(200, MAX(1, FFField(args, 3).integerValue));
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        CNContactStore *store = [CNContactStore new];
        CNContactFetchRequest *request = [[CNContactFetchRequest alloc] initWithKeysToFetch:
            @[[CNContactFormatter descriptorForRequiredKeysForStyle:CNContactFormatterStyleFullName],
              CNContactIdentifierKey, CNContactPhoneNumbersKey, CNContactEmailAddressesKey]];
        NSMutableArray<NSString *> *fields = [NSMutableArray new];
        __block NSUInteger index = 0;
        NSError *error;
        BOOL ok = [store enumerateContactsWithFetchRequest:request error:&error usingBlock:^(CNContact *contact, BOOL *stop) {
            if (index++ < offset) return;
            NSString *name = [CNContactFormatter stringFromContact:contact style:CNContactFormatterStyleFullName];
            [fields addObjectsFromArray:@[contact.identifier, name ?: @"", contact.phoneNumbers.firstObject.value.stringValue ?: @"",
                (NSString *)contact.emailAddresses.firstObject.value ?: @""]];
            *stop = fields.count >= limit * 4;
        }];
        if (ok) reply(@"ready", fields); else FFFailed(reply, error.localizedDescription);
    });
}

static void FFCalendar(NSArray<NSString *> *args, FFSystemReply reply) {
    BOOL compose = [FFField(args, 1) isEqual:@"compose"];
    NSUInteger first = compose ? 3 : 2;
    double start = FFField(args, first).doubleValue / 1000, end = FFField(args, first + 1).doubleValue / 1000;
    if (!isfinite(start) || !isfinite(end) || end <= start || end - start > 366 * 86400) {
        FFFailed(reply, @"Invalid calendar interval"); return;
    }
    NSDate *from = [NSDate dateWithTimeIntervalSince1970:start], *to = [NSDate dateWithTimeIntervalSince1970:end];
    if (compose) {
#if !TARGET_OS_OSX
        FFApplicationComposer *session = FFStartComposer(reply);
        if (!session) return;
        EKEventEditViewController *editor = [EKEventEditViewController new];
        editor.eventStore = [EKEventStore new];
        EKEvent *event = [EKEvent eventWithEventStore:editor.eventStore];
        event.title = FFField(args, 2); event.startDate = from; event.endDate = to;
        editor.event = event;
        editor.editViewDelegate = session;
        [FFPresenter() presentViewController:editor animated:YES completion:nil];
#else
        FFUnavailable(reply, @"Calendar editor");
#endif
        return;
    }
    if (![FFPermissionValue(@"calendar") isEqual:@"granted"]) {
        reply(@"denied", @[@"Full calendar access is required"]); return;
    }
    NSUInteger limit = MIN(200, MAX(1, FFField(args, 4).integerValue));
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        EKEventStore *store = [EKEventStore new];
        NSPredicate *query = [store predicateForEventsWithStartDate:from endDate:to calendars:nil];
        NSMutableArray<NSString *> *fields = [NSMutableArray new];
        for (EKEvent *event in [store eventsMatchingPredicate:query]) {
            [fields addObjectsFromArray:@[event.eventIdentifier ?: @"", event.title ?: @"",
                [@((int64_t)(1000 * event.startDate.timeIntervalSince1970)) stringValue],
                [@((int64_t)(1000 * event.endDate.timeIntervalSince1970)) stringValue]]];
            if (fields.count >= limit * 4) break;
        }
        reply(@"ready", fields);
    });
}

static void FFCompose(NSArray<NSString *> *args, FFSystemReply reply) {
    BOOL mail = [FFField(args, 1) isEqual:@"mail"];
#if TARGET_OS_OSX
    if (!mail) { FFUnavailable(reply, @"SMS composer"); return; }
    NSURLComponents *address = [NSURLComponents new];
    address.scheme = @"mailto"; address.path = FFField(args, 2);
    address.queryItems = @[[NSURLQueryItem queryItemWithName:@"subject" value:FFField(args, 3)],
        [NSURLQueryItem queryItemWithName:@"body" value:FFField(args, 4)]];
    if (address.URL && [NSWorkspace.sharedWorkspace openURL:address.URL]) reply(@"ready", @[@"presented"]);
    else FFUnavailable(reply, @"Mail composer");
#else
    if (mail ? !MFMailComposeViewController.canSendMail : !MFMessageComposeViewController.canSendText) {
        FFUnavailable(reply, mail ? @"Mail composer" : @"SMS composer"); return;
    }
    FFApplicationComposer *session = FFStartComposer(reply);
    if (!session) return;
    NSArray *recipients = FFField(args, 2).length ? [FFField(args, 2) componentsSeparatedByString:@","] : @[];
    if (mail) {
        MFMailComposeViewController *editor = [MFMailComposeViewController new];
        editor.mailComposeDelegate = session;
        [editor setToRecipients:recipients]; [editor setSubject:FFField(args, 3)];
        [editor setMessageBody:FFField(args, 4) isHTML:NO];
        [FFPresenter() presentViewController:editor animated:YES completion:nil];
    } else {
        MFMessageComposeViewController *editor = [MFMessageComposeViewController new];
        editor.messageComposeDelegate = session;
        editor.recipients = recipients; editor.body = FFField(args, 3);
        [FFPresenter() presentViewController:editor animated:YES completion:nil];
    }
#endif
}

@interface FFAppleSignIn : NSObject <ASAuthorizationControllerDelegate, ASAuthorizationControllerPresentationContextProviding>
@property(nonatomic, strong) ASAuthorizationController *controller;
@property(nonatomic, copy) FFSystemReply reply;
@end
static FFAppleSignIn *ffAppleSignIn;

@implementation FFAppleSignIn
- (ASPresentationAnchor)presentationAnchorForAuthorizationController:(ASAuthorizationController *)controller {
#if TARGET_OS_OSX
    return NSApp.keyWindow ?: NSApp.mainWindow;
#else
    return ff_mobile_system_window();
#endif
}
- (void)authorizationController:(ASAuthorizationController *)controller didCompleteWithAuthorization:(ASAuthorization *)authorization {
    if (![authorization.credential isKindOfClass:ASAuthorizationAppleIDCredential.class]) {
        FFFailed(self.reply, @"Apple returned an unsupported credential"); ffAppleSignIn = nil; return;
    }
    ASAuthorizationAppleIDCredential *credential = (ASAuthorizationAppleIDCredential *)authorization.credential;
    NSString *token = [[NSString alloc] initWithData:credential.identityToken ?: NSData.data encoding:NSUTF8StringEncoding];
    NSString *code = [[NSString alloc] initWithData:credential.authorizationCode ?: NSData.data encoding:NSUTF8StringEncoding];
    self.reply(@"ready", @[credential.user, token ?: @"", code ?: @"", credential.email ?: @"", credential.state ?: @""]);
    ffAppleSignIn = nil;
}
- (void)authorizationController:(ASAuthorizationController *)controller didCompleteWithError:(NSError *)error {
    self.reply(error.code == ASAuthorizationErrorCanceled ? @"cancelled" : @"failed", @[error.localizedDescription]);
    ffAppleSignIn = nil;
}
@end

static void FFSignIn(NSArray<NSString *> *args, FFSystemReply reply) {
    if (ffAppleSignIn) { FFFailed(reply, @"An Apple sign-in request is already open"); return; }
    ASAuthorizationAppleIDRequest *request = [[ASAuthorizationAppleIDProvider new] createRequest];
    request.nonce = FFField(args, 2);
    request.state = FFField(args, 3);
    if ([FFField(args, 4) isEqual:@"1"]) request.requestedScopes = @[ASAuthorizationScopeEmail];
    ffAppleSignIn = [FFAppleSignIn new];
    ffAppleSignIn.reply = reply;
    ffAppleSignIn.controller = [[ASAuthorizationController alloc] initWithAuthorizationRequests:@[request]];
    ffAppleSignIn.controller.delegate = ffAppleSignIn;
    ffAppleSignIn.controller.presentationContextProvider = ffAppleSignIn;
    [ffAppleSignIn.controller performRequests];
}

static void FFReview(NSArray<NSString *> *args, FFSystemReply reply) {
    if ([FFField(args, 1) isEqual:@"listing"]) {
        NSURL *url = FFMediaURL(FFField(args, 2));
        if (!url || url.isFileURL) { FFFailed(reply, @"Expected an HTTPS store listing"); return; }
#if TARGET_OS_OSX
        if ([NSWorkspace.sharedWorkspace openURL:url]) FFReady(reply); else FFUnavailable(reply, @"Store listing");
#else
        [UIApplication.sharedApplication openURL:url options:@{} completionHandler:^(BOOL opened) {
            if (opened) FFReady(reply); else FFUnavailable(reply, @"Store listing");
        }];
#endif
        return;
    }
#if TARGET_OS_OSX
    [SKStoreReviewController requestReview];
#else
    UIWindowScene *scene = ff_mobile_system_window().windowScene;
    if (!scene) { FFUnavailable(reply, @"Store review"); return; }
    [SKStoreReviewController requestReviewInScene:scene];
#endif
    FFReady(reply);
}

static void FFCapture(uint64_t window, NSArray<NSString *> *args, FFSystemReply reply) {
    NSString *verb = FFField(args, 1);
    if ([verb isEqual:@"stop"]) { [ffScreenCapture removeObjectForKey:@(window)]; FFReady(reply); return; }
#if TARGET_OS_OSX
    FFUnavailable(reply, @"System screen-capture control");
#else
    if (![verb isEqual:@"watch"]) { FFUnavailable(reply, @"Preventing system screenshots"); return; }
    if (!ffScreenCapture) {
        ffScreenCapture = [NSMutableDictionary new];
        [NSNotificationCenter.defaultCenter addObserverForName:UIApplicationUserDidTakeScreenshotNotification
            object:nil queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *note) {
                for (FFSystemReply listener in ffScreenCapture.allValues) listener(@"ready", @[@"screenshot"]);
            }];
        [NSNotificationCenter.defaultCenter addObserverForName:UIScreenCapturedDidChangeNotification
            object:nil queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *note) {
                BOOL recording = [(UIScreen *)note.object isCaptured];
                for (FFSystemReply listener in ffScreenCapture.allValues) listener(@"ready", @[recording ? @"recording" : @"stopped"]);
            }];
    }
    ffScreenCapture[@(window)] = [reply copy];
    reply(@"ready", @[ff_mobile_system_window().windowScene.screen.isCaptured ? @"recording" : @"idle"]);
#endif
}

static BOOL FFApplicationDispatch(uint64_t window, NSString *op, NSArray<NSString *> *args, FFSystemReply reply) {
    if ([op isEqual:@"permission"]) FFPermission(args, reply);
    else if ([op isEqual:@"lifecycle"]) FFLifecycle(window, FFField(args, 1), reply);
    else if ([op isEqual:@"contacts"]) FFContacts(args, reply);
    else if ([op isEqual:@"calendar"]) FFCalendar(args, reply);
    else if ([op isEqual:@"composer"]) FFCompose(args, reply);
    else if ([op isEqual:@"apple_authentication"]) FFSignIn(args, reply);
    else if ([op isEqual:@"screen_capture"]) FFCapture(window, args, reply);
    else if ([op isEqual:@"store_review"]) FFReview(args, reply);
    else return NO;
    return YES;
}
