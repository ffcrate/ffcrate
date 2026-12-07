#import <AppKit/AppKit.h>
#include <stdbool.h>

bool ffcrate_icon_render(const uint8_t *input, size_t length, uint8_t *output, size_t side) {
    @autoreleasepool {
        NSImage *image = [[NSImage alloc] initWithData:[NSData dataWithBytes:input length:length]];
        NSSize size = image.size;
        if (!image || size.width < 0.001 || size.height < 0.001 || !isfinite(size.width) || !isfinite(size.height)) return false;
        CGColorSpaceRef colors = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef raster = CGBitmapContextCreate(output,side,side,8,side*4,colors,
            kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big);
        CGColorSpaceRelease(colors);
        if (!raster) return false;
        CGFloat scale = (side * 0.92) / MAX(size.width,size.height);
        NSRect target = NSMakeRect((side-size.width*scale)/2,(side-size.height*scale)/2,size.width*scale,size.height*scale);
        [NSGraphicsContext saveGraphicsState];
        CGContextTranslateCTM(raster, 0, side);
        CGContextScaleCTM(raster, 1, -1);
        NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithCGContext:raster flipped:YES];
        [image drawInRect:target fromRect:NSZeroRect operation:NSCompositingOperationSourceOver fraction:1
            respectFlipped:YES hints:@{NSImageHintInterpolation:@(NSImageInterpolationHigh)}];
        [NSGraphicsContext restoreGraphicsState];
        CGContextRelease(raster);
        for (size_t i = 0; i < side * side * 4; i += 4) {
            unsigned a = output[i+3];
            if (!a) continue;
            for (size_t c = 0; c < 3; c++) output[i+c] = MIN(255,(output[i+c]*255 + a/2)/a);
        }
        return true;
    }
}
