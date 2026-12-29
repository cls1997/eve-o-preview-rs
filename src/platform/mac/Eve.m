#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#import <CoreImage/CoreImage.h>

// AppKit, source identity and stream ownership are confined to the main queue.
static void mainSync(dispatch_block_t work) {
    if (NSThread.isMainThread)
        work();
    else
        dispatch_sync(dispatch_get_main_queue(), work);
}
static char *encode(id value) {
    NSData *data = [NSJSONSerialization dataWithJSONObject:value options:0 error:nil];
    NSString *json = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
    return json ? strdup(json.UTF8String) : NULL;
}
void eve_free(char *ptr) { free(ptr); }

static NSDictionary<NSNumber *, SCWindow *> *windows;
static NSString *failure;
static BOOL exiting;

static NSNumber *identity(SCWindow *w) {
    return @(((int64_t)w.owningApplication.processID << 32) | w.windowID);
}

static id attribute(AXUIElementRef el, CFStringRef key) {
    CFTypeRef value = NULL;
    if (el)
        AXUIElementCopyAttributeValue(el, key, &value);
    return CFBridgingRelease(value);
}

// Only match a unique exact title in the owning game process.
static id matchWindow(SCWindow *w, AXUIElementRef app) {
    id result = nil;
    // An untitled temporary window is selectable only if it is the sole
    // AX window, and its size matches the discovered source.
    if (!w.title.length) {
        NSArray *entries = attribute(app, kAXWindowsAttribute);
        if (entries.count != 1)
            return nil;
        id size = attribute((__bridge AXUIElementRef)entries.firstObject, kAXSizeAttribute);
        CGSize value;
        if (!size || !AXValueGetValue((__bridge AXValueRef)size, kAXValueCGSizeType, &value) ||
            !CGSizeEqualToSize(value, w.frame.size))
            return nil;
        return entries.firstObject;
    }
    for (id entry in attribute(app, kAXWindowsAttribute)) {
        if ([attribute((__bridge AXUIElementRef)entry, kAXTitleAttribute) isEqual:w.title]) {
            if (result)
                return nil;
            result = entry;
        }
    }
    return result;
}
static BOOL gameWindow(NSString *bundle, NSInteger layer, CGSize size) {
    // EVE moves the very same window from layer 0 to 25 on activation.
    // Keep both layers while still excluding menu strips and other processes.
    return (layer == 0 || layer == 25) && size.width >= 320 && size.height >= 200 &&
           [bundle.lowercaseString isEqualToString:@"com.ccpgames.eveonline"];
}
static BOOL game(SCWindow *w) {
    return gameWindow(w.owningApplication.bundleIdentifier, w.windowLayer, w.frame.size);
}
uint32_t eve_permissions(void) {
    return (CGPreflightScreenCaptureAccess() ? 1 : 0) | (AXIsProcessTrusted() ? 2 : 0);
}
void eve_request(bool screen) {
    dispatch_async(dispatch_get_main_queue(), ^{
      if (screen)
          CGRequestScreenCaptureAccess();
      else
          AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)
                                            @{(__bridge NSString *)kAXTrustedCheckOptionPrompt : @YES});
    });
}

// Never enumerate on AppKit's event thread or prompt at startup.
char *eve_list(void) {
    @autoreleasepool {
        __block SCShareableContent *content = nil;
        if (CGPreflightScreenCaptureAccess()) {
            dispatch_semaphore_t done = dispatch_semaphore_create(0);
            [SCShareableContent
                getShareableContentExcludingDesktopWindows:YES
                                       onScreenWindowsOnly:NO
                                         completionHandler:^(SCShareableContent *value, NSError *error) {
                                           content = value;
                                           dispatch_semaphore_signal(done);
                                         }];
            if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 2 * NSEC_PER_SEC)) != 0 ||
                !content) {
                mainSync(^{
                  failure = @"无法读取窗口列表，请检查屏幕录制权限";
                  windows = @{};
                });
                return NULL;
            }
        }
        NSMutableArray *rows = [NSMutableArray array];
        NSMutableDictionary *next = [NSMutableDictionary dictionary];
        for (SCWindow *w in content.windows) {
            if (!game(w))
                continue;
            SCContentFilter *filter = [[SCContentFilter alloc] initWithDesktopIndependentWindow:w];
            CGFloat scale = filter.pointPixelScale;
            CGSize size = filter.contentRect.size;
            BOOL minimized = NO;
            if (AXIsProcessTrusted() && !w.isOnScreen) {
                AXUIElementRef app = AXUIElementCreateApplication(w.owningApplication.processID);
                AXUIElementSetMessagingTimeout(app, 0.15);
                id target = matchWindow(w, app);
                minimized =
                    [attribute((__bridge AXUIElementRef)target, kAXMinimizedAttribute) boolValue];
                CFRelease(app);
            }
            NSNumber *key = identity(w);
            next[key] = w;
            [rows addObject:@{
                @"id" : key.stringValue,
                @"title" : w.title ?: @"",
                @"width" : @(lround(size.width * scale)),
                @"height" : @(lround(size.height * scale)),
                @"minimized" : @(minimized)
            }];
        }
        mainSync(^{
          windows = next;
        });
        return encode(rows);
    }
}

