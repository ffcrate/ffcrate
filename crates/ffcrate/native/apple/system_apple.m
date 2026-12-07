#import <TargetConditionals.h>
#import <Foundation/Foundation.h>
#import <AVFoundation/AVFoundation.h>
#import <AVKit/AVKit.h>
#import <CoreLocation/CoreLocation.h>
#import <ImageIO/ImageIO.h>
#import <Photos/Photos.h>
#import <PhotosUI/PhotosUI.h>
#import <UserNotifications/UserNotifications.h>
#import <sys/sysctl.h>
#include "mobile_host.h"
#if TARGET_OS_OSX
#import <AppKit/AppKit.h>
#import <IOKit/ps/IOPSKeys.h>
#import <IOKit/ps/IOPowerSources.h>
#import <IOKit/pwr_mgt/IOPMLib.h>
#else
#import <UIKit/UIKit.h>
#import <CoreMotion/CoreMotion.h>
#import <AudioToolbox/AudioToolbox.h>
#endif

extern void ffcrate_system_complete(uint64_t, uint64_t, const uint8_t *, size_t);
typedef void (^FFSystemReply)(NSString *, NSArray<NSString *> *);

static NSString *FFUInt(uint64_t value) { return [NSString stringWithFormat:@"%llu", (unsigned long long)value]; }
static NSString *FFNumber(double value) { return isfinite(value) ? [@(value) stringValue] : @""; }
static NSString *FFField(NSArray<NSString *> *parts, NSUInteger index) {
    return index < parts.count ? parts[index] : @"";
}
static void FFReady(FFSystemReply reply) { reply(@"ready", @[]); }
static void FFFailed(FFSystemReply reply, NSString *message) { reply(@"failed", @[message ?: @"System request failed"]); }
static void FFUnavailable(FFSystemReply reply, NSString *name) {
    reply(@"unsupported", @[[name stringByAppendingString:@" is unavailable on this Apple host"]]);
}

static NSArray<NSString *> *FFDecodeSystem(NSString *packet) {
    NSArray<NSString *> *components = [packet componentsSeparatedByString:@"\t"];
    if (!components.count) return nil;
    NSMutableArray *result = [NSMutableArray arrayWithObject:components[0]];
    for (NSUInteger i = 1; i < components.count; ++i) {
        NSString *field = components[i];
        if (field.length % 2) return nil;
        NSMutableData *data = [NSMutableData dataWithLength:field.length / 2];
        uint8_t *bytes = data.mutableBytes;
        for (NSUInteger j = 0; j < field.length; ++j) {
            unichar c = [field characterAtIndex:j];
            int digit = c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : -1;
            if (digit < 0) return nil;
            bytes[j / 2] |= (uint8_t)(digit << (j % 2 ? 0 : 4));
        }
        NSString *value = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
        if (!value) return nil;
        [result addObject:value];
    }
    return result;
}

static NSData *FFSystemPacket(NSString *status, NSArray<NSString *> *fields) {
    NSMutableData *data = [NSMutableData dataWithData:[status dataUsingEncoding:NSASCIIStringEncoding]];
    static const char digits[] = "0123456789abcdef";
    for (NSString *field in fields) {
        NSData *bytes = [field dataUsingEncoding:NSUTF8StringEncoding];
        if (data.length + 1 + bytes.length * 2 > 256 * 1024) {
            return FFSystemPacket(@"failed", @[@"System result exceeds its size limit"]);
        }
        const uint8_t *input = bytes.bytes;
        [data appendBytes:"\t" length:1];
        for (NSUInteger i = 0; i < bytes.length; ++i) {
            const char pair[] = {digits[input[i] >> 4], digits[input[i] & 15]};
            [data appendBytes:pair length:2];
        }
    }
    return data;
}

static void FFSendSystem(uint64_t window, uint64_t callback, NSString *status, NSArray<NSString *> *fields) {
    NSData *data = FFSystemPacket(status, fields);
    ffcrate_system_complete(window, callback, data.bytes, data.length);
}

#include "background_transfer_apple.h"
#include "background_upload_apple.h"

static NSURL *FFMediaURL(NSString *source) {
    if (!source.length) return nil;
    if ([source hasPrefix:@"/"]) return [NSURL fileURLWithPath:source];
    NSURL *url = [NSURL URLWithString:source];
    if (url.isFileURL || ([url.scheme isEqualToString:@"https"] && url.host.length && !url.user && !url.password)) return url;
    return nil;
}

