// One Metal-backed surface per overlay. The AppKit content view handles input.
@interface EveSurface : NSView
@property(nonatomic, strong) CAMetalLayer *metal;
@property(nonatomic, strong) CATextLayer *caption;
@property(nonatomic) CGRect crop;
@property(nonatomic) CGSize nativeSize;
@property(nonatomic) CGFloat inset;
@property(nonatomic) BOOL busy;
@property(nonatomic) NSUInteger presented;
@property(nonatomic) CFTimeInterval firstDraw;
@property(nonatomic) NSUInteger totalDraws;
@property(nonatomic) NSUInteger skipped;
@property(nonatomic, strong) CIImage *pending;
@end

static id<MTLCommandQueue> commands;
static CIContext *renderer;
static dispatch_queue_t draws;
static NSWindow *hostWindow(intptr_t address) {
    for (NSWindow *window in NSApp.windows)
        if ((intptr_t)(__bridge void *)window == address)
            return window;
    return nil;
}
static EveSurface *surface(NSWindow *window) {
    for (NSView *view in window.contentView.subviews)
        if ([view isKindOfClass:EveSurface.class])
            return (EveSurface *)view;
    return nil;
}
static CGRect scaledCrop(CGRect crop, CGSize native, CGSize frame) {
    if (CGSizeEqualToSize(native, frame))
        return crop;
    return CGRectApplyAffineTransform(crop,
        CGAffineTransformMakeScale(frame.width / native.width, frame.height / native.height));
}
static CIImage *region(CIImage *source, CGRect crop, CGSize size) {
    // Core Image uses a bottom-left origin; saved rectangles start at top-left.
    crop.origin.y = source.extent.size.height - CGRectGetMaxY(crop);
    CIImage *image = [[source imageByCroppingToRect:crop]
        imageByApplyingTransform:CGAffineTransformMakeTranslation(-crop.origin.x, -crop.origin.y)];
    // Metal texture row zero is the top row. Flip after converting the ROI origin.
    return [image
        imageByApplyingTransform:CGAffineTransformMake(size.width / crop.size.width, 0, 0,
                                                       -size.height / crop.size.height, 0, size.height)];
}
@implementation EveSurface
- (NSView *)hitTest:(NSPoint)point {
    return nil;
}
- (void)layout {
    [super layout];
    CGFloat scale = self.window.backingScaleFactor ?: 1;
    CGRect rect = CGRectInset(self.bounds, _inset / scale, _inset / scale);
    if (CGRectIsEmpty(rect))
        return;
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    _metal.frame = rect;
    CGSize size = CGSizeMake(round(rect.size.width * scale), round(rect.size.height * scale));
    if (!CGSizeEqualToSize(_metal.drawableSize, size))
        _metal.drawableSize = size;
    _caption.contentsScale = scale;
    _caption.frame = CGRectMake(rect.origin.x, CGRectGetMaxY(rect) - 19, rect.size.width, 19);
    [CATransaction commit];
}
- (void)present:(CIImage *)source {
    if (!source || self.hidden || CGRectIsEmpty(_crop) || !self.superview || CGSizeEqualToSize(_metal.drawableSize, CGSizeZero))
        return;
    if (_busy) {
        if (_pending)
            _skipped++;
        _pending = source;
        return;
    }
    _busy = YES;
    CAMetalLayer *layer = _metal;
    // An in-flight draw may still use the previous resolution.
    CGRect crop = scaledCrop(_crop, _nativeSize, source.extent.size);
    dispatch_async(draws, ^{
      @autoreleasepool {
          void (^finish)(void) = ^{
            dispatch_async(dispatch_get_main_queue(), ^{
              self.busy = NO;
              CIImage *next = self.pending;
              self.pending = nil;
              if (next)
                  [self present:next];
            });
          };
          id<CAMetalDrawable> drawable = [layer nextDrawable];
          id<MTLCommandBuffer> buffer = [commands commandBuffer];
          if (!drawable || !buffer) {
              finish();
              return;
          }
          id<MTLTexture> texture = drawable.texture;
          CIImage *image = region(source, crop, CGSizeMake(texture.width, texture.height));
          [renderer render:image
               toMTLTexture:texture
              commandBuffer:buffer
                     bounds:CGRectMake(0, 0, texture.width, texture.height)
                 colorSpace:NSColorSpace.sRGBColorSpace.CGColorSpace];
          [buffer presentDrawable:drawable];
          [buffer addCompletedHandler:^(id<MTLCommandBuffer> completed) {
            if (completed.error)
                dispatch_async(dispatch_get_main_queue(), ^{
                  failure = completed.error.localizedDescription;
                });
            if (!completed.error)
                dispatch_async(dispatch_get_main_queue(), ^{
                  if (!self.totalDraws++)
                      self.firstDraw = CACurrentMediaTime();
                  self.presented++;
                });
            finish();
          }];
          [buffer commit];
      }
    });
}
@end

