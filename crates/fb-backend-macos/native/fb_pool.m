// Rotating IOSurface slots. Not the historical bounce copy.
// A slot stays checked out until simulated completion or retirement.
// Simulated completion is not native display completion.
// This file does not call presentSurface.

#import <Foundation/Foundation.h>
#import <IOSurface/IOSurface.h>
#include <stdint.h>
#include <string.h>
#include "fb_checked_surface.h"

#define FB_POOL_SLOTS 3

typedef struct {
    IOSurfaceRef surface;
    int inflight;
    uint64_t generation;
} FbSlot;

/* Every entry point below, including fb_pool_metal_store in fb_metal.m,
 * is called under the exclusive Rust PoolSession lifetime guard. Raw FFI
 * clients must hold that same guard; the borrowed checked surface cannot
 * outlive the guard. */
static FbSlot g_slots[FB_POOL_SLOTS];
static uint32_t g_w;
static uint32_t g_h;
static uint64_t g_pool_copied;
static uint64_t g_next_gen = 1;

static IOSurfaceRef make_bgra(uint32_t w, uint32_t h) {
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

static void drop_slots(void) {
    for (int i = 0; i < FB_POOL_SLOTS; i++) {
        if (g_slots[i].surface) {
            CFRelease(g_slots[i].surface);
            g_slots[i].surface = NULL;
        }
        g_slots[i].inflight = 0;
        g_slots[i].generation = 0;
    }
}

int fb_pool_configure(uint32_t w, uint32_t h) {
    for (int i = 0; i < FB_POOL_SLOTS; i++) {
        if (g_slots[i].inflight) {
            return -2;
        }
    }
    size_t row, bytes;
    if (!fb_bgra_iosurface_layout(w, h, &row, &bytes)) return -1;
    drop_slots();
    g_w = 0;
    g_h = 0;
    for (int i = 0; i < FB_POOL_SLOTS; i++) {
        g_slots[i].surface = make_bgra(w, h);
        if (!fb_bgra_surface(g_slots[i].surface)) {
            drop_slots();
            return -1;
        }
    }
    g_w = w;
    g_h = h;
    return 0;
}

uint32_t fb_pool_acquire(uint64_t *generation) {
    if (!generation || g_next_gen == UINT64_MAX) return 0;
    for (int i = 0; i < FB_POOL_SLOTS; i++) {
        if (g_slots[i].surface && !g_slots[i].inflight) {
            g_slots[i].inflight = 1;
            g_slots[i].generation = g_next_gen++;
            if (generation) {
                *generation = g_slots[i].generation;
            }
            return (uint32_t)IOSurfaceGetID(g_slots[i].surface);
        }
    }
    return 0;
}

static FbSlot *slot_for(uint32_t id) {
    for (int i = 0; i < FB_POOL_SLOTS; i++) {
        if (g_slots[i].surface && (uint32_t)IOSurfaceGetID(g_slots[i].surface) == id) {
            return &g_slots[i];
        }
    }
    return NULL;
}

int fb_pool_paint(uint32_t id, const uint8_t px[4]) {
    FbSlot *slot = slot_for(id);
    if (!slot || !slot->inflight || !px || !fb_bgra_surface(slot->surface)) {
        return -1;
    }
    if (IOSurfaceLock(slot->surface, 0, NULL) != 0) return -1;
    uint8_t *base = IOSurfaceGetBaseAddress(slot->surface);
    size_t bpr = IOSurfaceGetBytesPerRow(slot->surface);
    if (!base) {
        IOSurfaceUnlock(slot->surface, 0, NULL);
        return -1;
    }
    for (uint32_t y = 0; y < g_h; y++) {
        for (uint32_t x = 0; x < g_w; x++) {
            memcpy(base + y * bpr + x * 4, px, 4);
        }
    }
    return IOSurfaceUnlock(slot->surface, 0, NULL) == 0 ? 0 : -1;
}

int fb_pool_pixel(uint32_t id, uint32_t x, uint32_t y, uint8_t out[4]) {
    FbSlot *slot = slot_for(id);
    if (!slot || !slot->inflight || !out || !fb_bgra_coord(slot->surface, x, y) ||
        IOSurfaceLock(slot->surface, kIOSurfaceLockReadOnly, NULL) != 0) return -1;
    const uint8_t *base = IOSurfaceGetBaseAddress(slot->surface);
    size_t bpr = IOSurfaceGetBytesPerRow(slot->surface);
    if (!base) {
        IOSurfaceUnlock(slot->surface, kIOSurfaceLockReadOnly, NULL);
        return -1;
    }
    memcpy(out, base + (size_t)y * bpr + (size_t)x * 4, 4);
    return IOSurfaceUnlock(slot->surface, kIOSurfaceLockReadOnly, NULL) == 0 ? 0 : -1;
}

int fb_pool_simulated_complete(uint32_t id, uint64_t generation) {
    FbSlot *slot = slot_for(id);
    if (!slot || !slot->inflight || slot->generation != generation) {
        return -1;
    }
    slot->inflight = 0;
    return 0;
}

IOSurfaceRef fb_pool_checked_surface(uint32_t id, uint64_t generation) {
    FbSlot *slot = slot_for(id);
    if (!slot || !slot->inflight || slot->generation != generation) {
        return NULL;
    }
    if (!fb_bgra_surface(slot->surface)) {
        return NULL;
    }
    return slot->surface;
}

void fb_pool_note_copied(uint64_t bytes) {
    if (UINT64_MAX - g_pool_copied < bytes) g_pool_copied = UINT64_MAX;
    else g_pool_copied += bytes;
}

void fb_pool_retire(uint32_t id) {
    FbSlot *slot = slot_for(id);
    if (!slot) {
        return;
    }
    CFRelease(slot->surface);
    slot->surface = NULL;
    slot->inflight = 0;
}

uint64_t fb_pool_bytes_copied(void) {
    return g_pool_copied;
}

void fb_pool_shutdown(void) {
    drop_slots();
    g_w = 0;
    g_h = 0;
}