static NSURL *FFSystemFile(NSString *extension) {
    NSString *name = [[@"ffcrate-" stringByAppendingString:NSUUID.UUID.UUIDString] stringByAppendingPathExtension:extension];
    return [NSURL fileURLWithPath:[NSTemporaryDirectory() stringByAppendingPathComponent:name]];
}

#if !TARGET_OS_OSX
extern UIWindow *ff_mobile_system_window(void);
extern void ff_mobile_system_bars(BOOL status, BOOL home, NSString *appearance);
extern BOOL ff_mobile_system_orientation(NSString *orientation);
static UIViewController *FFPresenter(void) {
    UIViewController *controller = ff_mobile_system_window().rootViewController;
    while (controller.presentedViewController && !controller.presentedViewController.isBeingDismissed) controller = controller.presentedViewController;
    return controller;
}
#endif

#include "system_media.h"
#include "media_stream_apple.h"
#include "platform_apple.h"
#include "speech_apple.h"
#if defined(FFCRATE_LIVE_TRANSCRIPTION)
#include "live_transcription_apple.h"
#endif
#include "application_apple.h"
#include "diagnostics_apple.h"
#include "clipboard_apple.h"
#include "inbound_apple.h"
#include "widget_apple.h"
#include "websocket_apple.h"
#include "calls_apple.h"

static NSMutableDictionary<NSNumber *, NSMutableSet *> *awakeOwners;
#if TARGET_OS_OSX
static IOPMAssertionID displayAssertion = kIOPMNullAssertionID;
#endif

static BOOL FFUpdateWake(void) {
#if TARGET_OS_OSX
    if (awakeOwners.count && !displayAssertion) {
        return IOPMAssertionCreateWithName(kIOPMAssertionTypePreventUserIdleDisplaySleep,
            kIOPMAssertionLevelOn, CFSTR("FFCrate active display"), &displayAssertion) == kIOReturnSuccess;
    }
    if (!awakeOwners.count && displayAssertion) {
        if (IOPMAssertionRelease(displayAssertion) != kIOReturnSuccess) return NO;
        displayAssertion = kIOPMNullAssertionID;
    }
#else
    UIApplication.sharedApplication.idleTimerDisabled = awakeOwners.count > 0;
#endif
    return YES;
}

static void FFWake(uint64_t window, NSString *owner, BOOL active, FFSystemReply reply) {
    if (!awakeOwners) awakeOwners = [NSMutableDictionary dictionary];
    NSNumber *key = @(window);
    NSMutableSet *owners = awakeOwners[key] ?: [NSMutableSet set];
    BOOL previous = [owners containsObject:owner];
    if (active) [owners addObject:owner]; else [owners removeObject:owner];
    awakeOwners[key] = owners.count ? owners : nil;
    if (FFUpdateWake()) FFReady(reply);
    else {
        if (previous) [owners addObject:owner]; else [owners removeObject:owner];
        awakeOwners[key] = owners.count ? owners : nil;
        FFFailed(reply, @"Could not change display power settings");
    }
}

