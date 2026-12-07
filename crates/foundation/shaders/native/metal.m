#import <AppKit/AppKit.h>
#import <Metal/Metal.h>
#import <os/lock.h>

#include <math.h>
#include <stdatomic.h>
#include <stdint.h>
#include <string.h>

typedef struct {
    uint64_t instance;
    uint32_t width, height, effect;
    float strength;
    float primary[4], secondary[4];
} FFMaterialKey;

typedef struct {
    float primary[4], secondary[4];
    uint32_t width, height, stride, effect;
    float time, strength;
    float padding[2];
} FFMaterialUniforms;

_Static_assert(sizeof(FFMaterialUniforms) == 64, "MSL material uniform layout");
_Static_assert(sizeof(FFMaterialKey) == 56, "material key has no implicit padding");

@interface FFMaterialEntry : NSObject {
@public
    FFMaterialKey key;
    uint64_t stamp;
    int64_t frame;
    BOOL pending;
    BOOL failed;
    CGImageRef image;
}
@end

@implementation FFMaterialEntry
- (void)dealloc {
    if (image) CGImageRelease(image);
}
@end

typedef enum {
    FFMetalUninitialized,
    FFMetalLoading,
    FFMetalReady,
    FFMetalUnavailable,
} FFMetalState;

enum FFDrawStatus {
    FFDrawUnavailable = 0,
    FFDrawPending = 1,
    FFDrawDrawing = 2,
    FFDrawReady = 3,
};

static _Atomic FFMetalState engineState;
static _Atomic uint64_t redrawEpoch;

// The engine lock protects material entries. It is never held while encoding,
// running Metal, or painting a CoreGraphics context.
static os_unfair_lock materialsLock = OS_UNFAIR_LOCK_INIT;
static NSMutableArray<FFMaterialEntry *> *materials;
static uint64_t cacheStamp;
static NSUInteger cacheBytes;
static NSUInteger inFlight;
static id<MTLDevice> metalDevice;
static id<MTLCommandQueue> metalCommands;
static id<MTLComputePipelineState> metalPipeline;
static CGColorSpaceRef colorSpace;

static const NSUInteger maxEntries = 64;
static const NSUInteger maxCachedBytes = 28 * 1024 * 1024;
static const NSUInteger maxInFlight = 6;
static const double timeStepsPerSecond = 1000.0;

// A provider keeps its Metal buffer alive for as long as CoreGraphics needs
// its bytes. Only the provider's release callback may recycle that buffer.
static os_unfair_lock buffersLock = OS_UNFAIR_LOCK_INIT;
static NSMutableArray<id<MTLBuffer>> *idleBuffers;
static NSUInteger idleBytes;
static const NSUInteger maxIdleBytes = 8 * 1024 * 1024;

static dispatch_queue_t work_queue(void) {
    return dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0);
}

static void start_engine(const uint8_t *source, size_t size) {
    FFMetalState expected = FFMetalUninitialized;
    if (!atomic_compare_exchange_strong(&engineState, &expected, FFMetalLoading)) return;

    dispatch_async(work_queue(), ^{
        @autoreleasepool {
            id<MTLDevice> device = MTLCreateSystemDefaultDevice();
            NSString *code = [[NSString alloc] initWithBytes:source length:size
                                                    encoding:NSUTF8StringEncoding];
            NSError *error = nil;
            id<MTLLibrary> library = device && code
                ? [device newLibraryWithSource:code options:nil error:&error] : nil;
            id<MTLFunction> function = [library newFunctionWithName:@"ff_material"];
            id<MTLComputePipelineState> pipeline = function
                ? [device newComputePipelineStateWithFunction:function error:&error] : nil;
            id<MTLCommandQueue> commands = [device newCommandQueue];
            CGColorSpaceRef srgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
            if (pipeline && commands && srgb) {
                // The ready state publishes these immutable process-wide resources.
                metalDevice = device;
                metalPipeline = pipeline;
                metalCommands = commands;
                colorSpace = srgb;
                atomic_store(&engineState, FFMetalReady);
            } else {
                if (srgb) CGColorSpaceRelease(srgb);
                if (error) NSLog(@"FFCrate material shader initialization failed: %@", error.localizedDescription);
                atomic_store(&engineState, FFMetalUnavailable);
            }
            atomic_fetch_add(&redrawEpoch, 1);
        }
    });
}