static EveSurface *makeSurface(NSWindow *window) {
    if (!window.contentView)
        return nil;
    if (!commands) {
        id<MTLDevice> gpu = MTLCreateSystemDefaultDevice();
        commands = [gpu newCommandQueue];
        renderer = [CIContext contextWithMTLDevice:gpu options:@{kCIContextCacheIntermediates : @NO}];
        // Each surface admits only one job. A slow nextDrawable on a newly
        // visible window must not stall other windows or their ROI surfaces.
        draws = dispatch_queue_create("io.eveopreview.draw",
            dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_CONCURRENT, QOS_CLASS_USER_INITIATED, 0));
    }
    if (!commands || !renderer)
        return nil;
    EveSurface *v = [[EveSurface alloc] initWithFrame:window.contentView.bounds];
    v.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    v.wantsLayer = YES;
    v.metal = [CAMetalLayer layer];
    v.metal.device = commands.device;
    v.metal.pixelFormat = MTLPixelFormatBGRA8Unorm;
    v.metal.framebufferOnly = NO;
    v.metal.allowsNextDrawableTimeout = YES;
    [v.layer addSublayer:v.metal];
    v.caption = [CATextLayer layer];
    v.caption.alignmentMode = kCAAlignmentCenter;
    v.caption.fontSize = 13;
    v.caption.backgroundColor = [NSColor colorWithWhite:0 alpha:0.55].CGColor;
    v.caption.hidden = YES;
    [v.layer addSublayer:v.caption];
    [window.contentView addSubview:v positioned:NSWindowAbove relativeTo:nil];
    [v setNeedsLayout:YES];
    [v layoutSubtreeIfNeeded];
    return v;
}
void eve_label(intptr_t host, const char *name, double edge) {
    mainSync(^{
      EveSurface *v = surface(hostWindow(host));
      v.caption.string = @(name);
      v.caption.hidden = !name[0];
    });
}

// Stream callbacks publish at most one pending sample. No waiting on Metal or UI.
@class EveFeed;
@interface EveClient : NSObject
@property(nonatomic, weak) EveFeed *feed;
@property(nonatomic, strong) EveSurface *view;
@property(nonatomic) uint32_t fps;
@property(nonatomic) CGSize previewSize; // zero for a native-pixel consumer
@property(nonatomic, strong) id sample;
@property(nonatomic) CMTime requested;
@end
@implementation EveClient
@end

