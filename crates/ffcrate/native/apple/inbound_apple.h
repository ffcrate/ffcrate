#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

extern bool ffcrate_open_apple_documents(const uint8_t *, size_t);

const char *ff_apple_share_group_path(void) {
    static char *path;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        NSString *group = NSBundle.mainBundle.infoDictionary[@"FFCrateShareAppGroup"];
        if (![group isKindOfClass:NSString.class] || !group.length) return;
        NSURL *directory = [NSFileManager.defaultManager containerURLForSecurityApplicationGroupIdentifier:group];
        if (directory.fileSystemRepresentation) path = strdup(directory.fileSystemRepresentation);
    });
    return path;
}

void ff_open_apple_documents(NSArray<NSURL *> *urls, void (^completed)(BOOL)) {
    NSString *bundle = NSBundle.mainBundle.bundleIdentifier;
    if (!bundle.length || !urls.count || urls.count > 16) { completed(NO); return; }
    NSArray<NSURL *> *files = [urls copy];
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        NSMutableString *packet = [NSMutableString stringWithString:bundle];
        NSMutableArray<NSURL *> *scoped = [NSMutableArray new];
        static const char digits[] = "0123456789abcdef";
        BOOL valid = YES;
        for (NSURL *file in files) {
            if (!file.isFileURL || !file.path.length) { valid = NO; break; }
            if ([file startAccessingSecurityScopedResource]) [scoped addObject:file];
            NSString *name = file.lastPathComponent;
            UTType *type = [UTType typeWithFilenameExtension:file.pathExtension];
            for (NSString *field in @[name, type.preferredMIMEType ?: @"application/octet-stream", file.path]) {
                [packet appendString:@"\t"];
                NSData *encoded = [field dataUsingEncoding:NSUTF8StringEncoding];
                const uint8_t *bytes = encoded.bytes;
                for (NSUInteger i = 0; i < encoded.length; ++i) [packet appendFormat:@"%c%c", digits[bytes[i] >> 4], digits[bytes[i] & 15]];
            }
        }
        NSData *bytes = [packet dataUsingEncoding:NSASCIIStringEncoding];
        BOOL accepted = valid && ffcrate_open_apple_documents(bytes.bytes, bytes.length);
        for (NSURL *file in scoped) [file stopAccessingSecurityScopedResource];
        dispatch_async(dispatch_get_main_queue(), ^{ completed(accepted); });
    });
}
