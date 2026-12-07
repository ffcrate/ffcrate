#import <UIKit/UIKit.h>
#import <CoreText/CoreText.h>
#import <ImageIO/ImageIO.h>
#import <BackgroundTasks/BackgroundTasks.h>
#import <PhotosUI/PhotosUI.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <mach/mach.h>
#include "mobile_host.h"
#include "gradient_apple.h"
#include "image_lru.h"
#include "raster_apple.h"
#include "webview_apple.h"

static void *host;
static uint64_t active;
static BOOL monitorFrames;
static NSMutableArray<NSNumber *> *windowOrder;
static NSMutableDictionary<NSNumber *, NSNumber *> *fullscreens;
static NSCache<NSString *, UIFont *> *fonts;
static FFDecodedImages *images;
@class FFCanvasText;
static NSCache<UIFont *, NSCache<NSString *, FFCanvasText *> *> *textRuns;

static NSString *string(FFText text) {
    return text.len ? [[NSString alloc] initWithCharacters:text.data length:text.len] : @"";
}

static void withText(NSString *value, void (^use)(FFText)) {
    value = value ?: @"";
    NSUInteger length = value.length;
    NSMutableData *storage = [NSMutableData dataWithLength:length * sizeof(uint16_t)];
    if (length) [value getCharacters:storage.mutableBytes range:NSMakeRange(0, length)];
    use((FFText){storage.bytes, length});
}

void ff_mobile_apple_home(void *sink, void (*receive)(void *, FFText)) {
    @autoreleasepool { withText(NSHomeDirectory(), ^(FFText text) { receive(sink, text); }); }
}

bool ff_mobile_raster_image(FFText path, uint8_t *pixels, size_t side) {
    @autoreleasepool {
        NSURL *url = [NSURL fileURLWithPath:string(path)];
        CGImageSourceRef source = CGImageSourceCreateWithURL((__bridge CFURLRef)url, NULL);
        if (!source) return false;
        NSDictionary *options = @{(__bridge NSString *)kCGImageSourceCreateThumbnailFromImageAlways:@YES,
            (__bridge NSString *)kCGImageSourceCreateThumbnailWithTransform:@YES,
            (__bridge NSString *)kCGImageSourceThumbnailMaxPixelSize:@(side * 2)};
        CGImageRef image = CGImageSourceCreateThumbnailAtIndex(source, 0, (__bridge CFDictionaryRef)options);
        CFRelease(source);
        if (!image) return false;
        CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef bitmap = CGBitmapContextCreate(pixels, side, side, 8, side * 4, space,
            kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big);
        CGColorSpaceRelease(space);
        if (bitmap) {
            CGFloat width = CGImageGetWidth(image), height = CGImageGetHeight(image);
            CGFloat scale = side * 0.92 / fmax(width, height);
            width *= scale;
            height *= scale;
            CGContextDrawImage(bitmap, CGRectMake((side-width)/2, (side-height)/2, width, height), image);
            CGContextRelease(bitmap);
            for (size_t i = 0; i < side * side * 4; i += 4) {
                unsigned opacity = pixels[i+3];
                if (opacity) for (size_t channel = 0; channel < 3; ++channel) {
                    pixels[i+channel] = MIN(255, (pixels[i+channel] * 255 + opacity/2) / opacity);
                }
            }
        }
        CGImageRelease(image);
        return bitmap != NULL;
    }
}

static CGRect rectangle(FFRect r) { return CGRectMake(r.x, r.y, r.width, r.height); }
static UIColor *color(FFColor c) {
    return [UIColor colorWithRed:c.r / 255.0 green:c.g / 255.0 blue:c.b / 255.0 alpha:c.a / 255.0];
}

static void event(uint64_t id, FFEvent input) { ffcrate_host_event(host, id, input, NULL, 0); }
static void sendText(uint64_t id, FFEvent input, NSString *value) {
    withText(value, ^(FFText text) { ffcrate_mobile_event_utf16(host, id, input, text); });
}

@class FFSurface;
@interface FFKeyboard : UITextView
@property(nonatomic, weak) FFSurface *surface;
@end

@interface FFSurface : UIView <UITextViewDelegate>
@property(nonatomic, strong) NSMutableDictionary *accessibleItems;
@property(nonatomic, strong) FFKeyboard *keyboard;
@property(nonatomic, strong) NSMutableDictionary<NSValue *, NSNumber *> *pointers;
@property(nonatomic) uint32_t nextPointer;
@property(nonatomic) uint32_t keyboardKind;
@property(nonatomic) CGRect keyboardFrame;
@property(nonatomic, strong) UIView *keyboardMotion;
@property(nonatomic) CGFloat keyboardSample;
@property(nonatomic) BOOL keyboardAnimating;
@property(nonatomic) NSUInteger keyboardTransition;
@property(nonatomic) CGContextRef bitmap;
@property(nonatomic, strong) UIButton *back;
@property(nonatomic) BOOL lightStatus;
- (void)refreshWindow;
- (void)syncKeyboard;
- (void)sampleKeyboardFrame;
@end

@interface FFController : UIViewController
@property(nonatomic, strong) FFSurface *surface;
@property(nonatomic) BOOL systemStatusHidden;
@property(nonatomic) BOOL systemHomeHidden;
@property(nonatomic) UIStatusBarStyle systemStatusStyle;
@property(nonatomic) UIInterfaceOrientationMask systemOrientations;
@end

static __weak FFController *currentController;

#include "accessibility_apple.h"

#ifdef FFCRATE_WEBVIEW
static NSMutableDictionary<NSNumber *, NSMutableDictionary<NSNumber *, FFWebPage *> *> *webWindows;
void ff_sync_webviews(void *context, uint64_t window, const FFWebPlacement *placements, size_t count) {
    FFSurface *parent = currentController.surface;
    if (!parent || active != window) return;
    NSNumber *key = @(window);
    if (!count && !webWindows[key]) return;
    if (!webWindows) webWindows = [NSMutableDictionary new];
    if (!webWindows[key]) webWindows[key] = [NSMutableDictionary new];
    ffWebSync(parent, webWindows[key], context, window, placements, count);
}
#endif
static BOOL fullscreen(void) { return [fullscreens[@(active)] boolValue]; }

@implementation FFKeyboard
- (void)deleteBackward {
    if (self.hasText || self.markedTextRange) {
        [super deleteBackward];
    } else {
        event(active, (FFEvent){.kind=6, .code=11});
    }
}
- (void)paste:(id)sender { ff_mobile_paste(active, true); }
- (BOOL)isAccessibilityElement { return NO; }
- (void)pressesBegan:(NSSet<UIPress *> *)presses withEvent:(UIPressesEvent *)input {
    NSMutableSet<UIPress *> *remaining = [presses mutableCopy];
    for (UIPress *press in presses) {
        UIKey *key = press.key;
        if (!key) continue;
        uint32_t code = 0;
        switch (key.keyCode) {
            case 0x29: code = 3; break;
            case 0x50: code = 5; break;
            case 0x4f: code = 6; break;
            case 0x52: code = 7; break;
            case 0x51: code = 8; break;
            case 0x4a: code = 9; break;
            case 0x4d: code = 10; break;
            case 0x4c: code = 12; break;
            case 0x04: code = 13; break;
            case 0x06: code = 14; break;
            case 0x19: code = 15; break;
            case 0x1b: code = 16; break;
            case 0x1d: code = 18; break;
            case 0x1c: code = 19; break;
            case 0x4b: code = 20; break;
            case 0x4e: code = 21; break;
            default: break;
        }
        uint32_t flags = (key.modifierFlags & UIKeyModifierShift ? 1 : 0)
                       | (key.modifierFlags & UIKeyModifierCommand ? 2 : 0);
        if (!code || (code >= 13 && code <= 19 && !(flags & 2))) continue;
        event(active, (FFEvent){.kind=6, .code=code, .flags=flags});
        [remaining removeObject:press];
    }
    if (remaining.count) [super pressesBegan:remaining withEvent:input];
}
@end

