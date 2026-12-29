// Extracted from iLand framebufferd surface_for_present
// revision fb5e04a94824e60b4fd1a0e6738bf9cc1f30136c.
//
// CoreDisplay treats presentSurface of the same IOSurface object as a no-op.
// The historical daemon copied into a second surface when the client id
// repeated. This file keeps that resource behavior.
//
// It does not call presentSurface, bootstrap Mach services, or touch
// WindowServer. The caller owns one reference on every non-null return.

#import <Foundation/Foundation.h>
#import <IOSurface/IOSurface.h>
#import <CoreFoundation/CoreFoundation.h>
#include <string.h>
#include <stdint.h>

static IOSurfaceID g_last_id;
static int g_have_last;
static IOSurfaceRef g_bounce[2];
static int g_slot;
static size_t g_w;
static size_t g_h;
static uint64_t g_bytes_copied;

static IOSurfaceRef make_bgra(size_t w, size_t h) {
    const int bpr = (int)(w * 4);
    const int alloc = bpr * (int)h;
    NSDictionary *props = @{
        (id)kIOSurfaceWidth: @(w),
        (id)kIOSurfaceHeight: @(h),
        (id)kIOSurfaceBytesPerElement: @4,
        (id)kIOSurfaceBytesPerRow: @(bpr),
        (id)kIOSurfaceAllocSize: @(alloc),
        (id)kIOSurfacePixelFormat: @(0x42475241),
    };
    return IOSurfaceCreate((CFDictionaryRef)props);
}

void fb_bounce_reset(void) {
    for (int i = 0; i < 2; i++) {
        if (g_bounce[i]) {
            CFRelease(g_bounce[i]);
            g_bounce[i] = NULL;
        }
    }
    g_have_last = 0;
    g_last_id = 0;
    g_slot = 0;
    g_w = 0;
    g_h = 0;
}

IOSurfaceRef fb_bounce_prepare(IOSurfaceRef client) {
    if (!client) {
        return NULL;
    }
    size_t w = IOSurfaceGetWidth(client);
    size_t h = IOSurfaceGetHeight(client);
    if (w == 0 || h == 0) {
        return NULL;
    }
    IOSurfaceID sid = IOSurfaceGetID(client);
    if (!g_have_last || sid != g_last_id) {
        g_have_last = 1;
        g_last_id = sid;
        CFRetain(client);
        return client;
    }
    if (g_w != w || g_h != h) {
        for (int i = 0; i < 2; i++) {
            if (g_bounce[i]) {
                CFRelease(g_bounce[i]);
                g_bounce[i] = NULL;
            }
        }
        g_w = w;
        g_h = h;
    }
    int slot = g_slot ^ 1;
    if (!g_bounce[slot]) {
        g_bounce[slot] = make_bgra(w, h);
    }
    IOSurfaceRef bounce = g_bounce[slot];
    if (!bounce) {
        return NULL;
    }
    IOSurfaceLock(client, kIOSurfaceLockReadOnly, NULL);
    IOSurfaceLock(bounce, 0, NULL);
    const uint8_t *src = IOSurfaceGetBaseAddress(client);
    uint8_t *dst = IOSurfaceGetBaseAddress(bounce);
    size_t src_bpr = IOSurfaceGetBytesPerRow(client);
    size_t dst_bpr = IOSurfaceGetBytesPerRow(bounce);
    size_t row = src_bpr < dst_bpr ? src_bpr : dst_bpr;
    if (src && dst && row > 0) {
        for (size_t y = 0; y < h; y++) {
            memcpy(dst + y * dst_bpr, src + y * src_bpr, row);
            g_bytes_copied += row;
        }
    }
    IOSurfaceUnlock(bounce, 0, NULL);
    IOSurfaceUnlock(client, kIOSurfaceLockReadOnly, NULL);
    g_slot = slot;
    CFRetain(bounce);
    return bounce;
}

IOSurfaceRef fb_bounce_alloc(uint32_t w, uint32_t h, const uint8_t px[4]) {
    IOSurfaceRef s = make_bgra(w, h);
    if (!s) {
        return NULL;
    }
    IOSurfaceLock(s, 0, NULL);
    uint8_t *base = IOSurfaceGetBaseAddress(s);
    size_t bpr = IOSurfaceGetBytesPerRow(s);
    if (base) {
        for (uint32_t y = 0; y < h; y++) {
            for (uint32_t x = 0; x < w; x++) {
                memcpy(base + y * bpr + x * 4, px, 4);
            }
        }
    }
    IOSurfaceUnlock(s, 0, NULL);
    return s;
}

uint32_t fb_bounce_id(IOSurfaceRef s) {
    if (!s) {
        return 0;
    }
    return (uint32_t)IOSurfaceGetID(s);
}

int fb_bounce_pixel(IOSurfaceRef s, uint32_t x, uint32_t y, uint8_t out[4]) {
    if (!s || !out) {
        return -1;
    }
    IOSurfaceLock(s, kIOSurfaceLockReadOnly, NULL);
    const uint8_t *base = IOSurfaceGetBaseAddress(s);
    size_t bpr = IOSurfaceGetBytesPerRow(s);
    if (!base) {
        IOSurfaceUnlock(s, kIOSurfaceLockReadOnly, NULL);
        return -1;
    }
    memcpy(out, base + (size_t)y * bpr + (size_t)x * 4, 4);
    IOSurfaceUnlock(s, kIOSurfaceLockReadOnly, NULL);
    return 0;
}

void fb_bounce_release(IOSurfaceRef s) {
    if (s) {
        CFRelease(s);
    }
}

uint64_t fb_bounce_bytes_copied(void) {
    return g_bytes_copied;
}