@interface EveFeed : NSObject <SCStreamOutput, SCStreamDelegate>
@property(nonatomic, strong) SCStream *stream;
@property(nonatomic, strong) SCStreamConfiguration *config;
@property(nonatomic) CGSize nativeSize;
@property(nonatomic) NSUInteger updates;
@property(nonatomic) BOOL updating, shrinkPending;
@property(nonatomic, strong) NSMutableSet<EveClient *> *clients;
@property(nonatomic, strong) NSNumber *key;
@property(nonatomic, copy) NSString *sourceTitle;
@property(nonatomic, strong) id latest;
@property(nonatomic, strong) CIImage *image;
@property(nonatomic) BOOL failed;
@property(nonatomic) NSUInteger frames;
@property(nonatomic) NSUInteger complete, idle, suspended, replaced;
@property(nonatomic) CFTimeInterval checked;
@property(nonatomic) BOOL started;
@property(nonatomic) BOOL stopping;
@end
static NSMutableDictionary<NSNumber *, EveFeed *> *feeds;
static NSMutableDictionary<NSNumber *, EveClient *> *clients;
static uint64_t sequence;
static NSUInteger nextDepth = 5;
void eve_test_depth(uint32_t depth) {
    mainSync(^{
      nextDepth = depth == 3 ? 3 : 5;
    });
}
void eve_probe(int64_t key, uint32_t *out) {
    mainSync(^{
      EveFeed *feed = feeds[@(key)];
      if (!feed)
          return;
      out[0] = feed.image.extent.size.width;
      out[1] = feed.image.extent.size.height;
      out[2] = feed.config.queueDepth;
      out[3] = feed.updates;
      for (EveClient *c in feed.clients)
          if (c.view.totalDraws && !c.previewSize.width)
              out[4]++;
    });
}
static BOOL freshSnapshot(CMTime pts, CMTime requested, CGSize frame, CGSize native) {
    return CGSizeEqualToSize(frame, native) && CMTIME_IS_NUMERIC(pts) &&
           CMTimeCompare(pts, requested) >= 0;
}
static void receive(EveFeed *feed, CMSampleBufferRef sample) {
    if (!feed.clients.count || feed.failed || feed.stopping)
        return;
    SCWindow *current = windows[feed.key];
    if (!current || ![feed.sourceTitle isEqual:(current.title ?: @"")]) {
        feed.failed = YES;
        feed.image = nil;
        for (EveClient *c in feed.clients)
            c.view.hidden = YES;
        return;
    }
    CVPixelBufferRef pixels = CMSampleBufferGetImageBuffer(sample);
    if (!pixels || !CVPixelBufferGetIOSurface(pixels))
        return;
    if (CVPixelBufferGetWidth(pixels) != feed.config.width ||
        CVPixelBufferGetHeight(pixels) != feed.config.height)
        return;
    CIImage *image = [CIImage imageWithCVPixelBuffer:pixels];
    feed.frames++;
    feed.image = image;
    for (EveClient *c in feed.clients) {
        if (c.view) {
            if (c.previewSize.width || CGSizeEqualToSize(image.extent.size, feed.nativeSize))
                [c.view present:image];
        } else if (!c.sample && freshSnapshot(CMSampleBufferGetPresentationTimeStamp(sample),
                                              c.requested, image.extent.size, feed.nativeSize))
            c.sample = (__bridge id)pixels;
    }
}
@implementation EveFeed
- (void)stream:(SCStream *)stream
    didOutputSampleBuffer:(CMSampleBufferRef)sample
                   ofType:(SCStreamOutputType)type {
    if (type != SCStreamOutputTypeScreen || !CMSampleBufferIsValid(sample))
        return;
    NSArray *frames = (__bridge NSArray *)CMSampleBufferGetSampleAttachmentsArray(sample, false);
    NSNumber *status = frames.firstObject[SCStreamFrameInfoStatus];
    if (!status)
        return;
    @synchronized(self) {
        if (status.integerValue != SCFrameStatusComplete) {
            _idle += status.integerValue == SCFrameStatusIdle;
            _suspended += status.integerValue == SCFrameStatusSuspended;
            return;
        }
        _complete++;
        BOOL pending = _latest != nil;
        _replaced += pending;
        _latest = (__bridge id)sample;
        if (pending)
            return;
    }
    dispatch_async(dispatch_get_main_queue(), ^{
      id latest;
      @synchronized(self) {
          latest = self.latest;
          self.latest = nil;
      }
      receive(self, (__bridge CMSampleBufferRef)latest);
    });
}
- (void)stream:(SCStream *)stream didStopWithError:(NSError *)error {
    dispatch_async(dispatch_get_main_queue(), ^{
      if (self.stream == stream && !self.stopping) {
          self.failed = YES;
          failure = error.localizedDescription;
          for (EveClient *client in self.clients)
              client.view.hidden = YES;
      }
    });
}
@end