static void paint(CGContextRef target, CGRect bounds, FFViewport viewport) {
    CGContextSetFillColorWithColor(target, color(ffcrate_host_canvas_color(host, active)).CGColor);
    CGContextFillRect(target, bounds);
    ffcrate_host_paint(host, active, target, bounds.size.width, bounds.size.height, &viewport);
}

@implementation FFSurface
- (BOOL)isAccessibilityElement { return NO; }
- (NSArray *)accessibilityElements {
    if (!host || !active) return @[];
    if (!self.accessibleItems) self.accessibleItems = [NSMutableDictionary new];
    FFAccessibleItem *focused;
    NSArray *items = FFAccessibilityItems(self, host, active, self.accessibleItems, &focused);
    if (!self.back.hidden) items = [@[(id)self.back] arrayByAddingObjectsFromArray:items];
    return items;
}
- (instancetype)initWithFrame:(CGRect)frame {
    if (!(self = [super initWithFrame:frame])) return nil;
    self.opaque = YES;
    self.clearsContextBeforeDrawing = NO; // paint() fills the entire clipped surface.
    self.multipleTouchEnabled = YES;
    self.pointers = [NSMutableDictionary dictionary];
    self.keyboard = [[FFKeyboard alloc] initWithFrame:CGRectMake(1, 1, 2, 2)];
    self.keyboard.alpha = 0.02;
    self.keyboard.autocorrectionType = UITextAutocorrectionTypeNo;
    self.keyboard.delegate = self;
    self.keyboard.surface = self;
    [self addSubview:self.keyboard];
    self.keyboardMotion = [[UIView alloc] initWithFrame:CGRectMake(0, 0, 1, 1)];
    self.keyboardMotion.userInteractionEnabled = NO;
    self.keyboardMotion.accessibilityElementsHidden = YES;
    [self addSubview:self.keyboardMotion];
    self.back = [UIButton buttonWithType:UIButtonTypeSystem];
    UIImageSymbolConfiguration *backSize = [UIImageSymbolConfiguration configurationWithPointSize:17 weight:UIImageSymbolWeightSemibold];
    [self.back setImage:[UIImage systemImageNamed:@"chevron.backward" withConfiguration:backSize]
               forState:UIControlStateNormal];
    self.back.accessibilityLabel = @"Close current window";
    [self.back addTarget:self action:@selector(backPressed) forControlEvents:UIControlEventTouchUpInside];
    [self addSubview:self.back];
    UIHoverGestureRecognizer *hover = [[UIHoverGestureRecognizer alloc] initWithTarget:self action:@selector(pointerHover:)];
    hover.cancelsTouchesInView = NO;
    [self addGestureRecognizer:hover];
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserver:self selector:@selector(keyboardChanged:) name:UIKeyboardWillChangeFrameNotification object:nil];
    [center addObserver:self selector:@selector(keyboardChanged:) name:UIKeyboardWillHideNotification object:nil];
    [center addObserver:self selector:@selector(poseChanged) name:UIDeviceOrientationDidChangeNotification object:nil];
    return self;
}
- (void)dealloc {
    [NSNotificationCenter.defaultCenter removeObserver:self];
    if (_bitmap) CGContextRelease(_bitmap);
}
- (void)poseChanged { [self setNeedsDisplay]; }
- (void)backPressed { ff_mobile_window(active, 2, (FFText){0}, false); }
- (void)safeAreaInsetsDidChange {
    [super safeAreaInsetsDidChange];
    [self setNeedsDisplay];
}
- (void)layoutSubviews {
    [super layoutSubviews];
    UIEdgeInsets safe = self.safeAreaInsets;
    self.back.frame = CGRectMake(safe.left + 8, safe.top, 38, 38);
    [self setNeedsDisplay];
}
- (void)refreshWindow {
    [self.keyboard resignFirstResponder];
    self.keyboardKind = 0;
    self.keyboard.text = @"";
    [self.pointers removeAllObjects];
    self.back.hidden = windowOrder.count < 2;
    [currentController setNeedsStatusBarAppearanceUpdate];
    [currentController setNeedsUpdateOfHomeIndicatorAutoHidden];
    [self setNeedsLayout];
    [self setNeedsDisplay];
}
- (CGFloat)dockedInsetForFrame:(CGRect)frame {
    UIScreen *screen = self.window.windowScene.screen;
    if (!screen || CGRectIsEmpty(frame)) return 0;
    CGRect overlap = CGRectIntersection(self.bounds, [self convertRect:frame fromCoordinateSpace:screen.coordinateSpace]);
    return !CGRectIsEmpty(overlap) && CGRectGetMaxY(overlap) >= CGRectGetMaxY(self.bounds) - 1
        ? CGRectGetHeight(overlap) : 0;
}
- (void)keyboardChanged:(NSNotification *)notification {
    UIScreen *screen = self.window.windowScene.screen;
    if (!screen || ([notification.object isKindOfClass:UIScreen.class] && notification.object != screen)) return;
    NSDictionary *info = notification.userInfo;
    BOOL hiding = [notification.name isEqualToString:UIKeyboardWillHideNotification];
    CGFloat previous = [self dockedInsetForFrame:self.keyboardFrame];
    self.keyboardFrame = hiding ? CGRectNull : [info[UIKeyboardFrameEndUserInfoKey] CGRectValue];
    CGFloat target = [self dockedInsetForFrame:self.keyboardFrame];
    if (previous == target) return;

    NSUInteger transition = ++self.keyboardTransition;
    NSTimeInterval duration = [info[UIKeyboardAnimationDurationUserInfoKey] doubleValue];
    CGAffineTransform destination = CGAffineTransformMakeTranslation(0, target);
    if (duration <= 0 || UIAccessibilityIsReduceMotionEnabled()) {
        self.keyboardAnimating = NO;
        [self.keyboardMotion.layer removeAllAnimations];
        self.keyboardMotion.transform = destination;
    } else {
        if (!self.keyboardAnimating) {
            self.keyboardSample = previous;
            self.keyboardMotion.transform = CGAffineTransformMakeTranslation(0, previous);
        }
        self.keyboardAnimating = YES;
        UIViewAnimationOptions options = ([info[UIKeyboardAnimationCurveUserInfoKey] unsignedIntegerValue] << 16)
            | UIViewAnimationOptionBeginFromCurrentState | UIViewAnimationOptionAllowUserInteraction;
        [UIView animateWithDuration:duration delay:0 options:options animations:^{
            self.keyboardMotion.transform = destination;
        } completion:^(BOOL finished) {
            if (self.keyboardTransition != transition) return;
            self.keyboardAnimating = NO;
            [self setNeedsDisplay];
        }];
    }
    [self setNeedsDisplay];
}
- (void)sampleKeyboardFrame {
    if (!self.keyboardAnimating) return;
    // UIKit runs the keyboard's curve on this probe. Only its presentation
    // geometry is animated, so the scene sees a stable end-state viewport.
    CALayer *presentation = self.keyboardMotion.layer.presentationLayer;
    if (presentation && self.keyboardSample != presentation.affineTransform.ty) {
        self.keyboardSample = presentation.affineTransform.ty;
        [self setNeedsDisplay];
    }
}
- (void)syncKeyboard {
    uint32_t kind = ffcrate_mobile_ime(host, active);
    if (!kind) {
        [self.keyboard resignFirstResponder];
        self.keyboardKind = 0;
        return;
    }
    if (kind != self.keyboardKind) {
        self.keyboardKind = kind;
        self.keyboard.returnKeyType = kind == 2 ? UIReturnKeyDefault : UIReturnKeyDone;
        self.keyboard.keyboardType = kind == 5 ? UIKeyboardTypePhonePad :
            kind == 6 ? UIKeyboardTypeNumberPad :
            kind >= 3 ? UIKeyboardTypeNumbersAndPunctuation : UIKeyboardTypeDefault;
        [self.keyboard reloadInputViews];
    }
    [self.keyboard becomeFirstResponder];
}
- (BOOL)textView:(UITextView *)view shouldChangeTextInRange:(NSRange)range replacementText:(NSString *)text {
    if ([text isEqualToString:@"\n"] && self.keyboardKind != 2) {
        event(active, (FFEvent){.kind=6, .code=2});
        [view resignFirstResponder];
        return NO;
    }
    return YES;
}
- (void)textViewDidChange:(UITextView *)view {
    if (view.markedTextRange || !view.text.length) return;
    NSString *value = view.text;
    view.text = @"";
    sendText(active, (FFEvent){.kind=7}, value);
}
- (void)pointerHover:(UIHoverGestureRecognizer *)recognizer {
    if (self.pointers.count) return;
    CGPoint at = [recognizer locationInView:self];
    BOOL left = recognizer.state == UIGestureRecognizerStateEnded ||
        recognizer.state == UIGestureRecognizerStateCancelled;
    event(active, (FFEvent){.kind=left ? 4 : 2, .x=at.x, .y=at.y});
}
- (void)touches:(NSSet<UITouch *> *)touches phase:(uint32_t)phase {
    const uint64_t id = active;
    for (UITouch *touch in touches) {
        NSValue *key = [NSValue valueWithNonretainedObject:touch];
        NSNumber *pointer = self.pointers[key];
        if (phase == 1) self.pointers[key] = pointer = @(++self.nextPointer);
        if (!pointer) continue;
        CGPoint at = [touch locationInView:self];
        NSTimeInterval age = NSProcessInfo.processInfo.systemUptime - touch.timestamp;
        event(id, (FFEvent){.kind=phase, .code=pointer.unsignedIntValue, .x=at.x, .y=at.y,
            .a=(float)(age * 1000.0)});
        if (phase >= 3) [self.pointers removeObjectForKey:key];
        if (id != active) return;
    }
    if (phase == 3) [self syncKeyboard];
}
- (void)touchesBegan:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event { [self touches:touches phase:1]; }
- (void)touchesMoved:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event { [self touches:touches phase:2]; }
- (void)touchesEnded:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event { [self touches:touches phase:3]; }
- (void)touchesCancelled:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event { [self touches:touches phase:4]; }
- (void)drawRect:(CGRect)dirty {
    if (!host || !active) return;
    FFColor background = ffcrate_host_canvas_color(host, active);
    BOOL lightStatus = (background.r * 2 + background.g * 5 + background.b) / 8 < 128;
    if (lightStatus != self.lightStatus) {
        self.lightStatus = lightStatus;
        [currentController setNeedsStatusBarAppearanceUpdate];
    }
    UIWindowScene *scene = self.window.windowScene;
    UIScreen *screen = scene.screen;
    const CGFloat scale = screen.scale > 0 ? screen.scale : 1;
    CGSize display = screen.coordinateSpace.bounds.size;
    UIEdgeInsets safe = self.safeAreaInsets;
    int rotation = -1;
    switch (scene.interfaceOrientation) {
        case UIInterfaceOrientationPortrait: rotation = 0; break;
        case UIInterfaceOrientationLandscapeLeft: rotation = 90; break;
        case UIInterfaceOrientationPortraitUpsideDown: rotation = 180; break;
        case UIInterfaceOrientationLandscapeRight: rotation = 270; break;
        default: break;
    }
    CGRect bounds = self.bounds;
    CGFloat keyboardTarget = [self dockedInsetForFrame:self.keyboardFrame];
    CGFloat keyboardBottom = self.keyboardAnimating
        ? fmax(0, fmin(self.keyboardSample, bounds.size.height)) : keyboardTarget;
    FFViewport viewport = {scale, display.width, display.height, safe.top + (self.back.hidden ? 0 : 38),
        safe.right, safe.bottom, safe.left, rotation, safe.top, safe.right, safe.bottom, safe.left,
        bounds.size.width, fmax(0, bounds.size.height - keyboardTarget), keyboardBottom};
    if (ffcrate_host_uses_backdrop(host, active)) {
        size_t width = (size_t)ceil(bounds.size.width * scale), height = (size_t)ceil(bounds.size.height * scale);
        if (width && height && width * height <= 16000000) {
            if (!self.bitmap || CGBitmapContextGetWidth(self.bitmap) != width || CGBitmapContextGetHeight(self.bitmap) != height) {
                if (self.bitmap) CGContextRelease(self.bitmap);
                CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
                self.bitmap = CGBitmapContextCreate(NULL, width, height, 8, width * 4, space,
                    kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst);
                CGColorSpaceRelease(space);
            }
            if (self.bitmap) {
                CGContextSaveGState(self.bitmap);
                CGContextTranslateCTM(self.bitmap, 0, height);
                CGContextScaleCTM(self.bitmap, scale, -scale);
                UIGraphicsPushContext(self.bitmap);
                paint(self.bitmap, bounds, viewport);
                UIGraphicsPopContext();
                CGContextRestoreGState(self.bitmap);
                CGImageRef frame = CGBitmapContextCreateImage(self.bitmap);
                if (frame) {
                    [[UIImage imageWithCGImage:frame scale:scale orientation:UIImageOrientationUp] drawInRect:bounds];
                    CGImageRelease(frame);
                    return;
                }
            }
        }
    }
    paint(UIGraphicsGetCurrentContext(), bounds, viewport);
}
@end