static size_t pixel_stride(FFMaterialKey key) {
    return (((size_t)key.width * 4) + 63) & ~(size_t)63;
}

static size_t material_cost(FFMaterialKey key) {
    // Reserve for the displayed frame and the next frame being produced.
    return pixel_stride(key) * key.height * 2;
}

static FFMaterialEntry *acquire_entry(FFMaterialKey key) {
    if (!materials) materials = [NSMutableArray new];
    for (FFMaterialEntry *entry in materials) {
        if (memcmp(&entry->key, &key, sizeof key) == 0) return entry;
    }

    size_t cost = material_cost(key);
    while (materials.count >= maxEntries || cacheBytes + cost > maxCachedBytes) {
        FFMaterialEntry *oldest = nil;
        for (FFMaterialEntry *entry in materials) {
            if (!entry->pending && (!oldest || entry->stamp < oldest->stamp)) oldest = entry;
        }
        if (!oldest) return nil;
        cacheBytes -= material_cost(oldest->key);
        [materials removeObjectIdenticalTo:oldest];
    }

    FFMaterialEntry *entry = [FFMaterialEntry new];
    entry->key = key;
    entry->frame = INT64_MIN;
    [materials addObject:entry];
    cacheBytes += cost;
    return entry;
}

static id<MTLBuffer> take_buffer(NSUInteger bytes) {
    id<MTLBuffer> buffer = nil;
    os_unfair_lock_lock(&buffersLock);
    for (NSUInteger i = 0; i < idleBuffers.count; ++i) {
        if (idleBuffers[i].length == bytes) {
            buffer = idleBuffers[i];
            [idleBuffers removeObjectAtIndex:i];
            idleBytes -= bytes;
            break;
        }
    }
    os_unfair_lock_unlock(&buffersLock);
    return buffer ?: [metalDevice newBufferWithLength:bytes options:MTLResourceStorageModeShared];
}

static void release_provider_buffer(void *info, const void *data, size_t bytes) {
    (void)data;
    @autoreleasepool {
        id<MTLBuffer> buffer = (__bridge_transfer id<MTLBuffer>)info;
        os_unfair_lock_lock(&buffersLock);
        if (idleBuffers.count < 16 && idleBytes + bytes <= maxIdleBytes) {
            if (!idleBuffers) idleBuffers = [NSMutableArray new];
            [idleBuffers addObject:buffer];
            idleBytes += bytes;
        }
        os_unfair_lock_unlock(&buffersLock);
    }
}

static CGImageRef frame_image(id<MTLBuffer> buffer, FFMaterialKey key, size_t stride) {
    size_t bytes = stride * key.height;
    void *retainedBuffer = (__bridge_retained void *)buffer;
    CGDataProviderRef provider =
        CGDataProviderCreateWithData(retainedBuffer, buffer.contents, bytes, release_provider_buffer);
    if (!provider) {
        release_provider_buffer(retainedBuffer, buffer.contents, bytes);
        return NULL;
    }
    CGImageRef image = CGImageCreate(key.width, key.height, 8, 32, stride, colorSpace,
        kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst,
        provider, NULL, true, kCGRenderingIntentDefault);
    CGDataProviderRelease(provider);
    return image;
}

static void publish_frame(FFMaterialEntry *entry, CGImageRef image) {
    os_unfair_lock_lock(&materialsLock);
    CGImageRef old = entry->image;
    if (image) entry->image = image;
    entry->failed = !image;
    entry->pending = NO;
    --inFlight;
    os_unfair_lock_unlock(&materialsLock);

    if (image && old) CGImageRelease(old);
    atomic_fetch_add(&redrawEpoch, 1);
}

