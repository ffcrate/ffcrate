#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

static NSString *FFClipReadText(id value) {
    if ([value isKindOfClass:NSString.class]) return value;
    if ([value isKindOfClass:NSData.class]) return [[NSString alloc] initWithData:value encoding:NSUTF8StringEncoding];
    return nil;
}

static void FFClipboard(NSArray<NSString *> *args, FFSystemReply reply) {
    NSString *htmlType = @"public.html", *textType = @"public.utf8-plain-text";
    NSString *pngType = @"public.png", *jpegType = @"public.jpeg", *tiffType = @"public.tiff";
#if TARGET_OS_OSX
    NSPasteboard *board = NSPasteboard.generalPasteboard;
#else
    UIPasteboard *board = UIPasteboard.generalPasteboard;
#endif
    if ([FFField(args, 1) isEqual:@"read"]) {
        NSString *text, *html;
#if TARGET_OS_OSX
        text = [board stringForType:NSPasteboardTypeString];
        html = [board stringForType:NSPasteboardTypeHTML] ?: FFClipReadText([board dataForType:NSPasteboardTypeHTML]);
#else
        text = board.string;
        html = FFClipReadText([board valueForPasteboardType:htmlType]);
#endif
        if (html.length) { reply(@"ready", @[@"html", html, text ?: @""]); return; }
        NSArray<NSString *> *types = @[pngType, jpegType, tiffType];
        NSArray<NSString *> *mimes = @[@"image/png", @"image/jpeg", @"image/tiff"];
        for (NSUInteger i = 0; i < types.count; ++i) {
#if TARGET_OS_OSX
            NSData *data = [board dataForType:types[i]];
#else
            NSData *data = [board dataForPasteboardType:types[i]];
#endif
            if (!data.length) continue;
            NSURL *file = FFSystemFile(@[@"png", @"jpg", @"tiff"][i]);
            if (data.length > 64 * 1024 * 1024 || ![data writeToURL:file options:NSDataWritingAtomic error:nil]) {
                FFFailed(reply, @"Could not copy the clipboard image"); return;
            }
            reply(@"ready", @[@"image", file.lastPathComponent, mimes[i], file.path]); return;
        }
        if (text) reply(@"ready", @[@"text", text]); else FFReady(reply);
        return;
    }
    if (![FFField(args, 1) isEqual:@"write"]) { FFFailed(reply, @"Unknown clipboard operation"); return; }
    NSString *kind = FFField(args, 2);
    NSMutableDictionary<NSString *, id> *values = [NSMutableDictionary new];
    if ([kind isEqual:@"text"]) values[textType] = FFField(args, 3);
    else if ([kind isEqual:@"html"]) {
        values[htmlType] = [FFField(args, 3) dataUsingEncoding:NSUTF8StringEncoding];
        values[textType] = FFField(args, 4);
    } else if ([kind isEqual:@"image"]) {
        NSURL *file = FFMediaURL(FFField(args, 5));
        NSString *mime = FFField(args, 4);
        NSString *format = [mime isEqual:@"image/png"] ? pngType : [mime isEqual:@"image/jpeg"] ? jpegType
            : [mime isEqual:@"image/tiff"] ? tiffType : nil;
        NSNumber *size;
        if (!format || !file.isFileURL || ![file getResourceValue:&size forKey:NSURLFileSizeKey error:nil]
            || size.unsignedLongLongValue > 64 * 1024 * 1024) { FFFailed(reply, @"Invalid clipboard image"); return; }
        NSData *bytes = [NSData dataWithContentsOfURL:file];
        if (!bytes.length) { FFFailed(reply, @"Could not read the clipboard image"); return; }
        values[format] = bytes;
    } else { FFFailed(reply, @"Unknown clipboard format"); return; }
#if TARGET_OS_OSX
    NSPasteboardItem *item = [NSPasteboardItem new];
    for (NSString *type in values) {
        if ([values[type] isKindOfClass:NSString.class]) [item setString:values[type] forType:type];
        else [item setData:values[type] forType:type];
    }
    [board clearContents];
    if (![board writeObjects:@[item]]) { FFFailed(reply, @"Could not write clipboard content"); return; }
#else
    board.items = @[values];
#endif
    FFReady(reply);
}