@implementation FFController
- (void)loadView { self.view = self.surface = [[FFSurface alloc] initWithFrame:CGRectZero]; }
- (BOOL)prefersStatusBarHidden { return self.systemStatusHidden || fullscreen(); }
- (BOOL)prefersHomeIndicatorAutoHidden { return self.systemHomeHidden || fullscreen(); }
- (UIStatusBarStyle)preferredStatusBarStyle {
    if (self.systemStatusStyle != UIStatusBarStyleDefault) return self.systemStatusStyle;
    FFColor tint = ffcrate_host_canvas_color(host, active);
    return (tint.r * 2 + tint.g * 5 + tint.b) / 8 < 128 ? UIStatusBarStyleLightContent : UIStatusBarStyleDarkContent;
}
- (UIInterfaceOrientationMask)supportedInterfaceOrientations {
    return self.systemOrientations ?: [super supportedInterfaceOrientations];
}
@end

UIWindow *ff_mobile_system_window(void) { return currentController.view.window; }

void ff_mobile_system_bars(BOOL status, BOOL home, NSString *appearance) {
    FFController *controller = currentController;
    controller.systemStatusHidden = status;
    controller.systemHomeHidden = home;
    controller.systemStatusStyle = [appearance isEqualToString:@"light"] ? UIStatusBarStyleLightContent
        : [appearance isEqualToString:@"dark"] ? UIStatusBarStyleDarkContent : UIStatusBarStyleDefault;
    [controller setNeedsStatusBarAppearanceUpdate];
    [controller setNeedsUpdateOfHomeIndicatorAutoHidden];
}

