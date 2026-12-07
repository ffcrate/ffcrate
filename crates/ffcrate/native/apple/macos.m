#import <AppKit/AppKit.h>
#import <CoreText/CoreText.h>
#import <QuartzCore/QuartzCore.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#include <stdbool.h>
#include <stdint.h>
#include <mach/mach.h>
#include "viewport.h"
#include "image_lru.h"
#include "raster_apple.h"

typedef struct { float x, y; } FFPoint;
typedef struct { float width, height; } FFSize;
typedef struct { float x, y, width, height; } FFRect;
typedef struct { uint8_t r, g, b, a; } FFColor;
typedef struct { uint32_t kind, code, flags; float x, y, a, b; } FFEvent;
#include "gradient_apple.h"
#include "webview_apple.h"

extern void ffcrate_host_event(void *ctx, uint64_t id, FFEvent event, const uint8_t *bytes, size_t len);
extern void ffcrate_host_paint(void *ctx, uint64_t id, void *canvas, float width, float height, const FFViewport *viewport);
extern bool ffcrate_host_drag_region(void *ctx, uint64_t id, float x, float y);
extern uint8_t ffcrate_host_cursor(void *ctx, uint64_t id, float x, float y);
extern uint8_t ffcrate_host_file_hover(void *ctx, uint64_t id, float x, float y, bool inside);
extern bool ffcrate_host_drop_files(void *ctx, uint64_t id, float x, float y,
    const uint8_t *bytes, size_t len);
extern bool ffcrate_host_uses_backdrop(void *ctx, uint64_t id);
extern FFColor ffcrate_host_canvas_color(void *ctx, uint64_t id);
extern void ffcrate_blur_bgra(uint8_t *pixels, size_t stride, size_t height, FFRect area, FFRect clip,
    float radius, float corners, FFColor tint, bool fade);

static NSMutableDictionary<NSNumber *, NSWindow *> *windows;
static FFDecodedImages *images;
static NSCache<NSString *, NSFont *> *fonts;
static NSStatusItem *statusItem;
static NSPopover *statusPopover;
static uint64_t statusWindow;
static id statusController;

typedef struct { const uint8_t *text; size_t length; const uint8_t *icon; size_t iconLength; } FFStatus;

static NSString *ff_string(const uint8_t *bytes, size_t len) {
    if (len == 0) return @"";
    return [[NSString alloc] initWithBytes:bytes length:len encoding:NSUTF8StringEncoding] ?: @"";
}

static NSRect ff_rect(FFRect r) { return NSMakeRect(r.x, r.y, r.width, r.height); }
static NSColor *ff_color(FFColor c) {
    return [NSColor colorWithSRGBRed:c.r/255.0 green:c.g/255.0 blue:c.b/255.0 alpha:c.a/255.0];
}

static void emit(void *ctx, uint64_t id, FFEvent event, NSString *text) {
    NSData *data = [text dataUsingEncoding:NSUTF8StringEncoding];
    ffcrate_host_event(ctx, id, event, data.bytes, data.length);
}

static void stop_application(void) {
    [NSApp stop:nil];
    NSEvent *wake = [NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint
        modifierFlags:0 timestamp:0 windowNumber:0 context:nil subtype:0 data1:0 data2:0];
    [NSApp postEvent:wake atStart:NO];
}

@interface FFStatusController : NSObject <NSApplicationDelegate, NSPopoverDelegate>
@property(nonatomic) void *context;
@end
extern void ff_notifications_apns_result(NSData *token, NSError *failure);
extern void ff_open_apple_documents(NSArray<NSURL *> *, void (^)(BOOL));

@implementation FFStatusController
- (void)application:(NSApplication *)application didRegisterForRemoteNotificationsWithDeviceToken:(NSData *)token {
    ff_notifications_apns_result(token, nil);
}

- (void)application:(NSApplication *)application didFailToRegisterForRemoteNotificationsWithError:(NSError *)failure {
    ff_notifications_apns_result(nil, failure);
}
- (void)toggle:(id)sender { emit(self.context, 0, (FFEvent){.kind=16}, nil); }
- (void)quit:(id)sender { stop_application(); }
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 140000
- (void)monitorDisplayFrame:(CADisplayLink *)frame {
    emit(self.context, 0, (FFEvent){.kind=20}, nil);
}
#endif
- (void)application:(NSApplication *)application openURLs:(NSArray<NSURL *> *)urls {
    NSMutableArray<NSURL *> *files = [NSMutableArray new];
    for (NSURL *url in urls) {
        if (url.isFileURL) [files addObject:url];
        else emit(self.context, 0, (FFEvent){.kind=18}, url.absoluteString);
    }
    if (files.count) ff_open_apple_documents(files, ^(BOOL ok) {
        if (!ok || !self.context) return;
        NSString *route = NSBundle.mainBundle.infoDictionary[@"FFCrateShareRoute"];
        if ([route isKindOfClass:NSString.class] && route.length) emit(self.context, 0, (FFEvent){.kind=18}, route);
    });
}
- (BOOL)applicationShouldHandleReopen:(NSApplication *)sender hasVisibleWindows:(BOOL)visible {
    if (visible) return YES;
    emit(self.context, 0, (FFEvent){.kind=17}, nil);
    return NO;
}
- (void)popoverDidClose:(NSNotification *)notification {
    uint64_t id = statusWindow;
    statusWindow = 0;
    statusPopover = nil;
    if (id) emit(self.context, id, (FFEvent){.kind=9}, nil);
}
@end

@interface FFView : NSView <NSWindowDelegate, NSTextInputClient>
@property(nonatomic, strong) NSMutableDictionary *accessibleItems;
@property(nonatomic) void *context;
@property(nonatomic) uint64_t windowID;
@property(nonatomic) CGFloat magnification;
@property(nonatomic) CGFloat rotation;
@property(nonatomic, copy) NSAttributedString *marked;
@property(nonatomic) BOOL customChrome;
@property(nonatomic) CGContextRef raster;
@property(nonatomic) BOOL fallbackDrag;
@property(nonatomic) NSPoint dragWindowOrigin;
@property(nonatomic) NSPoint dragPointerOrigin;
#ifdef FFCRATE_WEBVIEW
@property(nonatomic, strong) NSMutableDictionary<NSNumber *, FFWebPage *> *webPages;
#endif
@end

