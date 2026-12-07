#pragma once
#include <CoreGraphics/CoreGraphics.h>
#include <math.h>

typedef struct { float offset; FFColor color; } FFGradientStop;

static inline bool ff_draw_gradient(CGContextRef context, FFRect rect, float radius,
                                    FFPoint start, FFPoint end, const FFGradientStop *stops,
                                    size_t count, float opacity) {
    if (!context || rect.width <= 0 || rect.height <= 0 || opacity <= 0) return true;
    const float x = end.x - start.x, y = end.y - start.y;
    if (count < 2 || count > 128 || x * x + y * y < 1.1921e-7f) return false;
    CGFloat components[128 * 4], locations[128];
    for (size_t i = 0; i < count; ++i) {
        const FFColor tint = stops[i].color;
        components[i * 4] = tint.r / 255.0;
        components[i * 4 + 1] = tint.g / 255.0;
        components[i * 4 + 2] = tint.b / 255.0;
        components[i * 4 + 3] = tint.a / 255.0;
        locations[i] = stops[i].offset;
    }
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    if (!space) return false;
    CGGradientRef gradient = CGGradientCreateWithColorComponents(space, components, locations, count);
    CGColorSpaceRelease(space);
    if (!gradient) return false;
    const CGRect bounds = CGRectMake(rect.x, rect.y, rect.width, rect.height);
    CGContextSaveGState(context);
    if (radius > 0) {
        const CGFloat corner = fmin(radius, fmin(rect.width, rect.height) / 2.0);
        CGPathRef path = CGPathCreateWithRoundedRect(bounds, corner, corner, NULL);
        CGContextAddPath(context, path);
        CGContextClip(context);
        CGPathRelease(path);
    } else {
        CGContextClipToRect(context, bounds);
    }
    CGContextSetAlpha(context, opacity);
    CGContextTranslateCTM(context, rect.x, rect.y);
    CGContextScaleCTM(context, rect.width, rect.height);
    CGContextDrawLinearGradient(context, gradient, CGPointMake(start.x, start.y),
        CGPointMake(end.x, end.y), kCGGradientDrawsBeforeStartLocation | kCGGradientDrawsAfterEndLocation);
    CGContextRestoreGState(context);
    CGGradientRelease(gradient);
    return true;
}