BOOL ff_mobile_system_orientation(NSString *orientation) {
    FFController *controller = currentController;
    if (!controller) return NO;
    UIInterfaceOrientationMask mask = 0;
    if ([orientation isEqualToString:@"portrait"]) mask = UIInterfaceOrientationMaskPortrait;
    else if ([orientation isEqualToString:@"portrait-reverse"]) mask = UIInterfaceOrientationMaskPortraitUpsideDown;
    else if ([orientation isEqualToString:@"landscape"]) mask = UIInterfaceOrientationMaskLandscape;
    else if ([orientation isEqualToString:@"landscape-reverse"]) mask = UIInterfaceOrientationMaskLandscapeRight;
    else if ([orientation isEqualToString:@"any"]) mask = UIInterfaceOrientationMaskAll;
    else if (![orientation isEqualToString:@"system"]) return NO;
    controller.systemOrientations = mask;
    if (@available(iOS 16.0, *)) {
        [controller setNeedsUpdateOfSupportedInterfaceOrientations];
        UIWindowScene *scene = controller.view.window.windowScene;
        if (scene && mask) {
            [scene requestGeometryUpdateWithPreferences:[[UIWindowSceneGeometryPreferencesIOS alloc] initWithInterfaceOrientations:mask]
                errorHandler:^(NSError *error) { NSLog(@"FFCrate orientation: %@", error.localizedDescription); }];
        }
    } else {
        [UIViewController attemptRotationToDeviceOrientation];
    }
    return YES;
}

@interface FFDocuments : NSObject <UIDocumentPickerDelegate, PHPickerViewControllerDelegate>
@property(nonatomic) uint64_t window;
@property(nonatomic) uint64_t action;
@property(nonatomic) BOOL exporting;
@end
static FFDocuments *documentRequest;

@implementation FFDocuments
- (void)finish:(NSArray<NSURL *> *)files error:(NSString *)error {
    NSMutableArray *paths = [NSMutableArray arrayWithCapacity:files.count];
    for (NSURL *url in files) if (url.isFileURL) [paths addObject:url.path];
    uint64_t window = self.window, action = self.action;
    documentRequest = nil;
    NSString *value = error ?: [paths componentsJoinedByString:[NSString stringWithFormat:@"%C", (unichar)0]];
    withText(value, ^(FFText text) { ffcrate_mobile_document_result(host, window, action, text, error != nil); });
}
- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)controller { [self finish:@[] error:nil]; }
- (void)picker:(PHPickerViewController *)picker didFinishPicking:(NSArray<PHPickerResult *> *)results {
    [picker dismissViewControllerAnimated:YES completion:nil];
    [self importPhotos:results index:0 copies:[NSMutableArray new]];
}
- (void)importPhotos:(NSArray<PHPickerResult *> *)results index:(NSUInteger)index copies:(NSMutableArray<NSURL *> *)copies {
    if (index == results.count) {
        [self finish:copies error:nil];
        return;
    }
    NSItemProvider *provider = results[index].itemProvider;
    NSString *identifier = nil;
    for (NSString *candidate in provider.registeredTypeIdentifiers) {
        UTType *type = [UTType typeWithIdentifier:candidate];
        if ([type conformsToType:UTTypeImage] || [type conformsToType:UTTypeMovie]) {
            identifier = candidate;
            break;
        }
    }
    if (!identifier) { [self finish:@[] error:@"Image provider does not supply a file"]; return; }
    [provider loadFileRepresentationForTypeIdentifier:identifier completionHandler:^(NSURL *url, NSError *error) {
        NSURL *copy = nil;
        NSString *failure = error.localizedDescription;
        if (url) {
            NSNumber *size = nil;
            NSError *fileError = nil;
            if (![url getResourceValue:&size forKey:NSURLFileSizeKey error:&fileError] || size.unsignedLongLongValue > 128 * 1024 * 1024) {
                failure = fileError.localizedDescription ?: @"Photo exceeds the import size limit";
            } else {
                NSFileManager *files = NSFileManager.defaultManager;
                NSURL *directory = [[NSURL fileURLWithPath:NSTemporaryDirectory() isDirectory:YES]
                    URLByAppendingPathComponent:NSUUID.UUID.UUIDString isDirectory:YES];
                if ([files createDirectoryAtURL:directory withIntermediateDirectories:YES attributes:nil error:&fileError]) {
                    copy = [directory URLByAppendingPathComponent:url.lastPathComponent];
                    if (![files copyItemAtURL:url toURL:copy error:&fileError]) {
                        [files removeItemAtURL:directory error:nil];
                        copy = nil;
                    }
                }
                failure = fileError.localizedDescription;
            }
        }
        dispatch_async(dispatch_get_main_queue(), ^{
            if (documentRequest != self) return;
            if (!copy) {
                for (NSURL *item in copies) [NSFileManager.defaultManager removeItemAtURL:item.URLByDeletingLastPathComponent error:nil];
                [self finish:@[] error:failure ?: @"Could not import the photo"];
            } else {
                [copies addObject:copy];
                [self importPhotos:results index:index + 1 copies:copies];
            }
        });
    }];
}
- (void)documentPicker:(UIDocumentPickerViewController *)controller didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    if (self.exporting) {
        [self finish:urls error:nil];
        return;
    }
    // Pick-as-copy stays usable by the scene after the provider's temporary grant ends.
    NSMutableArray *copies = [NSMutableArray arrayWithCapacity:urls.count];
    NSFileManager *files = NSFileManager.defaultManager;
    for (NSURL *url in urls) {
        NSURL *directory = [[NSURL fileURLWithPath:NSTemporaryDirectory() isDirectory:YES]
            URLByAppendingPathComponent:NSUUID.UUID.UUIDString isDirectory:YES];
        NSError *error;
        if (![files createDirectoryAtURL:directory withIntermediateDirectories:YES attributes:nil error:&error]) {
            [self finish:@[] error:error.localizedDescription];
            return;
        }
        NSURL *copy = [directory URLByAppendingPathComponent:url.lastPathComponent];
        BOOL access = [url startAccessingSecurityScopedResource];
        BOOL copied = [files copyItemAtURL:url toURL:copy error:&error];
        if (access) [url stopAccessingSecurityScopedResource];
        if (!copied) {
            [self finish:@[] error:error.localizedDescription];
            return;
        }
        [copies addObject:copy];
    }
    [self finish:copies error:nil];
}
@end

