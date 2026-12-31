#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#import <OpenGL/gl3.h>
#import <IOSurface/IOSurface.h>
#import <OpenGL/CGLIOSurface.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
extern char *xplayer(uint64_t,const char *,const char *);
extern bool xplayer_render_frame(void *,int,int,int);
static dispatch_queue_t setupQueue;
extern void *xplayer_claim_frame(uint64_t,bool);
extern void xplayer_frame_submitted(uint64_t,bool);

// The UI thread assigns each movie a stable serial queue. A bounded number of
// queues lets unrelated GL contexts progress without one thread per decoder.
static dispatch_queue_t renderQueue(uint64_t pane) {
    enum { lanes=8 };
    static dispatch_queue_t queues[lanes];
    unsigned lane=pane%lanes;
    if (!queues[lane]) {
        dispatch_queue_attr_t attr=dispatch_queue_attr_make_with_qos_class(
            DISPATCH_QUEUE_SERIAL,QOS_CLASS_USER_INTERACTIVE,0);
        queues[lane]=dispatch_queue_create("local.xplayer.render",attr);
    }
    return queues[lane];
}
extern const void *xplayer_thumbnail(uint64_t,double,size_t *);
extern void xplayer_free(char *);
static NSString *json(id v) {
    NSData *d=[NSJSONSerialization dataWithJSONObject:v options:0 error:nil];
    return [[NSString alloc] initWithData:d encoding:NSUTF8StringEncoding];
}
static id E(uint64_t pane, NSString *op, NSString *arg) {
    char *s=xplayer(pane,op.UTF8String,(arg?:@"").UTF8String);
    NSData *d=[NSData dataWithBytesNoCopy:s length:strlen(s) freeWhenDone:NO];
    id value=[NSJSONSerialization JSONObjectWithData:d options:NSJSONReadingFragmentsAllowed error:nil];
    xplayer_free(s);
    return value==NSNull.null ? nil : value;
}
static NSColor *color(unsigned hex) {
    return [NSColor colorWithSRGBRed:(hex>>16)/255. green:((hex>>8)&255)/255. blue:(hex&255)/255. alpha:1];
}
static NSColor *accent(void) {return color(0x419dff);}
static void paint(NSView *v,NSColor *c,CGFloat r) {
    v.wantsLayer=YES; v.layer.backgroundColor=c.CGColor;
    v.layer.cornerRadius=r; v.layer.cornerCurve=kCACornerCurveContinuous;
}
static NSTextField *label(NSView *parent,NSString *s,CGFloat size,unsigned hex,BOOL bold) {
    NSTextField *f=[NSTextField labelWithString:s];
    f.font=[NSFont systemFontOfSize:size weight:bold?NSFontWeightSemibold:NSFontWeightRegular];
    f.textColor=color(hex); f.lineBreakMode=NSLineBreakByTruncatingMiddle;
    f.maximumNumberOfLines=1; [parent addSubview:f]; return f;
}
static void place(NSView *v,CGFloat x,CGFloat y,CGFloat w,CGFloat h) {
    NSRect frame=NSMakeRect(round(x),round(y),round(MAX(w,0)),round(MAX(h,0)));
    if (!NSEqualRects(v.frame,frame)) v.frame=frame;
}
static void text(NSTextField *f,NSString *s) {
    if (![f.stringValue isEqualToString:s]) f.stringValue=s?:@"";
}
static void png(NSBitmapImageRep *rep,NSString *path) {
    [[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:path atomically:YES];
}

@interface Canvas : NSView
@property BOOL passthrough;
@end
@implementation Canvas
- (BOOL)isFlipped {return YES;}
- (NSView *)hitTest:(NSPoint)p {return self.passthrough?nil:[super hitTest:p];}
@end

// Render libmpv straight into Core Animation's BGRA surface. Each slot has
// its own GL attachment. Never write to a surface the compositor still owns.
typedef struct {
    IOSurfaceRef surface;
    GLuint texture, fbo;
} Slot;

static void clearSlot(Slot *s) {
    if (s->fbo) glDeleteFramebuffers(1,&s->fbo);
    if (s->texture) glDeleteTextures(1,&s->texture);
    if (s->surface) CFRelease(s->surface);
    *s=(Slot){0};
}

static BOOL allocateSlot(Slot *s, int w, int h) {
    s->surface=IOSurfaceCreate((__bridge CFDictionaryRef)@{
        (id)kIOSurfaceWidth:@(w), (id)kIOSurfaceHeight:@(h),
        (id)kIOSurfaceBytesPerElement:@4, (id)kIOSurfacePixelFormat:@((uint32_t)'BGRA')
    });
    if (!s->surface) return NO;
    glGenTextures(1,&s->texture);
    glBindTexture(GL_TEXTURE_RECTANGLE,s->texture);
    CGLError error=CGLTexImageIOSurface2D(CGLGetCurrentContext(),GL_TEXTURE_RECTANGLE,
        GL_RGBA8,w,h,GL_BGRA,GL_UNSIGNED_INT_8_8_8_8_REV,s->surface,0);
    glBindTexture(GL_TEXTURE_RECTANGLE,0);
    if (error!=kCGLNoError) {clearSlot(s); return NO;}
    glGenFramebuffers(1,&s->fbo);
    glBindFramebuffer(GL_FRAMEBUFFER,s->fbo);
    glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_RECTANGLE,s->texture,0);
    if (glCheckFramebufferStatus(GL_FRAMEBUFFER)!=GL_FRAMEBUFFER_COMPLETE) {
        clearSlot(s); return NO;
    }
    return YES;
}