#include "accessibility_apple.h"

NSView *ff_macos_video_parent(uint64_t id) {
    return id == statusWindow ? statusPopover.contentViewController.view : windows[@(id)].contentView;
}

#ifdef FFCRATE_WEBVIEW
void ff_sync_webviews(void *context, uint64_t window, const FFWebPlacement *placements, size_t count) {
    FFView *parent = (FFView *)(window == statusWindow ? statusPopover.contentViewController.view : windows[@(window)].contentView);
    if (!parent || (!count && !parent.webPages)) return;
    if (!parent.webPages) parent.webPages = [NSMutableDictionary new];
    ffWebSync(parent, parent.webPages, context, window, placements, count);
}
#endif

@implementation FFView
- (BOOL)isAccessibilityElement { return NO; }
- (NSArray *)accessibilityChildren {
    if (!self.accessibleItems) self.accessibleItems = [NSMutableDictionary new];
    FFAccessibleItem *focused;
    NSArray *items = FFAccessibilityItems(self, self.context, self.windowID, self.accessibleItems, &focused);
    return [items arrayByAddingObjectsFromArray:super.accessibilityChildren ?: @[]];
}
- (id)accessibilityFocusedUIElement {
    if (!self.accessibleItems) self.accessibleItems = [NSMutableDictionary new];
    FFAccessibleItem *focused;
    FFAccessibilityItems(self, self.context, self.windowID, self.accessibleItems, &focused);
    return focused ?: [super accessibilityFocusedUIElement];
}
- (BOOL)isFlipped { return YES; }
- (BOOL)acceptsFirstResponder { return YES; }
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (BOOL)isOpaque { return YES; }
- (void)dealloc { if (_raster) CGContextRelease(_raster); }

// The identifiers match Cursor's repr(u8) in style.rs.
- (void)updatePointerCursorAt:(NSPoint)point {
    if (!self.window.isKeyWindow || !NSMouseInRect(point, self.visibleRect, self.isFlipped)) return;
    NSCursor *cursor;
    switch (ffcrate_host_cursor(self.context, self.windowID, point.x, point.y)) {
        case 2: cursor = NSCursor.pointingHandCursor; break;
        case 3: cursor = NSCursor.IBeamCursor; break;
        case 4: cursor = NSCursor.crosshairCursor; break;
        case 5: case 7: cursor = NSCursor.closedHandCursor; break;
        case 6: cursor = NSCursor.openHandCursor; break;
        case 8: cursor = NSCursor.operationNotAllowedCursor; break;
        case 9: cursor = NSCursor.resizeLeftRightCursor; break;
        case 10: cursor = NSCursor.resizeUpDownCursor; break;
        default: cursor = NSCursor.arrowCursor; break;
    }
    [cursor set];
}

- (void)refreshPointerCursor {
    if (!self.window.isKeyWindow) return;
    NSPoint point = [self convertPoint:self.window.mouseLocationOutsideOfEventStream fromView:nil];
    [self updatePointerCursorAt:point];
}

- (NSDragOperation)draggingUpdated:(id<NSDraggingInfo>)sender {
    NSPoint at = [self convertPoint:sender.draggingLocation fromView:nil];
    uint8_t state = ffcrate_host_file_hover(self.context, self.windowID, at.x, at.y, true);
    if (state & 2) self.needsDisplay = YES;
    return (state & 1) && (sender.draggingSourceOperationMask & NSDragOperationCopy)
        ? NSDragOperationCopy : NSDragOperationNone;
}
- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)sender {
    return [self draggingUpdated:sender];
}
- (void)draggingExited:(id<NSDraggingInfo>)sender {
    if (ffcrate_host_file_hover(self.context, self.windowID, 0, 0, false) & 2) self.needsDisplay = YES;
}
- (BOOL)performDragOperation:(id<NSDraggingInfo>)sender {
    NSPoint at = [self convertPoint:sender.draggingLocation fromView:nil];
    NSArray<NSURL *> *urls = [sender.draggingPasteboard readObjectsForClasses:@[[NSURL class]]
        options:@{NSPasteboardURLReadingFileURLsOnlyKey: @YES}];
    NSMutableData *paths = [NSMutableData data];
    const char separator = 0;
    NSUInteger count = 0;
    for (NSURL *url in urls) {
        if (count == 128) break;
        NSData *path = [url.path dataUsingEncoding:NSUTF8StringEncoding];
        if (!path.length || paths.length + path.length + 1 > 1024 * 1024) continue;
        [paths appendData:path];
        [paths appendBytes:&separator length:1];
        ++count;
    }
    BOOL accepted = ffcrate_host_drop_files(self.context, self.windowID, at.x, at.y,
        paths.bytes, paths.length);
    [self draggingExited:sender];
    return accepted;
}

- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    for (NSTrackingArea *area in self.trackingAreas.copy) [self removeTrackingArea:area];
    [self addTrackingArea:[[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingMouseMoved | NSTrackingMouseEnteredAndExited | NSTrackingCursorUpdate | NSTrackingActiveInKeyWindow | NSTrackingInVisibleRect
        owner:self userInfo:nil]];
}

