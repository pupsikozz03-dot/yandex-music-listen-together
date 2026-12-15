#import <UIKit/UIKit.h>
#import <AVFoundation/AVFoundation.h>
#import <MediaPlayer/MediaPlayer.h>
#include <stdint.h>
#include <stdbool.h>
#include <string.h>

extern void ym_ios_on_action(int code);
extern void ym_ios_on_seek(double seconds);

static UIWindow *ym_active_window(void) {
    for (UIScene *scene in [UIApplication sharedApplication].connectedScenes) {
        if (![scene isKindOfClass:[UIWindowScene class]]) continue;
        UIWindowScene *ws = (UIWindowScene *)scene;
        for (UIWindow *w in ws.windows) {
            if (w.isKeyWindow) return w;
        }
        if (ws.windows.firstObject) return ws.windows.firstObject;
    }
    return nil;
}

void ym_ios_open_url(const char *url_c) {
    if (!url_c) return;
    NSString *str = [NSString stringWithUTF8String:url_c];
    if (!str) return;
    NSURL *url = [NSURL URLWithString:str];
    if (!url) return;
    dispatch_async(dispatch_get_main_queue(), ^{
        [[UIApplication sharedApplication] openURL:url options:@{} completionHandler:nil];
    });
}

void ym_ios_share(const char *text_c) {
    if (!text_c) return;
    NSString *text = [NSString stringWithUTF8String:text_c];
    if (!text) return;
    dispatch_async(dispatch_get_main_queue(), ^{
        UIWindow *w = ym_active_window();
        UIViewController *vc = w.rootViewController;
        while (vc.presentedViewController) {
            vc = vc.presentedViewController;
        }
        if (!vc) return;
        UIActivityViewController *avc = [[UIActivityViewController alloc] initWithActivityItems:@[text] applicationActivities:nil];
        if (avc.popoverPresentationController) {
            avc.popoverPresentationController.sourceView = vc.view;
            avc.popoverPresentationController.sourceRect = CGRectMake(vc.view.bounds.size.width / 2.0, vc.view.bounds.size.height / 2.0, 1.0, 1.0);
        }
        [vc presentViewController:avc animated:YES completion:nil];
    });
}

const char *ym_ios_hostname(void) {
    static char buf[256];
    __block NSString *name = nil;
    if ([NSThread isMainThread]) {
        name = [UIDevice currentDevice].name;
    } else {
        dispatch_sync(dispatch_get_main_queue(), ^{
            name = [UIDevice currentDevice].name;
        });
    }
    const char *utf8 = name ? [name UTF8String] : "iPhone";
    strncpy(buf, utf8 ? utf8 : "iPhone", sizeof(buf) - 1);
    buf[sizeof(buf) - 1] = '\0';
    return buf;
}

bool ym_ios_night_mode(void) {
    __block BOOL dark = YES;
    void (^check)(void) = ^{
        dark = (UIScreen.mainScreen.traitCollection.userInterfaceStyle == UIUserInterfaceStyleDark);
    };
    if ([NSThread isMainThread]) {
        check();
    } else {
        dispatch_sync(dispatch_get_main_queue(), check);
    }
    return dark;
}

float ym_ios_status_bar_height(void) {
    __block CGFloat top = 0.0;
    void (^readTop)(void) = ^{
        UIWindow *w = ym_active_window();
        if (w) {
            top = w.safeAreaInsets.top;
        }
    };
    if ([NSThread isMainThread]) {
        readTop();
    } else {
        dispatch_sync(dispatch_get_main_queue(), readTop);
    }
    return (float)top;
}

uint32_t ym_ios_output_sample_rate(void) {
    AVAudioSession *session = [AVAudioSession sharedInstance];
    [session setCategory:AVAudioSessionCategoryPlayback mode:AVAudioSessionModeDefault options:0 error:nil];
    [session setActive:YES error:nil];
    double sr = session.sampleRate;
    return sr > 0.0 ? (uint32_t)sr : 48000;
}

void ym_ios_media_init(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        AVAudioSession *session = [AVAudioSession sharedInstance];
        [session setCategory:AVAudioSessionCategoryPlayback mode:AVAudioSessionModeDefault options:0 error:nil];
        [session setActive:YES error:nil];

        MPRemoteCommandCenter *cc = [MPRemoteCommandCenter sharedCommandCenter];
        [cc.playCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
            (void)event;
            ym_ios_on_action(1);
            return MPRemoteCommandHandlerStatusSuccess;
        }];
        [cc.pauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
            (void)event;
            ym_ios_on_action(2);
            return MPRemoteCommandHandlerStatusSuccess;
        }];
        [cc.togglePlayPauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
            (void)event;
            ym_ios_on_action(3);
            return MPRemoteCommandHandlerStatusSuccess;
        }];
        [cc.nextTrackCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
            (void)event;
            ym_ios_on_action(4);
            return MPRemoteCommandHandlerStatusSuccess;
        }];
        [cc.previousTrackCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
            (void)event;
            ym_ios_on_action(5);
            return MPRemoteCommandHandlerStatusSuccess;
        }];
        [cc.changePlaybackPositionCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
            MPChangePlaybackPositionCommandEvent *pe = (MPChangePlaybackPositionCommandEvent *)event;
            ym_ios_on_seek(pe.positionTime);
            return MPRemoteCommandHandlerStatusSuccess;
        }];
    });
}

void ym_ios_media_update(
    const char *title_c,
    const char *artist_c,
    const char *album_c,
    double duration,
    double position,
    bool playing,
    const uint8_t *art_ptr,
    size_t art_len
) {
    NSString *title = title_c ? [NSString stringWithUTF8String:title_c] : @"";
    NSString *artist = artist_c ? [NSString stringWithUTF8String:artist_c] : @"";
    NSString *album = album_c ? [NSString stringWithUTF8String:album_c] : @"";
    NSData *artData = (art_ptr && art_len > 0) ? [NSData dataWithBytes:art_ptr length:art_len] : nil;

    dispatch_async(dispatch_get_main_queue(), ^{
        NSMutableDictionary *info = [NSMutableDictionary dictionary];
        if (title.length > 0) info[MPMediaItemPropertyTitle] = title;
        if (artist.length > 0) info[MPMediaItemPropertyArtist] = artist;
        if (album.length > 0) info[MPMediaItemPropertyAlbumTitle] = album;
        info[MPMediaItemPropertyPlaybackDuration] = @(duration > 0 ? duration : 0.0);
        info[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(position > 0 ? position : 0.0);
        info[MPNowPlayingInfoPropertyPlaybackRate] = playing ? @1.0 : @0.0;
        if (artData) {
            UIImage *img = [UIImage imageWithData:artData];
            if (img) {
                MPMediaItemArtwork *artwork = [[MPMediaItemArtwork alloc] initWithBoundsSize:img.size requestHandler:^UIImage * _Nonnull(CGSize size) {
                    (void)size;
                    return img;
                }];
                info[MPMediaItemPropertyArtwork] = artwork;
            }
        }
        [MPNowPlayingInfoCenter defaultCenter].nowPlayingInfo = info;
    });
}

void ym_ios_media_clear(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        [MPNowPlayingInfoCenter defaultCenter].nowPlayingInfo = nil;
    });
}