static void FFBattery(FFSystemReply reply) {
    NSString *charge = @"", *state = @"unknown", *saver = @"";
#if TARGET_OS_OSX
    CFTypeRef info = IOPSCopyPowerSourcesInfo();
    if (!info) { FFUnavailable(reply, @"Battery"); return; }
    NSArray *sources = CFBridgingRelease(IOPSCopyPowerSourcesList(info));
    BOOL hasBattery = NO;
    for (id source in sources) {
        NSDictionary *description = (__bridge NSDictionary *)IOPSGetPowerSourceDescription(info, (__bridge CFTypeRef)source);
        if (![description[(__bridge NSString *)CFSTR(kIOPSTypeKey)] isEqual:(__bridge NSString *)CFSTR(kIOPSInternalBatteryType)]) continue;
        if ([description[(__bridge NSString *)CFSTR(kIOPSIsPresentKey)] isEqual:@NO]) continue;
        hasBattery = YES;
        double max = [description[(__bridge NSString *)CFSTR(kIOPSMaxCapacityKey)] doubleValue];
        double current = [description[(__bridge NSString *)CFSTR(kIOPSCurrentCapacityKey)] doubleValue];
        if (max > 0 && current >= 0 && current <= max) charge = FFNumber(current / max);
        if ([description[(__bridge NSString *)CFSTR(kIOPSIsChargingKey)] boolValue]) state = @"charging";
        else if ([description[(__bridge NSString *)CFSTR(kIOPSPowerSourceStateKey)] isEqual:(__bridge NSString *)CFSTR(kIOPSBatteryPowerValue)]) state = @"discharging";
        else if (max > 0 && current >= max) state = @"full";
        break;
    }
    CFRelease(info);
    if (!hasBattery) state = @"none";
    if (@available(macOS 12.0, *)) saver = NSProcessInfo.processInfo.lowPowerModeEnabled ? @"1" : @"0";
#else
    UIDevice *device = UIDevice.currentDevice;
    device.batteryMonitoringEnabled = YES;
    if (device.batteryLevel >= 0) charge = FFNumber(device.batteryLevel);
    switch (device.batteryState) {
        case UIDeviceBatteryStateUnplugged: state = @"discharging"; break;
        case UIDeviceBatteryStateCharging: state = @"charging"; break;
        case UIDeviceBatteryStateFull: state = @"full"; break;
        default: break;
    }
    saver = NSProcessInfo.processInfo.lowPowerModeEnabled ? @"1" : @"0";
#endif
    reply(@"ready", @[charge, state, saver]);
}

static NSString *FFMachine(const char *key) {
    char value[256];
    size_t size = sizeof(value);
    if (sysctlbyname(key, value, &size, NULL, 0) != 0 || !size) return @"";
    return [[NSString alloc] initWithBytes:value length:strnlen(value, sizeof(value)) encoding:NSUTF8StringEncoding] ?: @"";
}

static void FFDevice(FFSystemReply reply) {
    NSProcessInfo *info = NSProcessInfo.processInfo;
#if TARGET_OS_OSX
    NSString *platform = @"macos", *model = FFMachine("hw.model");
#else
    NSString *platform = @"ios", *model = FFMachine("hw.machine");
#endif
#if __arm64__
    NSString *architecture = @"aarch64";
#else
    NSString *architecture = @"x86_64";
#endif
    NSOperatingSystemVersion version = info.operatingSystemVersion;
    NSString *os = [NSString stringWithFormat:@"%ld.%ld.%ld", (long)version.majorVersion, (long)version.minorVersion, (long)version.patchVersion];
    reply(@"ready", @[platform, os, @"Apple", model, architecture, FFUInt(info.activeProcessorCount), FFUInt(info.physicalMemory)]);
}

@interface FFLocationRequest : NSObject <CLLocationManagerDelegate>
@property(nonatomic,strong) CLLocationManager *manager;
@property(nonatomic,copy) FFSystemReply reply;
@property(nonatomic) NSTimeInterval maxAge;
@property(nonatomic) BOOL started;
@property(nonatomic) BOOL received;
@property(nonatomic) NSTimeInterval interval;
@property(nonatomic) NSTimeInterval lastUpdate;
- (void)end:(NSString *)status data:(NSArray<NSString *> *)data;
- (void)check;
@end