static BOOL showDocuments(uint64_t id, uint64_t action, UIDocumentPickerViewController *picker, BOOL exporting) {
    if (documentRequest || !currentController.view.window || currentController.presentedViewController) return NO;
    documentRequest = [FFDocuments new];
    documentRequest.window = id;
    documentRequest.action = action;
    documentRequest.exporting = exporting;
    picker.delegate = documentRequest;
    [currentController presentViewController:picker animated:YES completion:nil];
    return YES;
}

bool ff_mobile_choose(uint64_t id, uint64_t action, FFText title, const FFText *extensions, size_t count, bool multi) {
    NSMutableArray<UTType *> *types = [NSMutableArray array];
    for (size_t i = 0; i < count; ++i) {
        UTType *type = [UTType typeWithFilenameExtension:string(extensions[i])];
        if (type) [types addObject:type];
    }
    if (!types.count) [types addObject:UTTypeItem];
    UIDocumentPickerViewController *picker = [[UIDocumentPickerViewController alloc] initForOpeningContentTypes:types asCopy:YES];
    picker.title = string(title);
    picker.allowsMultipleSelection = multi;
    return showDocuments(id, action, picker, NO);
}

bool ff_mobile_export(uint64_t id, uint64_t action, const FFText *paths, size_t count) {
    NSMutableArray<NSURL *> *files = [NSMutableArray arrayWithCapacity:count];
    for (size_t i = 0; i < count; ++i) [files addObject:[NSURL fileURLWithPath:string(paths[i])]];
    return showDocuments(id, action, [[UIDocumentPickerViewController alloc] initForExportingURLs:files asCopy:YES], YES);
}

bool ff_mobile_choose_photos(uint64_t id, uint64_t action, uint8_t kind, uint32_t limit) {
    if (documentRequest || !currentController.view.window || currentController.presentedViewController) return NO;
    PHPickerConfiguration *config = [PHPickerConfiguration new];
    config.selectionLimit = limit;
    config.preferredAssetRepresentationMode = PHPickerConfigurationAssetRepresentationModeCurrent;
    config.filter = kind == 0 ? PHPickerFilter.imagesFilter : kind == 1 ? PHPickerFilter.videosFilter
        : [PHPickerFilter anyFilterMatchingSubfilters:@[PHPickerFilter.imagesFilter, PHPickerFilter.videosFilter]];
    documentRequest = [FFDocuments new];
    documentRequest.window = id;
    documentRequest.action = action;
    PHPickerViewController *picker = [[PHPickerViewController alloc] initWithConfiguration:config];
    picker.delegate = documentRequest;
    [currentController presentViewController:picker animated:YES completion:nil];
    return YES;
}

extern void ff_open_apple_documents(NSArray<NSURL *> *, void (^)(BOOL));
static void openLink(NSURL *url) {
    if (url.isFileURL) {
        ff_open_apple_documents(@[url], ^(BOOL ok) {
            if (!ok) return;
            NSString *route = NSBundle.mainBundle.infoDictionary[@"FFCrateShareRoute"];
            if ([route isKindOfClass:NSString.class] && route.length) sendText(active, (FFEvent){.kind=18}, route);
        });
    } else if (url) sendText(active, (FFEvent){.kind=18}, url.absoluteString);
}

@interface FFSceneDelegate : UIResponder <UIWindowSceneDelegate>
@property(nonatomic, strong) UIWindow *window;
@property(nonatomic, strong) CADisplayLink *clock;
@end

