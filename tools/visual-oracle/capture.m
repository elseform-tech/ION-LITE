#import <WebKit/WebKit.h>

static void fail(NSString *reason) {
    NSLog(@"Visual oracle failed: %@", reason);
    exit(1);
}

static void capture(WKWebView *view, int step, NSString *script) {
    BOOL smoke = NSProcessInfo.processInfo.environment[@"ION_SMOKE"] != nil;
    NSArray *states = smoke ? @[@"chat", @"stop", @"permission", @"denied", @"dispatch", @"history"] : @[@"start", @"limits", @"team", @"question", @"approval", @"activity", @"compact"];
    if (NSProcessInfo.processInfo.environment[@"ION_LIVE"]) states = @[@"live-chat", @"live-dispatch"];
    if ([NSProcessInfo.processInfo.environment[@"ION_LIVE"] isEqualToString:@"challenge"]) states = @[@"live-challenge"];
    if ([NSProcessInfo.processInfo.environment[@"ION_SMOKE"] isEqualToString:@"stream"]) states = @[@"stream"];
    if ([NSProcessInfo.processInfo.environment[@"ION_SMOKE"] isEqualToString:@"smooth"]) states = @[@"smooth"];
    NSString *scenario = NSProcessInfo.processInfo.environment[@"ION_SMOKE"];
    if ([scenario containsString:@"department"] || [scenario isEqualToString:@"live-team"]) states = @[scenario];
    NSString *theme = step % 2 ? @"dark" : @"light";
    NSString *state = states[smoke ? step : step/2];
    if ([state isEqual:@"compact"] && step % 2 == 0) {
        [view.window setContentSize:NSMakeSize(660,480)];
        view.pageZoom = 1.25;
    }
    [view callAsyncJavaScript:script arguments:@{@"state":state, @"theme":theme} inFrame:nil
        inContentWorld:WKContentWorld.pageWorld completionHandler:^(id ready, NSError *error) {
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
                if (step + 1 == states.count * (smoke ? 1 : 2)) [NSApp terminate:nil];
                else capture(view, step+1, script);
            }];
        });
    }];
}

void ion_capture(WKWebView *view) {
    NSString *path = NSProcessInfo.processInfo.environment[@"ION_CAPTURE_SCRIPT"];
    NSString *source = [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:nil];
    if (!source) fail(@"Missing fixture script");
    NSString *script = [NSString stringWithFormat:@"return await (%@)(state,theme)",source];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 500*NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        capture(view, 0, script);
    });
}
