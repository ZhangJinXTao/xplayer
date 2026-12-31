#include "views.h"
#include "gaps.h"

// GPUI owns the window, control strip, playlist, input and application lifecycle.
// One native sibling hosts libmpv. It never intercepts input intended for GPUI.
@interface Bridge : NSObject <NSMenuDelegate> {
@public
    __weak NSWindow *_window;
    __weak NSView *_root;
    Movie *_movie;
    Canvas *_overlay,*_clip;
    NSImageView *_preview;
    NSTextField *_toast,*_details,*_time;
    NSPanel *_adjust;
    BOOL _ready,_cursorHidden,_selected;
    uint64_t _pane;
    dispatch_group_t _setup;
    void *_renderer;
    int _status;
    Canvas *_host;
    NSTrackingArea *_tracking;
    id _playback;
    NSUInteger _previousFrames;
    NSInteger _previewId;
}
- (void)handle:(NSString *)cmd;
- (void)present:(NSString *)cmd;
@end
static BOOL backgroundTest(void);
@implementation Bridge
- (void)keyWindow:(NSNotification *)note {
    if (_selected && _window.isKeyWindow && !backgroundTest()) [self makeMenus];
}
- (void)mouseEntered:(NSEvent *)event { if (_selected) E(_pane,@"post",@"pointer-in"); }
- (void)mouseExited:(NSEvent *)event { if (_selected) E(_pane,@"post",@"pointer-out"); }
#include "actions.h"
@end