- (void)drawRect:(NSRect)dirtyRect {
    NSSize size = self.bounds.size;
    NSScreen *screen = self.window.screen;
    NSSize displaySize = screen ? screen.frame.size : NSZeroSize;
    NSEdgeInsets insets = self.safeAreaInsets;
    NSNumber *screenId = screen.deviceDescription[@"NSScreenNumber"];
    CGFloat scale = self.window.backingScaleFactor ?: 1.0;
    FFViewport viewport = {
        scale, displaySize.width, displaySize.height, insets.top, insets.right, insets.bottom, insets.left,
        screenId ? (int32_t)lround(CGDisplayRotation(screenId.unsignedIntValue)) : -1,
        insets.top, insets.right, insets.bottom, insets.left, size.width, size.height, 0,
    };
    if (ffcrate_host_uses_backdrop(self.context, self.windowID)) {
        size_t width = (size_t)ceil(size.width * scale), height = (size_t)ceil(size.height * scale);
        if (width > 0 && height > 0 && width * height <= 16000000) {
            CGContextRef raster = self.raster;
            if (!raster || CGBitmapContextGetWidth(raster) != width || CGBitmapContextGetHeight(raster) != height) {
                if (raster) CGContextRelease(raster);
                CGColorSpaceRef colors = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
                raster = CGBitmapContextCreate(NULL, width, height, 8, width * 4, colors,
                    kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst);
                CGColorSpaceRelease(colors);
                self.raster = raster;
            }
            if (raster) {
                [NSGraphicsContext saveGraphicsState];
                CGContextSaveGState(raster);
                CGContextTranslateCTM(raster, 0, height);
                CGContextScaleCTM(raster, scale, -scale);
                NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithCGContext:raster flipped:YES];
                [ff_color(ffcrate_host_canvas_color(self.context, self.windowID)) setFill];
                NSRectFill(self.bounds);
                ffcrate_host_paint(self.context, self.windowID, raster, size.width, size.height, &viewport);
                CGContextRestoreGState(raster);
                [NSGraphicsContext restoreGraphicsState];
                CGImageRef bitmap = CGBitmapContextCreateImage(raster);
                if (bitmap) {
                    NSImage *image = [[NSImage alloc] initWithCGImage:bitmap size:size];
                    [image drawInRect:self.bounds fromRect:NSZeroRect operation:NSCompositingOperationCopy
                        fraction:1.0 respectFlipped:YES hints:nil];
                    CGImageRelease(bitmap);
                    [self refreshPointerCursor];
                    return;
                }
            }
        }
    } else if (self.raster) {
        CGContextRelease(self.raster);
        self.raster = NULL;
    }
    [ff_color(ffcrate_host_canvas_color(self.context, self.windowID)) setFill];
    NSRectFill(dirtyRect);
    ffcrate_host_paint(self.context, self.windowID, NULL, size.width, size.height, &viewport);
    [self refreshPointerCursor];
}

- (void)viewDidChangeBackingProperties {
    [super viewDidChangeBackingProperties];
    [self setNeedsDisplay:YES];
}

- (void)layout {
    [super layout];
    [self setNeedsDisplay:YES];
}

- (void)sendPointer:(uint32_t)kind event:(NSEvent *)event {
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    emit(self.context, self.windowID, (FFEvent){.kind=kind, .code=1, .x=p.x, .y=p.y}, nil);
    [self updatePointerCursorAt:p];
}

- (void)cursorUpdate:(NSEvent *)event {
    [self updatePointerCursorAt:[self convertPoint:event.locationInWindow fromView:nil]];
}

- (void)mouseDown:(NSEvent *)event {
    self.fallbackDrag = NO;
    NSWindow *window = self.window;
    [window makeFirstResponder:self];
    if (!(window.styleMask & NSWindowStyleMaskFullScreen)) {
        NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
        if (ffcrate_host_drag_region(self.context, self.windowID, p.x, p.y)) {
            if (event.clickCount == 2) {
                [window zoom:nil];
            } else {
                NSPoint origin = window.frame.origin;
                NSPoint pointer = [window convertPointToScreen:event.locationInWindow];
                [window performWindowDragWithEvent:event];
                // Continue through client events if AppKit did not start native tracking.
                if (window == self.window && NSEqualPoints(origin, window.frame.origin)) {
                    self.dragWindowOrigin = origin;
                    self.dragPointerOrigin = pointer;
                    self.fallbackDrag = YES;
                }
            }
            return;
        }
    }
    [self sendPointer:1 event:event];
}
- (void)rightMouseDown:(NSEvent *)event { [self sendPointer:14 event:event]; }
- (void)mouseUp:(NSEvent *)event {
    if (self.fallbackDrag) {
        self.fallbackDrag = NO;
        return;
    }
    [self sendPointer:3 event:event];
}
- (void)mouseDragged:(NSEvent *)event {
    if (self.fallbackDrag) {
        NSWindow *window = self.window;
        NSPoint pointer = [window convertPointToScreen:event.locationInWindow];
        NSPoint start = self.dragPointerOrigin;
        NSPoint origin = self.dragWindowOrigin;
        [window setFrameOrigin:NSMakePoint(origin.x + pointer.x - start.x, origin.y + pointer.y - start.y)];
        return;
    }
    [self sendPointer:2 event:event];
}
- (void)mouseMoved:(NSEvent *)event { [self sendPointer:2 event:event]; }
- (void)mouseEntered:(NSEvent *)event { [self sendPointer:2 event:event]; }
- (void)mouseExited:(NSEvent *)event { [self sendPointer:22 event:event]; }

- (void)scrollWheel:(NSEvent *)event {
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    CGFloat factor = event.hasPreciseScrollingDeltas ? 1.0 : 20.0;
    uint32_t control = (event.modifierFlags & NSEventModifierFlagControl) != 0;
    emit(self.context, self.windowID, (FFEvent){.kind=5, .flags=control, .x=p.x, .y=p.y,
        .a=-event.scrollingDeltaX*factor, .b=-event.scrollingDeltaY*factor}, nil);
}