static int64_t foreground(void) {
    pid_t pid = NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier;
    if (pid == getpid())
        return -1;
    __block NSDictionary *snapshot;
    mainSync(^{
      snapshot = windows;
    });
    for (SCWindow *w in snapshot.allValues) {
        if (pid != w.owningApplication.processID)
            continue;
        if (!AXIsProcessTrusted())
            return 0;
        AXUIElementRef app = AXUIElementCreateApplication(pid);
        AXUIElementSetMessagingTimeout(app, 0.15);
        id focused = attribute(app, kAXFocusedWindowAttribute);
        id target = matchWindow(w, app);
        CFRelease(app);
        if (target && [target isEqual:focused])
            return identity(w).longLongValue;
    }
    return 0;
}
int64_t eve_front(void) {
    @autoreleasepool {
        return foreground();
    }
}
// Timings are cumulative milliseconds from entry, on the calling worker.
int eve_focus(int64_t key, const char *title, uint32_t *timings) {
    @autoreleasepool {
        CFTimeInterval start = CACurrentMediaTime();
        if (!AXIsProcessTrusted())
            return -1;
        __block SCWindow *w;
        __block NSUInteger candidates = 0;
        mainSync(^{
          w = windows[@(key)];
          for (SCWindow *other in windows.allValues) {
              if (other.owningApplication.processID == w.owningApplication.processID &&
                  !(other.frame.size.width == 500 && other.frame.size.height == 500 && !other.isOnScreen))
                  candidates++;
          }
        });
        if (!w || ![(w.title ?: @"") isEqual:@(title)])
            return 0;
        NSRunningApplication *owner =
            [NSRunningApplication runningApplicationWithProcessIdentifier:w.owningApplication.processID];
        if (![owner.bundleIdentifier isEqualToString:w.owningApplication.bundleIdentifier])
            return -3;
        if (owner.isActive && foreground() == key)
            return 1;
        pid_t pid = w.owningApplication.processID;
        AXUIElementRef app = AXUIElementCreateApplication(pid);
        AXUIElementSetMessagingTimeout(app, 0.3);
        id target = matchWindow(w, app);
        NSArray *entries = target ? nil : attribute(app, kAXWindowsAttribute);
        id axOwner = CFBridgingRelease(app);
        // A background EVE process may not expose an AX window until activated.
        // Only use application activation alone for a single identified game
        // window. Never infer success from a process ID: re-check AX focus below.
        BOOL unique = candidates == 1 && [w.title hasPrefix:@"EVE "] && w.frame.size.width > 500;
        if (!target && (!unique || entries.count != 0))
            return -4;
        AXUIElementRef element = (__bridge AXUIElementRef)target;
        if (element) {
            if ([attribute(element, kAXMinimizedAttribute) boolValue] &&
                AXUIElementSetAttributeValue(element, kAXMinimizedAttribute, kCFBooleanFalse) != kAXErrorSuccess)
                return -5;
            // A single game window needs no pre-activation main/raise round trips.
            if (!unique) {
                AXError main = AXUIElementSetAttributeValue(element, kAXMainAttribute, kCFBooleanTrue);
                if (main != kAXErrorSuccess && ![attribute(element, kAXMainAttribute) boolValue])
                    return -6;
                AXUIElementPerformAction(element, kAXRaiseAction);
            }
        }
        timings[0] = lround((CACurrentMediaTime() - start) * 1000);
        __block BOOL requested = NO, validOwner = NO;
        mainSync(^{
          NSRunningApplication *gameApp =
              [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
          if (!gameApp || ![gameApp isEqual:owner] || gameApp.terminated ||
              ![gameApp.bundleIdentifier isEqualToString:w.owningApplication.bundleIdentifier])
              return;
          validOwner = YES;
          if (NSApp.isActive) {
              [NSApp yieldActivationToApplication:gameApp];
              requested = [gameApp activateFromApplication:NSRunningApplication.currentApplication options:0];
          } else {
              requested = [gameApp activateWithOptions:0];
          }
        });
        if (!validOwner)
            return -3;
        // An inactive AppKit caller may be refused even for a regular EVE app.
        // Use the trusted AX application for this PID only, never a bundle-wide open.
        CFTimeInterval sent = CACurrentMediaTime();
        timings[1] = lround((sent - start) * 1000);
        AXError frontError = kAXErrorSuccess;
        BOOL retried = NO, raised = NO, observedFront = NO;
        while (CACurrentMediaTime() - sent < 2.2) {
            if (owner.terminated)
                return -3;
            CFTimeInterval elapsed = CACurrentMediaTime() - sent;
            if (NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier == pid) {
                observedFront = YES;
                if (!timings[2])
                    timings[2] = lround((CACurrentMediaTime() - start) * 1000);
                // Reuse the exact AX match. Never query the outgoing game during a Space transition.
                id focused = attribute((__bridge AXUIElementRef)axOwner, kAXFocusedWindowAttribute);
                if (focused && target && [target isEqual:focused] &&
                    (!w.title.length || [attribute(element, kAXTitleAttribute) isEqual:w.title]) &&
                    NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier == pid)
                    return 1;
                if (focused && (!target || ![target isEqual:focused]) && foreground() == key)
                    return 1;
                if (!raised && element && elapsed >= 0.12 &&
                    NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier == pid &&
                    (!w.title.length || [attribute(element, kAXTitleAttribute) isEqual:w.title])) {
                    raised = YES;
                    AXUIElementPerformAction(element, kAXRaiseAction);
                }
            } else if (observedFront) {
                // A later user activation supersedes this request. Never take focus back.
                return -2;
            } else if (!retried && (!requested || elapsed >= 0.06)) {
                if (!AXIsProcessTrusted())
                    return -1;
                retried = YES;
                frontError = AXUIElementSetAttributeValue((__bridge AXUIElementRef)axOwner,
                                                          kAXFrontmostAttribute, kCFBooleanTrue);
                timings[3] = lround((CACurrentMediaTime() - start) * 1000);
                continue;
            }
            usleep(elapsed < 0.25 ? 10000 : 25000);
        }
        if (frontError != kAXErrorSuccess)
            return (int)frontError;
        return -2;
    }
}
#import "Panel.h"
#import "Render.h"
