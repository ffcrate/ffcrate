#pragma once
#include <CoreGraphics/CoreGraphics.h>
#include <limits.h>
#include <stdint.h>

static CGImageRef ff_raster_image(const uint8_t *rgba, size_t length, uint32_t width, uint32_t height) {
    if (!rgba || !width || !height || length > LONG_MAX) return NULL;
    CFDataRef data = CFDataCreate(kCFAllocatorDefault, rgba, (CFIndex)length);
    if (!data) return NULL;
    CGDataProviderRef provider = CGDataProviderCreateWithCFData(data);
    CGColorSpaceRef colors = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image = NULL;
    if (provider && colors) {
        image = CGImageCreate(width, height, 8, 32, (size_t)width * 4, colors,
            kCGBitmapByteOrder32Big | kCGImageAlphaLast, provider, NULL, true, kCGRenderingIntentDefault);
    }
    if (colors) CGColorSpaceRelease(colors);
    if (provider) CGDataProviderRelease(provider);
    CFRelease(data);
    return image;
}
