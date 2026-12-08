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

#ifdef __ANDROID__
#include <android/bitmap.h>
#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static JavaVM *g_img_vm = NULL;

void fl_img_init(void *vm) {
    g_img_vm = (JavaVM *)vm;
}

static JNIEnv *img_env(int *detach) {
    *detach = 0;
    if (!g_img_vm) return NULL;
    JNIEnv *env = NULL;
    if ((*g_img_vm)->GetEnv(g_img_vm, (void **)&env, JNI_VERSION_1_6) == JNI_EDETACHED) {
        if ((*g_img_vm)->AttachCurrentThread(g_img_vm, &env, NULL) != 0) return NULL;
        *detach = 1;
    }
    return env;
}

uint8_t *fl_img_decode(const uint8_t *data, int len, int *out_w, int *out_h) {
    if (!data || len <= 0) return NULL;
    int detach = 0;
    JNIEnv *env = img_env(&detach);
    if (!env) return NULL;

    uint8_t *rgba = NULL;
    jbyteArray arr = (*env)->NewByteArray(env, len);
    if (arr) {
        (*env)->SetByteArrayRegion(env, arr, 0, len, (const jbyte *)data);
        jclass bf = (*env)->FindClass(env, "android/graphics/BitmapFactory");
        jclass opts_cls = (*env)->FindClass(env, "android/graphics/BitmapFactory$Options");
        jclass cfg_cls = (*env)->FindClass(env, "android/graphics/Bitmap$Config");
        if (bf && opts_cls && cfg_cls) {
            jmethodID opts_init = (*env)->GetMethodID(env, opts_cls, "<init>", "()V");
            jobject opts = (*env)->NewObject(env, opts_cls, opts_init);
            jfieldID pref_fid = (*env)->GetFieldID(env, opts_cls, "inPreferredConfig", "Landroid/graphics/Bitmap$Config;");
            jfieldID argb_fid = (*env)->GetStaticFieldID(env, cfg_cls, "ARGB_8888", "Landroid/graphics/Bitmap$Config;");
            jobject argb = (*env)->GetStaticObjectField(env, cfg_cls, argb_fid);
            (*env)->SetObjectField(env, opts, pref_fid, argb);

            jmethodID dec = (*env)->GetStaticMethodID(env, bf, "decodeByteArray",
                "([BIILandroid/graphics/BitmapFactory$Options;)Landroid/graphics/Bitmap;");
            jobject bmp = (*env)->CallStaticObjectMethod(env, bf, dec, arr, 0, len, opts);
            if (bmp) {
                AndroidBitmapInfo info;
                void *pixels = NULL;
                if (AndroidBitmap_getInfo(env, bmp, &info) == ANDROID_BITMAP_RESULT_SUCCESS &&
                    info.format == ANDROID_BITMAP_FORMAT_RGBA_8888 &&
                    AndroidBitmap_lockPixels(env, bmp, &pixels) == ANDROID_BITMAP_RESULT_SUCCESS) {
                    size_t row = (size_t)info.width * 4;
                    rgba = (uint8_t *)malloc(row * info.height);
                    if (rgba) {
                        for (uint32_t y = 0; y < info.height; y++) {
                            memcpy(rgba + y * row, (const uint8_t *)pixels + y * info.stride, row);
                        }
                        *out_w = (int)info.width;
                        *out_h = (int)info.height;
                    }
                    AndroidBitmap_unlockPixels(env, bmp);
                }
                jclass bmp_cls = (*env)->GetObjectClass(env, bmp);
                jmethodID rec = (*env)->GetMethodID(env, bmp_cls, "recycle", "()V");
                if (rec) (*env)->CallVoidMethod(env, bmp, rec);
                (*env)->DeleteLocalRef(env, bmp_cls);
                (*env)->DeleteLocalRef(env, bmp);
            }
            (*env)->DeleteLocalRef(env, argb);
            (*env)->DeleteLocalRef(env, opts);
        }
        if (bf) (*env)->DeleteLocalRef(env, bf);
        if (opts_cls) (*env)->DeleteLocalRef(env, opts_cls);
        if (cfg_cls) (*env)->DeleteLocalRef(env, cfg_cls);
        (*env)->DeleteLocalRef(env, arr);
    }
    if (detach) (*g_img_vm)->DetachCurrentThread(g_img_vm);
    return rgba;
}