static NSMutableDictionary<NSNumber *, FFLocationRequest *> *locations;
@implementation FFLocationRequest
- (void)end:(NSString *)status data:(NSArray<NSString *> *)data {
    FFSystemReply reply = self.reply;
    self.reply = nil;
    [self.manager stopUpdatingLocation];
    self.manager.delegate = nil;
    if (reply) reply(status, data);
}
- (void)check {
    if (!self.reply) return;
    CLAuthorizationStatus status = self.manager.authorizationStatus;
    if (status == kCLAuthorizationStatusDenied || status == kCLAuthorizationStatusRestricted) {
        [self end:@"denied" data:@[@"Location permission was denied"]];
    } else if (status != kCLAuthorizationStatusNotDetermined && !self.started) {
        self.started = YES;
        CLLocation *last = self.manager.location;
        if (last && last.horizontalAccuracy >= 0 && self.maxAge > 0 && fabs(last.timestamp.timeIntervalSinceNow) <= self.maxAge) {
            [self locationManager:self.manager didUpdateLocations:@[last]];
        } else if (self.interval == 0) [self.manager requestLocation];
        if (self.interval > 0) [self.manager startUpdatingLocation];
    }
}
- (void)locationManagerDidChangeAuthorization:(CLLocationManager *)manager { [self check]; }
- (void)locationManager:(CLLocationManager *)manager didUpdateLocations:(NSArray<CLLocation *> *)items {
    CLLocation *location = items.lastObject;
    if (!location || location.horizontalAccuracy < 0) return;
    NSArray<NSString *> *fields = @[FFNumber(location.coordinate.latitude), FFNumber(location.coordinate.longitude),
        FFNumber(location.horizontalAccuracy), location.verticalAccuracy >= 0 ? FFNumber(location.altitude) : @"",
        location.speed >= 0 ? FFNumber(location.speed) : @"", location.course >= 0 ? FFNumber(location.course) : @"",
        FFNumber(location.timestamp.timeIntervalSince1970 * 1000)];
    if (self.interval == 0) { [self end:@"ready" data:fields]; return; }
    NSTimeInterval now = NSProcessInfo.processInfo.systemUptime;
    if (self.reply && (!self.received || now - self.lastUpdate >= self.interval)) {
        self.lastUpdate = now;
        self.received = YES;
        self.reply(@"ready", fields);
    }
}
- (void)locationManager:(CLLocationManager *)manager didFailWithError:(NSError *)error {
    if (error.code == kCLErrorLocationUnknown) return;
    [self end:error.code == kCLErrorDenied ? @"denied" : @"failed" data:@[error.localizedDescription]];
}
@end

static void FFLocate(uint64_t window, NSArray<NSString *> *args, BOOL watch, FFSystemReply reply) {
    NSDictionary *config = NSBundle.mainBundle.infoDictionary;
#if TARGET_OS_OSX
    if (![config[@"NSLocationUsageDescription"] length] && ![config[@"NSLocationWhenInUseUsageDescription"] length]) {
#else
    if (![config[@"NSLocationWhenInUseUsageDescription"] length]) {
#endif
        reply(@"denied", @[@"Declare a location usage description in the application bundle"]);
        return;
    }
    if (!locations) locations = [NSMutableDictionary dictionary];
    NSNumber *key = @(window);
    if (locations[key]) { FFFailed(reply, @"Another location request is active"); return; }
    FFLocationRequest *request = [FFLocationRequest new];
    request.interval = watch ? MIN(60, MAX(0.25, [FFField(args, 4) doubleValue] / 1000)) : 0;
    request.maxAge = MAX(0, [FFField(args, 3) doubleValue]) / 1000;
    request.reply = ^(NSString *status, NSArray<NSString *> *fields) {
        if (!watch || ![status isEqualToString:@"ready"]) [locations removeObjectForKey:key];
        reply(status, fields);
    };
    request.manager = [CLLocationManager new];
    request.manager.desiredAccuracy = [FFField(args, 1) isEqualToString:@"1"] ? kCLLocationAccuracyBest : kCLLocationAccuracyHundredMeters;
    locations[key] = request;
    request.manager.delegate = request;
    if (request.manager.authorizationStatus == kCLAuthorizationStatusNotDetermined) [request.manager requestWhenInUseAuthorization];
    [request check];
    NSTimeInterval seconds = MIN(120, MAX(1, [FFField(args, 2) doubleValue] / 1000));
    __weak FFLocationRequest *weak = request;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(seconds * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
        FFLocationRequest *active = weak;
        if (!active.received) [active end:@"failed" data:@[@"Location timed out"]];
    });
}

#if !TARGET_OS_OSX
@interface FFSystemMotion : NSObject
@property(nonatomic,strong) CMMotionManager *motion;
@property(nonatomic,strong) CMAltimeter *altimeter;
@property(nonatomic,copy) NSArray<NSString *> *pressure;
@end
@implementation FFSystemMotion
- (void)dealloc {
    [_motion stopAccelerometerUpdates]; [_motion stopGyroUpdates]; [_motion stopMagnetometerUpdates];
    [_altimeter stopRelativeAltitudeUpdates];
}
@end
static NSMutableDictionary<NSString *, FFSystemMotion *> *motions;
static NSString *FFWindowKey(uint64_t window, NSString *tag) {
    return [NSString stringWithFormat:@"%@:%@", FFUInt(window), tag];
}
static NSArray<NSString *> *FFTriple(double timestamp, double x, double y, double z) {
    return @[FFNumber(timestamp * 1000), FFNumber(x), FFNumber(y), FFNumber(z)];
}