@implementation FFSceneDelegate
- (void)scene:(UIScene *)scene willConnectToSession:(UISceneSession *)session options:(UISceneConnectionOptions *)options {
    if (![scene isKindOfClass:UIWindowScene.class]) return;
    self.window = [[UIWindow alloc] initWithWindowScene:(UIWindowScene *)scene];
    FFController *controller = [FFController new];
    self.window.rootViewController = controller;
    currentController = controller;
    [self.window makeKeyAndVisible];
    [controller.surface refreshWindow];
    [UIDevice.currentDevice beginGeneratingDeviceOrientationNotifications];
    self.clock = [CADisplayLink displayLinkWithTarget:self selector:@selector(frame)];
    float preferredRate = fminf(((UIWindowScene *)scene).screen.maximumFramesPerSecond, 60);
    if (preferredRate > 0) {
        self.clock.preferredFrameRateRange = CAFrameRateRangeMake(fminf(30, preferredRate), preferredRate, preferredRate);
    }
    [self.clock addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
    for (UIOpenURLContext *link in options.URLContexts) openLink(link.URL);
}
- (void)scene:(UIScene *)scene openURLContexts:(NSSet<UIOpenURLContext *> *)contexts {
    for (UIOpenURLContext *link in contexts) openLink(link.URL);
}
- (void)sceneDidBecomeActive:(UIScene *)scene {
    event(active, (FFEvent){.kind=21});
    self.clock.paused = NO;
    [currentController.surface setNeedsDisplay];
}
- (void)sceneWillResignActive:(UIScene *)scene { self.clock.paused = YES; event(active, (FFEvent){.kind=10}); }
- (void)sceneDidDisconnect:(UIScene *)scene {
    [self.clock invalidate];
    self.clock = nil;
    [UIDevice.currentDevice endGeneratingDeviceOrientationNotifications];
}
- (void)frame {
    if (!active) return;
    [currentController.surface sampleKeyboardFrame];
    event(active, (FFEvent){.kind=8, .flags=monitorFrames});
}
@end

@interface FFAppDelegate : UIResponder <UIApplicationDelegate>
@end

static void backgroundCompleted(uint64_t ticket, bool success) {
    BGTask *task = CFBridgingRelease((void *)(uintptr_t)ticket);
    dispatch_async(dispatch_get_main_queue(), ^{
        task.expirationHandler = nil;
        [task setTaskCompletedWithSuccess:success];
    });
}

extern void ff_notifications_prepare(void);
extern void ff_notifications_apns_result(NSData *token, NSError *failure);

static BOOL submitBackground(NSString *identifier, double delay, uint32_t conditions) {
    BGTaskRequest *request;
    if (conditions) {
        BGProcessingTaskRequest *processing = [[BGProcessingTaskRequest alloc] initWithIdentifier:identifier];
        processing.requiresNetworkConnectivity = (conditions & 1) != 0;
        processing.requiresExternalPower = (conditions & 2) != 0;
        request = processing;
    } else {
        request = [[BGAppRefreshTaskRequest alloc] initWithIdentifier:identifier];
    }
    request.earliestBeginDate = [NSDate dateWithTimeIntervalSinceNow:delay];
    return [BGTaskScheduler.sharedScheduler submitTaskRequest:request error:NULL];
}

static NSString *backgroundKey(NSString *identifier) {
    return [@"ffcrate.background.repeat." stringByAppendingString:identifier];
}

@implementation FFAppDelegate
- (void)application:(UIApplication *)application handleEventsForBackgroundURLSession:(NSString *)identifier
    completionHandler:(void (^)(void))completionHandler {
    extern bool ff_apple_background_events(NSString *, void (^)(void));
    extern bool ff_apple_background_upload_events(NSString *, void (^)(void));
    if (!ff_apple_background_events(identifier, completionHandler) &&
        !ff_apple_background_upload_events(identifier, completionHandler)) completionHandler();
}
- (void)application:(UIApplication *)application didRegisterForRemoteNotificationsWithDeviceToken:(NSData *)token {
    ff_notifications_apns_result(token, nil);
}

- (void)application:(UIApplication *)application didFailToRegisterForRemoteNotificationsWithError:(NSError *)failure {
    ff_notifications_apns_result(nil, failure);
}
- (BOOL)application:(UIApplication *)application didFinishLaunchingWithOptions:(NSDictionary *)options {
    extern void ff_apple_boot_voip(void);
    ff_apple_boot_voip();
    ff_notifications_prepare();
    NSArray<NSString *> *jobs = [NSBundle.mainBundle objectForInfoDictionaryKey:@"BGTaskSchedulerPermittedIdentifiers"];
    for (NSString *identifier in jobs) {
        [BGTaskScheduler.sharedScheduler registerForTaskWithIdentifier:identifier usingQueue:nil launchHandler:^(BGTask *task) {
            @synchronized (BGTaskScheduler.sharedScheduler) {
                NSDictionary *repeat = [NSUserDefaults.standardUserDefaults dictionaryForKey:backgroundKey(identifier)];
                if (repeat) submitBackground(identifier, [repeat[@"seconds"] doubleValue], [repeat[@"conditions"] unsignedIntValue]);
            }
            uint64_t ticket = (uint64_t)(uintptr_t)CFBridgingRetain(task);
            task.expirationHandler = ^{ ffcrate_background_cancel(ticket); };
            withText(identifier, ^(FFText name) {
                if (!ffcrate_background_start(name, ticket, backgroundCompleted)) backgroundCompleted(ticket, false);
            });
        }];
    }
    return YES;
}
- (UISceneConfiguration *)application:(UIApplication *)application configurationForConnectingSceneSession:(UISceneSession *)session options:(UISceneConnectionOptions *)options {
    UISceneConfiguration *configuration = [[UISceneConfiguration alloc] initWithName:nil sessionRole:session.role];
    configuration.delegateClass = FFSceneDelegate.class;
    return configuration;
}
@end

int ff_mobile_run(void *context, uint64_t id, FFText title, bool full, bool monitor) {
    if (!NSThread.isMainThread) return -1;
    @autoreleasepool {
        host = context;
        active = id;
        monitorFrames = monitor;
        windowOrder = [NSMutableArray arrayWithObject:@(id)];
        fullscreens = [NSMutableDictionary dictionaryWithObject:@(full) forKey:@(id)];
        return UIApplicationMain(0, NULL, nil, NSStringFromClass(FFAppDelegate.class));
    }
}

static FFSceneDelegate *embeddedDriver;

bool ff_mobile_embed(void *context, uint64_t id, void *owner, bool full) {
    if (!NSThread.isMainThread || host || !context || !owner || !id) return false;
    UIViewController *parent = (__bridge UIViewController *)owner;
    if (![parent isKindOfClass:UIViewController.class]) return false;
    FFController *controller = [FFController new];
    host = context; active = id; monitorFrames = NO;
    windowOrder = [NSMutableArray arrayWithObject:@(id)];
    fullscreens = [NSMutableDictionary dictionaryWithObject:@(full) forKey:@(id)];
    currentController = controller;
    [parent addChildViewController:controller];
    controller.view.frame = parent.view.bounds;
    controller.view.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
    [parent.view addSubview:controller.view];
    [controller didMoveToParentViewController:parent];
    [controller.surface refreshWindow];
    embeddedDriver = [FFSceneDelegate new];
    embeddedDriver.clock = [CADisplayLink displayLinkWithTarget:embeddedDriver selector:@selector(frame)];
    [embeddedDriver.clock addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
    return true;
}

void ff_mobile_detach(void *context) {
    if (!NSThread.isMainThread || !embeddedDriver || context != host) return;
    [embeddedDriver.clock invalidate];
    embeddedDriver = nil;
    FFController *controller = currentController;
    [controller willMoveToParentViewController:nil];
    [controller.view removeFromSuperview];
    [controller removeFromParentViewController];
    currentController = nil;
    host = NULL; active = 0;
    [windowOrder removeAllObjects]; [fullscreens removeAllObjects];
}

bool ff_mobile_background_request(FFText raw, double delay, double interval, uint32_t conditions) {
    @autoreleasepool {
        NSString *identifier = string(raw);
        BGTaskScheduler *scheduler = BGTaskScheduler.sharedScheduler;
        @synchronized (scheduler) {
            NSUserDefaults *defaults = NSUserDefaults.standardUserDefaults;
            NSString *key = backgroundKey(identifier);
            if (delay < 0) {
                [defaults removeObjectForKey:key];
                [scheduler cancelTaskRequestWithIdentifier:identifier];
                return true;
            }
            if (!submitBackground(identifier, interval > 0 ? interval : delay, conditions)) return false;
            if (interval > 0) [defaults setObject:@{@"seconds": @(interval), @"conditions": @(conditions)} forKey:key];
            else [defaults removeObjectForKey:key];
            return true;
        }
    }
}

void ff_mobile_window(uint64_t id, uint32_t operation, FFText title, bool full) {
    uint64_t before = active;
    NSNumber *key = @(id);
    switch (operation) {
        case 0:
            if (active) event(active, (FFEvent){.kind=10});
            [windowOrder addObject:key];
            fullscreens[key] = @(full);
            active = id;
            break;
        case 1:
            if (active == id || ![windowOrder containsObject:key]) return;
            if (active) event(active, (FFEvent){.kind=10});
            [windowOrder removeObject:key];
            [windowOrder addObject:key];
            active = id;
            break;
        case 2:
            if (windowOrder.count < 2 || ![windowOrder containsObject:key]) return;
#ifdef FFCRATE_WEBVIEW
            [webWindows removeObjectForKey:key];
#endif
            [windowOrder removeObject:key];
            [fullscreens removeObjectForKey:key];
            if (active == id) active = windowOrder.lastObject.unsignedLongLongValue;
            event(id, (FFEvent){.kind=9});
            break;
        case 3:
            if (active == id) [currentController.surface setNeedsDisplay];
            return;
        case 4:
            fullscreens[key] = @(![fullscreens[key] boolValue]);
            if (active != id) return;
            break;
        case 5:
            if (active != id || windowOrder.count < 2) return;
            [windowOrder removeObject:key];
            [windowOrder insertObject:key atIndex:0];
            event(id, (FFEvent){.kind=10});
            active = windowOrder.lastObject.unsignedLongLongValue;
            break;
        case 7:
            if (id == active) [currentController.surface syncKeyboard];
            return;
        case 8:
            if (id == active) [currentController.surface.keyboard resignFirstResponder];
            return;
        default: return;
    }
#ifdef FFCRATE_WEBVIEW
    if (before != active)
        for (FFWebPage *page in webWindows[@(before)].allValues) page.clip.hidden = YES;
#endif
    if (before != active && UIApplication.sharedApplication.applicationState == UIApplicationStateActive)
        event(active, (FFEvent){.kind=21});
    [currentController.surface refreshWindow];
}

bool ff_mobile_browser(FFText value) {
    NSURL *url = [NSURL URLWithString:string(value)];
    if (!url) return false;
    [UIApplication.sharedApplication openURL:url options:@{} completionHandler:nil];
    return true;
}

bool ff_mobile_reduced_motion(void) { return UIAccessibilityIsReduceMotionEnabled(); }
uint8_t ff_mobile_orientation(void) { return (uint8_t)UIDevice.currentDevice.orientation; }
size_t ff_mobile_resident(void) {
    mach_task_basic_info_data_t info = {0};
    mach_msg_type_number_t count = MACH_TASK_BASIC_INFO_COUNT;
    return task_info(mach_task_self(), MACH_TASK_BASIC_INFO, (task_info_t)&info, &count) == KERN_SUCCESS
        ? info.resident_size : 0;
}

bool ff_mobile_font(FFText path) {
    @autoreleasepool {
        NSURL *url = [NSURL fileURLWithPath:string(path)];
        bool registered = CTFontManagerRegisterFontsForURL((__bridge CFURLRef)url, kCTFontManagerScopeProcess, NULL);
        [fonts removeAllObjects];
        [textRuns removeAllObjects];
        return registered;
    }
}

uint64_t ff_mobile_clipboard_stamp(void) { return (uint64_t)UIPasteboard.generalPasteboard.changeCount + 1; }
uint64_t ff_mobile_copy(FFText text) {
    UIPasteboard.generalPasteboard.string = string(text);
    return ff_mobile_clipboard_stamp();
}
void ff_mobile_paste(uint64_t id, bool rich) {
    UIPasteboard *board = UIPasteboard.generalPasteboard;
    if (rich && board.hasImages) {
        NSData *png = UIImagePNGRepresentation(board.image);
        if (png.length && png.length <= 64 * 1024 * 1024) {
            ffcrate_host_event(host, id, (FFEvent){.kind=13, .code=1}, png.bytes, png.length);
            return;
        }
    }
    if (board.hasStrings) sendText(id, (FFEvent){.kind=12}, board.string);
}

static UIFont *font(FFText requested, float size, uint32_t traits) {
    if (!fonts) { fonts = [NSCache new]; fonts.countLimit = 256; }
    NSString *name = string(requested);
    NSString *key = [NSString stringWithFormat:@"%@/%g/%u", name, size, traits];
    UIFont *selected = [fonts objectForKey:key];
    if (selected) return selected;
    const CGFloat pointSize = fmax(size, 1);
    UIFontWeight weight = traits & 1 ? UIFontWeightBold : UIFontWeightRegular;
    if (traits & 4) selected = [UIFont monospacedSystemFontOfSize:pointSize weight:weight];
    else if (name.length) selected = [UIFont fontWithName:name size:pointSize];
    selected = selected ?: [UIFont systemFontOfSize:pointSize weight:weight];
    UIFontDescriptorSymbolicTraits style = (traits & 1 ? UIFontDescriptorTraitBold : 0)
        | (traits & 2 ? UIFontDescriptorTraitItalic : 0);
    if (style) {
        UIFontDescriptor *descriptor = [selected.fontDescriptor fontDescriptorWithSymbolicTraits:style];
        if (descriptor) selected = [UIFont fontWithDescriptor:descriptor size:pointSize];
    }
    [fonts setObject:selected forKey:key];
    return selected;
}

@interface FFCanvasText : NSObject
- (instancetype)initWithValue:(NSString *)value font:(UIFont *)font;
- (CGFloat)width;
- (CTLineRef)line;
- (CGRect)ink;
@end

@implementation FFCanvasText {
    NSString *_value;
    UIFont *_font;
    CGFloat _width;
    CTLineRef _line;
    CGRect _ink;
}
- (instancetype)initWithValue:(NSString *)value font:(UIFont *)font {
    if ((self = [super init])) {
        _value = value;
        _font = font;
        _width = -1;
        _ink = CGRectNull;
    }
    return self;
}
- (void)dealloc {
    if (_line) CFRelease(_line);
}
- (CGFloat)width {
    if (_width < 0) _width = [_value sizeWithAttributes:@{NSFontAttributeName:_font}].width;
    return _width;
}
- (CTLineRef)line {
    if (!_line) {
        NSDictionary *attributes = @{
            NSFontAttributeName:_font,
            (__bridge NSString *)kCTForegroundColorFromContextAttributeName:@YES,
        };
        NSAttributedString *text = [[NSAttributedString alloc] initWithString:_value attributes:attributes];
        _line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)text);
    }
    return _line;
}
- (CGRect)ink {
    if (CGRectIsNull(_ink)) _ink = CTLineGetBoundsWithOptions(self.line, kCTLineBoundsUseGlyphPathBounds);
    return _ink;
}
@end