- (void)magnifyWithEvent:(NSEvent *)event {
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    if (event.phase == NSEventPhaseBegan || self.magnification <= 0) self.magnification = 1.0;
    self.magnification *= 1.0 + event.magnification;
    uint32_t phase = event.phase == NSEventPhaseBegan ? 1 : event.phase == NSEventPhaseEnded ? 2 : event.phase == NSEventPhaseCancelled ? 3 : 0;
    emit(self.context, self.windowID, (FFEvent){.kind=11, .flags=phase, .x=p.x, .y=p.y, .a=self.magnification}, nil);
    if (event.phase == NSEventPhaseEnded || event.phase == NSEventPhaseCancelled) self.magnification = 1.0;
}
- (void)rotateWithEvent:(NSEvent *)event {
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    uint32_t phase = event.phase == NSEventPhaseBegan ? 1 : event.phase == NSEventPhaseEnded ? 2 : event.phase == NSEventPhaseCancelled ? 3 : 0;
    if (phase == 1) self.rotation = 0;
    self.rotation -= event.rotation * M_PI / 180.0;
    emit(self.context, self.windowID, (FFEvent){.kind=19, .flags=phase, .x=p.x, .y=p.y, .a=self.rotation}, nil);
    if (phase >= 2) self.rotation = 0;
}

static uint32_t ff_key(unsigned short code) {
    switch (code) {
        case 48: return 1; case 36: case 76: return 2; case 53: return 3;
        case 49: return 4; case 123: return 5; case 124: return 6;
        case 126: return 7; case 125: return 8; case 115: return 9;
        case 119: return 10; case 51: return 11; case 117: return 12;
        case 0: return 13; case 8: return 14; case 9: return 15;
        case 7: return 16; case 103: return 17; case 6: return 18; case 16: return 19;
        case 116: return 20; case 121: return 21;
        case 111: return 22;
        default: return 0;
    }
}

- (BOOL)dispatchKey:(NSEvent *)event {
    uint32_t key = ff_key(event.keyCode);
    BOOL shortcut = (event.modifierFlags & NSEventModifierFlagCommand) != 0;
    if (key == 0 || (key >= 13 && key <= 19 && key != 17 && !shortcut)) return NO;
    uint32_t flags = ((event.modifierFlags & NSEventModifierFlagShift) != 0) | (shortcut ? 2 : 0);
    emit(self.context, self.windowID, (FFEvent){.kind=6, .code=key, .flags=flags}, nil);
    return YES;
}

- (BOOL)performKeyEquivalent:(NSEvent *)event {
    return (event.modifierFlags & NSEventModifierFlagCommand)
        && ff_key(event.keyCode) >= 13 && ff_key(event.keyCode) <= 19 && ff_key(event.keyCode) != 17
        && [self dispatchKey:event];
}

- (void)keyDown:(NSEvent *)event {
    BOOL dispatched = [self dispatchKey:event];
    if ((!dispatched || ff_key(event.keyCode) == 4) &&
        !(event.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagControl))) {
        [self interpretKeyEvents:@[event]];
    }
}

- (void)insertText:(id)text replacementRange:(NSRange)range {
    self.marked = nil;
    if ([text isKindOfClass:NSAttributedString.class]) text = [text string];
    emit(self.context, self.windowID, (FFEvent){.kind=7}, text);
}
- (void)doCommandBySelector:(SEL)selector {}
- (void)setMarkedText:(id)value selectedRange:(NSRange)selected replacementRange:(NSRange)replacement {
    self.marked = [value isKindOfClass:NSAttributedString.class] ? value :
        [[NSAttributedString alloc] initWithString:value];
}
- (void)unmarkText { self.marked = nil; }
- (BOOL)hasMarkedText { return self.marked.length > 0; }
- (NSRange)markedRange { return self.hasMarkedText ? NSMakeRange(0, self.marked.length) : NSMakeRange(NSNotFound, 0); }
- (NSRange)selectedRange { return NSMakeRange(NSNotFound, 0); }
- (NSArray<NSAttributedStringKey> *)validAttributesForMarkedText { return @[]; }
- (NSAttributedString *)attributedSubstringForProposedRange:(NSRange)range actualRange:(NSRangePointer)actual { return nil; }
- (NSUInteger)characterIndexForPoint:(NSPoint)point { return NSNotFound; }
- (NSRect)firstRectForCharacterRange:(NSRange)range actualRange:(NSRangePointer)actual {
    NSRect rect = [self convertRect:NSMakeRect(10, 25, 1, 16) toView:nil];
    return [self.window convertRectToScreen:rect];
}

- (void)windowDidResignKey:(NSNotification *)notification {
    emit(self.context, self.windowID, (FFEvent){.kind=10}, nil);
}

- (void)windowDidBecomeKey:(NSNotification *)notification {
    emit(self.context, self.windowID, (FFEvent){.kind=21}, nil);
    [self setNeedsDisplay:YES];
}

- (void)windowDidChangeScreen:(NSNotification *)notification {
    [((NSWindow *)notification.object).contentView setNeedsDisplay:YES];
}

- (void)windowDidEnterFullScreen:(NSNotification *)notification {
    if (self.customChrome) self.layer.cornerRadius = 0;
}

- (void)windowDidExitFullScreen:(NSNotification *)notification {
    if (self.customChrome) self.layer.cornerRadius = 12;
}

- (void)windowWillClose:(NSNotification *)notification {
    emit(self.context, self.windowID, (FFEvent){.kind=9}, nil);
    [windows removeObjectForKey:@(self.windowID)];
    if (windows.count == 0 && !statusItem) stop_application();
}
@end

@interface FFBorderlessWindow : NSWindow
@end
@implementation FFBorderlessWindow
- (BOOL)canBecomeKeyWindow { return YES; }
- (BOOL)canBecomeMainWindow { return YES; }
@end