static void FFSensor(uint64_t window, NSString *operation, NSArray<NSString *> *args, FFSystemReply reply) {
    NSString *kind = FFField(args, 1), *key = FFWindowKey(window, kind);
    if (!motions) motions = [NSMutableDictionary dictionary];
    if ([operation isEqualToString:@"sensor_stop"]) {
        [motions removeObjectForKey:key]; FFReady(reply); return;
    }
    FFSystemMotion *stream = motions[key];
    BOOL accelerometer = [kind isEqualToString:@"accelerometer"], gyro = [kind isEqualToString:@"gyroscope"],
        magnetometer = [kind isEqualToString:@"magnetometer"], pressure = [kind isEqualToString:@"pressure"];
    if ([operation isEqualToString:@"sensor_start"]) {
        stream = [FFSystemMotion new];
        CMMotionManager *motion = [CMMotionManager new]; stream.motion = motion;
        double interval = MIN(10, MAX(0.016, [FFField(args, 2) doubleValue] / 1000));
        if (accelerometer && motion.accelerometerAvailable) { motion.accelerometerUpdateInterval = interval; [motion startAccelerometerUpdates]; }
        else if (gyro && motion.gyroAvailable) { motion.gyroUpdateInterval = interval; [motion startGyroUpdates]; }
        else if (magnetometer && motion.magnetometerAvailable) { motion.magnetometerUpdateInterval = interval; [motion startMagnetometerUpdates]; }
        else if (pressure && CMAltimeter.isRelativeAltitudeAvailable && [NSBundle.mainBundle.infoDictionary[@"NSMotionUsageDescription"] length]) {
            stream.altimeter = [CMAltimeter new];
            __weak FFSystemMotion *weak = stream;
            [stream.altimeter startRelativeAltitudeUpdatesToQueue:NSOperationQueue.mainQueue
                withHandler:^(CMAltitudeData *data, NSError *error) {
                    if (data) weak.pressure = FFTriple(data.timestamp, data.pressure.doubleValue * 10, 0, 0);
                }];
        } else { FFUnavailable(reply, kind); return; }
        motions[key] = stream; FFReady(reply); return;
    }
    NSArray *sample = pressure ? stream.pressure : nil;
    if (accelerometer && stream.motion.accelerometerData) {
        CMAccelerometerData *data = stream.motion.accelerometerData;
        sample = FFTriple(data.timestamp, data.acceleration.x * 9.80665, data.acceleration.y * 9.80665, data.acceleration.z * 9.80665);
    } else if (gyro && stream.motion.gyroData) {
        CMGyroData *data = stream.motion.gyroData;
        sample = FFTriple(data.timestamp, data.rotationRate.x, data.rotationRate.y, data.rotationRate.z);
    } else if (magnetometer && stream.motion.magnetometerData) {
        CMMagnetometerData *data = stream.motion.magnetometerData;
        sample = FFTriple(data.timestamp, data.magneticField.x, data.magneticField.y, data.magneticField.z);
    }
    if (sample) reply(@"ready", sample); else FFFailed(reply, @"No sensor sample is available");
}

static UIView *splash;
static void FFSplash(BOOL visible) {
    if (!visible) { [splash removeFromSuperview]; splash = nil; return; }
    UIWindow *window = ff_mobile_system_window();
    if (splash || !window) return;
    splash = [[UIView alloc] initWithFrame:window.bounds];
    splash.backgroundColor = UIColor.systemBackgroundColor;
    splash.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
    NSDictionary *icons = NSBundle.mainBundle.infoDictionary[@"CFBundleIcons"][@"CFBundlePrimaryIcon"];
    NSString *icon = [icons[@"CFBundleIconFiles"] lastObject];
    if (icon.length) {
        UIImageView *image = [[UIImageView alloc] initWithImage:[UIImage imageNamed:icon]];
        image.frame = CGRectMake((window.bounds.size.width - 80) / 2, (window.bounds.size.height - 80) / 2, 80, 80);
        image.contentMode = UIViewContentModeScaleAspectFit;
        image.autoresizingMask = UIViewAutoresizingFlexibleLeftMargin | UIViewAutoresizingFlexibleRightMargin
            | UIViewAutoresizingFlexibleTopMargin | UIViewAutoresizingFlexibleBottomMargin;
        [splash addSubview:image];
    }
    [window addSubview:splash];
}
#endif