static void produce_frame(FFMaterialEntry *entry, int64_t frame) {
    dispatch_async(work_queue(), ^{
        @autoreleasepool {
            FFMaterialKey key = entry->key;
            size_t stride = pixel_stride(key);
            id<MTLBuffer> result = take_buffer(stride * key.height);
            id<MTLCommandBuffer> commands = [metalCommands commandBuffer];
            id<MTLComputeCommandEncoder> encoder = [commands computeCommandEncoder];
            if (!result || !encoder) {
                [encoder endEncoding];
                publish_frame(entry, NULL);
                return;
            }

            FFMaterialUniforms uniforms = {
                .width = key.width,
                .height = key.height,
                .stride = (uint32_t)(stride / 4),
                .effect = key.effect,
                .time = (float)((double)frame / timeStepsPerSecond),
                .strength = key.strength,
            };
            memcpy(uniforms.primary, key.primary, sizeof key.primary);
            memcpy(uniforms.secondary, key.secondary, sizeof key.secondary);
            [encoder setComputePipelineState:metalPipeline];
            [encoder setBuffer:result offset:0 atIndex:0];
            [encoder setBytes:&uniforms length:sizeof uniforms atIndex:1];
            NSUInteger groupWidth = metalPipeline.threadExecutionWidth;
            NSUInteger groupHeight = MAX(1, MIN(8, metalPipeline.maxTotalThreadsPerThreadgroup / groupWidth));
            MTLSize group = MTLSizeMake(groupWidth, groupHeight, 1);
            // An explicit bounds check in the kernel keeps the encoder usable on
            // Macs that require uniform threadgroups at the edge of the image.
            MTLSize grid = MTLSizeMake((key.width + group.width - 1) / group.width,
                (key.height + group.height - 1) / group.height, 1);
            [encoder dispatchThreadgroups:grid threadsPerThreadgroup:group];
            [encoder endEncoding];
            [commands addCompletedHandler:^(id<MTLCommandBuffer> completed) {
                @autoreleasepool {
                    CGImageRef image = completed.status == MTLCommandBufferStatusCompleted
                        ? frame_image(result, key, stride) : NULL;
                    publish_frame(entry, image);
                }
            }];
            [commands commit];
        }
    });
}

static float component(float value, float maximum) {
    if (!isfinite(value) || value <= 0) return 0;
    return fminf(value, maximum);
}

static FFMaterialKey material_key(CGContextRef context, CGRect rect, uint32_t effect,
                                  const float *primary, const float *secondary, float strength, uint64_t instance) {
    CGFloat width = rect.size.width, height = rect.size.height;
    CGAffineTransform transform = CGContextGetCTM(context);
    // Large animated backgrounds are sampled at a bounded resolution. Compact
    // control surfaces retain backing scale so their narrow highlights stay sharp.
    CGFloat scale = effect >= 2 ? 1.0 : fmax(1.0, fmin(2.0, hypot(transform.a, transform.b)));
    scale = fmin(scale, 960.0 / fmax(width, height));
    scale = fmin(scale, sqrt(500000.0 / (width * height)));
    FFMaterialKey key = {
        .instance = instance,
        .width = (uint32_t)fmax(8.0, ceil(width * scale / 8.0) * 8.0),
        .height = (uint32_t)fmax(8.0, ceil(height * scale / 8.0) * 8.0),
        .effect = effect,
        .strength = component(strength, 2.0f),
    };
    for (NSUInteger i = 0; i < 4; ++i) {
        key.primary[i] = component(primary[i], 1.0f);
        key.secondary[i] = component(secondary[i], 1.0f);
    }
    return key;
}

