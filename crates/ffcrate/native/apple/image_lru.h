#import <Foundation/Foundation.h>
#include <stdint.h>

@interface FFDecodedImages : NSObject
@property(nonatomic) uint64_t maxItem;
@property(nonatomic) uint64_t maxTotal;
@property(nonatomic) uint64_t epoch;
@property(nonatomic) uint64_t bytes;
@property(nonatomic, strong) NSMutableDictionary<NSString *, NSArray *> *entries;
@property(nonatomic, strong) NSMutableOrderedSet<NSString *> *access;
@end

@implementation FFDecodedImages
- (instancetype)init {
    if ((self = [super init])) {
        _entries = [NSMutableDictionary new];
        _access = [NSMutableOrderedSet new];
        _maxItem = 24 * 1024 * 1024;
        _maxTotal = 64 * 1024 * 1024;
    }
    return self;
}

- (id)get:(NSString *)key {
    NSArray *entry = self.entries[key];
    if (entry) {
        [self.access removeObject:key];
        [self.access addObject:key];
    }
    return entry.firstObject;
}

- (void)put:(id)value key:(NSString *)key bytes:(uint64_t)size {
    if (!value || size == 0 || size > self.maxItem || size > self.maxTotal) return;
    while (self.bytes > self.maxTotal - size || self.access.count >= 512) {
        NSString *old = self.access.firstObject;
        self.bytes -= [self.entries[old].lastObject unsignedLongLongValue];
        [self.entries removeObjectForKey:old];
        [self.access removeObjectAtIndex:0];
    }
    self.entries[key] = @[value, @(size)];
    [self.access addObject:key];
    self.bytes += size;
}

- (void)configure:(uint64_t)item total:(uint64_t)total epoch:(uint64_t)epoch {
    if (self.maxItem == item && self.maxTotal == total && self.epoch == epoch) return;
    self.maxItem = item;
    self.maxTotal = total;
    self.epoch = epoch;
    [self.entries removeAllObjects];
    [self.access removeAllObjects];
    self.bytes = 0;
}
@end

static uint64_t ff_image_cost(uint64_t width, uint64_t height) {
    if (width && height > UINT64_MAX / width / 4) return UINT64_MAX;
    return width * height * 4;
}