@interface Movie : NSView {
    Slot _pool[5]; // allocated lazily as the compositor holds older frames
    int _width, _height;
    BOOL _retry, _pending, _force;
    unsigned _attempts;
    dispatch_group_t _job;
}
@property(strong) NSOpenGLContext *openGLContext;
@property BOOL ready;
@property(nonatomic) BOOL resizing;
@property BOOL tiled, cold;
- (void)finishRendering;
@property uint64_t pane;
@property NSUInteger frames, surfaceChanges, retries;
@property(nonatomic) double scheduling, drawing, delivery, queueing, lastFrame, interval;
- (BOOL)matchesSurface;
- (void)render:(BOOL)force capture:(NSString *)path;
- (void)releaseFrames;
@end

@implementation Movie
- (BOOL)matchesSurface {
    NSRect size=[self convertRectToBacking:self.bounds];
    return _width>0 && _height>0 && (int)NSWidth(size)==_width && (int)NSHeight(size)==_height;
}
- (void)setResizing:(BOOL)resizing {
    if (_resizing==resizing) return;
    _resizing=resizing;
    // Scale the previous surface uniformly while the slot is moving. The
    // clip view masks overflow until libmpv renders the final dimensions.
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    self.layer.contentsGravity=resizing?kCAGravityResizeAspectFill:kCAGravityResize;
    [CATransaction commit];
}
- (void)finishRendering {
    if (!_job) return;
    dispatch_group_wait(_job,DISPATCH_TIME_FOREVER);
    _job=nil; // invalidate a queued main-thread completion before releasing slots
    _pending=_force=NO;
}
- (void)present:(Slot *)slot force:(BOOL)force {
    _frames++;
    double now=CACurrentMediaTime();
    if (_lastFrame) _interval=MAX(_interval,now-_lastFrame);
    _lastFrame=now;
    // Share AppKit's implicit transaction with the other ready panes.
    // Committing each surface separately can serialize WindowServer waits.
    self.layer.contents=(__bridge id)slot->surface;
    xplayer_frame_submitted(_pane,force);
}
- (void)releaseFrames {
    [_openGLContext makeCurrentContext];
    for (int i=0;i<5;i++) clearSlot(&_pool[i]);
    self.layer.contents=nil;
}
- (void)render:(BOOL)force capture:(NSString *)path {
    if (!_ready || self.hidden || !self.window) return;
    if (_job) {
        if (!path) {
            _pending=YES;
            _force|=force;
            return;
        }
        [self finishRendering];
    }
    NSRect size=[self convertRectToBacking:self.bounds];
    int w=NSWidth(size),h=NSHeight(size);
    if (_resizing && _width>0 && _height>0) {w=_width; h=_height;}
    if (w<=0||h<=0) return;
    if (w!=_width||h!=_height) {
        [_openGLContext makeCurrentContext];
        for (int i=0;i<5;i++) clearSlot(&_pool[i]);
        _width=w; _height=h;
        _surfaceChanges++;
    }
    Slot *slot=NULL;
    int capacity=_tiled?5:3;
    for (int i=0;i<capacity;i++) {
        Slot *candidate=&_pool[i];
        if (!candidate->surface) {
            [_openGLContext makeCurrentContext];
            if (!allocateSlot(candidate,w,h)) {
                if (i>0) break; // Existing surfaces can still become available.
                // Resizing can fail under memory pressure. Avoid spinning on a
                // permanent GL error. Only report it for the still-active view.
                _ready=NO;
                __weak Movie *failed=self;
                dispatch_async(dispatch_get_main_queue(),^{
                    if (failed.window && !failed.ready) E(failed.pane,@"post",@"video-error");
                });
                return;
            }
        } else if (self.layer.contents==(__bridge id)candidate->surface || IOSurfaceIsInUse(candidate->surface)) {
            continue;
        }
        slot=candidate; break;
    }
    if (!slot) {
        // Core Animation may hold every slot for a refresh cycle during
        // resize/startup. The mpv callback coalesces updates until draw, so
        // arrange one retry and invalidate it on release or a newer frame.
        if (!_retry) {
            _retry=YES;
            __weak Movie *weakMovie=self;
            _retries++;
            int delay=_attempts<6 ? 2 : 12;
            if (_attempts<6) _attempts++;
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, delay*NSEC_PER_MSEC),dispatch_get_main_queue(),^{
                Movie *movie=weakMovie;
                if (!movie || !movie.ready || !movie->_retry) return;
                movie->_retry=NO;
                [movie render:YES capture:path];
            });
        }
        return;
    }
    void *renderer=xplayer_claim_frame(_pane,force);
    if (!renderer) return;
    _retry=NO;
    _attempts=0;
    if ((_tiled || _cold) && !path) {
        dispatch_queue_t queue=_cold?setupQueue:renderQueue(_pane);
        _cold=NO;
        NSOpenGLContext *gl=_openGLContext;
        if (NSOpenGLContext.currentContext==gl) [NSOpenGLContext clearCurrentContext];
        GLuint fbo=slot->fbo;
        dispatch_group_t job=dispatch_group_create();
        _job=job;
        __weak Movie *weakMovie=self;
        double queued=CACurrentMediaTime();
        // Only the GL context, renderer and FBO cross the queue boundary.
        // All NSView, session and surface lifetime decisions stay on main.
        dispatch_group_async(job,queue,^{
            double began=CACurrentMediaTime();
            bool drawn;
            @autoreleasepool {
                [gl makeCurrentContext];
                glBindFramebuffer(GL_FRAMEBUFFER,fbo);
                drawn=xplayer_render_frame(renderer,w,h,fbo);
                glFlush();
                [NSOpenGLContext clearCurrentContext];
            }
            double ended=CACurrentMediaTime();
            // Queue delivery immediately, even during AppKit menu tracking.
            // The worker no longer touches the renderer or surface.
            CFRunLoopPerformBlock(CFRunLoopGetMain(),kCFRunLoopCommonModes,^{
                Movie *movie=weakMovie;
                if (!movie || movie->_job!=job) return;
                movie->_job=nil;
                movie->_queueing=MAX(movie->_queueing,began-queued);
                movie->_drawing=MAX(movie->_drawing,ended-began);
                movie->_delivery=MAX(movie->_delivery,CACurrentMediaTime()-ended);
                BOOL again=movie->_pending, redraw=movie->_force;
                movie->_pending=movie->_force=NO;
                if (!movie.ready || movie.hidden || !movie.window) return;
                if (drawn) [movie present:slot force:force];
                if (again) [movie render:redraw capture:nil];
            });
            CFRunLoopWakeUp(CFRunLoopGetMain());
        });
        return;
    }
    [_openGLContext makeCurrentContext];
    glBindFramebuffer(GL_FRAMEBUFFER,slot->fbo);
    if (!xplayer_render_frame(renderer,w,h,slot->fbo)) return;
    if (path) {
        // Explicit regression snapshots only. Verify the actual BGRA memory
        // passed to Core Animation, including stride, channel order and origin.
        glFinish();
        if (IOSurfaceLock(slot->surface,kIOSurfaceLockReadOnly,NULL)==kIOReturnSuccess) {
            const uint8_t *base=IOSurfaceGetBaseAddress(slot->surface);
            size_t stride=IOSurfaceGetBytesPerRow(slot->surface);
            NSBitmapImageRep *rep=[[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL
                pixelsWide:w pixelsHigh:h bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES
                isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:w*4 bitsPerPixel:32];
            // The PNG encoder expects RGBA in byte order.
            for (int y=0;y<h;y++) {
                const uint8_t *src=base+y*stride;
                uint8_t *dst=rep.bitmapData+y*rep.bytesPerRow;
                for (int x=0;x<w;x++,src+=4,dst+=4) {
                    dst[0]=src[2]; dst[1]=src[1]; dst[2]=src[0]; dst[3]=src[3];
                }
            }
            IOSurfaceUnlock(slot->surface,kIOSurfaceLockReadOnly,NULL);
            png(rep,path);
        }
    }
    glFlush();
    [self present:slot force:force];
}
- (void)setFrameSize:(NSSize)size {
    if (NSEqualSizes(self.frame.size,size)) return;
    [super setFrameSize:size];
    if (!self.resizing && ![self matchesSurface]) [self render:YES capture:nil];
}
- (void)viewDidChangeBackingProperties {
    [super viewDidChangeBackingProperties];
    [self render:YES capture:nil];
}
- (NSView *)hitTest:(NSPoint)p {return nil;}
@end
