#import <TargetConditionals.h>
#include "accessibility.h"

static void FFAccessibilityBytes(void *target, const uint8_t *bytes, size_t len) {
    [(__bridge NSMutableData *)target appendBytes:bytes length:len];
}

#if TARGET_OS_OSX
@interface FFAccessibleItem : NSAccessibilityElement
#else
@interface FFAccessibleItem : UIAccessibilityElement
#endif
@property(nonatomic, weak) id owner;
@property(nonatomic) void *host;
@property(nonatomic) uint64_t windowID;
@property(nonatomic) uint64_t nodeID;
@property(nonatomic) unsigned flags;
@property(nonatomic) NSInteger roleCode;
@property(nonatomic) CGRect frame;
@property(nonatomic, strong) id axValue;
- (BOOL)send:(uint32_t)operation value:(NSString *)value;
@end

@implementation FFAccessibleItem
- (BOOL)send:(uint32_t)operation value:(NSString *)value {
    if (!self.owner || !self.host || !(self.flags & 1)) return NO;
    NSData *utf8 = [value dataUsingEncoding:NSUTF8StringEncoding];
    return ffcrate_accessibility_action(self.host, self.windowID, self.nodeID, operation, utf8.bytes, utf8.length);
}
#if TARGET_OS_OSX
- (BOOL)accessibilityPerformPress { return (self.flags & 16) && [self send:2 value:nil]; }
- (BOOL)isAccessibilityFocused { return (self.flags & 4) != 0; }
- (id)accessibilityValue { return self.axValue; }
- (void)setAccessibilityFocused:(BOOL)focused { if (focused && (self.flags & 2)) [self send:1 value:nil]; }
- (void)setAccessibilityValue:(id)value {
    if (self.flags & 32 && [value isKindOfClass:NSString.class]) [self send:3 value:value];
}
- (NSRect)accessibilityFrame {
    NSView *owner = self.owner;
    return owner.window ? NSAccessibilityFrameInView(owner, self.frame) : NSZeroRect;
}
#else
- (BOOL)accessibilityActivate {
    if (self.flags & 16) return [self send:2 value:nil];
    if ((self.flags & 32) && [self send:1 value:nil]) {
        [(FFSurface *)self.owner syncKeyboard];
        return YES;
    }
    return NO;
}
- (BOOL)accessibilityScroll:(UIAccessibilityScrollDirection)direction {
    if (self.roleCode != 15) return NO;
    switch (direction) {
        case UIAccessibilityScrollDirectionDown: case UIAccessibilityScrollDirectionRight:
            return [self send:4 value:nil];
        case UIAccessibilityScrollDirectionUp: case UIAccessibilityScrollDirectionLeft:
            return [self send:5 value:nil];
        default: return NO;
    }
}
#endif
@end

#if TARGET_OS_OSX
static NSString *FFAXRole(NSInteger role) {
    switch (role) {
        case 2: return NSAccessibilityStaticTextRole;
        case 3: return @"AXHeading";
        case 4: return NSAccessibilityButtonRole;
        case 5: return NSAccessibilityLinkRole;
        case 6: case 8: return NSAccessibilityCheckBoxRole;
        case 7: case 9: return NSAccessibilityRadioButtonRole;
        case 10: case 12: return NSAccessibilityTextFieldRole;
        case 11: return NSAccessibilityTextAreaRole;
        case 13: return NSAccessibilityImageRole;
        case 14: return NSAccessibilityProgressIndicatorRole;
        case 15: return NSAccessibilityScrollAreaRole;
        case 16: return NSAccessibilityListRole;
        case 18: return NSAccessibilityTableRole;
        case 19: return NSAccessibilityRowRole;
        case 20: case 21: return NSAccessibilityCellRole;
        case 23: return NSAccessibilityComboBoxRole;
        default: return NSAccessibilityGroupRole;
    }
}
#endif

