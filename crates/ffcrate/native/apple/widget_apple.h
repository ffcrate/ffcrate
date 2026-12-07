#include <dlfcn.h>

static NSURL *FFWidgetGroup(void) {
    NSString *group = NSBundle.mainBundle.infoDictionary[@"FFCrateWidgetAppGroup"];
    if (![group isKindOfClass:NSString.class] || !group.length) return nil;
    return [NSFileManager.defaultManager containerURLForSecurityApplicationGroupIdentifier:group];
}

static BOOL FFWidgetRoute(NSString *value) {
    if (!value.length) return YES;
    NSURL *url = [NSURL URLWithString:value];
    if (!url.scheme.length || !url.host.length || url.user.length || url.password.length) return NO;
    for (NSDictionary *type in NSBundle.mainBundle.infoDictionary[@"CFBundleURLTypes"]) {
        if ([type[@"CFBundleURLSchemes"] containsObject:url.scheme]) return YES;
    }
    return NO;
}

static void FFWidgets(NSArray<NSString *> *parts, FFSystemReply reply) {
    NSString *kind = FFField(parts, 2), *command = FFField(parts, 1);
    NSCharacterSet *valid = [NSCharacterSet characterSetWithCharactersInString:
        @"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"];
    if (!kind.length || kind.length > 64 || [kind rangeOfCharacterFromSet:valid.invertedSet].location != NSNotFound) {
        FFFailed(reply, @"Invalid widget kind"); return;
    }
    NSURL *group = FFWidgetGroup();
    if (!group || [command isEqual:@"pin"]) { FFUnavailable(reply, @"This widget command"); return; }
    void (*refresh)(const char *) = dlsym(RTLD_DEFAULT, "ffcrate_widget_refresh");
    if ([command isEqual:@"refresh"]) {
        if (refresh) { refresh(kind.UTF8String); FFReady(reply); }
        else FFUnavailable(reply, @"WidgetKit reload bridge");
        return;
    }
    NSString *link = FFField(parts, 5);
    if (![command isEqual:@"publish"] || !FFWidgetRoute(link)) { FFFailed(reply, @"Invalid widget state or app route"); return; }
    NSDictionary *state = @{@"title":FFField(parts, 3), @"detail":FFField(parts, 4), @"openURL":link,
        @"updatedAtMs":@((uint64_t)MAX(0, FFField(parts, 6).longLongValue))};
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
        NSURL *folder = [group URLByAppendingPathComponent:@"ffcrate-widgets" isDirectory:YES];
        NSError *error;
        NSData *bytes = [NSJSONSerialization dataWithJSONObject:state options:0 error:&error];
        if (!bytes || ![NSFileManager.defaultManager createDirectoryAtURL:folder withIntermediateDirectories:YES attributes:nil error:&error]
            || ![bytes writeToURL:[folder URLByAppendingPathComponent:[kind stringByAppendingPathExtension:@"json"]]
                options:NSDataWritingAtomic error:&error]) { FFFailed(reply, error.localizedDescription); return; }
        dispatch_async(dispatch_get_main_queue(), ^{
            if (refresh) refresh(kind.UTF8String);
            reply(@"ready", @[refresh ? @"refresh_requested" : @"snapshot_saved"]);
        });
    });
}
