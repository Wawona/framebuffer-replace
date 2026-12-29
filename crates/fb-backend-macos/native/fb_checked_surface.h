#ifndef FB_CHECKED_SURFACE_H
#define FB_CHECKED_SURFACE_H

#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include <IOSurface/IOSurface.h>

/* This offscreen lab bounds allocations to 256 MiB per BGRA surface and
 * the Metal texture dimension limit. Three slots are separately owned. */
#define FB_MAX_SURFACE_BYTES ((size_t)256 * 1024 * 1024)
#define FB_MAX_SURFACE_DIMENSION ((size_t)16384)

static inline bool fb_bgra_layout(size_t w, size_t h, size_t *row, size_t *bytes) {
    if (!w || !h || w > FB_MAX_SURFACE_DIMENSION || h > FB_MAX_SURFACE_DIMENSION ||
        w > SIZE_MAX / 4) return false;
    size_t stride = w * 4;
    if (h > FB_MAX_SURFACE_BYTES / stride) return false;
    *row = stride;
    *bytes = stride * h;
    return true;
}

/* IOSurface and Metal may require more than tightly-packed row bytes.
 * Use native alignment rather than silently accepting an invalid texture. */
static inline bool fb_bgra_iosurface_layout(size_t w, size_t h, size_t *row, size_t *bytes) {
    size_t packed_row, packed_bytes;
    if (!fb_bgra_layout(w, h, &packed_row, &packed_bytes)) return false;
    size_t stride = IOSurfaceAlignProperty(kIOSurfaceBytesPerRow, packed_row);
    if (stride < packed_row || stride > FB_MAX_SURFACE_BYTES / h) return false;
    size_t alloc = IOSurfaceAlignProperty(kIOSurfaceAllocSize, stride * h);
    if (alloc < stride * h || alloc > FB_MAX_SURFACE_BYTES) return false;
    *row = stride;
    *bytes = alloc;
    return true;
}

static inline bool fb_bgra_source(size_t w, size_t h, size_t stride, size_t len) {
    size_t row, bytes;
    return fb_bgra_layout(w, h, &row, &bytes) && stride >= row &&
           stride % 4 == 0 && stride <= FB_MAX_SURFACE_BYTES / h &&
           len >= stride * h;
}

/* Verify the actual IOSurface storage before CPU reads or writes. */
static inline bool fb_bgra_surface(IOSurfaceRef s) {
    if (!s || IOSurfaceGetPlaneCount(s) != 0 ||
        IOSurfaceGetBytesPerElement(s) != 4 ||
        IOSurfaceGetPixelFormat(s) != 0x42475241) return false;
    size_t h = IOSurfaceGetHeight(s), row, bytes;
    if (!fb_bgra_layout(IOSurfaceGetWidth(s), h, &row, &bytes)) return false;
    size_t stride = IOSurfaceGetBytesPerRow(s);
    return stride >= row && stride <= FB_MAX_SURFACE_BYTES / h &&
           IOSurfaceGetAllocSize(s) >= stride * h;
}

static inline bool fb_bgra_coord(IOSurfaceRef s, size_t x, size_t y) {
    return fb_bgra_surface(s) && x < IOSurfaceGetWidth(s) && y < IOSurfaceGetHeight(s);
}

#endif
