#import <AppKit/AppKit.h>

// Decode both images through the same sRGB conversion, at their native pixel size.
static CGContextRef decode(const char *path) {
    NSBitmapImageRep *rep = [NSBitmapImageRep imageRepWithData:[NSData dataWithContentsOfFile:@(path)]];
    if (!rep) exit(1);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx = CGBitmapContextCreate(NULL, rep.pixelsWide, rep.pixelsHigh, 8,
        rep.pixelsWide*4, space, kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big);
    CGColorSpaceRelease(space);
    if (!ctx) exit(1);
    CGContextDrawImage(ctx, CGRectMake(0,0,rep.pixelsWide,rep.pixelsHigh), rep.CGImage);
    return ctx;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 4) return 1;
        CGContextRef a = decode(argv[1]), b = decode(argv[2]);
        size_t width = CGBitmapContextGetWidth(a), height = CGBitmapContextGetHeight(a);
        if (width != CGBitmapContextGetWidth(b) || height != CGBitmapContextGetHeight(b)) {
            fprintf(stderr, "Expected %zux%zu, got %zux%zu\n", width,height,CGBitmapContextGetWidth(b),CGBitmapContextGetHeight(b));
            return 2;
        }
        unsigned char *ref = CGBitmapContextGetData(a), *out = CGBitmapContextGetData(b);
        size_t changed = 0, sum = 0;
        for (size_t i=0; i<width*height*4; i+=4) {
            for (int j=0; j<3; j++) {
                out[i+j] = abs(ref[i+j]-out[i+j]);
                sum += out[i+j];
            }
            out[i+3] = 255;
            if (out[i] || out[i+1] || out[i+2]) changed++;
        }
        CGImageRef image = CGBitmapContextCreateImage(b);
        NSBitmapImageRep *diff = [[NSBitmapImageRep alloc] initWithCGImage:image];
        NSData *png = [diff representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        if (![png writeToFile:@(argv[3]) atomically:YES]) return 1;
        printf("{\"width\":%zu,\"height\":%zu,\"changedPixels\":%zu,\"meanAbsoluteRGB\":%.5f}\n",
            width,height,changed,(double)sum/(3*width*height));
    }
}