bool ff_mac_open(void *ctx, uint64_t id, const uint8_t *title, size_t len, uint32_t width, uint32_t height,
    bool full, bool custom) {
    NSWindowStyleMask styles = NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
        NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable;
    if (custom) styles &= ~NSWindowStyleMaskTitled;
    NSRect bounds = NSMakeRect(0, 0, MAX(280,width), MAX(180,height));
    Class windowClass = custom ? FFBorderlessWindow.class : NSWindow.class;
    NSWindow *window = [[windowClass alloc] initWithContentRect:bounds styleMask:styles backing:NSBackingStoreBuffered defer:NO];
    if (!window) return false;
    FFView *view = [[FFView alloc] initWithFrame:bounds];
    view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    view.context = ctx;
    view.windowID = id;
    view.customChrome = custom;
    [view registerForDraggedTypes:@[NSPasteboardTypeFileURL]];
    window.contentView = view;
    window.delegate = view;
    window.title = ff_string(title, len);
    if (custom) {
        window.opaque = NO;
        window.backgroundColor = NSColor.clearColor;
        window.hasShadow = YES;
        view.wantsLayer = YES;
        view.layer.cornerRadius = 12;
        view.layer.masksToBounds = YES;
    }
    window.releasedWhenClosed = NO;
    window.collectionBehavior = NSWindowCollectionBehaviorFullScreenPrimary;
    window.contentMinSize = NSMakeSize(360, 260);
    windows[@(id)] = window;
    [window center];
    if (id > 1) {
        NSPoint position = window.frame.origin;
        [window setFrameOrigin:NSMakePoint(position.x + MIN(id, 8) * 18, position.y - MIN(id, 8) * 14)];
    }
    [window makeKeyAndOrderFront:nil];
    [window makeFirstResponder:view];
    if (full) dispatch_async(dispatch_get_main_queue(), ^{ [window toggleFullScreen:nil]; });
    return true;
}

bool ff_mac_extra(void *ctx, uint64_t id, uint32_t width, uint32_t height) {
    if (!statusItem.button || statusPopover) return false;
    NSRect bounds = NSMakeRect(0, 0, MAX(180,width), MAX(120,height));
    FFView *view = [[FFView alloc] initWithFrame:bounds];
    view.context = ctx;
    view.windowID = id;
    [view registerForDraggedTypes:@[NSPasteboardTypeFileURL]];
    NSViewController *controller = [NSViewController new];
    controller.view = view;
    NSPopover *popover = [NSPopover new];
    popover.delegate = statusController;
    popover.contentViewController = controller;
    popover.contentSize = bounds.size;
    popover.behavior = NSPopoverBehaviorTransient;
    statusWindow = id;
    statusPopover = popover;
    [NSApp activateIgnoringOtherApps:YES];
    [popover showRelativeToRect:statusItem.button.bounds ofView:statusItem.button preferredEdge:NSRectEdgeMinY];
    [view.window makeFirstResponder:view];
    if (!popover.shown) { statusWindow = 0; statusPopover = nil; return false; }
    return true;
}

extern void ff_notifications_prepare(void);
static NSImage *applicationIconOverride;

bool ff_mac_application_icon(const uint8_t *path, size_t length) {
    if (![NSThread isMainThread] || !length) return false;
    @autoreleasepool {
        NSImage *image = [[NSImage alloc] initWithContentsOfFile:ff_string(path, length)];
        if (!image || !image.valid) return false;
        applicationIconOverride = image;
        return true;
    }
}

