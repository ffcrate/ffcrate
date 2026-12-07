#import <Foundation/Foundation.h>
#import <TargetConditionals.h>
#import <UserNotifications/UserNotifications.h>
#if TARGET_OS_OSX
#import <AppKit/AppKit.h>
#else
#import <UIKit/UIKit.h>
#endif

extern void ffcrate_notification_complete(uint64_t, uint64_t, const uint8_t *, size_t);

static NSString *const prefix = @"ffcrate:";
static void send_result(uint64_t window, uint64_t callback, NSString *packet) {
    NSData *data = [packet dataUsingEncoding:NSUTF8StringEncoding];
    ffcrate_notification_complete(window, callback, data.bytes, data.length);
}

static NSString *hex_data(NSData *data) {
    const uint8_t *bytes = data.bytes;
    static const char digits[] = "0123456789abcdef";
    NSMutableData *output = [NSMutableData dataWithLength:data.length * 2];
    char *result = output.mutableBytes;
    for (NSUInteger index = 0; index < data.length; ++index) {
        result[index * 2] = digits[bytes[index] >> 4];
        result[index * 2 + 1] = digits[bytes[index] & 15];
    }
    return [[NSString alloc] initWithData:output encoding:NSASCIIStringEncoding];
}

static NSString *hex(NSString *string) { return hex_data([string dataUsingEncoding:NSUTF8StringEncoding]); }

static uint8_t nibble(char digit) {
    return digit >= 'a' ? digit - 'a' + 10 : digit - '0';
}

static NSString *unhex(NSString *string) {
    const char *input = string.UTF8String;
    NSMutableData *data = [NSMutableData dataWithLength:string.length / 2];
    uint8_t *result = data.mutableBytes;
    for (NSUInteger index = 0; index < data.length; ++index) {
        result[index] = (nibble(input[index * 2]) << 4) | nibble(input[index * 2 + 1]);
    }
    return [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] ?: @"";
}

static NSString *error(NSString *kind, NSString *detail) {
    return [NSString stringWithFormat:@"error\t%@\t%@", kind, hex(detail)];
}

static NSString *permission(UNAuthorizationStatus status) {
    switch (status) {
        case UNAuthorizationStatusAuthorized: return @"granted";
        case UNAuthorizationStatusDenied: return @"denied";
        case UNAuthorizationStatusProvisional: return @"provisional";
#if TARGET_OS_IOS
        case UNAuthorizationStatusEphemeral: return @"provisional";
#endif
        default: return @"prompt";
    }
}

static BOOL authorized(UNAuthorizationStatus status) {
    return [permission(status) isEqualToString:@"granted"] ||
           [permission(status) isEqualToString:@"provisional"];
}

static NSString *identifier(NSString *name) {
    return [prefix stringByAppendingString:name];
}

static NSString *tag(NSString *name) {
    return [name hasPrefix:prefix] ? [name substringFromIndex:prefix.length] : nil;
}

static NSDictionary *remote_values(UNNotificationRequest *request) {
    id value = request.content.userInfo[@"ffcrate"];
    return [value isKindOfClass:NSDictionary.class] ? value : nil;
}

static NSString *string_value(NSDictionary *values, NSString *key) {
    id value = values[key];
    return [value isKindOfClass:NSString.class] ? value : @"";
}

static NSString *notice_id(UNNotificationRequest *request) {
    NSString *local = tag(request.identifier);
    if (local) return local;
    NSString *remote = string_value(remote_values(request), @"id");
    if (remote.length == 0 || remote.length > 64) return nil;
    NSCharacterSet *invalid = [[NSCharacterSet characterSetWithCharactersInString:
        @"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"] invertedSet];
    return [remote rangeOfCharacterFromSet:invalid].location == NSNotFound ? remote : nil;
}

@interface FFNoticeDelegate : NSObject <UNUserNotificationCenterDelegate>
@end

@implementation FFNoticeDelegate
- (void)userNotificationCenter:(UNUserNotificationCenter *)center
       willPresentNotification:(UNNotification *)notification
         withCompletionHandler:(void (^)(UNNotificationPresentationOptions))completion {
    UNNotificationPresentationOptions visible = UNNotificationPresentationOptionBanner |
        UNNotificationPresentationOptionList;
    if (notification.request.content.sound) visible |= UNNotificationPresentationOptionSound;
    completion(visible);
}