static FFCanvasText *textRun(NSString *value, UIFont *font) {
    // Keep short, single-line runs reusable across layout and Core Graphics frames.
    static NSCharacterSet *lineBreaks;
    if (!lineBreaks) lineBreaks = [NSCharacterSet characterSetWithCharactersInString:@"\r\n\t"];
    if (value.length > 160 || [value rangeOfCharacterFromSet:lineBreaks].location != NSNotFound) {
        return nil;
    }
    if (!textRuns) { textRuns = [NSCache new]; textRuns.countLimit = 24; }
    NSCache<NSString *, FFCanvasText *> *lines = [textRuns objectForKey:font];
    if (!lines) {
        lines = [NSCache new];
        lines.countLimit = 128;
        lines.totalCostLimit = 128 * 1024;
        [textRuns setObject:lines forKey:font];
    }
    FFCanvasText *run = [lines objectForKey:value];
    if (!run) {
        run = [[FFCanvasText alloc] initWithValue:value font:font];
        [lines setObject:run forKey:value cost:256 + 32 * value.length];
    }
    return run;
}

void ff_mobile_fill(void *canvas, FFRect rect, FFColor tint, float radius, bool ellipse) {
    if (rect.width <= 0 || rect.height <= 0 || !tint.a) return;
    CGContextRef context = canvas;
    CGContextSetFillColorWithColor(context, color(tint).CGColor);
    if (ellipse) { CGContextFillEllipseInRect(context, rectangle(rect)); return; }
    if (radius <= 0) { CGContextFillRect(context, rectangle(rect)); return; }
    UIBezierPath *path = [UIBezierPath bezierPathWithRoundedRect:rectangle(rect) cornerRadius:radius];
    CGContextAddPath(context, path.CGPath);
    CGContextFillPath(context);
}

bool ff_mobile_linear_gradient(void *canvas, FFRect rect, float radius, FFPoint start, FFPoint end,
                               const FFGradientStop *stops, size_t count, float opacity) {
    return ff_draw_gradient(canvas, rect, radius, start, end, stops, count, opacity);
}