bool ff_mac_run(void *ctx, uint64_t id, const uint8_t *title, size_t len, uint32_t width, uint32_t height,
    bool full, bool custom, const FFStatus *extra, bool monitorFrames) {
    if (![NSThread isMainThread]) return false;
    @autoreleasepool {
        [NSApplication sharedApplication];
        ff_notifications_prepare();
        [NSApp setActivationPolicy:id ? NSApplicationActivationPolicyRegular : NSApplicationActivationPolicyAccessory];
        if (applicationIconOverride) NSApp.applicationIconImage = applicationIconOverride;
        windows = [NSMutableDictionary dictionary];
        images = [FFDecodedImages new];
        fonts = [NSCache new];
        fonts.countLimit = 64;
        FFStatusController *controller = [FFStatusController new];
        controller.context = ctx;
        statusController = controller;
        NSApp.delegate = controller;
        if (extra) {
            statusItem = [NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
            NSStatusBarButton *button = statusItem.button;
            NSString *label = ff_string(extra->text, extra->length);
            if (extra->iconLength) {
                NSImage *image = [[NSImage alloc] initWithContentsOfFile:ff_string(extra->icon, extra->iconLength)];
                if (image) { image.size = NSMakeSize(18,18); button.image = image; }
            }
            if (!button.image) button.title = label;
            button.toolTip = label;
            button.accessibilityLabel = label;
            button.target = controller;
            button.action = @selector(toggle:);
            if (!button) { statusController = nil; statusItem = nil; return false; }
        }
        NSMenu *bar = [NSMenu new];
        NSMenuItem *entry = [NSMenuItem new];
        NSMenu *menu = [[NSMenu alloc] initWithTitle:@"Application"];
        [menu addItemWithTitle:@"Quit" action:@selector(quit:) keyEquivalent:@"q"];
        [menu itemAtIndex:0].target = controller;
        entry.submenu = menu;
        [bar addItem:entry];
        NSApp.mainMenu = bar;
        if (id && !ff_mac_open(ctx, id, title, len, width, height, full, custom)) {
            if (statusItem) [NSStatusBar.systemStatusBar removeStatusItem:statusItem];
            statusItem = nil; statusController = nil;
            return false;
        }
        if (id) [NSApp activateIgnoringOtherApps:YES];
        BOOL timerProbesUI = monitorFrames;
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 140000
        CADisplayLink *monitor = nil;
        if (@available(macOS 14.0, *)) {
            if (monitorFrames) {
                monitor = [NSScreen.mainScreen displayLinkWithTarget:controller selector:@selector(monitorDisplayFrame:)];
                [monitor addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
                timerProbesUI = monitor == nil;
            }
        }
#endif
        NSTimer *timer = [NSTimer timerWithTimeInterval:(1.0 / 60.0) repeats:YES block:^(NSTimer *fired) {
            emit(ctx, 0, (FFEvent){.kind=8, .flags=timerProbesUI ? 1 : 0}, nil);
        }];
        [[NSRunLoop mainRunLoop] addTimer:timer forMode:NSRunLoopCommonModes];
        [NSApp run];
        [timer invalidate];
        controller.context = NULL;
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 140000
        if (@available(macOS 14.0, *)) {
            [monitor invalidate];
        }
#endif
        [statusPopover close];
        if (statusItem) [NSStatusBar.systemStatusBar removeStatusItem:statusItem];
        statusItem = nil;
        NSApp.delegate = nil;
        statusController = nil;
        for (NSWindow *window in windows.allValues) { window.delegate = nil; [window close]; }
        windows = nil;
        images = nil;
        fonts = nil;
    }
    return true;
}

void ff_mac_close(uint64_t id) {
    if (id == statusWindow) [statusPopover close];
    else [windows[@(id)] close];
}
void ff_mac_invalidate(uint64_t id) {
    NSView *view = id == statusWindow ? statusPopover.contentViewController.view : windows[@(id)].contentView;
    [view setNeedsDisplay:YES];
}
void ff_mac_focus(uint64_t id) {
    [NSApp activateIgnoringOtherApps:YES];
    [windows[@(id)] deminiaturize:nil];
    [windows[@(id)] makeKeyAndOrderFront:nil];
}
void ff_mac_fullscreen(uint64_t id) { [windows[@(id)] toggleFullScreen:nil]; }
bool ff_mac_is_fullscreen(uint64_t id) {
    return NSThread.isMainThread && (windows[@(id)].styleMask & NSWindowStyleMaskFullScreen) != 0;
}
void ff_mac_zoom(uint64_t id) { [windows[@(id)] zoom:nil]; }
bool ff_mac_reduced_motion(void) { return NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion; }
bool ff_mac_open_browser(const uint8_t *url, size_t len) {
    NSURL *target = [NSURL URLWithString:ff_string(url, len)];
    return target && [NSWorkspace.sharedWorkspace openURL:target];
}
bool ff_mac_open_file(const uint8_t *path, size_t len) {
    NSString *name = [NSFileManager.defaultManager stringWithFileSystemRepresentation:(const char *)path length:len];
    return name && [NSWorkspace.sharedWorkspace openURL:[NSURL fileURLWithPath:name isDirectory:NO]];
}
size_t ff_mac_resident_bytes(void) {
    mach_task_basic_info_data_t info = {0};
    mach_msg_type_number_t count = MACH_TASK_BASIC_INFO_COUNT;
    return task_info(mach_task_self(), MACH_TASK_BASIC_INFO, (task_info_t)&info, &count) == KERN_SUCCESS
        ? (size_t)info.resident_size : 0;
}
void ff_mac_minimize(uint64_t id) { [windows[@(id)] miniaturize:nil]; }
void ff_mac_quit(void) { stop_application(); }

void ff_mac_backdrop(void *context, FFRect rect, float radius, float corners, FFColor tint, bool fade) {
    CGContextRef raster = context;
    if (!raster) { [ff_color(tint) setFill]; NSRectFillUsingOperation(ff_rect(rect), NSCompositingOperationSourceOver); return; }
    CGAffineTransform transform = CGContextGetCTM(raster);
    const CGFloat scale = hypot(transform.a, transform.b);
    const CGFloat height = CGBitmapContextGetHeight(raster);
    CGRect area = CGRectApplyAffineTransform(ff_rect(rect), transform);
    CGRect clip = CGRectApplyAffineTransform(CGContextGetClipBoundingBox(raster), transform);
    CGContextFlush(raster);
    ffcrate_blur_bgra(CGBitmapContextGetData(raster), CGBitmapContextGetBytesPerRow(raster), height,
        (FFRect){area.origin.x, height - CGRectGetMaxY(area), area.size.width, area.size.height},
        (FFRect){clip.origin.x, height - CGRectGetMaxY(clip), clip.size.width, clip.size.height},
        radius * scale, corners * scale, tint, fade);
}

bool ff_mac_font(const uint8_t *path, size_t len) {
    @autoreleasepool {
        NSURL *url = [NSURL fileURLWithPath:ff_string(path, len)];
        bool ok = CTFontManagerRegisterFontsForURL((__bridge CFURLRef)url, kCTFontManagerScopeProcess, NULL);
        [fonts removeAllObjects];
        return ok;
    }
}

int64_t ff_mac_copy(const uint8_t *bytes, size_t len) {
    [NSPasteboard.generalPasteboard clearContents];
    return [NSPasteboard.generalPasteboard setString:ff_string(bytes, len) forType:NSPasteboardTypeString]
        ? NSPasteboard.generalPasteboard.changeCount : -1;
}

uint64_t ff_mac_clipboard_stamp(void) { return NSPasteboard.generalPasteboard.changeCount; }

void ff_mac_paste(void *ctx, uint64_t id, bool rich) {
    NSPasteboard *pasteboard = NSPasteboard.generalPasteboard;
    if (rich) {
        NSArray<NSPasteboardType> *types = @[NSPasteboardTypePNG, NSPasteboardTypeTIFF, @"public.jpeg"];
        const uint32_t codes[] = {1, 2, 4};
        for (NSUInteger i=0; i<types.count; i++) {
            NSData *data = [pasteboard dataForType:types[i]];
            if (data.length > 0 && data.length <= 64 * 1024 * 1024) {
                ffcrate_host_event(ctx, id, (FFEvent){.kind=13, .code=codes[i]}, data.bytes, data.length);
                return;
            }
        }
    }
    emit(ctx, id, (FFEvent){.kind=12}, [pasteboard stringForType:NSPasteboardTypeString]);
}

static NSFont *ff_font(const uint8_t *name, size_t len, float size, uint8_t traits) {
    NSString *family = ff_string(name, len);
    NSString *key = [NSString stringWithFormat:@"%@/%g/%u", family, size, (unsigned)traits];
    NSFont *font = [fonts objectForKey:key];
    if (!font) {
        NSFontWeight weight = traits & 1 ? NSFontWeightSemibold : NSFontWeightRegular;
        if (traits & 4) font = [NSFont monospacedSystemFontOfSize:size weight:weight];
        else if (len) font = [NSFont fontWithName:family size:size];
        font = font ?: [NSFont systemFontOfSize:size weight:weight];
        if (traits & 2) font = [NSFontManager.sharedFontManager convertFont:font toHaveTrait:NSItalicFontMask] ?: font;
        [fonts setObject:font forKey:key];
    }
    return font;
}

void ff_mac_stroke_path(const FFPoint *points, size_t count, float width, FFColor color) {
    const bool fill = width == 0;
    if (count < (fill ? 3 : 2) || width < 0 || !color.a) return;
    CGContextRef context = NSGraphicsContext.currentContext.CGContext;
    CGContextSaveGState(context);
    CGContextBeginPath(context);
    CGContextMoveToPoint(context, points[0].x, points[0].y);
    for (size_t i = 1; i < count; ++i) {
        CGContextAddLineToPoint(context, points[i].x, points[i].y);
    }
    if (fill) {
        CGContextSetRGBFillColor(context, color.r / 255.0, color.g / 255.0, color.b / 255.0, color.a / 255.0);
        CGContextEOFillPath(context);
    } else {
        CGContextSetRGBStrokeColor(context, color.r / 255.0, color.g / 255.0, color.b / 255.0, color.a / 255.0);
        CGContextSetLineWidth(context, width);
        CGContextSetLineCap(context, kCGLineCapRound);
        CGContextSetLineJoin(context, kCGLineJoinRound);
        CGContextStrokePath(context);
    }
    CGContextRestoreGState(context);
}

extern void ffcrate_overlay_bgra(uint8_t *pixels, size_t stride, size_t width, size_t height, FFColor color);

bool ff_mac_overlay_raster(void *context, FFRect rect, FFColor color) {
    CGContextRef raster = context;
    if (!raster) return false;
    const CGAffineTransform transform = CGContextGetCTM(raster);
    if (transform.b != 0 || transform.c != 0) return false;
    const size_t width = CGBitmapContextGetWidth(raster), height = CGBitmapContextGetHeight(raster);
    if (!width || !height) return false;
    const CGRect pixels = CGRectMake(0, 0, width, height);
    const CGRect area = CGRectApplyAffineTransform(ff_rect(rect), transform);
    if (!CGRectContainsRect(area, pixels)) return false;
    const CGRect clip = CGRectApplyAffineTransform(CGContextGetClipBoundingBox(raster), transform);
    if (!CGRectContainsRect(clip, pixels)) return false;
    uint8_t *data = CGBitmapContextGetData(raster);
    if (!data || CGBitmapContextGetBitmapInfo(raster) !=
        (kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst)) return false;
    CGContextFlush(raster);
    ffcrate_overlay_bgra(data, CGBitmapContextGetBytesPerRow(raster), width, height, color);
    return true;
}

void ff_mac_fill(FFRect rect, FFColor color, float radius) {
    [ff_color(color) setFill];
    if (radius > 0) [[NSBezierPath bezierPathWithRoundedRect:ff_rect(rect) xRadius:radius yRadius:radius] fill];
    else NSRectFillUsingOperation(ff_rect(rect), NSCompositingOperationSourceOver);
}

bool ff_mac_linear_gradient(FFRect rect, float radius, FFPoint start, FFPoint end,
                            const FFGradientStop *stops, size_t count, float opacity) {
    return ff_draw_gradient(NSGraphicsContext.currentContext.CGContext,
                            rect, radius, start, end, stops, count, opacity);
}

void ff_mac_text(FFPoint at, const uint8_t *text, size_t len, const uint8_t *font, size_t font_len,
                 float size, uint8_t traits, bool right_to_left, FFColor color) {
    if (len == 0) return;
    NSFont *face = ff_font(font,font_len,size,traits);
    NSColor *foreground = ff_color(color);
    NSDictionary *attributes;
    if (right_to_left) {
        static NSMutableParagraphStyle *paragraph;
        if (!paragraph) {
            paragraph = [NSParagraphStyle.defaultParagraphStyle mutableCopy];
            paragraph.baseWritingDirection = NSWritingDirectionRightToLeft;
            paragraph.alignment = NSTextAlignmentLeft;
        }
        attributes = @{ NSFontAttributeName:face, NSForegroundColorAttributeName:foreground,
                        NSParagraphStyleAttributeName:paragraph };
    } else {
        attributes = @{ NSFontAttributeName:face, NSForegroundColorAttributeName:foreground };
    }
    [ff_string(text,len) drawAtPoint:NSMakePoint(at.x,at.y) withAttributes:attributes];
}

float ff_mac_measure(const uint8_t *text, size_t len, const uint8_t *font, size_t font_len,
                     float size, uint8_t traits) {
    if (len == 0) return 0;
    NSString *value = ff_string(text, len);
    NSFont *face = ff_font(font, font_len, size, traits);
    return [value sizeWithAttributes:@{NSFontAttributeName:face}].width;
}

void ff_mac_glyph(FFRect rect, const uint8_t *text, size_t len, const uint8_t *font, size_t font_len,
                  float size, FFColor color) {
    NSAttributedString *value = [[NSAttributedString alloc] initWithString:ff_string(text,len) attributes:@{
        NSFontAttributeName:ff_font(font,font_len,size,0), NSForegroundColorAttributeName:ff_color(color)
    }];
    CTLineRef line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)value);
    CGContextRef ctx = NSGraphicsContext.currentContext.CGContext;
    CGRect ink = CTLineGetBoundsWithOptions(line, kCTLineBoundsUseGlyphPathBounds);
    if (!CGRectIsEmpty(ink)) {
        CGContextSaveGState(ctx);
        CGContextTranslateCTM(ctx, rect.x + rect.width / 2 - CGRectGetMidX(ink),
            rect.y + rect.height / 2 + CGRectGetMidY(ink));
        CGContextScaleCTM(ctx, 1, -1);
        CGContextSetTextMatrix(ctx, CGAffineTransformIdentity);
        CGContextSetTextPosition(ctx, 0, 0);
        CTLineDraw(line, ctx);
        CGContextRestoreGState(ctx);
    }
    CFRelease(line);
}

