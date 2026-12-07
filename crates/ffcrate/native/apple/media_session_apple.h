#import <MediaPlayer/MediaPlayer.h>

static FFSystemPlayer *ffSystemMediaOwner;
static NSArray *ffMediaTargets;
static NSDictionary *ffMediaMetadata;
static id ffMediaObserver;

static void FFMediaNowPlaying(FFSystemPlayer *entry) {
    if (ffSystemMediaOwner != entry) return;
    NSMutableDictionary *info = [ffMediaMetadata mutableCopy];
    double time = CMTimeGetSeconds(entry.player.currentTime), duration = CMTimeGetSeconds(entry.player.currentItem.duration);
    if (isfinite(time)) info[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(time);
    if (isfinite(duration)) info[MPMediaItemPropertyPlaybackDuration] = @(duration);
    info[MPNowPlayingInfoPropertyPlaybackRate] = @(entry.player.rate);
    MPNowPlayingInfoCenter.defaultCenter.nowPlayingInfo = info;
}

static void FFMediaClear(FFSystemPlayer *entry) {
    if (!entry || ffSystemMediaOwner != entry) return;
    if (ffMediaObserver) [entry.player removeTimeObserver:ffMediaObserver];
    ffMediaObserver = nil;
    for (NSArray *binding in ffMediaTargets) [binding[0] removeTarget:binding[1]];
    ffMediaTargets = nil;
    ffSystemMediaOwner = nil;
    ffMediaMetadata = nil;
    MPNowPlayingInfoCenter.defaultCenter.nowPlayingInfo = nil;
}

static void FFMediaSession(FFSystemPlayer *entry, NSArray<NSString *> *args, FFSystemReply reply) {
    if (![FFField(args, 3) isEqual:@"1"]) { FFMediaClear(entry); FFReady(reply); return; }
#if !TARGET_OS_OSX
    NSError *error;
    if (![AVAudioSession.sharedInstance setCategory:AVAudioSessionCategoryPlayback error:&error]
        || ![AVAudioSession.sharedInstance setActive:YES error:&error]) { FFFailed(reply, error.localizedDescription); return; }
#endif
    FFMediaClear(ffSystemMediaOwner);
    ffSystemMediaOwner = entry;
    ffMediaMetadata = @{MPMediaItemPropertyTitle:FFField(args, 4), MPMediaItemPropertyArtist:FFField(args, 5),
        MPMediaItemPropertyAlbumTitle:FFField(args, 6)};
    MPRemoteCommandCenter *center = MPRemoteCommandCenter.sharedCommandCenter;
    __weak FFSystemPlayer *weak = entry;
    id play = [center.playCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
        dispatch_async(dispatch_get_main_queue(), ^{
            FFSystemPlayer *target = weak;
            if (!target || ffSystemMediaOwner != target) return;
            if (target.ended) [target.player seekToTime:kCMTimeZero];
            target.wantsPlay = YES; target.ended = NO;
            [target.player playImmediatelyAtRate:target.rate]; FFMediaNowPlaying(target);
        });
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    id pause = [center.pauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
        dispatch_async(dispatch_get_main_queue(), ^{
            FFSystemPlayer *target = weak;
            if (!target || ffSystemMediaOwner != target) return;
            target.wantsPlay = NO;
            [target.player pause]; FFMediaNowPlaying(target);
        });
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    id seek = [center.changePlaybackPositionCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
        double to = ((MPChangePlaybackPositionCommandEvent *)event).positionTime;
        dispatch_async(dispatch_get_main_queue(), ^{
            FFSystemPlayer *target = weak;
            if (target && ffSystemMediaOwner == target && isfinite(to)) [target.player seekToTime:CMTimeMakeWithSeconds(MAX(0, to), 1000)];
        });
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    ffMediaTargets = @[@[center.playCommand, play], @[center.pauseCommand, pause], @[center.changePlaybackPositionCommand, seek]];
    ffMediaObserver = [entry.player addPeriodicTimeObserverForInterval:CMTimeMake(1, 1) queue:dispatch_get_main_queue()
        usingBlock:^(CMTime time) { FFMediaNowPlaying(weak); }];
    FFMediaNowPlaying(entry);
    FFReady(reply);
}

static void FFPictureInPicture(FFSystemPlayer *entry, BOOL enabled, FFSystemReply reply) {
    if (!enabled) { [entry.pip stopPictureInPicture]; FFReady(reply); return; }
    if (!entry.videoLayer || !AVPictureInPictureController.isPictureInPictureSupported) {
        FFUnavailable(reply, @"Picture in picture for this surface"); return;
    }
    if (!entry.pip) entry.pip = [[AVPictureInPictureController alloc] initWithPlayerLayer:entry.videoLayer];
    if (!entry.pip.pictureInPicturePossible) { FFUnavailable(reply, @"Picture in picture while the video is not visible or ready"); return; }
    [entry.pip startPictureInPicture];
    FFReady(reply);
}

static void FFSubtitleLanguage(FFSystemPlayer *entry, NSString *language, FFSystemReply reply) {
    AVPlayerItem *item = entry.player.currentItem;
    AVMediaSelectionGroup *group = [item.asset mediaSelectionGroupForMediaCharacteristic:AVMediaCharacteristicLegible];
    if (!group) { FFUnavailable(reply, @"Embedded subtitles for this video"); return; }
    AVMediaSelectionOption *chosen;
    if (language.length) {
        NSArray *matches = [AVMediaSelectionGroup mediaSelectionOptionsFromArray:group.options
            withLocale:[NSLocale localeWithLocaleIdentifier:language]];
        chosen = matches.firstObject;
        if (!chosen) { FFUnavailable(reply, @"Requested subtitle language"); return; }
    }
    [item selectMediaOption:chosen inMediaSelectionGroup:group];
    FFReady(reply);
}
