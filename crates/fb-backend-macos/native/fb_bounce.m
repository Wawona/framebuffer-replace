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
#include "fb_checked_surface.h"

static IOSurfaceID g_last_id;
static int g_have_last;
static IOSurfaceRef g_bounce[2];
static int g_slot;
static size_t g_w;
static size_t g_h;
static uint64_t g_bytes_copied;

static IOSurfaceRef make_bgra(size_t w, size_t h) {
    size_t bpr, alloc;
    if (!fb_bgra_iosurface_layout(w, h, &bpr, &alloc)) return NULL;
    NSDictionary *props = @{
        (id)kIOSurfaceWidth: @(w),
        (id)kIOSurfaceHeight: @(h),
        (id)kIOSurfaceBytesPerElement: @4,
        (id)kIOSurfaceBytesPerRow: @(bpr),
        (id)kIOSurfaceAllocSize: @(alloc),
        (id)kIOSurfacePixelFormat: @(0x42475241),
    };
    IOSurfaceRef surface = IOSurfaceCreate((CFDictionaryRef)props);
    if (!fb_bgra_surface(surface) ||
        IOSurfaceGetWidth(surface) != w || IOSurfaceGetHeight(surface) != h) {
        if (surface) CFRelease(surface);
        return NULL;
    }
    return surface;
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
    if (!fb_bgra_surface(client)) return NULL;
    size_t w = IOSurfaceGetWidth(client);
    size_t h = IOSurfaceGetHeight(client);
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
    if (!fb_bgra_surface(bounce) ||
        IOSurfaceLock(client, kIOSurfaceLockReadOnly, NULL) != 0) return NULL;
    if (IOSurfaceLock(bounce, 0, NULL) != 0) {
        IOSurfaceUnlock(client, kIOSurfaceLockReadOnly, NULL);
        return NULL;
    }
    const uint8_t *src = IOSurfaceGetBaseAddress(client);
    uint8_t *dst = IOSurfaceGetBaseAddress(bounce);
    size_t src_bpr = IOSurfaceGetBytesPerRow(client);
    size_t dst_bpr = IOSurfaceGetBytesPerRow(bounce);
    size_t row = w * 4;
    if (src && dst) {
        for (size_t y = 0; y < h; y++)
            memcpy(dst + y * dst_bpr, src + y * src_bpr, row);
    }
    IOReturn dst_unlock = IOSurfaceUnlock(bounce, 0, NULL);
    IOReturn src_unlock = IOSurfaceUnlock(client, kIOSurfaceLockReadOnly, NULL);
    if (!src || !dst || dst_unlock != 0 || src_unlock != 0) return NULL;
    if (UINT64_MAX - g_bytes_copied < row * h) g_bytes_copied = UINT64_MAX;
    else g_bytes_copied += row * h;
    g_slot = slot;
    CFRetain(bounce);
    return bounce;
}

IOSurfaceRef fb_bounce_alloc(uint32_t w, uint32_t h, const uint8_t px[4]) {
    if (!px) return NULL;
    IOSurfaceRef s = make_bgra(w, h);
    if (!s) return NULL;
    if (!fb_bgra_surface(s) || IOSurfaceLock(s, 0, NULL) != 0) {
        CFRelease(s);
        return NULL;
    }
    uint8_t *base = IOSurfaceGetBaseAddress(s);
    size_t bpr = IOSurfaceGetBytesPerRow(s);
    if (base) {
        for (uint32_t y = 0; y < h; y++) {
            for (uint32_t x = 0; x < w; x++) {
                memcpy(base + y * bpr + x * 4, px, 4);
            }
        }
    }
    IOReturn unlock = IOSurfaceUnlock(s, 0, NULL);
    if (!base || unlock != 0) {
        CFRelease(s);
        return NULL;
    }
    return s;
}

uint32_t fb_bounce_id(IOSurfaceRef s) {
    if (!s) {
        return 0;
    }
    return (uint32_t)IOSurfaceGetID(s);
}

int fb_bounce_pixel(IOSurfaceRef s, uint32_t x, uint32_t y, uint8_t out[4]) {
    if (!out || !fb_bgra_coord(s, x, y) ||
        IOSurfaceLock(s, kIOSurfaceLockReadOnly, NULL) != 0) return -1;
    const uint8_t *base = IOSurfaceGetBaseAddress(s);
    size_t bpr = IOSurfaceGetBytesPerRow(s);
    if (!base) {
        IOSurfaceUnlock(s, kIOSurfaceLockReadOnly, NULL);
        return -1;
    }
    memcpy(out, base + (size_t)y * bpr + (size_t)x * 4, 4);
    return IOSurfaceUnlock(s, kIOSurfaceLockReadOnly, NULL) == 0 ? 0 : -1;
}

void fb_bounce_release(IOSurfaceRef s) {
    if (s) {
        CFRelease(s);
    }
}

uint64_t fb_bounce_bytes_copied(void) {
    return g_bytes_copied;
}