static CGSize outputSize(EveFeed *feed) {
    CGSize native = feed.nativeSize;
    CGFloat scale = 0;
    for (EveClient *c in feed.clients) {
        if (!c.previewSize.width || !c.previewSize.height)
            return native;
        scale = MAX(scale, MAX(c.previewSize.width / native.width, c.previewSize.height / native.height));
    }
    if (scale >= 1)
        return native;
    return CGSizeMake(MIN(native.width, MAX(2, 2 * ceil(native.width * scale / 2))),
                      MIN(native.height, MAX(2, 2 * ceil(native.height * scale / 2))));
}
static SCStreamConfiguration *configuration(CGSize size, uint32_t fps, NSUInteger depth) {
    SCStreamConfiguration *cfg = [SCStreamConfiguration new];
    cfg.width = size.width;
    cfg.height = size.height;
    cfg.minimumFrameInterval = CMTimeMake(1, fps);
    cfg.pixelFormat = kCVPixelFormatType_32BGRA;
    cfg.queueDepth = depth;
    cfg.showsCursor = NO;
    cfg.ignoreShadowsSingleWindow = YES;
    cfg.includeChildWindows = NO;
    return cfg;
}
// Main queue only. Submit at most one update, then reconcile current demand.
static void reconcile(EveFeed *feed, BOOL allowShrink) {
    if (!feed.clients.count || feed.stopping || feed.failed || feed.updating ||
        (feed.stream && !feed.started))
        return;
    uint32_t display = 0, sample = 0;
    for (EveClient *c in feed.clients) {
        if (c.view)
            display = MAX(display, c.fps);
        else
            sample = MAX(sample, c.fps);
    }
    uint32_t fps = display ?: sample;
    CGSize size = outputSize(feed);
    SCStreamConfiguration *old = feed.config;
    if (!old) {
        feed.config = configuration(size, fps, nextDepth);
        return;
    }
    if (!allowShrink && (size.width < old.width || size.height < old.height)) {
        if (!feed.shrinkPending) {
            feed.shrinkPending = YES;
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 500 * NSEC_PER_MSEC),
                           dispatch_get_main_queue(), ^{
              feed.shrinkPending = NO;
              reconcile(feed, YES);
            });
        }
        size = CGSizeMake(old.width, old.height);
    }
    if (old.width == size.width && old.height == size.height &&
        old.minimumFrameInterval.timescale == fps)
        return;
    feed.config = configuration(size, fps, old.queueDepth);
    if (!feed.started)
        return;
    feed.updating = YES;
    feed.updates++;
    [feed.stream updateConfiguration:feed.config completionHandler:^(NSError *error) {
      dispatch_async(dispatch_get_main_queue(), ^{
        feed.updating = NO;
        if (feed.stopping)
            return;
        if (error) {
            feed.failed = YES;
            failure = error.localizedDescription;
        } else {
            reconcile(feed, NO);
        }
      });
    }];
}
static void stopFeed(EveFeed *feed) {
    feed.stopping = YES;
    [feeds removeObjectForKey:feed.key];
    feed.image = nil;
    if (feed.started) {
        [feed.stream stopCaptureWithCompletionHandler:nil];
        feed.stream = nil;
    }
}
static BOOL startFeed(EveFeed *feed, SCWindow *window) {
    SCContentFilter *filter = [[SCContentFilter alloc] initWithDesktopIndependentWindow:window];
    feed.stream = [[SCStream alloc] initWithFilter:filter configuration:feed.config delegate:feed];
    NSError *error = nil;
    dispatch_queue_attr_t attr = dispatch_queue_attr_make_with_qos_class(
        DISPATCH_QUEUE_SERIAL, QOS_CLASS_USER_INITIATED, 0);
    dispatch_queue_t queue = dispatch_queue_create("io.eveopreview.capture", attr);
    if (![feed.stream addStreamOutput:feed
                                 type:SCStreamOutputTypeScreen
                   sampleHandlerQueue:queue
                                error:&error]) {
        failure = error.localizedDescription;
        feed.stream = nil;
        return NO;
    }
    [feed.stream startCaptureWithCompletionHandler:^(NSError *error) {
      dispatch_async(dispatch_get_main_queue(), ^{
        if (error) {
            feed.stream = nil;
            feed.failed = YES;
            if (!feed.stopping)
                failure = error.localizedDescription;
        } else if (feed.stopping) {
            [feed.stream stopCaptureWithCompletionHandler:nil];
            feed.stream = nil;
        } else {
            feed.started = YES;
            reconcile(feed, NO);
        }
      });
    }];
    return YES;
}

