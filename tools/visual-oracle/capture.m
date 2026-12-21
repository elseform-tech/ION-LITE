#import <WebKit/WebKit.h>
#include <libproc.h>
#include <mach/mach_time.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <unistd.h>

// Tauri handed us the WKWebView here. This does not imply a rendered page.
static uint64_t webViewHandleTime;

static void fail(NSString *reason) {
    NSLog(@"Visual oracle failed: %@", reason);
    exit(1);
}

// Private WebKit test SPI, only linked by the debug visual oracle.
@interface WKWebView (IonRendererProbe)
- (void)_killWebContentProcessAndResetState;
- (pid_t)_webProcessIdentifier;
@end

static void capture(WKWebView *view, NSUInteger step, NSString *script);
static NSString *const readyDocument = @"document.readyState === 'complete' && !!document.querySelector('#prompt')";

static NSButton *keepOpenButton(NSView *view) {
    if ([view isKindOfClass:NSButton.class] && [[(NSButton *)view title] isEqual:@"Keep open"])
        return (NSButton *)view;
    for (NSView *child in view.subviews) {
        NSButton *button = keepOpenButton(child);
        if (button) return button;
    }
    return nil;
}

static void checkQuitWarning(WKWebView *view, NSString *script, int remaining) {
    if (!remaining) fail(@"Missing unsaved reply confirmation");
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 100*NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        NSButton *button = keepOpenButton(view.window.attachedSheet.contentView);
        if (!button) return checkQuitWarning(view, script, remaining-1);
        [button performClick:nil];
        NSLog(@"Kept unsaved reply open after Quit");
        capture(view, 2, script);
    });
}

static void waitForRenderer(WKWebView *view, pid_t previous, NSURL *url, NSString *script, int remaining) {
    if (!remaining) fail([NSString stringWithFormat:@"Renderer recovery failed (alive=%d replaced=%d loading=%d sameURL=%d)",
        view._webProcessIdentifier > 0, view._webProcessIdentifier != previous, view.loading, [view.URL isEqual:url]]);
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 100*NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        pid_t current = view._webProcessIdentifier;
        struct proc_bsdshortinfo old;
        if (current <= 0 || current == previous || view.loading || ![view.URL isEqual:url] ||
            proc_pidinfo(previous, PROC_PIDT_SHORTBSDINFO, 0, &old, sizeof(old)) != 0 || errno != ESRCH) {
            waitForRenderer(view, previous, url, script, remaining-1);
            return;
        }
        [view evaluateJavaScript:readyDocument
            completionHandler:^(id ready, NSError *error) {
                if (!error && [ready boolValue] && view._webProcessIdentifier == current) {
                    NSLog(@"Verified replacement WebKit renderer and ready document");
                    capture(view, 1, script);
                } else waitForRenderer(view, previous, url, script, remaining-1);
            }];
    });
}

static void requireRendererOracle(WKWebView *view) {
    NSDictionary *env = NSProcessInfo.processInfo.environment;
    NSString *out = env[@"ION_CAPTURE_DIR"];
    struct stat dir;
    if (![out.lastPathComponent hasPrefix:@"ion-oracle-"] ||
        ![out isEqual:env[@"HOME"]] || ![out isEqual:env[@"TMPDIR"]] ||
        ![env[@"ION_ACP_EXECUTABLE"] isEqual:[out stringByAppendingPathComponent:@"counted-agent.mjs"]] ||
        ![env[@"ION_HOME"] isEqual:[out stringByAppendingPathComponent:@"lab/profile"]] ||
        ![env[@"ION_V3_MIGRATE_FROM"] isEqual:[out stringByAppendingPathComponent:@"lab/projects.json"]] ||
        ![env[@"ION_V3_SANDBOX"] isEqual:@"1"] ||
        env[@"ION_LIVE"] || env[@"CODEX_HOME"] || !view.window ||
        view.configuration.websiteDataStore.isPersistent ||
        lstat(out.fileSystemRepresentation, &dir) || !S_ISDIR(dir.st_mode) ||
        dir.st_uid != geteuid() || (dir.st_mode & 0777) != 0700)
        fail(@"Renderer interruption requires a private dummy oracle");
    if (![view respondsToSelector:@selector(_killWebContentProcessAndResetState)] ||
        ![view respondsToSelector:@selector(_webProcessIdentifier)])
        fail(@"WebKit renderer test selectors unavailable");
}

static void interruptRenderer(WKWebView *view, NSString *script) {
    requireRendererOracle(view);
    pid_t previous = view._webProcessIdentifier;
    NSURL *url = view.URL;
    if (previous <= 0 || !url || view.loading) fail(@"No stable test renderer");
    [view _killWebContentProcessAndResetState];
    waitForRenderer(view, previous, url, script, 200);
}

