#ifdef __APPLE__
#include <CoreFoundation/CoreFoundation.h>
#include <CoreGraphics/CoreGraphics.h>
#include <ImageIO/ImageIO.h>
#include <stdlib.h>
#include <stdint.h>

uint8_t *fl_img_decode(const uint8_t *data, int len, int *out_w, int *out_h) {
    if (!data || len <= 0) return NULL;
    CFDataRef cf = CFDataCreateWithBytesNoCopy(NULL, data, len, kCFAllocatorNull);
    if (!cf) return NULL;
    CGImageSourceRef src = CGImageSourceCreateWithData(cf, NULL);
    CFRelease(cf);
    if (!src) return NULL;
    CGImageRef img = CGImageSourceCreateImageAtIndex(src, 0, NULL);
    CFRelease(src);
    if (!img) return NULL;

    int w = (int)CGImageGetWidth(img);
    int h = (int)CGImageGetHeight(img);
    if (w <= 0 || h <= 0) {
        CGImageRelease(img);
        return NULL;
    }
    uint8_t *rgba = (uint8_t *)calloc((size_t)w * (size_t)h, 4);
    if (!rgba) {
        CGImageRelease(img);
        return NULL;
    }
    CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
    CGContextRef ctx = CGBitmapContextCreate(
        rgba, (size_t)w, (size_t)h, 8, (size_t)w * 4, cs,
        kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big);
    CGColorSpaceRelease(cs);
    if (ctx) {
        CGContextDrawImage(ctx, CGRectMake(0, 0, w, h), img);
        CGContextRelease(ctx);
        *out_w = w;
        *out_h = h;
    } else {
        free(rgba);
        rgba = NULL;
    }
    CGImageRelease(img);
    return rgba;
}

uint8_t *fl_img_encode_png(const uint8_t *rgba, int w, int h, int *out_len) {
    if (!rgba || w <= 0 || h <= 0) return NULL;
    CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
    CGDataProviderRef dp = CGDataProviderCreateWithData(NULL, rgba, (size_t)w * (size_t)h * 4, NULL);
    CGImageRef img = CGImageCreate(
        (size_t)w, (size_t)h, 8, 32, (size_t)w * 4, cs,
        kCGImageAlphaLast | kCGBitmapByteOrder32Big, dp, NULL, false, kCGRenderingIntentDefault);
    CGDataProviderRelease(dp);
    CGColorSpaceRelease(cs);
    if (!img) return NULL;

    CFMutableDataRef out = CFDataCreateMutable(NULL, 0);
    CGImageDestinationRef dst = out ? CGImageDestinationCreateWithData(out, CFSTR("public.png"), 1, NULL) : NULL;
    uint8_t *buf = NULL;
    if (dst) {
        CGImageDestinationAddImage(dst, img, NULL);
        if (CGImageDestinationFinalize(dst)) {
            CFIndex n = CFDataGetLength(out);
            buf = (uint8_t *)malloc((size_t)n);
            if (buf) {
                CFDataGetBytes(out, CFRangeMake(0, n), buf);
                *out_len = (int)n;
            }
        }
        CFRelease(dst);
    }
    if (out) CFRelease(out);
    CGImageRelease(img);
    return buf;
}

void fl_img_free(uint8_t *p) {
    free(p);
}
#endif