uint64_t eve_subscribe(int64_t key, intptr_t host, uint32_t width, uint32_t height, uint32_t fps,
                       int previewWidth, int previewHeight) {
    __block uint64_t token = 0;
    mainSync(^{
      SCWindow *w = windows[@(key)];
      if (exiting || !w || !width || !height || !fps)
          return;
      if (!feeds) {
          feeds = [NSMutableDictionary dictionary];
          clients = [NSMutableDictionary dictionary];
      }
      EveFeed *feed = feeds[@(key)];
      CGSize native = CGSizeMake(width, height);
      if (feed && (feed.failed || !CGSizeEqualToSize(feed.nativeSize, native) ||
                   ![feed.sourceTitle isEqual:(w.title ?: @"")]))
          return;
      EveClient *c = [EveClient new];
      c.fps = fps;
      if (host) {
          c.view = makeSurface(hostWindow(host));
          if (!c.view)
              return;
          c.view.nativeSize = native;
          if (previewWidth > 0 && previewHeight > 0)
              c.previewSize = CGSizeMake(previewWidth, previewHeight);
      } else
          c.requested = CMClockGetTime(CMClockGetHostTimeClock());
      BOOL fresh = !feed;
      if (fresh) {
          feed = [EveFeed new];
          feed.key = @(key);
          feed.sourceTitle = w.title ?: @"";
          feed.checked = CACurrentMediaTime();
          feed.clients = [NSMutableSet set];
          feed.nativeSize = native;
          feeds[feed.key] = feed;
      }
      c.feed = feed;
      [feed.clients addObject:c];
      reconcile(feed, NO);
      if (fresh && !startFeed(feed, w)) {
          [c.view removeFromSuperview];
          stopFeed(feed);
          return;
      }
      token = ++sequence;
      clients[@(token)] = c;
    });
    return token;
}
uint64_t eve_preview_token(int64_t key) {
    __block uint64_t result = 0;
    mainSync(^{
      for (NSNumber *token in clients) {
          EveClient *c = clients[token];
          if (c.view && c.previewSize.width && c.feed.key.longLongValue == key &&
              !c.feed.failed && !c.view.hidden && [c.view.window isKindOfClass:EvePanel.class] &&
              c.view.window.visible && [((EveInput *)c.view.superview) panelMenu].numberOfItems == 7)
              result = token.unsignedLongLongValue;
      }
    });
    return result;
}
void eve_limit(uint64_t token, uint32_t fps) {
    mainSync(^{
      EveClient *c = clients[@(token)];
      c.fps = fps;
      reconcile(c.feed, NO);
    });
}
bool eve_crop(uint64_t token, int edge, const int *rect, int width, int height) {
    __block BOOL ok = NO;
    mainSync(^{
      EveClient *c = clients[@(token)];
      if (!c.view || c.feed.failed || width <= 0 || height <= 0)
          return;
      if (c.previewSize.width) {
          c.previewSize = CGSizeMake(width, height);
          reconcile(c.feed, NO);
      }
      c.view.crop = CGRectMake(rect[0], rect[1], rect[2] - rect[0], rect[3] - rect[1]);
      c.view.inset = edge;
      [c.view setNeedsLayout:YES];
      [c.view layoutSubtreeIfNeeded];
      if (c.previewSize.width || CGSizeEqualToSize(c.feed.image.extent.size, c.feed.nativeSize))
          [c.view present:c.feed.image];
      ok = YES;
    });
    return ok;
}
void eve_remove(uint64_t token) {
    mainSync(^{
      EveClient *c = clients[@(token)];
      if (!c)
          return;
      c.view.pending = nil;
      [c.view removeFromSuperview];
      [clients removeObjectForKey:@(token)];
      EveFeed *feed = c.feed;
      [feed.clients removeObject:c];
      if (!feed.clients.count)
          stopFeed(feed);
      else
          reconcile(feed, NO);
    });
}
// CPU readback is restricted to a requested editor snapshot, on a Rust worker.
int eve_pixels(uint64_t token, uint8_t *out, size_t length) {
    @autoreleasepool {
        __block id retained;
        __block BOOL failed;
        mainSync(^{
          EveClient *c = clients[@(token)];
          SCWindow *w = c.feed ? windows[c.feed.key] : nil;
          failed = !c || c.feed.failed || (c.feed.sourceTitle &&
                    (!w || ![c.feed.sourceTitle isEqual:(w.title ?: @"")]));
          retained = c.sample;
        });
        if (failed)
            return -1;
        if (!retained)
            return 0;
        CVPixelBufferRef pixels = (__bridge CVPixelBufferRef)retained;
        size_t width = CVPixelBufferGetWidth(pixels), height = CVPixelBufferGetHeight(pixels);
        if (length != width * height * 4 ||
            CVPixelBufferGetPixelFormatType(pixels) != kCVPixelFormatType_32BGRA ||
            CVPixelBufferLockBaseAddress(pixels, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess)
            return -1;
        const uint8_t *base = CVPixelBufferGetBaseAddress(pixels);
        size_t stride = CVPixelBufferGetBytesPerRow(pixels);
        if (base && stride >= width * 4) {
            for (size_t y = 0; y < height; y++) {
                const uint8_t *row = base + y * stride;
                for (size_t x = 0; x < width; x++, row += 4, out += 4) {
                    out[0] = row[2];
                    out[1] = row[1];
                    out[2] = row[0];
                    out[3] = row[3];
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(pixels, kCVPixelBufferLock_ReadOnly);
        return base && stride >= width * 4 ? 1 : -1;
    }
}
// Only used by the live test with exactly one restored preview per feed.
// Do not consume the regular status counters or retain any pixels.
double eve_draw_progress(int64_t key, uint64_t *count) {
    __block double age = -1;
    mainSync(^{
      for (EveClient *c in feeds[@(key)].clients) {
          if (c.view && c.view.totalDraws) {
              *count = c.view.totalDraws;
              age = CACurrentMediaTime() - c.view.firstDraw;
              break;
          }
      }
    });
    return age;
}
char *eve_status(void) {
    __block char *result;
    mainSync(^{
      NSMutableDictionary *streams = [NSMutableDictionary dictionary];
      for (EveFeed *feed in feeds.allValues) {
          if (feed.failed)
              streams[feed.key.stringValue] = @"failed";
          else if (feed.started) {
              double now = CACurrentMediaTime(), elapsed = MAX(0.001, now - feed.checked);
              NSUInteger draws = 0, skipped = 0, views = 0;
              for (EveClient *c in feed.clients)
                  if (c.view) {
                      draws += c.view.presented;
                      skipped += c.view.skipped;
                      views++;
                      c.view.presented = 0;
                      c.view.skipped = 0;
                  }
              NSUInteger complete, idle, suspended, replaced;
              @synchronized(feed) {
                  complete = feed.complete;
                  idle = feed.idle;
                  suspended = feed.suspended;
                  replaced = feed.replaced;
                  feed.complete = feed.idle = feed.suspended = feed.replaced = 0;
              }
              streams[feed.key.stringValue] =
                  [NSString stringWithFormat:@"%@ · 上限 %d · 系统 %.1f FPS · 输入 %.1f FPS · 每窗平均绘制 %.1f FPS · 空闲 %lu · 暂停 %lu · 替换 %lu/%lu",
                      windows[feed.key].isOnScreen ? @"在屏" : @"离屏",
                      feed.config.minimumFrameInterval.timescale, complete / elapsed,
                      feed.frames / elapsed, draws / elapsed / MAX(1, views),
                      (unsigned long)idle, (unsigned long)suspended, (unsigned long)replaced,
                      (unsigned long)skipped];
              feed.checked = now;
              feed.frames = 0;
          }
      }
      result = encode(@[ streams, failure ?: @"" ]);
      failure = nil;
    });
    return result;
}
void eve_shutdown(void) {
    exiting = YES;
    for (NSNumber *key in clients.allKeys)
        eve_remove(key.unsignedLongLongValue);
    for (NSNumber *key in panels.allKeys)
        eve_panel_close(key.longLongValue);
}
