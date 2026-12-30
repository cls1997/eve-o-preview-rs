// Run as a separate command-line target. Uses synthetic pixels only.
#import "Eve.m"
#import <assert.h>
static int lastAction, lastX, lastY;
static void testPanelAction(intptr_t panel, int64_t source, int op, int x, int y, double scale) {
    assert(panel && source == 123 && scale > 0);
    lastAction = op;
    lastX = x;
    lastY = y;
}

int main(void) {
    @autoreleasepool {
        NSString *eve = @"com.ccpgames.eveonline";
        CGSize size = CGSizeMake(2560, 1410);
        assert(gameWindow(eve, 0, size));
        assert(gameWindow(eve, 25, size));
        assert(!gameWindow(eve, 25, CGSizeMake(2560, 44)));
        assert(!gameWindow(@"com.ccpgames.eve-online-launcher", 25, size));
        assert(!gameWindow(eve, 5, size));
        CVPixelBufferRef pixels = NULL;
        NSDictionary *props = @{
            (__bridge NSString *)kCVPixelBufferIOSurfacePropertiesKey : @{},
            (__bridge NSString *)kCVPixelBufferMetalCompatibilityKey : @YES
        };
        assert(CVPixelBufferCreate(NULL, 8, 8, kCVPixelFormatType_32BGRA,
                                   (__bridge CFDictionaryRef)props, &pixels) == 0);
        assert(CVPixelBufferGetIOSurface(pixels));
        CVPixelBufferLockBaseAddress(pixels, 0);
        for (int y = 0; y < 8; y++) {
            uint8_t *row = CVPixelBufferGetBaseAddress(pixels) + CVPixelBufferGetBytesPerRow(pixels) * y;
            for (int x = 0; x < 8; x++, row += 4) {
                row[0] = x >= 4 ? 255 : 0;
                row[1] = y >= 4 ? 255 : 0;
                row[2] = x == y ? 255 : 0;
                row[3] = 255;
            }
        }
        CVPixelBufferUnlockBaseAddress(pixels, 0);
        [NSApplication sharedApplication];
        intptr_t panelID = eve_panel_create(testPanelAction);
        EvePanel *native = panels[@(panelID)];
        for (NSScreen *screen in NSScreen.screens) {
            CGDirectDisplayID display = [screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
            CGRect bounds = CGDisplayBounds(display);
            double scale = screen.backingScaleFactor;
            int rect[] = { lround((CGRectGetMinX(bounds) + 48) * scale),
                           lround((CGRectGetMinY(bounds) + 80) * scale),
                           lround(320 * scale), lround(176 * scale) };
            eve_panel_frame(panelID, rect, scale);
            assert(NSEqualRects(native.frame, panelFrame(rect[0], rect[1], rect[2], rect[3], scale)));
            assert([native.screen isEqual:screen]);
            uint8_t actual[16];
            assert(eve_display_uuid(CGRectGetMidX(bounds), CGRectGetMidY(bounds), actual));
            CFUUIDRef expected = CGDisplayCreateUUIDFromDisplayID(display);
            assert(expected);
            CFUUIDBytes bytes = CFUUIDGetUUIDBytes(expected);
            CFRelease(expected);
            assert(!memcmp(actual, &bytes, sizeof(bytes)));
        }
        intptr_t second = eve_panel_create(testPanelAction);
        assert(![native.title isEqual:panels[@(second)].title]);
        eve_panel_close(second);
        assert(native && !native.canBecomeKeyWindow && !native.canBecomeMainWindow);
        int frame[] = {40, 80, 480, 264};
        eve_panel_frame(panelID, frame, 2);
        eve_panel_style(panelID, 123, PanelLocked | LockExplicit, 0x22c55e, true);
        assert(native.frame.size.width == 240 && native.frame.size.height == 132);
        EveInput *input = (EveInput *)native.contentView;
        NSMenu *menu = input.panelMenu;
        assert(menu.numberOfItems == 7 && [menu itemWithTag:LockPanel].state == NSControlStateValueOn);
        assert(![menu itemWithTag:ResetPanel].enabled && input.grip.hidden);
        eve_panel_visible(panelID, true);
        input.pressedSource = 123;
        [input choose:[menu itemWithTag:UnlockPanel]];
        assert(lastAction == UnlockPanel);
        // Exercise the native gesture handlers directly, without posting system input.
        NSRect before = native.frame;
        NSPoint center = NSMakePoint(NSMidX(before), NSMidY(before));
        NSPoint edge = NSMakePoint(NSMaxX(before) - 2, center.y);
        NSPoint wider = NSMakePoint(edge.x + 52, edge.y);
        [input beginAt:center];
        [input dragTo:wider];
        [input endAt:wider];
        assert(lastAction == BlockedDrag && NSEqualRects(before, native.frame));
        [input beginAt:edge];
        [input endAt:wider];
        assert(lastAction == BlockedResize && NSEqualRects(before, native.frame));
        [input beginAt:center];
        [input endAt:center];
        assert(lastAction == SelectGame);
        eve_panel_style(panelID, 123, UnlockExplicit, 0x22c55e, true);
        [input beginAt:edge];
        [input dragTo:wider];
        [input endAt:wider];
        assert(lastAction == ResizePanel && lastX == 52);
        for (NSScreen *screen in NSScreen.screens.reverseObjectEnumerator) {
            NSPoint from = NSMakePoint(NSMidX(native.frame), NSMidY(native.frame));
            NSPoint to = NSMakePoint(NSMidX(screen.frame), NSMidY(screen.frame));
            [input beginAt:from];
            [input dragTo:to];
            [input endAt:to];
            assert(lastAction == MovePanel && [native.screen isEqual:screen]);
            assert(lastX == lround(NSMinX(native.frame) * screen.backingScaleFactor));
            assert(lastY == lround((NSMaxY(NSScreen.screens.firstObject.frame) -
                                    NSMaxY(native.frame)) * screen.backingScaleFactor));
        }
        printf("native gesture checks: %lu screens, move/resize/lock/click OK\n",
               (unsigned long)NSScreen.screens.count);
        eve_panel_style(panelID, 456, PanelROI, 0x202c37, false);
        [input choose:[menu itemWithTag:HidePanel]];
        assert(lastAction == MovePanel && ![input.panelMenu itemWithTag:EditPanel]);
        eve_panel_close(panelID);
        assert(!panels[@(panelID)] && !native.visible);
        NSWindow *host = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 320, 200)
                                                     styleMask:NSWindowStyleMaskBorderless
                                                       backing:NSBackingStoreBuffered
                                                         defer:NO];
        EveSurface *testView = makeSurface(host);
        [testView layoutSubtreeIfNeeded];
        assert(testView && [testView hitTest:NSMakePoint(2, 2)] == nil);
        assert(surface(host) == testView && hostWindow((intptr_t)(__bridge void *)host) == host);
        [testView removeFromSuperview];
        assert(!surface(host));
        EveFeed *f = [EveFeed new];
        f.key = @1;
        f.nativeSize = CGSizeMake(5120, 2820);
        f.clients = [NSMutableSet set];
        clients = [NSMutableDictionary dictionary];
        feeds = [@{@1 : f} mutableCopy];
        for (int i = 1; i <= 4; i++) {
            EveClient *c = [EveClient new];
            c.feed = f;
            if (i < 4)
                c.view = [EveSurface new];
            c.fps = i < 4 ? 15 : 5;
            clients[@(i)] = c;
            [f.clients addObject:c];
        }
        reconcile(f, NO);
        assert(f.config.width == 5120 && f.config.height == 2820);
        clients[@1].previewSize = CGSizeMake(480, 266);
        EveFeed *sized = [EveFeed new];
        sized.nativeSize = f.nativeSize;
        EveClient *preview = [EveClient new];
        preview.previewSize = CGSizeMake(512, 282);
        preview.view = [EveSurface new];
        preview.fps = 15;
        sized.clients = [NSMutableSet setWithObject:preview];
        reconcile(sized, NO);
        assert(sized.config.width == 512 && sized.config.height == 282);
        assert(CGRectEqualToRect(scaledCrop(CGRectMake(100, 200, 300, 400), f.nativeSize,
                                              outputSize(sized)), CGRectMake(10, 20, 30, 40)));
        [sized.clients addObject:clients[@4]];
        reconcile(sized, NO);
        assert(sized.config.width == 5120 && sized.config.minimumFrameInterval.timescale == 15);
        [sized.clients removeObject:clients[@4]];
        reconcile(sized, NO);
        assert(sized.shrinkPending && sized.config.width == 5120);
        reconcile(sized, YES);
        assert(sized.config.width == 512);
        CMTime now = CMTimeMake(10, 1);
        assert(!freshSnapshot(now, now, outputSize(sized), f.nativeSize));
        assert(!freshSnapshot(CMTimeMake(9, 1), now, f.nativeSize, f.nativeSize));
        assert(!freshSnapshot(kCMTimeInvalid, now, f.nativeSize, f.nativeSize));
        assert(freshSnapshot(CMTimeMake(11, 1), now, f.nativeSize, f.nativeSize));
        assert(f.config.minimumFrameInterval.timescale == 15);
        uint64_t draws = 0;
        assert(eve_draw_progress(1, &draws) < 0 && draws == 0);
        clients[@1].view.firstDraw = CACurrentMediaTime() - 0.5;
        clients[@1].view.totalDraws = 7;
        assert(eve_draw_progress(1, &draws) >= 0.5 && draws == 7);
        f.started = YES;
        f.checked = CACurrentMediaTime() - 1;
        f.complete = 2;
        f.idle = 3;
        f.suspended = 1;
        f.replaced = 1;
        char *stats = eve_status();
        assert(stats && strstr(stats, "空闲 3") && strstr(stats, "暂停 1"));
        eve_free(stats);
        assert(!f.complete && !f.idle && !f.suspended && !f.replaced);
        f.started = NO;
        eve_remove(1);
        assert(eve_draw_progress(1, &draws) < 0);
        assert(f.clients.count == 3 && feeds.count == 1);
        eve_remove(2);
        eve_remove(3);
        assert(f.config.minimumFrameInterval.timescale == 5);
        clients[@4].sample = (__bridge id)pixels;
        uint8_t rgba[8 * 8 * 4];
        assert(eve_pixels(4, rgba, 1) == -1);
        assert(eve_pixels(4, rgba, sizeof rgba) == 1);
        assert(rgba[0] == 255 && rgba[2] == 0 && rgba[7 * 4 + 2] == 255 && rgba[7 * 32 + 1] == 255);
        eve_remove(4);
        assert(feeds.count == 0 && clients.count == 0);

        id<MTLDevice> device = MTLCreateSystemDefaultDevice();
        assert(device);
        CIContext *ctx = [CIContext contextWithMTLDevice:device];
        CIImage *source = [CIImage imageWithCVPixelBuffer:pixels];
        MTLTextureDescriptor *desc =
            [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm
                                                               width:2
                                                              height:2
                                                           mipmapped:NO];
        desc.usage =
            MTLTextureUsageShaderWrite | MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
        desc.storageMode = MTLStorageModeShared;
        id<MTLTexture> texture = [device newTextureWithDescriptor:desc];
        id<MTLCommandQueue> queue = [device newCommandQueue];
        for (int y = 0; y <= 6; y += 3)
            for (int x = 0; x <= 6; x += 3) {
                CIImage *crop = region(source, CGRectMake(x, y, 2, 2), CGSizeMake(2, 2));
                id<MTLCommandBuffer> buffer = [queue commandBuffer];
                [ctx render:crop
                     toMTLTexture:texture
                    commandBuffer:buffer
                           bounds:CGRectMake(0, 0, 2, 2)
                       colorSpace:NSColorSpace.sRGBColorSpace.CGColorSpace];
                [buffer commit];
                [buffer waitUntilCompleted];
                assert(!buffer.error);
                uint8_t bgra[16];
                [texture getBytes:bgra
                      bytesPerRow:8
                       fromRegion:MTLRegionMake2D(0, 0, 2, 2)
                      mipmapLevel:0];
                for (int i = 0; i < 4; i++) {
                    uint8_t *expected = rgba + ((y + i / 2) * 8 + x + i % 2) * 4;
                    if (bgra[i * 4] != expected[2] || bgra[i * 4 + 1] != expected[1] ||
                        bgra[i * 4 + 2] != expected[0])
                        fprintf(stderr, "%d %d index=%d BGR=%d,%d,%d expected=%d,%d,%d\n", x, y, i,
                                bgra[i * 4], bgra[i * 4 + 1], bgra[i * 4 + 2], expected[2], expected[1],
                                expected[0]);
                    assert(bgra[i * 4] == expected[2] && bgra[i * 4 + 1] == expected[1] &&
                           bgra[i * 4 + 2] == expected[0]);
                }
            }
        CVPixelBufferRelease(pixels);
        printf("Metal: %s, 9 crops, BGRA snapshot, rate selection and subscription cleanup OK\n",
               device.name.UTF8String);
    }
    return 0;
}