static void capture(WKWebView *view, NSUInteger step, NSString *script) {
    BOOL smoke = NSProcessInfo.processInfo.environment[@"ION_SMOKE"] != nil;
    NSArray *states = smoke ? @[@"chat", @"stop", @"permission", @"denied", @"dispatch", @"history"] : @[@"start", @"limits", @"team", @"question", @"approval", @"activity", @"compact", @"chat-view", @"team-view", @"customize-view"];
    if (NSProcessInfo.processInfo.environment[@"ION_LIVE"]) states = @[@"live-chat", @"live-dispatch"];
    if ([NSProcessInfo.processInfo.environment[@"ION_LIVE"] isEqualToString:@"challenge"]) states = @[@"live-challenge"];
    if ([NSProcessInfo.processInfo.environment[@"ION_SMOKE"] isEqualToString:@"stream"]) states = @[@"stream"];
    if ([NSProcessInfo.processInfo.environment[@"ION_SMOKE"] isEqualToString:@"smooth"]) states = @[@"smooth"];
    NSString *scenario = NSProcessInfo.processInfo.environment[@"ION_SMOKE"];
    if ([scenario isEqualToString:@"renderer"]) {
        requireRendererOracle(view);
        states = @[@"pending", @"reloaded", @"completed"];
    }
    BOOL denyWrite = [scenario isEqualToString:@"denied-save"] || [scenario isEqualToString:@"denied-reply"];
    if (denyWrite) states = @[@"pending", @"denied", @"completed"];
    if ([scenario isEqualToString:@"account"]) states = @[@"refused", @"empty"];
    if ([scenario hasPrefix:@"memory"]) states = @[scenario];
    if ([scenario containsString:@"department"] || [scenario isEqualToString:@"live-team"] || [scenario isEqualToString:@"history"] || [scenario isEqualToString:@"paging"]) states = @[scenario];
    NSString *theme = step % 2 ? @"dark" : @"light";
    NSString *state = states[smoke ? step : step/2];
    if ([state isEqual:@"compact"] && step % 2 == 0) {
        [view.window setContentSize:NSMakeSize(660,480)];
        view.pageZoom = 1.25;
    }
    // macOS may constrain the initial window to the CI display's work area.
    if (([state isEqual:@"start"] || [state isEqual:@"chat-view"]) && step % 2 == 0) {
        view.pageZoom = 1;
        [view.window setContentSize:NSMakeSize(1180,787)];
    }
    BOOL paging = [state isEqualToString:@"paging"];
    uint64_t probeStart = paging ? mach_absolute_time() : 0;
    [view callAsyncJavaScript:script arguments:@{@"state":state, @"theme":theme} inFrame:nil
        inContentWorld:WKContentWorld.pageWorld completionHandler:^(id ready, NSError *error) {
        if (paging && [ready isKindOfClass:NSDictionary.class]) {
            // Sample before encoding or snapshotting. Darwin reports ru_maxrss in bytes.
            uint64_t end = mach_absolute_time();
            struct rusage usage;
            struct rusage_info_v0 info = {0};
            mach_timebase_info_data_t clock;
            if (getrusage(RUSAGE_SELF, &usage) != 0 ||
                proc_pid_rusage(getpid(), RUSAGE_INFO_V0, (rusage_info_t *)&info) != 0 ||
                mach_timebase_info(&clock) != KERN_SUCCESS || !clock.denom ||
                !info.ri_proc_start_abstime || info.ri_proc_start_abstime > webViewHandleTime ||
                webViewHandleTime > probeStart || probeStart > end) fail(@"Invalid paging host metrics");
            double ms = (double)clock.numer / clock.denom / 1e6;
            NSMutableDictionary *metrics = [ready mutableCopy];
            metrics[@"nativeHost"] = @{
                @"peakRssBytes": @(usage.ru_maxrss),
                @"startToWebViewHandleMs": @((webViewHandleTime - info.ri_proc_start_abstime) * ms),
                @"startToProbeEndMs": @((end - info.ri_proc_start_abstime) * ms),
                @"probeMs": @((end - probeStart) * ms)
            };
            ready = metrics;
        }
        if ([ready isKindOfClass:NSDictionary.class]) {
            NSString *folder = NSProcessInfo.processInfo.environment[@"ION_CAPTURE_DIR"];
            NSString *file = [folder stringByAppendingPathComponent:[state stringByAppendingPathExtension:@"json"]];
            if (![[NSJSONSerialization dataWithJSONObject:ready options:0 error:nil] writeToFile:file atomically:YES]) fail(@"Cannot save metrics");
            ready = @YES;
        }
        if (error) NSLog(@"Snapshot state %@ failed: %@",state,error);
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 350*NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
            WKSnapshotConfiguration *config = [WKSnapshotConfiguration new];
            config.snapshotWidth = @(view.bounds.size.width / view.window.backingScaleFactor);
            // WebKit rounds the output down to whole points before applying
            // the Retina scale. Include a spare row for odd-height viewports.
            NSRect rect = view.bounds;
            if (view.window.backingScaleFactor == 2 && (NSInteger)rect.size.height % 2)
                rect.size.height++;
            config.rect = rect;
            [view takeSnapshotWithConfiguration:config completionHandler:^(NSImage *image, NSError *err) {
                if (!image) fail(err.localizedDescription);
                NSBitmapImageRep *bitmap = [NSBitmapImageRep imageRepWithData:image.TIFFRepresentation];
                if (bitmap.pixelsHigh == view.bounds.size.height + 1) {
                    CGImageRef crop = CGImageCreateWithImageInRect(bitmap.CGImage, view.bounds);
                    bitmap = [[NSBitmapImageRep alloc] initWithCGImage:crop];
                    CGImageRelease(crop);
                }
                NSData *png = [bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
                NSString *dir = NSProcessInfo.processInfo.environment[@"ION_CAPTURE_DIR"];
                NSString *name = smoke ? [state stringByAppendingPathExtension:@"png"] : [NSString stringWithFormat:@"%@-%@.png",state,theme];
                if (![ready boolValue]) name = @"unready.png";
                NSString *path = [dir stringByAppendingPathComponent:name];
                if (![png writeToFile:path atomically:YES]) fail(@"Cannot write PNG");
                NSLog(@"%@ %ld x %ld, display scale %.1f",path,bitmap.pixelsWide,bitmap.pixelsHigh,view.window.backingScaleFactor);
                if (![ready boolValue]) fail(error.localizedDescription ?: state);
                if (denyWrite && step < 2) {
                    // The parent verifies the database at each write boundary.
                    puts(state.UTF8String);
                    fflush(stdout);
                    if (getchar() != '+') fail(@"Missing permission probe acknowledgement");
                }
                if ([scenario isEqualToString:@"denied-reply"] && step == 1) {
                    NSMenu *appMenu = NSApp.mainMenu.itemArray.firstObject.submenu;
                    NSInteger quit = -1;
                    for (NSMenuItem *item in appMenu.itemArray) {
                        if ([item.keyEquivalent.lowercaseString isEqual:@"q"] &&
                            item.keyEquivalentModifierMask == NSEventModifierFlagCommand)
                            quit = [appMenu indexOfItem:item];
                    }
                    if (!appMenu || quit < 0) fail(@"Missing Command-Q menu action");
                    NSLog(@"Invoking Quit in the unsaved fixture");
                    checkQuitWarning(view, script, 60);
                    [appMenu performActionForItemAtIndex:quit];
                    return;
                }
                if ([scenario isEqualToString:@"renderer"] && [state isEqualToString:@"pending"]) {
                    interruptRenderer(view, script);
                    return;
                }
                if ([state isEqualToString:@"refused"]) {
                    // Send Return only to this webview's window after the probe confirms focus.
                    for (NSNumber *type in @[@(NSEventTypeKeyDown), @(NSEventTypeKeyUp)]) {
                        [view.window sendEvent:[NSEvent keyEventWithType:type.unsignedIntegerValue
                            location:NSZeroPoint modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime
                            windowNumber:view.window.windowNumber context:nil characters:@"\r"
                            charactersIgnoringModifiers:@"\r" isARepeat:NO keyCode:36]];
                    }
                }
                if (step + 1 == states.count * (smoke ? 1 : 2)) [NSApp terminate:nil];
                else capture(view, step+1, script);
            }];
        });
    }];
}

// Initial navigation can discard an async script injected into the blank page.
// Only poll the read-only probe. Run each scenario exactly once.
static void waitForDocument(WKWebView *view, NSString *script, int remaining) {
    if (!remaining) fail(@"Timed out waiting for the ION document");
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 50*NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        [view evaluateJavaScript:readyDocument completionHandler:^(id ready, NSError *error) {
            if (!error && [ready boolValue] && !view.loading) capture(view, 0, script);
            else waitForDocument(view, script, remaining-1);
        }];
    });
}

void ion_capture(WKWebView *view) {
    if ([NSProcessInfo.processInfo.environment[@"ION_SMOKE"] isEqualToString:@"paging"])
        webViewHandleTime = mach_absolute_time();
    NSString *path = NSProcessInfo.processInfo.environment[@"ION_CAPTURE_SCRIPT"];
    NSString *source = [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:nil];
    if (!source) fail(@"Missing fixture script");
    NSString *script = [NSString stringWithFormat:@"return await (%@)(state,theme)",source];
    waitForDocument(view, script, 200);
}