static void FFShare(NSArray<NSString *> *args, FFSystemReply reply) {
    NSMutableArray *items = [NSMutableArray array];
    NSString *text = FFField(args, 2), *url = FFField(args, 3);
    if (text.length) [items addObject:text];
    if (url.length) {
        NSURL *link = [NSURL URLWithString:url];
        if (link) [items addObject:link];
    }
    for (NSUInteger i = 4; i < args.count && i < 36; ++i) {
        NSURL *file = FFMediaURL(args[i]);
        if (!file.isFileURL || ![NSFileManager.defaultManager isReadableFileAtPath:file.path]) {
            FFFailed(reply, @"A shared file could not be read"); return;
        }
        [items addObject:file];
    }
    if (!items.count) { FFFailed(reply, @"No share content was provided"); return; }
#if TARGET_OS_OSX
    NSView *view = NSApp.keyWindow.contentView;
    if (!view) { FFFailed(reply, @"No active sharing window"); return; }
    NSSharingServicePicker *picker = [[NSSharingServicePicker alloc] initWithItems:items];
    [picker showRelativeToRect:NSMakeRect(NSMidX(view.bounds), NSMidY(view.bounds), 1, 1) ofView:view preferredEdge:NSRectEdgeMaxY];
    FFReady(reply);
#else
    UIViewController *presenter = FFPresenter();
    if (!presenter) { FFFailed(reply, @"No active sharing window"); return; }
    UIActivityViewController *controller = [[UIActivityViewController alloc] initWithActivityItems:items applicationActivities:nil];
    controller.popoverPresentationController.sourceView = presenter.view;
    controller.popoverPresentationController.sourceRect = CGRectMake(CGRectGetMidX(presenter.view.bounds), CGRectGetMidY(presenter.view.bounds), 1, 1);
    controller.completionWithItemsHandler = ^(UIActivityType type, BOOL completed, NSArray *items, NSError *error) {
        if (error) FFFailed(reply, error.localizedDescription);
        else if (completed) FFReady(reply);
        else reply(@"cancelled", @[@"Sharing cancelled"]);
    };
    [presenter presentViewController:controller animated:YES completion:nil];
#endif
}