- (void)userNotificationCenter:(UNUserNotificationCenter *)center
 didReceiveNotificationResponse:(UNNotificationResponse *)response
          withCompletionHandler:(void (^)(void))completion {
    UNNotificationRequest *request = response.notification.request;
    NSString *name = notice_id(request);
    NSDictionary *values = remote_values(request);
    if (!values && [request.content.userInfo[@"ffcrate"] isEqual:@YES]) values = request.content.userInfo;
    NSString *action = response.actionIdentifier;
    if (name && values) {
        if ([action isEqualToString:UNNotificationDismissActionIdentifier]) {
            send_result(0, 0, [@"dismissed\t" stringByAppendingString:hex(name)]);
        } else {
            if ([action isEqualToString:UNNotificationDefaultActionIdentifier]) action = @"";
            send_result(0, 0, [NSString stringWithFormat:@"activated\t%@\t%@\t%@\t%@", hex(name), hex(action),
                hex(string_value(values, @"route")), hex(string_value(values, @"payload"))]);
        }
    }
    completion();
}
@end

static UNUserNotificationCenter *center;

void ff_notifications_prepare(void) {
    if (center || !NSBundle.mainBundle.bundleIdentifier) return;
    @try {
        center = UNUserNotificationCenter.currentNotificationCenter;
        static FFNoticeDelegate *delegate;
        delegate = [FFNoticeDelegate new];
        center.delegate = delegate;
    } @catch (NSException *exception) {
        center = nil;
    }
}

typedef void (^Reply)(NSString *);

static void post(NSArray<NSString *> *fields, Reply reply) {
    NSString *name = unhex(fields[1]);
    uint64_t at = fields[8].longLongValue;
    NSTimeInterval interval = (double)at / 1000.0 - NSDate.date.timeIntervalSince1970;
    if (at && interval <= 0) { reply(error(@"invalid", @"Choose a delivery time in the future.")); return; }
    UNMutableNotificationContent *content = [UNMutableNotificationContent new];
    content.title = unhex(fields[2]);
    content.body = unhex(fields[3]);
    content.threadIdentifier = unhex(fields[4]);
    content.userInfo = @{@"ffcrate": @YES, @"route": unhex(fields[5]), @"payload": unhex(fields[6])};
    if (![fields[7] isEqualToString:@"1"]) content.sound = UNNotificationSound.defaultSound;
    NSMutableArray<UNNotificationAction *> *actions = [NSMutableArray array];
    // Include both IDs and labels in the category identity. Changing a label
    // on one notice does not change the buttons of earlier deliveries.
    uint64_t hash = UINT64_C(14695981039346656037);
    for (NSUInteger index = 9; index < fields.count; index += 2) {
        NSString *idField = fields[index], *labelField = fields[index + 1];
        [actions addObject:[UNNotificationAction actionWithIdentifier:unhex(idField) title:unhex(labelField)
            options:UNNotificationActionOptionForeground]];
        const char *bytes = [[NSString stringWithFormat:@"%@:%@;", idField, labelField] UTF8String];
        for (; *bytes; ++bytes) hash = (hash ^ (uint8_t)*bytes) * UINT64_C(1099511628211);
    }
    content.categoryIdentifier = [NSString stringWithFormat:@"ffcrate-%016llx", (unsigned long long)hash];
    UNNotificationCategory *category = [UNNotificationCategory categoryWithIdentifier:content.categoryIdentifier
        actions:actions intentIdentifiers:@[] options:UNNotificationCategoryOptionCustomDismissAction];
    [center getNotificationCategoriesWithCompletionHandler:^(NSSet<UNNotificationCategory *> *categories) {
        if (![categories containsObject:category]) {
            NSMutableSet *updated = [categories mutableCopy];
            [updated filterUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(UNNotificationCategory *entry, NSDictionary *bindings) {
                return ![entry.identifier isEqualToString:category.identifier];
            }]];
            [updated addObject:category];
            [center setNotificationCategories:updated];
        }
        UNNotificationTrigger *trigger = at
            ? [UNTimeIntervalNotificationTrigger triggerWithTimeInterval:MAX(1.0,
                (double)at / 1000.0 - NSDate.date.timeIntervalSince1970) repeats:NO] : nil;
        NSString *identity = identifier(name);
        UNNotificationRequest *request = [UNNotificationRequest requestWithIdentifier:identity content:content trigger:trigger];
        // The center replaces a pending request with this identifier. Remove a
        // previously presented request when the replacement is scheduled.
        [center addNotificationRequest:request withCompletionHandler:^(NSError *failure) {
            if (failure) {
                reply(error(@"platform", failure.localizedDescription));
            } else {
                if (at) [center removeDeliveredNotificationsWithIdentifiers:@[identity]];
                reply([NSString stringWithFormat:@"posted\t%@\t%@", fields[1], at ? @"pending" : @"delivered"]);
            }
        }];
    }];
}