static NSArray *FFAccessibilityItems(
    id owner, void *host, uint64_t window, NSMutableDictionary<NSString *, FFAccessibleItem *> *cache,
    FFAccessibleItem *__autoreleasing *focused) {
    NSMutableData *bytes = [NSMutableData new];
    ffcrate_accessibility_read(host, window, (__bridge void *)bytes, FFAccessibilityBytes);
    NSArray *rows = [NSJSONSerialization JSONObjectWithData:bytes options:0 error:NULL];
    NSMutableArray *result = [NSMutableArray new];
    NSMutableSet *seen = [NSMutableSet new];
    NSMutableDictionary<NSString *, NSMutableArray *> *children = [NSMutableDictionary new];
    *focused = nil;
    for (NSArray *row in rows) {
        if (row.count != 11) continue;
        NSString *key = [NSString stringWithFormat:@"%llu:%@", (unsigned long long)window, row[0]];
        NSString *parentKey = [NSString stringWithFormat:@"%llu:%@", (unsigned long long)window, row[1]];
        FFAccessibleItem *item = cache[key];
        if (!item) {
#if TARGET_OS_OSX
            item = [FFAccessibleItem new];
            item.accessibilityElement = YES;
#else
            item = [[FFAccessibleItem alloc] initWithAccessibilityContainer:owner];
#endif
            cache[key] = item;
        }
        [seen addObject:key];
        item.owner = owner; item.host = host; item.windowID = window;
        item.nodeID = strtoull([row[0] UTF8String], NULL, 10);
        item.roleCode = [row[2] integerValue]; item.flags = [row[3] unsignedIntValue];
        NSInteger checked = [row[4] integerValue];
        item.frame = CGRectMake([row[5] doubleValue], [row[6] doubleValue], [row[7] doubleValue], [row[8] doubleValue]);
        NSString *name = row[9], *value = row[10];
        item.accessibilityLabel = name;
#if TARGET_OS_OSX
        item.accessibilityRole = FFAXRole(item.roleCode);
        item.accessibilityEnabled = (item.flags & 1) != 0;
        item.accessibilitySelected = (item.flags & 8) != 0;
        item.accessibilitySubrole = item.roleCode == 12 ? NSAccessibilitySecureTextFieldSubrole : nil;
        item.axValue = checked >= 0 ? @(checked) : item.roleCode == 14 ? @(value.doubleValue) : value;
        item.accessibilityParent = cache[parentKey] ?: owner;
        if (cache[parentKey]) {
            if (!children[parentKey]) children[parentKey] = [NSMutableArray new];
            [children[parentKey] addObject:item];
        } else [result addObject:item];
#else
        UIAccessibilityTraits traits = UIAccessibilityTraitNone;
        if ((item.flags & 16) != 0 || item.roleCode == 4) traits |= UIAccessibilityTraitButton;
        if (item.roleCode == 3) traits |= UIAccessibilityTraitHeader;
        if (item.roleCode == 5) traits = UIAccessibilityTraitLink;
        if (item.roleCode == 13) traits |= UIAccessibilityTraitImage;
        if (item.roleCode == 2) traits |= UIAccessibilityTraitStaticText;
        if ((item.flags & 1) == 0) traits |= UIAccessibilityTraitNotEnabled;
        if ((item.flags & 8) || checked == 1) traits |= UIAccessibilityTraitSelected;
        item.accessibilityTraits = traits;
        item.accessibilityValue = checked < 0 ? value
            : checked == 1 ? NSLocalizedString(@"On", nil) : checked == 2 ? NSLocalizedString(@"Mixed", nil) : NSLocalizedString(@"Off", nil);
        item.accessibilityFrameInContainerSpace = item.frame;
        if (name.length || value.length || (item.flags & 18)) [result addObject:item];
#endif
        if (item.flags & 4) *focused = item;
    }
    for (NSString *key in cache.allKeys) {
        if (![seen containsObject:key]) {
            cache[key].owner = nil;
            [cache removeObjectForKey:key];
        }
#if TARGET_OS_OSX
        else cache[key].accessibilityChildren = children[key] ?: @[];
#endif
    }
    return result;
}
