#import <AVFoundation/AVFoundation.h>

// Inspect only the sample index, never decode a second copy of the video.
// The completion owns a ticket, not a player or a view. Late responses after
// a seek, file change or close have no way to operate the current decoder.
@interface GapTicket : NSObject
@property(atomic) double next;
@end
@implementation GapTicket
@end

void *xplayer_find_gap(const char *file, double position) {
    NSString *path=[NSString stringWithUTF8String:file];
    if (!path.isAbsolutePath) return NULL;
    GapTicket *ticket=[GapTicket new];
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY,0),^{
        @autoreleasepool {
            NSURL *url=[NSURL fileURLWithPath:path];
            AVURLAsset *asset=[AVURLAsset URLAssetWithURL:url options:@{
                AVURLAssetPreferPreciseDurationAndTimingKey:@YES,
                AVURLAssetReferenceRestrictionsKey:@(AVAssetReferenceRestrictionForbidAll)}];
            [asset loadTracksWithMediaType:AVMediaTypeVideo completionHandler:^(NSArray<AVAssetTrack *> *tracks,NSError *error) {
                // Keep the asset alive as long as the cursor needs it.
                __attribute__((objc_precise_lifetime)) AVAsset *owner=asset;
                if (!owner || error || tracks.count!=1) return;
                AVSampleCursor *cursor=[tracks.firstObject makeSampleCursorWithPresentationTimeStamp:
                                         CMTimeMakeWithSeconds(position+0.005, 1000000)];
                if (!cursor) return;
                double here=CMTimeGetSeconds(cursor.presentationTimeStamp);
                if (!isfinite(here) || fabs(here-position)>0.01 || [cursor stepInPresentationOrderByCount:1]!=1) return;
                double next=CMTimeGetSeconds(cursor.presentationTimeStamp);
                if (isfinite(next) && next-here>=1.0) ticket.next=next;
            }];
        }
    });
    return (__bridge_retained void *)ticket;
}
double xplayer_gap_result(void *ptr) {
    return ((__bridge GapTicket *)ptr).next;
}
void xplayer_drop_gap(void *ptr) {
    (void)(__bridge_transfer GapTicket *)ptr;
}