static void listOrRemove(BOOL clear, NSString *only, Reply reply) {
    [center getPendingNotificationRequestsWithCompletionHandler:^(NSArray<UNNotificationRequest *> *pending) {
        [center getDeliveredNotificationsWithCompletionHandler:^(NSArray<UNNotification *> *delivered) {
            NSMutableArray<NSString *> *pendingIds = [NSMutableArray array], *deliveredIds = [NSMutableArray array];
            NSMutableString *result = [NSMutableString stringWithString:@"inventory"];
            NSUInteger count = 0;
            for (UNNotificationRequest *entry in pending) {
                NSString *id = notice_id(entry);
                if (!id || (only && ![id isEqualToString:only])) continue;
                [pendingIds addObject:entry.identifier];
                if (!clear && count++ < 256)
                    [result appendFormat:@"\npending\t%@\t%@", hex(id), hex(entry.content.title)];
            }
            for (UNNotification *item in delivered) {
                NSString *id = notice_id(item.request);
                if (!id || (only && ![id isEqualToString:only])) continue;
                [deliveredIds addObject:item.request.identifier];
                if (!clear && count++ < 256 && result.length < 240 * 1024)
                    [result appendFormat:@"\ndelivered\t%@\t%@", hex(id), hex(item.request.content.title)];
            }
            if (clear) {
                [center removePendingNotificationRequestsWithIdentifiers:pendingIds];
                [center removeDeliveredNotificationsWithIdentifiers:deliveredIds];
            }
            reply(only ? [@"cancelled\t" stringByAppendingString:hex(only)] : (clear ? @"cleared" : result));
        }];
    }];
}

static void execute(NSArray<NSString *> *fields, Reply reply) {
    NSString *command = fields.firstObject;
    ff_notifications_prepare();
    if ([command isEqualToString:@"capabilities"]) {
        unsigned int caps = center ? (143 | 256) : 0;
#if TARGET_OS_OSX
        if (center) caps |= 32;
#else
        if (@available(iOS 16.0, *)) { if (center) caps |= 32; }
#endif
        reply([NSString stringWithFormat:@"caps\t%u", caps]);
        return;
    }
    if (!center) {
        if ([command isEqualToString:@"permission"]) reply(@"permission\tunsupported");
        else reply(error(@"identity", @"Launch a packaged application with an Apple bundle identifier."));
        return;
    }
    if ([command isEqualToString:@"permission"] || [command isEqualToString:@"request"] ||
        [command isEqualToString:@"post"]) {
        [center getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *settings) {
            if ([command isEqualToString:@"permission"]) {
                reply([@"permission\t" stringByAppendingString:permission(settings.authorizationStatus)]);
            } else if ([command isEqualToString:@"request"]) {
                dispatch_async(dispatch_get_main_queue(), ^{
                    [center requestAuthorizationWithOptions:UNAuthorizationOptionAlert | UNAuthorizationOptionBadge |
                        UNAuthorizationOptionSound completionHandler:^(BOOL granted, NSError *failure) {
                        if (failure) { reply(error(@"platform", failure.localizedDescription)); return; }
                        [center getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *updated) {
                            reply([@"permission\t" stringByAppendingString:permission(updated.authorizationStatus)]);
                        }];
                    }];
                });
            } else if (authorized(settings.authorizationStatus)) {
                post(fields, reply);
            } else {
                reply(error(@"denied", @"Enable notifications for this app in system settings."));
            }
        }];
    } else if ([command isEqualToString:@"cancel"]) {
        listOrRemove(YES, unhex(fields[1]), reply);
    } else if ([command isEqualToString:@"inventory"] || [command isEqualToString:@"clear"]) {
        listOrRemove([command isEqualToString:@"clear"], nil, reply);
    } else if ([command isEqualToString:@"badge"]) {
        NSInteger count = fields[1].longLongValue;
        if (@available(macOS 13.0, iOS 16.0, *)) {
            [center setBadgeCount:count withCompletionHandler:^(NSError *failure) {
                reply(failure ? error(@"platform", failure.localizedDescription) :
                    [@"badge\t" stringByAppendingString:fields[1]]);
            }];
        } else {
#if TARGET_OS_OSX
            NSApplication.sharedApplication.dockTile.badgeLabel = count ? fields[1] : nil;
            reply([@"badge\t" stringByAppendingString:fields[1]]);
#else
            reply(error(@"unsupported", @"Notification badges require iOS 16 or later."));
#endif
        }
    } else {
        reply(error(@"unsupported", @"This notification operation is unavailable on Apple platforms."));
    }
}

