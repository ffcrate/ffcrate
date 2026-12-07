#import <Foundation/Foundation.h>
#import <Photos/Photos.h>
#include <math.h>
#include <stdbool.h>

typedef struct { const uint8_t *ptr; size_t len; } FFBytes;
typedef struct {
    FFBytes id, name;
    uint8_t kind;
    size_t width, height;
    double duration, created;
} FFPhoto;

static FFBytes bytes(NSData *data) {
    return (FFBytes){data.bytes, data.length};
}

static NSString *string(FFBytes value) {
    return value.len ? [[NSString alloc] initWithBytes:value.ptr length:value.len encoding:NSUTF8StringEncoding] : @"";
}

static bool readable(void) {
    PHAuthorizationStatus status = [PHPhotoLibrary authorizationStatusForAccessLevel:PHAccessLevelReadWrite];
    return status == PHAuthorizationStatusAuthorized || status == PHAuthorizationStatusLimited;
}

uint8_t ff_photos_permission(bool addOnly) {
    return (uint8_t)[PHPhotoLibrary authorizationStatusForAccessLevel:addOnly ? PHAccessLevelAddOnly : PHAccessLevelReadWrite];
}

void ff_photos_authorize(bool addOnly, void *context, void (*result)(void *, uint8_t)) {
    [PHPhotoLibrary requestAuthorizationForAccessLevel:addOnly ? PHAccessLevelAddOnly : PHAccessLevelReadWrite handler:^(PHAuthorizationStatus status) {
        result(context, (uint8_t)status);
    }];
}

int32_t ff_photos_list(FFBytes albumID, uint8_t kind, size_t offset, size_t limit,
    void *context, void (*visit)(void *, FFPhoto), bool *more) {
    @autoreleasepool {
        if (!readable()) return -1;
        PHFetchOptions *options = [PHFetchOptions new];
        options.sortDescriptors = @[[NSSortDescriptor sortDescriptorWithKey:@"creationDate" ascending:NO]];
        options.predicate = kind ? [NSPredicate predicateWithFormat:@"mediaType == %d", (int)kind]
            : [NSPredicate predicateWithFormat:@"mediaType == %d OR mediaType == %d", (int)PHAssetMediaTypeImage, (int)PHAssetMediaTypeVideo];
        PHFetchResult<PHAsset *> *assets;
        if (albumID.len) {
            PHAssetCollection *album = [PHAssetCollection fetchAssetCollectionsWithLocalIdentifiers:@[string(albumID)] options:nil].firstObject;
            if (!album) return -2;
            assets = [PHAsset fetchAssetsInAssetCollection:album options:options];
        } else {
            assets = [PHAsset fetchAssetsWithOptions:options];
        }
        NSUInteger start = MIN(offset, assets.count);
        NSUInteger count = MIN(limit, assets.count - start);
        for (NSUInteger index = start; index < start + count; ++index) {
            @autoreleasepool {
                PHAsset *asset = assets[index];
                PHAssetResource *resource = [PHAssetResource assetResourcesForAsset:asset].firstObject;
                NSData *identifier = [asset.localIdentifier dataUsingEncoding:NSUTF8StringEncoding];
                NSData *name = [resource.originalFilename dataUsingEncoding:NSUTF8StringEncoding];
                visit(context, (FFPhoto){
                    bytes(identifier), bytes(name), (uint8_t)asset.mediaType, asset.pixelWidth, asset.pixelHeight,
                    asset.duration, asset.creationDate ? asset.creationDate.timeIntervalSince1970 : NAN
                });
            }
        }
        *more = start + count < assets.count;
        return 0;
    }
}

int32_t ff_photos_albums(void *context, void (*visit)(void *, FFBytes, FFBytes, size_t)) {
    @autoreleasepool {
        if (!readable()) return -1;
        PHFetchResult<PHAssetCollection *> *albums = [PHAssetCollection fetchAssetCollectionsWithType:PHAssetCollectionTypeAlbum
            subtype:PHAssetCollectionSubtypeAny options:nil];
        for (NSUInteger index = 0; index < albums.count; ++index) {
            @autoreleasepool {
                PHAssetCollection *album = albums[index];
                NSData *identifier = [album.localIdentifier dataUsingEncoding:NSUTF8StringEncoding];
                NSData *name = [album.localizedTitle dataUsingEncoding:NSUTF8StringEncoding];
                NSUInteger count = album.estimatedAssetCount;
                visit(context, bytes(identifier), bytes(name), count == NSNotFound ? SIZE_MAX : count);
            }
        }
        return 0;
    }
}

void ff_photos_add(FFBytes path, uint8_t kind, void *context, void (*result)(void *, int32_t, FFBytes)) {
    @autoreleasepool {
        NSString *file = string(path);
        if (!file.length || ![NSFileManager.defaultManager isReadableFileAtPath:file]) {
            result(context, -2, (FFBytes){0});
            return;
        }
        NSURL *url = [NSURL fileURLWithPath:file];
        __block NSString *identifier = nil;
        [PHPhotoLibrary.sharedPhotoLibrary performChanges:^{
            PHAssetChangeRequest *request = kind == 2
                ? [PHAssetChangeRequest creationRequestForAssetFromVideoAtFileURL:url]
                : [PHAssetChangeRequest creationRequestForAssetFromImageAtFileURL:url];
            identifier = request.placeholderForCreatedAsset.localIdentifier;
        } completionHandler:^(BOOL success, NSError *error) {
            NSData *value = [identifier dataUsingEncoding:NSUTF8StringEncoding];
            result(context, success && identifier ? 0 : (int32_t)(error ? error.code : -2), bytes(value));
        }];
    }
}

int32_t ff_photos_export(FFBytes id, FFBytes path, uint64_t limit, bool network) {
    @autoreleasepool {
        if (!readable()) return -1;
        PHAsset *asset = [PHAsset fetchAssetsWithLocalIdentifiers:@[string(id)] options:nil].firstObject;
        if (!asset) return -2;
        PHAssetResourceType type = asset.mediaType == PHAssetMediaTypeVideo ? PHAssetResourceTypeVideo : PHAssetResourceTypePhoto;
        PHAssetResource *resource = nil;
        for (PHAssetResource *candidate in [PHAssetResource assetResourcesForAsset:asset]) {
            if (candidate.type == type) { resource = candidate; break; }
        }
        if (!resource) return -2;
        FILE *file = fopen(string(path).fileSystemRepresentation, "wb");
        if (!file) return -4;
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        PHAssetResourceRequestOptions *options = [PHAssetResourceRequestOptions new];
        options.networkAccessAllowed = network;
        __block uint64_t received = 0;
        __block int32_t status = 0;
        [PHAssetResourceManager.defaultManager requestDataForAssetResource:resource options:options dataReceivedHandler:^(NSData *chunk) {
            if (status) return;
            if (chunk.length > limit - received) { status = -3; return; }
            if (fwrite(chunk.bytes, 1, chunk.length, file) != chunk.length) { status = -4; return; }
            received += chunk.length;
        } completionHandler:^(NSError *error) {
            if (error && !status) status = (int32_t)error.code;
            dispatch_semaphore_signal(done);
        }];
        dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
        if (fclose(file) && !status) status = -4;
        return status;
    }
}