void ff_mobile_text(void *canvas, FFPoint at, FFText text, FFText name, float size, uint32_t traits, FFColor tint, FFRect frame) {
    if (!text.len || !tint.a) return;
    NSString *value = string(text);
    UIFont *selected = font(name, size, traits);
    FFCanvasText *cached = textRun(value, selected);
    if (cached) {
        CGPoint baseline = CGPointMake(at.x, at.y + selected.ascender);
        if (frame.width > 0 && frame.height > 0) {
            CGRect ink = cached.ink;
            if (!CGRectIsEmpty(ink)) {
                baseline.x = frame.x + frame.width / 2 - CGRectGetMidX(ink);
                baseline.y = frame.y + frame.height / 2 + CGRectGetMidY(ink);
            }
        }
        CGContextRef context = canvas;
        CGContextSaveGState(context);
        CGContextTranslateCTM(context, baseline.x, baseline.y);
        CGContextScaleCTM(context, 1, -1);
        CGContextSetTextMatrix(context, CGAffineTransformIdentity);
        CGContextSetTextPosition(context, 0, 0);
        CGContextSetAlpha(context, tint.a / 255.0);
        tint.a = 255;
        CGContextSetFillColorWithColor(context, color(tint).CGColor);
        CTLineDraw(cached.line, context);
        CGContextRestoreGState(context);
        return;
    }
    NSDictionary *attributes = @{NSFontAttributeName:selected, NSForegroundColorAttributeName:color(tint)};
    if (frame.width > 0 && frame.height > 0) {
        NSAttributedString *run = [[NSAttributedString alloc] initWithString:value attributes:attributes];
        CTLineRef line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)run);
        CGRect ink = CTLineGetBoundsWithOptions(line, kCTLineBoundsUseGlyphPathBounds);
        CFRelease(line);
        if (!CGRectIsEmpty(ink)) {
            at.x = frame.x + frame.width / 2.0 - CGRectGetMidX(ink);
            at.y = frame.y + frame.height / 2.0 + CGRectGetMidY(ink) - selected.ascender;
        }
    }
    [value drawAtPoint:CGPointMake(at.x, at.y) withAttributes:attributes];
}

float ff_mobile_measure(void *canvas, FFText text, FFText name, float size, uint32_t traits) {
    if (!text.len) return 0;
    NSString *value = string(text);
    UIFont *selected = font(name, size, traits);
    FFCanvasText *run = textRun(value, selected);
    return run ? run.width : [value sizeWithAttributes:@{NSFontAttributeName:selected}].width;
}

static UIImage *loadImage(FFText path) {
    if (!path.len) return nil;
    if (!images) images = [FFDecodedImages new];
    NSString *key = string(path);
    UIImage *image = [images get:key];
    if (!image) {
        image = [UIImage imageWithContentsOfFile:key];
        if (!image) return nil;
        [images put:image key:key bytes:ff_image_cost(image.size.width * image.scale, image.size.height * image.scale)];
    }
    return image;
}

FFSize ff_mobile_image_size(FFText path) {
    UIImage *image = loadImage(path);
    return image ? (FFSize){image.size.width, image.size.height} : (FFSize){0, 0};
}

void ff_mobile_image(void *canvas, FFRect rect, FFText path, uint32_t fit, FFRect crop, float opacity) {
    if (rect.width <= 0 || rect.height <= 0 || opacity <= 0) return;
    UIImage *image = loadImage(path);
    if (!image) return;
    CGFloat width = image.size.width * crop.width, height = image.size.height * crop.height;
    if (width <= 0 || height <= 0) return;
    CGFloat sx = rect.width / width, sy = rect.height / height;
    if (fit < 2) sx = sy = fit == 1 ? fmax(sx, sy) : fmin(sx, sy);
    CGRect visible = CGRectMake(rect.x + (rect.width - width * sx) / 2, rect.y + (rect.height - height * sy) / 2, width * sx, height * sy);
    CGContextRef context = canvas;
    CGContextSaveGState(context);
    CGContextClipToRect(context, CGRectIntersection(rectangle(rect), visible));
    [image drawInRect:CGRectMake(visible.origin.x - image.size.width * crop.x * sx,
        visible.origin.y - image.size.height * crop.y * sy, image.size.width * sx, image.size.height * sy)
        blendMode:kCGBlendModeNormal alpha:opacity];
    CGContextRestoreGState(context);
}

void ff_mobile_raster(FFRect rect, const uint8_t *rgba, size_t length, uint32_t width, uint32_t height) {
    CGImageRef bitmap = ff_raster_image(rgba, length, width, height);
    if (!bitmap) return;
    [[UIImage imageWithCGImage:bitmap] drawInRect:rectangle(rect)];
    CGImageRelease(bitmap);
}

void ff_mobile_image_budget(uint64_t item, uint64_t total, uint64_t epoch) {
    if (!images) images = [FFDecodedImages new];
    [images configure:item total:total epoch:epoch];
}

void ff_mobile_clip(void *canvas, FFRect rect, float radius) {
    CGContextRef context = canvas;
    CGContextSaveGState(context);
    if (radius > 0) {
        CGContextAddPath(context, [UIBezierPath bezierPathWithRoundedRect:rectangle(rect) cornerRadius:radius].CGPath);
        CGContextClip(context);
    } else CGContextClipToRect(context, rectangle(rect));
}
void ff_mobile_scale(void *canvas, FFPoint at, float x, float y) {
    CGContextRef context = canvas;
    CGContextSaveGState(context);
    CGContextTranslateCTM(context, at.x, at.y);
    CGContextScaleCTM(context, x, y);
    CGContextTranslateCTM(context, -at.x, -at.y);
}
void ff_mobile_restore(void *canvas) { CGContextRestoreGState(canvas); }
void ff_mobile_transform(void *canvas, FFAffine t) {
    CGContextSaveGState(canvas);
    CGContextConcatCTM(canvas, CGAffineTransformMake(t.a, t.b, t.c, t.d, t.tx, t.ty));
}

void ff_mobile_stroke(void *canvas, const FFPoint *points, size_t count, float width, FFColor tint) {
    const bool fill = width == 0;
    if (count < (fill ? 3 : 2) || width < 0 || !tint.a) return;
    CGContextRef context = canvas;
    CGContextBeginPath(context);
    CGContextMoveToPoint(context, points[0].x, points[0].y);
    for (size_t i = 1; i < count; ++i) CGContextAddLineToPoint(context, points[i].x, points[i].y);
    if (fill) {
        CGContextSetFillColorWithColor(context, color(tint).CGColor);
        CGContextEOFillPath(context);
    } else {
        CGContextSetStrokeColorWithColor(context, color(tint).CGColor);
        CGContextSetLineCap(context, kCGLineCapRound);
        CGContextSetLineJoin(context, kCGLineJoinRound);
        CGContextSetLineWidth(context, width);
        CGContextStrokePath(context);
    }
}

void ff_mobile_blur(void *canvas, FFRect rect, float radius, float corners, FFColor tint) {
    CGContextRef raster = canvas;
    if (raster != currentController.surface.bitmap) {
        ff_mobile_fill(canvas, rect, tint, corners, false);
        return;
    }
    CGAffineTransform transform = CGContextGetCTM(raster);
    const CGFloat scale = fabs(transform.a);
    const CGFloat height = CGBitmapContextGetHeight(raster);
    CGRect area = CGRectApplyAffineTransform(rectangle(rect), transform);
    CGRect clip = CGRectApplyAffineTransform(CGContextGetClipBoundingBox(raster), transform);
    CGContextFlush(raster);
    ffcrate_blur_bgra(CGBitmapContextGetData(raster), CGBitmapContextGetBytesPerRow(raster), height,
        (FFRect){area.origin.x, height - CGRectGetMaxY(area), area.size.width, area.size.height},
        (FFRect){clip.origin.x, height - CGRectGetMaxY(clip), clip.size.width, clip.size.height},
        radius * scale, corners * scale, tint, false);
}