static void FFDispatchSystem(uint64_t window, NSArray<NSString *> *args, FFSystemReply reply) {
    NSString *op = args.firstObject;
    if ([op isEqualToString:@"close_window"]) {
        FFSpeechClose(window);
        FFSocketCloseWindow(window);
#if !TARGET_OS_OSX
        FFCallClose(window);
#endif
#if defined(FFCRATE_LIVE_TRANSCRIPTION)
        FFLiveClose(window);
#endif
        [ffLifecycle removeObjectForKey:@(window)];
        [ffScreenCapture removeObjectForKey:@(window)];
        [awakeOwners removeObjectForKey:@(window)];
        FFUpdateWake();
        [locations[@(window)] end:@"cancelled" data:@[@"Window closed"]];
        FFMediaCloseWindow(window);
        FFMediaStreamWindowClosed(window);
        [FFNetworkObservers removeObjectForKey:@(window)];
#if !TARGET_OS_OSX
        NSString *prefix = [FFUInt(window) stringByAppendingString:@":"];
        for (NSString *key in motions.allKeys) if ([key hasPrefix:prefix]) [motions removeObjectForKey:key];
        FFSplash(NO);
#endif
    } else if ([op isEqualToString:@"capabilities"]) {
        NSMutableArray *names = [NSMutableArray arrayWithArray:@[@"battery", @"device", @"display_acquire",
            @"display_release", @"location", @"location_watch", @"location_stop", @"share", @"random", @"websocket"]];
        FFMediaCapabilities(names);
        [names addObject:@"media_stream"];
        FFPlatformCapabilities(names);
#if defined(FFCRATE_LIVE_TRANSCRIPTION)
        [names addObject:@"live_transcription"];
#endif
        [names addObjectsFromArray:@[@"speech", @"permission", @"lifecycle", @"contacts", @"calendar", @"composer",
            @"apple_authentication", @"store_review", @"clipboard"]];
        if (@available(iOS 14.0, macOS 12.0, *)) [names addObject:@"exit_diagnostics"];
        if (FFWidgetGroup()) [names addObject:@"widgets"];
#if !TARGET_OS_OSX
        [names addObject:@"call_integration"];
        [names addObjectsFromArray:@[@"system_bars", @"orientation", @"intent", @"splash", @"sensor_start", @"sensor_read", @"sensor_stop", @"vibration", @"screen_capture"]];
#endif
        reply(@"ready", names);
    } else if ([op isEqualToString:@"battery"]) FFBattery(reply);
    else if ([op isEqualToString:@"device"]) FFDevice(reply);
    else if ([op isEqualToString:@"display_acquire"] || [op isEqualToString:@"display_release"]) {
        NSString *owner = FFField(args, 1);
        if (!owner.length) { FFFailed(reply, @"Invalid display owner"); return; }
        FFWake(window, owner, [op isEqualToString:@"display_acquire"], reply);
    } else if ([op isEqualToString:@"location"] || [op isEqualToString:@"location_watch"]) {
        FFLocate(window, args, [op isEqualToString:@"location_watch"], reply);
    } else if ([op isEqualToString:@"location_stop"]) {
        [locations[@(window)] end:@"cancelled" data:@[@"Location request stopped"]];
        FFReady(reply);
    }
    else if ([op isEqualToString:@"share"]) FFShare(args, reply);
#if !TARGET_OS_OSX
    else if ([op isEqualToString:@"call_integration"]) FFCallCommand(window, args, reply);
    else if ([op hasPrefix:@"sensor_"]) FFSensor(window, op, args, reply);
    else if ([op isEqualToString:@"vibration"]) {
        if ([FFField(args, 1) intValue] > 0) AudioServicesPlaySystemSound(kSystemSoundID_Vibrate);
        FFReady(reply);
    } else if ([op isEqualToString:@"splash"]) { FFSplash([FFField(args, 1) isEqualToString:@"1"]); FFReady(reply); }
    else if ([op isEqualToString:@"system_bars"]) {
        ff_mobile_system_bars([FFField(args, 1) isEqualToString:@"1"], [FFField(args, 3) isEqualToString:@"1"], FFField(args, 4));
        FFReady(reply);
    } else if ([op isEqualToString:@"orientation"]) {
        if (ff_mobile_system_orientation(FFField(args, 1))) FFReady(reply);
        else FFUnavailable(reply, @"Orientation locking");
    } else if ([op isEqualToString:@"intent"]) {
        if (![FFField(args, 1) isEqualToString:@"settings"] || ![FFField(args, 2) isEqualToString:@"application"]) {
            FFUnavailable(reply, @"This intent"); return;
        }
        [UIApplication.sharedApplication openURL:[NSURL URLWithString:UIApplicationOpenSettingsURLString] options:@{}
            completionHandler:^(BOOL opened) { if (opened) FFReady(reply); else FFFailed(reply, @"Could not open application settings"); }];
    }
#endif
    else if ([op isEqualToString:@"speech"]) FFSpeech(window, args, reply);
    else if ([op isEqualToString:@"websocket"]) FFSocketCommand(window, args, reply);
    else if ([op isEqualToString:@"media_stream"]) FFMediaStreamCommand(window, args, reply);
#if defined(FFCRATE_LIVE_TRANSCRIPTION)
    else if ([op isEqualToString:@"live_transcription"]) FFLiveTranscription(window, args, reply);
#endif
    else if ([op isEqualToString:@"clipboard"]) FFClipboard(args, reply);
    else if ([op isEqualToString:@"exit_diagnostics"]) FFExitDiagnostics(args, reply);
    else if ([op isEqualToString:@"widgets"]) FFWidgets(args, reply);
    else if (!FFMediaDispatch(window, op, args, reply) && !FFPlatformDispatch(window, op, args, reply)
        && !FFApplicationDispatch(window, op, args, reply))
        FFUnavailable(reply, op ?: @"System command");
}

void ff_system_command(uint64_t window, uint64_t callback, const uint8_t *bytes, size_t length) {
    if (!bytes || length > 256 * 1024) return;
    NSString *packet = [[NSString alloc] initWithBytes:bytes length:length encoding:NSASCIIStringEncoding];
    FFSystemReply reply = ^(NSString *status, NSArray<NSString *> *fields) {
        if (callback != 0) FFSendSystem(window, callback, status, fields);
    };
    NSArray *args = packet ? FFDecodeSystem(packet) : nil;
    if (!args) { FFFailed(reply, @"Invalid system command"); return; }
    dispatch_async(dispatch_get_main_queue(), ^{ FFDispatchSystem(window, args, reply); });
}