static NSImage *ff_image(const uint8_t *path, size_t len) {
    if (!len) return nil;
    NSString *name = ff_string(path, len);
    NSImage *image = [images get:name];
    if (!image) {
        image = [[NSImage alloc] initWithContentsOfFile:name];
        uint64_t bytes = 0;
        for (NSImageRep *representation in image.representations) {
            uint64_t cost = ff_image_cost(MAX(0, representation.pixelsWide), MAX(0, representation.pixelsHigh));
            bytes = cost > UINT64_MAX - bytes ? UINT64_MAX : bytes + cost;
        }
        [images put:image key:name bytes:bytes];
    }
    return image;
}

FFSize ff_mac_image_size(const uint8_t *path, size_t len) {
    NSImage *image = ff_image(path, len);
    return image ? (FFSize){image.size.width, image.size.height} : (FFSize){0, 0};
}

void ff_mac_image(FFRect rect, const uint8_t *path, size_t len, uint32_t fit, FFRect crop, float opacity) {
    NSImage *image = ff_image(path, len);
    if (!image || image.size.width <= 0 || image.size.height <= 0) return;
    NSRect source = NSMakeRect(crop.x * image.size.width,
        (1.0 - crop.y - crop.height) * image.size.height,
        crop.width * image.size.width, crop.height * image.size.height);
    NSRect box = ff_rect(rect);
    NSRect destination = box;
    if (fit != 2) {
        CGFloat x = box.size.width / source.size.width, y = box.size.height / source.size.height;
        CGFloat scale = fit == 0 ? MIN(x, y) : MAX(x, y);
        destination.size = NSMakeSize(source.size.width * scale, source.size.height * scale);
        destination.origin = NSMakePoint(NSMidX(box)-destination.size.width/2, NSMidY(box)-destination.size.height/2);
    }
    [NSGraphicsContext saveGraphicsState];
    NSRectClip(box);
    [image drawInRect:destination fromRect:source operation:NSCompositingOperationSourceOver
             fraction:opacity respectFlipped:YES hints:nil];
    [NSGraphicsContext restoreGraphicsState];
}