static uint64_t apns_window, apns_callback, apns_generation;

void ff_notifications_apns_result(NSData *token, NSError *failure) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!apns_callback) return;
        uint64_t callback = apns_callback;
        apns_callback = 0;
        send_result(apns_window, callback, token.length
            ? [@"apns\t" stringByAppendingString:hex_data(token)]
            : error(@"platform", failure.localizedDescription ?: @"Apple returned no APNs token."));
    });
}

static void apns_command(uint64_t window, uint64_t callback, BOOL registerPush) {
    ff_notifications_prepare();
    if (!center) {
        send_result(window, callback, error(@"identity", @"APNs requires a provisioned Apple application."));
        return;
    }
#if TARGET_OS_OSX
    NSApplication *application = NSApplication.sharedApplication;
#else
    UIApplication *application = UIApplication.sharedApplication;
#endif
    if (!registerPush) {
        [application unregisterForRemoteNotifications];
        if (apns_callback) send_result(apns_window, apns_callback, error(@"platform", @"APNs registration cancelled."));
        apns_callback = 0;
        send_result(window, callback, @"apns");
        return;
    }
    if (apns_callback) {
        send_result(window, callback, error(@"busy", @"APNs registration is already in progress."));
        return;
    }
    apns_window = window;
    apns_callback = callback;
    uint64_t generation = ++apns_generation;
    [application registerForRemoteNotifications];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 30 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        if (apns_callback && generation == apns_generation) {
            apns_callback = 0;
            send_result(window, callback, error(@"platform", @"Apple did not complete APNs registration within 30 seconds."));
        }
    });
}

typedef void (^Job)(void);
static NSMutableArray<Job> *jobs;
static BOOL busy;

static void next(void) {
    if (busy || jobs.count == 0) return;
    busy = YES;
    Job job = jobs.firstObject;
    [jobs removeObjectAtIndex:0];
    job();
}

void ff_notifications_command(uint64_t window, uint64_t callback, const uint8_t *bytes, size_t length) {
    NSString *packet = [[NSString alloc] initWithBytes:bytes length:length encoding:NSUTF8StringEncoding];
    dispatch_async(dispatch_get_main_queue(), ^{
        if ([packet isEqualToString:@"apns_register"] || [packet isEqualToString:@"apns_unregister"]) {
            apns_command(window, callback, [packet isEqualToString:@"apns_register"]);
            return;
        }
        if (!jobs) jobs = [NSMutableArray array];
        if (jobs.count == 64) {
            send_result(window, callback, error(@"busy", @"Too many notification requests are waiting."));
            return;
        }
        [jobs addObject:[^{
            execute([packet componentsSeparatedByString:@"\t"], ^(NSString *result) {
                send_result(window, callback, result);
                dispatch_async(dispatch_get_main_queue(), ^{ busy = NO; next(); });
            });
        } copy]];
        next();
    });
}
