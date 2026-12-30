// Match Tao's physical origin using the same display's backing scale.
bool eve_display_uuid(double x, double y, uint8_t *out) {
    CGDirectDisplayID display;
    uint32_t count = 0;
    if (CGGetDisplaysWithPoint(CGPointMake(x, y), 1, &display, &count) != kCGErrorSuccess || !count)
        return false;
    CFUUIDRef uuid = CGDisplayCreateUUIDFromDisplayID(display);
    if (!uuid)
        return false;
    CFUUIDBytes bytes = CFUUIDGetUUIDBytes(uuid);
    CFRelease(uuid);
    memcpy(out, &bytes, sizeof(bytes));
    return true;
}

// All panel ownership and event handling stays on AppKit's main queue.
// The callback copies scalar values only; Rust handles actions off this queue.
typedef void (*PanelAction)(intptr_t, int64_t, int, int, int, double);
@interface EvePanel : NSPanel
@property(nonatomic) PanelAction actionSink;
@property(nonatomic) int64_t source;
@property(nonatomic) NSUInteger flags;
@end
@implementation EvePanel
- (BOOL)canBecomeKeyWindow { return NO; }
- (BOOL)canBecomeMainWindow { return NO; }
@end
static NSMutableDictionary<NSNumber *, EvePanel *> *panels;
enum { PanelLocked = 1, PanelROI = 2, LockExplicit = 4, UnlockExplicit = 8 };
enum { SelectGame = 1, MovePanel, ResizePanel, UnlockPanel, LockPanel, InheritPanel, HidePanel,
       ResetPanel, EditPanel, BlockedDrag, BlockedResize };
static NSRect panelFrame(int x, int y, int w, int h, double scale) {
    return NSMakeRect(x / scale, NSMaxY(NSScreen.screens.firstObject.frame) - (y + (double)h) / scale,
                      w / scale, h / scale);
}
@interface EveInput : NSView
@property(nonatomic) NSPoint start, origin;
@property(nonatomic) BOOL pressed, moving, resizing;
@property(nonatomic) int64_t pressedSource;
@property(nonatomic, strong) CATextLayer *grip;
@end
@implementation EveInput
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (void)send:(int)op x:(int)x y:(int)y {
    EvePanel *p = (EvePanel *)self.window;
    if (p.actionSink && p.visible && p.source && p.source == _pressedSource)
        p.actionSink((intptr_t)(__bridge void *)p, p.source, op, x, y, p.backingScaleFactor);
}
- (void)beginAt:(NSPoint)point {
    EvePanel *p = (EvePanel *)self.window;
    _pressedSource = p.source;
    _pressed = YES;
    _moving = NO;
    _start = point;
    _origin = p.frame.origin;
    _resizing = !(p.flags & (PanelROI | PanelLocked)) &&
                point.x >= NSMaxX(p.frame) - 14;
}
- (void)dragTo:(NSPoint)point {
    EvePanel *p = (EvePanel *)self.window;
    if (!_pressed || _pressedSource != p.source || (p.flags & PanelLocked) || _resizing)
        return;
    CGFloat dx = point.x - _start.x, dy = point.y - _start.y;
    if (!_moving && hypot(dx, dy) < 4)
        return;
    _moving = YES;
    [p setFrameOrigin:NSMakePoint(_origin.x + dx, _origin.y + dy)];
}
- (void)endAt:(NSPoint)point {
    if (!_pressed)
        return;
    _pressed = NO;
    EvePanel *p = (EvePanel *)self.window;
    CGFloat dx = point.x - _start.x, dy = point.y - _start.y;
    if (!_moving && hypot(dx, dy) < 4)
        [self send:SelectGame x:0 y:0];
    else if (p.flags & PanelLocked) {
        [self send:(_start.x >= NSMaxX(p.frame) - 14 ? BlockedResize : BlockedDrag) x:0 y:0];
    } else {
        if (_resizing)
            [self send:ResizePanel x:lround(dx) y:0];
        else {
            CGFloat scale = p.backingScaleFactor;
            [self send:MovePanel x:lround((_origin.x + dx) * scale)
                         y:lround((NSMaxY(NSScreen.screens.firstObject.frame) -
                                   _origin.y - dy - p.frame.size.height) * scale)];
        }
    }
}
- (void)mouseDown:(NSEvent *)event {
    if (event.modifierFlags & NSEventModifierFlagControl)
        [self rightMouseDown:event];
    else
        [self beginAt:[self.window convertPointToScreen:event.locationInWindow]];
}
- (void)mouseDragged:(NSEvent *)event { [self dragTo:NSEvent.mouseLocation]; }
- (void)mouseUp:(NSEvent *)event { [self endAt:NSEvent.mouseLocation]; }
- (void)choose:(NSMenuItem *)item {
    [self send:(int)item.tag x:0 y:0];
}
- (NSMenu *)panelMenu {
    EvePanel *p = (EvePanel *)self.window;
    NSMenu *menu = [NSMenu new];
    menu.autoenablesItems = NO;
    NSInteger selected = p.flags & LockExplicit ? LockPanel :
        (p.flags & UnlockExplicit ? UnlockPanel : InheritPanel);
    NSArray *titles = @[@"解锁", @"锁定", @"跟随全局", @"隐藏", @"恢复尺寸", @"创建 ROI"];
    for (NSInteger op = UnlockPanel; op <= EditPanel; op++) {
        if ((p.flags & PanelROI) && op >= ResetPanel)
            break;
        if (op == HidePanel)
            [menu addItem:NSMenuItem.separatorItem];
        NSMenuItem *item = [menu addItemWithTitle:titles[op - UnlockPanel]
                                           action:@selector(choose:) keyEquivalent:@""];
        item.tag = op;
        item.target = self;
        item.state = op == selected ? NSControlStateValueOn : NSControlStateValueOff;
        item.enabled = op != ResetPanel || !(p.flags & PanelLocked);
    }
    return menu;
}
- (void)rightMouseDown:(NSEvent *)event {
    _pressed = NO;
    _pressedSource = ((EvePanel *)self.window).source;
    [NSMenu popUpContextMenu:self.panelMenu withEvent:event forView:self];
}
@end