uint8_t *fl_img_encode_png(const uint8_t *rgba, int w, int h, int *out_len) {
    if (!rgba || w <= 0 || h <= 0) return NULL;
    int detach = 0;
    JNIEnv *env = img_env(&detach);
    if (!env) return NULL;

    uint8_t *buf = NULL;
    jclass bmp_cls = (*env)->FindClass(env, "android/graphics/Bitmap");
    jclass cfg_cls = (*env)->FindClass(env, "android/graphics/Bitmap$Config");
    jclass fmt_cls = (*env)->FindClass(env, "android/graphics/Bitmap$CompressFormat");
    jclass baos_cls = (*env)->FindClass(env, "java/io/ByteArrayOutputStream");
    if (bmp_cls && cfg_cls && fmt_cls && baos_cls) {
        jfieldID argb_fid = (*env)->GetStaticFieldID(env, cfg_cls, "ARGB_8888", "Landroid/graphics/Bitmap$Config;");
        jobject argb = (*env)->GetStaticObjectField(env, cfg_cls, argb_fid);
        jmethodID create = (*env)->GetStaticMethodID(env, bmp_cls, "createBitmap",
            "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;");
        jobject bmp = (*env)->CallStaticObjectMethod(env, bmp_cls, create, w, h, argb);
        if (bmp) {
            void *pixels = NULL;
            if (AndroidBitmap_lockPixels(env, bmp, &pixels) == ANDROID_BITMAP_RESULT_SUCCESS) {
                memcpy(pixels, rgba, (size_t)w * (size_t)h * 4);
                AndroidBitmap_unlockPixels(env, bmp);

                jmethodID baos_init = (*env)->GetMethodID(env, baos_cls, "<init>", "()V");
                jobject baos = (*env)->NewObject(env, baos_cls, baos_init);
                jfieldID png_fid = (*env)->GetStaticFieldID(env, fmt_cls, "PNG", "Landroid/graphics/Bitmap$CompressFormat;");
                jobject png_fmt = (*env)->GetStaticObjectField(env, fmt_cls, png_fid);
                jmethodID comp = (*env)->GetMethodID(env, bmp_cls, "compress",
                    "(Landroid/graphics/Bitmap$CompressFormat;ILjava/io/OutputStream;)Z");
                if (baos && png_fmt && (*env)->CallBooleanMethod(env, bmp, comp, png_fmt, 100, baos)) {
                    jmethodID to_bytes = (*env)->GetMethodID(env, baos_cls, "toByteArray", "()[B");
                    jbyteArray out_arr = (jbyteArray)(*env)->CallObjectMethod(env, baos, to_bytes);
                    if (out_arr) {
                        jsize n = (*env)->GetArrayLength(env, out_arr);
                        buf = (uint8_t *)malloc((size_t)n);
                        if (buf) {
                            (*env)->GetByteArrayRegion(env, out_arr, 0, n, (jbyte *)buf);
                            *out_len = (int)n;
                        }
                        (*env)->DeleteLocalRef(env, out_arr);
                    }
                }
                if (png_fmt) (*env)->DeleteLocalRef(env, png_fmt);
                if (baos) (*env)->DeleteLocalRef(env, baos);
            }
            jmethodID rec = (*env)->GetMethodID(env, bmp_cls, "recycle", "()V");
            if (rec) (*env)->CallVoidMethod(env, bmp, rec);
            (*env)->DeleteLocalRef(env, bmp);
        }
        (*env)->DeleteLocalRef(env, argb);
    }
    if (bmp_cls) (*env)->DeleteLocalRef(env, bmp_cls);
    if (cfg_cls) (*env)->DeleteLocalRef(env, cfg_cls);
    if (fmt_cls) (*env)->DeleteLocalRef(env, fmt_cls);
    if (baos_cls) (*env)->DeleteLocalRef(env, baos_cls);
    if (detach) (*g_img_vm)->DetachCurrentThread(g_img_vm);
    return buf;
}

void fl_img_free(uint8_t *p) {
    free(p);
}
#endif