void ff_mac_raster(FFRect rect, const uint8_t *rgba, size_t length, uint32_t width, uint32_t height) {
    CGImageRef bitmap = ff_raster_image(rgba, length, width, height);
    if (!bitmap) return;
    NSImage *image = [[NSImage alloc] initWithCGImage:bitmap size:NSZeroSize];
    [image drawInRect:ff_rect(rect) fromRect:NSZeroRect operation:NSCompositingOperationSourceOver
             fraction:1.0 respectFlipped:YES hints:nil];
    CGImageRelease(bitmap);
}

void ff_mac_image_budget(uint64_t item, uint64_t total, uint64_t epoch) {
    [images configure:item total:total epoch:epoch];
}

void ff_mac_clip(FFRect rect) { [NSGraphicsContext saveGraphicsState]; NSRectClip(ff_rect(rect)); }
typedef struct { float a, b, c, d, tx, ty; } FFAffine;
void ff_mac_transform(FFAffine value) {
    [NSGraphicsContext saveGraphicsState];
    CGContextConcatCTM(NSGraphicsContext.currentContext.CGContext,
        CGAffineTransformMake(value.a, value.b, value.c, value.d, value.tx, value.ty));
}
void ff_mac_round_clip(FFRect rect, float radius) {
    [NSGraphicsContext saveGraphicsState];
    [[NSBezierPath bezierPathWithRoundedRect:ff_rect(rect) xRadius:radius yRadius:radius] addClip];
}

typedef void (*FFPathResult)(void *, const uint8_t *, size_t);
static void selected_path(NSURL *url, void *result, FFPathResult push) {
    NSData *bytes = [url.path dataUsingEncoding:NSUTF8StringEncoding];
    if (bytes.length) push(result, bytes.bytes, bytes.length);
}

void ff_mac_choose_directory(const uint8_t *title, size_t titleLen, const uint8_t *initial,
    size_t initialLen, void *result, FFPathResult push) {
    NSOpenPanel *panel = [NSOpenPanel openPanel];
    panel.title = ff_string(title, titleLen);
    panel.canChooseFiles = NO;
    panel.canChooseDirectories = YES;
    panel.allowsMultipleSelection = NO;
    if (initialLen) panel.directoryURL = [NSURL fileURLWithPath:ff_string(initial, initialLen) isDirectory:YES];
    if ([panel runModal] == NSModalResponseOK) selected_path(panel.URL, result, push);
}

void ff_mac_choose_files(const uint8_t *title, size_t titleLen, const uint8_t *extensions,
    size_t extensionsLen, const uint8_t *suggested, size_t suggestedLen, bool save, bool multiple,
    void *result, FFPathResult push) {
    NSSavePanel *panel = save ? [NSSavePanel savePanel] : [NSOpenPanel openPanel];
    panel.title = ff_string(title,titleLen);
    NSMutableArray<UTType *> *types = [NSMutableArray array];
    for (NSString *extension in [ff_string(extensions,extensionsLen) componentsSeparatedByString:@","]) {
        if (!extension.length) continue;
        UTType *type = [UTType typeWithFilenameExtension:extension];
        if (type) [types addObject:type];
    }
    panel.allowedContentTypes = types;
    panel.canCreateDirectories = save;
    if (save) {
        panel.nameFieldStringValue = ff_string(suggested,suggestedLen);
    } else {
        NSOpenPanel *open = (NSOpenPanel *)panel;
        open.canChooseFiles = YES;
        open.canChooseDirectories = NO;
        open.allowsMultipleSelection = multiple;
    }
    if ([panel runModal] != NSModalResponseOK) return;
    NSArray<NSURL *> *urls = save ? (panel.URL ? @[panel.URL] : @[]) : ((NSOpenPanel *)panel).URLs;
    for (NSURL *url in urls) selected_path(url, result, push);
}
void ff_mac_unclip(void) { [NSGraphicsContext restoreGraphicsState]; }