intptr_t eve_panel_create(PanelAction callback) {
    __block intptr_t key = 0;
    mainSync(^{
      if (exiting)
          return;
      EvePanel *p = [[EvePanel alloc] initWithContentRect:NSMakeRect(0, 0, 80, 60)
          styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
          backing:NSBackingStoreBuffered defer:NO];
      if (!p)
          return;
      p.releasedWhenClosed = NO;
      p.hidesOnDeactivate = NO;
      p.hasShadow = NO;
      p.level = NSFloatingWindowLevel;
      p.animationBehavior = NSWindowAnimationBehaviorNone;
      p.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces |
          NSWindowCollectionBehaviorFullScreenAuxiliary | NSWindowCollectionBehaviorCanJoinAllApplications |
          NSWindowCollectionBehaviorIgnoresCycle;
      p.actionSink = callback;
      static NSUInteger sequence;
      p.title = [NSString stringWithFormat:@"EVE · Preview %lu", (unsigned long)++sequence];
      EveInput *v = [[EveInput alloc] initWithFrame:p.contentView.bounds];
      v.wantsLayer = YES;
      p.contentView = v;
      v.grip = [CATextLayer layer];
      v.grip.string = @"◢";
      v.grip.fontSize = 12;
      v.grip.frame = CGRectMake(0, 0, 14, 16);
      v.grip.zPosition = 1;
      [v.layer addSublayer:v.grip];
      key = (intptr_t)(__bridge void *)p;
      if (!panels)
          panels = [NSMutableDictionary dictionary];
      panels[@(key)] = p;
    });
    return key;
}
void eve_panel_frame(intptr_t key, const int *rect, double scale) {
    mainSync(^{
      EvePanel *p = panels[@(key)];
      [p setFrame:panelFrame(rect[0], rect[1], rect[2], rect[3], scale) display:NO];
    });
}
void eve_panel_style(intptr_t key, int64_t source, uint32_t flags, uint32_t rgb, bool top) {
    mainSync(^{
      EvePanel *p = panels[@(key)];
      EveInput *v = (EveInput *)p.contentView;
      p.source = source;
      p.flags = flags;
      p.level = top ? NSFloatingWindowLevel : NSNormalWindowLevel;
      p.backgroundColor = [NSColor colorWithSRGBRed:((rgb >> 16) & 255) / 255.0
          green:((rgb >> 8) & 255) / 255.0 blue:(rgb & 255) / 255.0 alpha:1];
      [CATransaction begin];
      [CATransaction setDisableActions:YES];
      v.layer.backgroundColor = p.backgroundColor.CGColor;
      v.grip.hidden = (flags & (PanelLocked | PanelROI)) != 0;
      v.grip.contentsScale = p.backingScaleFactor;
      v.grip.frame = CGRectMake(v.bounds.size.width - 16, 1, 14, 16);
      [CATransaction commit];
    });
}
void eve_panel_visible(intptr_t key, bool show) {
    mainSync(^{
      EvePanel *p = panels[@(key)];
      if (show)
          [p orderFrontRegardless];
      else {
          ((EveInput *)p.contentView).pressed = NO;
          [p orderOut:nil];
      }
    });
}
void eve_panel_close(intptr_t key) {
    mainSync(^{
      EvePanel *p = panels[@(key)];
      p.actionSink = NULL;
      [p close];
      [panels removeObjectForKey:@(key)];
    });
}