uint8_t ffcrate_shader_draw_cg(void *rawContext, const float *bounds, float cornerRadius,
                            uint32_t effect, const float *primary, const float *secondary,
                            float strength, uint64_t instance, float time, float opacity,
                            const uint8_t *source, size_t sourceSize) {
    NSGraphicsContext *appKit = NSThread.isMainThread ? NSGraphicsContext.currentContext : nil;
    CGContextRef context = rawContext ?: appKit.CGContext;
    if (!context || !isfinite(bounds[0]) || !isfinite(bounds[1]) ||
        !isfinite(bounds[2]) || !isfinite(bounds[3]) || bounds[2] <= 0 || bounds[3] <= 0) {
        return FFDrawUnavailable;
    }
    CGRect rect = CGRectMake(bounds[0], bounds[1], bounds[2], bounds[3]);
    opacity = component(opacity, 1.0f);
    if (opacity == 0 || !CGRectIntersectsRect(CGContextGetClipBoundingBox(context), rect)) return FFDrawReady;

    FFMetalState state = atomic_load(&engineState);
    if (state == FFMetalUninitialized) start_engine(source, sourceSize);
    if (state == FFMetalUnavailable) return FFDrawUnavailable;
    if (state != FFMetalReady) return FFDrawPending;

    FFMaterialKey key = material_key(context, rect, effect, primary, secondary, strength, instance);
    // Time is already multiplied by playback speed. Keep millisecond precision
    // so a slower material can still change on every display tick.
    double boundedTime = isfinite(time) ? fmax(-1e7, fmin(time, 1e7)) : 0;
    int64_t frame = (int64_t)round(boundedTime * timeStepsPerSecond);

    os_unfair_lock_lock(&materialsLock);
    FFMaterialEntry *entry = acquire_entry(key);
    if (!entry || entry->failed) {
        os_unfair_lock_unlock(&materialsLock);
        return entry ? FFDrawUnavailable : FFDrawPending;
    }
    entry->stamp = ++cacheStamp;
    CGImageRef image = entry->image ? CGImageRetain(entry->image) : NULL;
    BOOL exact = image && !entry->pending && entry->frame == frame;
    BOOL submit = !entry->pending && entry->frame != frame && inFlight < maxInFlight;
    if (submit) {
        entry->pending = YES;
        entry->frame = frame;
        ++inFlight;
    }
    os_unfair_lock_unlock(&materialsLock);
    if (submit) produce_frame(entry, frame);
    if (!image) return FFDrawPending;

    CGContextSaveGState(context);
    CGFloat radius = component(cornerRadius, (float)(fmin(rect.size.width, rect.size.height) / 2.0));
    if (radius > 0) {
        CGPathRef clip = CGPathCreateWithRoundedRect(rect, radius, radius, NULL);
        CGContextAddPath(context, clip);
        CGContextClip(context);
        CGPathRelease(clip);
    }
    CGContextSetInterpolationQuality(context, kCGInterpolationLow);
    if (!rawContext) {
        // AppKit may defer drawing to a layer in a differently oriented
        // context. An explicit bitmap target already has its paint transform.
        NSImage *tile = [[NSImage alloc] initWithCGImage:image size:rect.size];
        [tile drawInRect:rect fromRect:NSZeroRect operation:NSCompositingOperationSourceOver
                fraction:opacity respectFlipped:YES hints:nil];
    } else {
        CGContextSetAlpha(context, opacity);
        CGAffineTransform transform = CGContextGetCTM(context);
        if (transform.a * transform.d - transform.b * transform.c < 0) {
            CGContextTranslateCTM(context, 0, 2.0 * rect.origin.y + rect.size.height);
            CGContextScaleCTM(context, 1.0, -1.0);
        }
        CGContextDrawImage(context, rect, image);
    }
    CGContextRestoreGState(context);
    CGImageRelease(image);
    return exact ? FFDrawReady : FFDrawDrawing;
}

uint64_t ffcrate_shader_redraw_epoch(void) {
    return atomic_load(&redrawEpoch);
}