static NSMutableDictionary<NSNumber *,Bridge *> *bridges;
static BOOL backgroundTest(void){return getenv("XPLAYER_BACKGROUND") && getenv("XPLAYER_SMOKE_DIR") && getenv("XPLAYER_DATA");}
void xplayer_background_test(void) {
    if (!backgroundTest() || ![NSApp setActivationPolicy:NSApplicationActivationPolicyProhibited]) abort();
}
static void untrack(Bridge *bridge) {
    [NSNotificationCenter.defaultCenter removeObserver:bridge];
    if (bridge->_tracking) [bridge->_root removeTrackingArea:bridge->_tracking];
    bridge->_tracking=nil;
}
static void positionLayers(Bridge *bridge) {
    NSView *root=bridge->_root;
    Canvas *host=bridge->_host;
    if (host) {
        if (bridge->_clip) [host addSubview:bridge->_clip];
        [host addSubview:bridge->_overlay];
    } else {
        if (bridge->_clip) [root.superview addSubview:bridge->_clip positioned:NSWindowAbove relativeTo:root];
        [root.superview addSubview:bridge->_overlay positioned:NSWindowAbove relativeTo:root];
    }
}
void xplayer_bind(uint64_t pane,void *view) {
    NSView *root=(__bridge NSView *)view;
    if (!bridges) bridges=NSMutableDictionary.dictionary;
    Bridge *bridge=bridges[@(pane)];
    if (!bridge) {
        bridge=[Bridge new];
        bridge->_pane=pane;
        bridges[@(pane)]=bridge;
    } else {
        untrack(bridge);
        bridge->_host=nil;
        bridge->_selected=NO;
        bridge->_movie.resizing=NO;
    }
    bridge->_root=root;
    bridge->_window=root.window;
    bridge->_ready=YES;
    root.window.appearance=[NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    root.window.backgroundColor=color(0x101115);
    root.window.acceptsMouseMovedEvents=YES;
    root.window.tabbingMode=NSWindowTabbingModeDisallowed;
    if ([root.layer isKindOfClass:CAMetalLayer.class]) ((CAMetalLayer *)root.layer).maximumDrawableCount=2;
    bridge->_tracking=[[NSTrackingArea alloc] initWithRect:NSZeroRect options:NSTrackingInVisibleRect|NSTrackingActiveAlways|NSTrackingMouseEnteredAndExited|NSTrackingEnabledDuringMouseDrag owner:bridge userInfo:nil];
    [root addTrackingArea:bridge->_tracking];
    [NSNotificationCenter.defaultCenter addObserver:bridge selector:@selector(keyWindow:) name:NSWindowDidBecomeKeyNotification object:root.window];
    if (bridge->_overlay) {positionLayers(bridge);return;}
    Canvas *v=[Canvas new];
    v.passthrough=YES;
    bridge->_overlay=v;
    [root.superview addSubview:v positioned:NSWindowAbove relativeTo:root];
    bridge->_toast=label(v,@"",14,0xffffff,YES);
    bridge->_details=label(v,@"",12,0xeeeeee,NO);
    bridge->_time=label(v,@"",12,0xffffff,YES);
    bridge->_time.alignment=NSTextAlignmentCenter;
    bridge->_details.maximumNumberOfLines=5;
    bridge->_details.font=[NSFont monospacedSystemFontOfSize:12 weight:NSFontWeightRegular];
    for (NSTextField *field in @[bridge->_toast,bridge->_details,bridge->_time]) {
        paint(field,[NSColor.blackColor colorWithAlphaComponent:0.76],6);
        field.hidden=YES;
    }
    NSImageView *p=[NSImageView new]; [v addSubview:p];
    paint(p,color(0x17191e),8); p.layer.masksToBounds=YES;
    p.layer.borderColor=color(0x535560).CGColor; p.layer.borderWidth=1;
    p.hidden=YES; bridge->_preview=p;
}

bool xplayer_pointer_inside(uint64_t pane) {
    if (backgroundTest()) return true;
    Bridge *bridge=bridges[@(pane)];
    if (!bridge) return false;
    NSView *view=bridge->_root;
    NSPoint p=[view convertPoint:bridge->_window.mouseLocationOutsideOfEventStream fromView:nil];
    return NSPointInRect(p,view.bounds);
}
void xplayer_select(uint64_t pane) {
    Bridge *bridge=bridges[@(pane)];
    if (!bridge) return;
    for (Bridge *other in bridges.objectEnumerator) {
        if (other->_window==bridge->_window) other->_selected=other==bridge;
    }
    [bridge keyWindow:nil];
}
void *xplayer_host(uint64_t pane) {
    Bridge *bridge=bridges[@(pane)];
    if (!bridge) return NULL;
    Canvas *host=[Canvas new];
    host.passthrough=YES;
    host.wantsLayer=YES;
    host.layer.backgroundColor=NSColor.blackColor.CGColor;
    bridge->_host=host;
    positionLayers(bridge);
    return (__bridge void *)host;
}
void xplayer_single(uint64_t pane){
    Bridge *bridge=bridges[@(pane)];
    if (!bridge||!bridge->_host) return;
    bridge->_host=nil;
    bridge->_movie.resizing=NO;
    positionLayers(bridge);
}
void xplayer_present(uint64_t pane,const char *command) {
    if (backgroundTest()) return;
    Bridge *bridge=bridges[@(pane)];
    NSString *cmd=[NSString stringWithUTF8String:command];
    // Modal panels start a nested run loop. Wait until the GPUI update has returned.
    CFRunLoopPerformBlock(CFRunLoopGetMain(),kCFRunLoopDefaultMode,^{ [bridge present:cmd]; });
    CFRunLoopWakeUp(CFRunLoopGetMain());
}

extern int xplayer_create_renderer(void **renderer,void *mpv);
bool xplayer_attach_video(uint64_t pane,void *mpv) {
    Bridge *bridge=bridges[@(pane)];
    if (!bridge) return false;
    if (!bridge->_movie) {
        NSOpenGLPixelFormatAttribute attr[]={NSOpenGLPFAOpenGLProfile,NSOpenGLProfileVersion3_2Core,
            NSOpenGLPFAAccelerated,NSOpenGLPFAColorSize,24,NSOpenGLPFAAlphaSize,8,0};
        NSView *root=bridge->_root;
        NSOpenGLPixelFormat *pf=[[NSOpenGLPixelFormat alloc] initWithAttributes:attr];
        if (!pf) return false;
        Movie *movie=[[Movie alloc] initWithFrame:bridge->_overlay.frame];
        movie.openGLContext=[[NSOpenGLContext alloc] initWithFormat:pf shareContext:nil];
        if (!movie.openGLContext) return false;
        movie.layer=[CALayer layer];
        movie.layer.opaque=YES;
        movie.layer.actions=@{@"contents":NSNull.null};
        movie.wantsLayer=YES;
        movie.hidden=YES;
        // Clip the video around the GPUI controls without resizing the backing
        // surface when full-screen chrome slides in or out.
        Canvas *clip=[[Canvas alloc] initWithFrame:bridge->_overlay.frame];
        clip.passthrough=YES;
        clip.clipsToBounds=YES;
        clip.wantsLayer=YES;
        clip.layer.masksToBounds=YES;
        if (bridge->_host) [bridge->_host addSubview:clip positioned:NSWindowBelow relativeTo:bridge->_overlay];
        else [root.superview addSubview:clip positioned:NSWindowAbove relativeTo:root];
        movie.pane=pane;
        bridge->_clip=clip;
        [clip addSubview:movie];
        bridge->_movie=movie;
    }
    NSOpenGLContext *ctx=bridge->_movie.openGLContext;
    // A cold renderer compiles shaders. Keep work off the playback thread
    // and serialize startup so multiple new decoders do not race for the GPU.
    if (!setupQueue) setupQueue=dispatch_queue_create("local.xplayer.setup",DISPATCH_QUEUE_SERIAL);
    bridge->_setup=dispatch_group_create();
    dispatch_group_async(bridge->_setup,setupQueue,^{
        @autoreleasepool {
            [ctx makeCurrentContext];
            bridge->_status=xplayer_create_renderer(&bridge->_renderer,mpv);
            [NSOpenGLContext clearCurrentContext];
        }
    });
    return true;
}
// Only the GPUI thread consumes this result. Even a cancelled open joins
// before releasing its GL context or destroying the borrowed mpv handle.
int xplayer_take_renderer(uint64_t pane,bool wait,void **renderer) {
    Bridge *bridge=bridges[@(pane)];
    if (!bridge || !bridge->_setup) return -1;
    if (dispatch_group_wait(bridge->_setup,wait?DISPATCH_TIME_FOREVER:DISPATCH_TIME_NOW)) return 1;
    bridge->_setup=nil;
    if (bridge->_status<0) return bridge->_status;
    *renderer=bridge->_renderer;
    bridge->_renderer=NULL;
    [bridge->_movie.openGLContext makeCurrentContext];
    if (bridges.count>1) bridge->_movie.cold=YES;
    bridge->_movie.ready=YES;
    return 0;
}

void xplayer_schedule_frame(uint64_t pane) {
    // Tracking a menu or running an open panel nests the main run loop.
    // A block on the main dispatch queue alone can starve until dismissal.
    double signaled=CACurrentMediaTime();
    CFRunLoopPerformBlock(CFRunLoopGetMain(),kCFRunLoopCommonModes,^{
        Bridge *bridge=bridges[@(pane)];
        if (!bridge) return;
        Movie *movie=bridge->_movie;
        movie.scheduling=MAX(movie.scheduling,CACurrentMediaTime()-signaled);
        [movie render:NO capture:nil];
    });
    CFRunLoopWakeUp(CFRunLoopGetMain());
}
void xplayer_current(uint64_t pane) {
    Bridge *bridge=bridges[@(pane)];
    if (bridge) {
        [bridge->_movie finishRendering];
        [bridge->_movie.openGLContext makeCurrentContext];
    }
}
// Keep video deadlines responsive even when the application loses focus.
// Do not hold a power assertion while paused or prevent idle system sleep.
static void playbackActivity(Bridge *bridge,BOOL playing) {
    if (playing && !bridge->_playback) {
        bridge->_playback=[NSProcessInfo.processInfo
            beginActivityWithOptions:NSActivityUserInitiatedAllowingIdleSystemSleep
            reason:@"Xplayer video playback"];
    } else if (!playing && bridge->_playback) {
        [NSProcessInfo.processInfo endActivity:bridge->_playback];
        bridge->_playback=nil;
    }
}
void xplayer_release_video(uint64_t pane) {
    Bridge *bridge=bridges[@(pane)];
    if (!bridge || !bridge->_movie) return;
    playbackActivity(bridge,NO);
    Movie *movie=bridge->_movie;
    bridge->_previousFrames+=movie.frames;
    movie.ready=NO;
    [movie releaseFrames];
    [NSOpenGLContext clearCurrentContext];
    [movie removeFromSuperview];
    [bridge->_clip removeFromSuperview];
    bridge->_clip=nil;
    bridge->_movie=nil;
}
// AppKit views stay on the main thread. Teardown of libmpv can block for
// several frame intervals, so transfer its now-exclusive GL context to a
// serial queue after detaching the surface and invalidating pending retries.
extern void xplayer_destroy_retired(void *);
static dispatch_queue_t cleanup;
void xplayer_retire(uint64_t pane,void *job) {
    Bridge *bridge=bridges[@(pane)];
    NSOpenGLContext *gl=bridge->_movie.openGLContext;
    xplayer_release_video(pane);
    if (!cleanup) cleanup=dispatch_queue_create("local.xplayer.cleanup",DISPATCH_QUEUE_SERIAL);
    dispatch_async(cleanup,^{
        @autoreleasepool {
            [gl makeCurrentContext];
            xplayer_destroy_retired(job);
            [NSOpenGLContext clearCurrentContext];
        }
    });
}
void xplayer_drain(void) { if (cleanup) dispatch_sync(cleanup,^{}); }

void xplayer_shutdown(uint64_t pane) {
    Bridge *bridge=bridges[@(pane)];
    if (!bridge) return;
    bridge->_ready=NO;
    if (bridge->_cursorHidden) [NSCursor setHiddenUntilMouseMoves:NO];
    untrack(bridge);
    xplayer_release_video(pane);
    [bridge->_overlay removeFromSuperview];
    [bridge->_adjust close];
    [bridges removeObjectForKey:@(pane)];
}

void xplayer_viewport(uint64_t pane,double top,double bottom,double side,bool video,bool playing,bool fullscreen,bool hideCursor) {
    Bridge *bridge=bridges[@(pane)];
    if (!bridge) return;
    playbackActivity(bridge,bridge->_movie && video && playing);
    BOOL hide=hideCursor && !backgroundTest() && bridge->_window.isKeyWindow && NSApp.isActive;
    if (bridge->_cursorHidden!=hide) {
        [NSCursor setHiddenUntilMouseMoves:hide];
        bridge->_cursorHidden=hide;
    }
    if (bridge->_host) return;
    NSView *root=bridge->_root;
    CGFloat w=NSWidth(root.frame)-side,h=NSHeight(root.frame)-top-bottom;
    CGFloat y=NSMinY(root.frame)+(root.superview.isFlipped ? top : bottom);
    Movie *movie=bridge->_movie;
    if (movie) {
        movie.tiled=NO;
        BOOL redraw=movie.hidden&&video;
        NSUInteger before=movie.frames;
        if (movie.hidden==video) movie.hidden=!video;
        if (video) {
            place(bridge->_clip,NSMinX(root.frame),y,w,h);
            if (fullscreen) place(movie,0,-top,NSWidth(root.frame),NSHeight(root.frame));
            else place(movie,0,0,w,h);
            if (redraw && before==movie.frames) [movie render:YES capture:nil];
        }
    }
    place(bridge->_overlay,NSMinX(root.frame),y,w,h);
}
void xplayer_tile(uint64_t pane,double w,double h,bool video,bool playing,bool resizing) {
    Bridge *bridge=bridges[@(pane)];
    if (!bridge) return;
    if (bridge->_cursorHidden) { [NSCursor setHiddenUntilMouseMoves:NO]; bridge->_cursorHidden=NO; }
    playbackActivity(bridge,bridge->_movie && video && playing);
    Movie *movie=bridge->_movie;
    movie.tiled=YES;
    BOOL hidden=movie.hidden;
    BOOL wasResizing=movie.resizing;
    NSUInteger before=movie.frames;
    movie.hidden=!video;
    movie.resizing=resizing || bridge->_window.inLiveResize;
    if (movie && video) {
        place(bridge->_clip,0,0,w,h);
        place(movie,0,0,w,h);
        if (before==movie.frames && (hidden || (wasResizing && !movie.resizing && ![movie matchesSurface])))
            [movie render:YES capture:nil];
    }
    place(bridge->_overlay,0,0,w,h);
}
void xplayer_overlay(uint64_t pane,const char *notice,const char *details) {
    Bridge *bridge=bridges[@(pane)];
    if (!bridge) return;
    NSTextField *toast=bridge->_toast,*stats=bridge->_details;
    CGFloat w=NSWidth(bridge->_overlay.bounds);
    toast.hidden=!*notice; stats.hidden=!*details;
    if (*notice) {
        text(toast,[NSString stringWithFormat:@"  %s",notice]);
        place(toast,15,14,MIN(w-30,toast.intrinsicContentSize.width+16),25);
    }
    if (*details) {
        text(stats,[NSString stringWithUTF8String:details]);
        place(stats,15,toast.hidden?14:47,MIN(w-30,550),76);
    }
}

void xplayer_preview(uint64_t pane,double seconds,double x,bool reset) {
    Bridge *bridge=bridges[@(pane)];
    if (!bridge) return;
    NSImageView *p=bridge->_preview;
    if ((reset || seconds<0) && (!p.hidden || p.image)) {p.hidden=YES; p.image=nil;}
    NSTextField *time=bridge->_time;
    time.hidden=seconds<0;
    if (time.hidden) return;
    int at=(int)seconds;
    text(time,at>=3600?[NSString stringWithFormat:@"%d:%02d:%02d",at/3600,at/60%60,at%60]:
                       [NSString stringWithFormat:@"%02d:%02d",at/60,at%60]);
    NSInteger tick=floor(seconds*4);
    if (p.hidden||bridge->_previewId!=tick) {
        size_t len=0;
        const void *bytes=xplayer_thumbnail(pane,seconds,&len);
        if (len) {
            p.image=[[NSImage alloc] initWithData:[NSData dataWithBytes:bytes length:len]];
            p.hidden=NO; bridge->_previewId=tick;
        } else if (labs(tick-bridge->_previewId)>4) p.hidden=YES;
    }
    NSRect r=bridge->_overlay.bounds;
    CGFloat middle=MAX(104,MIN(NSWidth(r)-104,x));
    place(p,middle-96,NSHeight(r)-143,192,108);
    place(time,middle-36,NSHeight(r)-30,72,22);
}

// Read the presentation surface only for an explicitly requested integration test capture.
const char *xplayer_probe(uint64_t pane,const char *file) {
    Bridge *bridge=bridges[@(pane)];
    if (!backgroundTest() && file && *file && bridge->_movie) {
        [bridge->_movie render:YES capture:[NSString stringWithUTF8String:file]];
    }
    Movie *m=bridge->_movie;
    NSDictionary *result=@{@"scheduling":@(m.scheduling),@"queueing":@(m.queueing),@"drawing":@(m.drawing),
        @"delivery":@(m.delivery),@"interval":@(m.interval),@"frames":@(bridge->_previousFrames+bridge->_movie.frames),
        @"retries":@(bridge->_movie.retries),@"surfaceChanges":@(bridge->_movie.surfaceChanges),@"resizing":@(bridge->_movie.resizing),
        @"preview":@(!bridge->_preview.hidden),@"bounds":NSStringFromRect(bridge->_window.frame),
        @"display":NSStringFromRect(bridge->_window.screen.frame),@"surface":@((BOOL)(bridge->_movie!=nil)),
        @"activity":@(bridge->_playback!=nil),@"cursorHidden":@(bridge->_cursorHidden),
        @"keyActive":@(bridge->_window.isKeyWindow && NSApp.isActive),
        @"clip":NSStringFromRect(bridge->_clip.frame),
        @"ordered":@(bridge->_window.isVisible),@"unoccluded":@((bridge->_window.occlusionState & NSWindowOcclusionStateVisible)!=0),
        @"visible":@(bridge->_movie && !bridge->_movie.hidden),@"viewport":NSStringFromRect(bridge->_movie.frame)};
    m.scheduling=m.queueing=m.drawing=m.delivery=m.interval=0.;
    return json(result).UTF8String;
}
