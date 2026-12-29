#import <CoreFoundation/CoreFoundation.h>
#if TARGET_OS_IPHONE
#import <IOSurface/IOSurfaceRef.h>
#else
#import <IOSurface/IOSurface.h>
#endif
#import <Metal/Metal.h>
#if !TARGET_OS_IPHONE
#import <CoreGraphics/CoreGraphics.h>
#endif
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include "fb_checked_surface.h"

typedef struct {
    uint32_t width;
    uint32_t height;
    uint32_t bytes_per_row;
    uint64_t alloc_size;
    uint32_t surface_id;
    uint8_t tl[4];
    uint8_t tr[4];
    uint8_t bl[4];
    uint8_t br[4];
    uint8_t marker[4];
    uint8_t alpha[4];
    int32_t status;
} FbNativeReport;

enum {
    FB_OK = 0,
    FB_NO_DEVICE = 1,
    FB_SURFACE = 2,
    FB_TEXTURE = 3,
    FB_LIBRARY = 4,
    FB_PIPELINE = 5,
    FB_SUBMIT = 6,
    FB_LOCK = 7,
    FB_BAD_SIZE = 8
};

static const char *SHADER =
    "#include <metal_stdlib>\n"
    "using namespace metal;\n"
    "kernel void paint(texture2d<float, access::write> tex [[texture(0)]],\n"
    "                   constant uint &frame_id [[buffer(0)]],\n"
    "                   uint2 gid [[thread_position_in_grid]]) {\n"
    "  uint w = tex.get_width();\n"
    "  uint h = tex.get_height();\n"
    "  if (gid.x >= w || gid.y >= h) return;\n"
    "  float4 c = float4(0.0, 0.0, 0.0, 1.0);\n"
    "  bool left = gid.x == 0;\n"
    "  bool right = gid.x + 1 == w;\n"
    "  bool top = gid.y == 0;\n"
    "  bool bottom = gid.y + 1 == h;\n"
    "  if (left && top) c = float4(1.0, 0.0, 0.0, 1.0);\n"
    "  else if (right && top) c = float4(0.0, 1.0, 0.0, 1.0);\n"
    "  else if (left && bottom) c = float4(0.0, 0.0, 1.0, 1.0);\n"
    "  else if (right && bottom) c = float4(1.0, 1.0, 0.0, 1.0);\n"
    "  else if (gid.x == 2 && gid.y == h - 2) c = float4(0.2, 0.4, 0.6, 1.0);\n"
    "  else if (gid.x == 4 && gid.y == 2) c = float4(float(frame_id) / 255.0, 0.0, 0.0, 1.0);\n"
    "  else if (gid.x == 3 && gid.y > 0 && gid.y + 1 < h)\n"
    "    c = float4(0.1, 0.2, 0.3, 0.5);\n"
    "  tex.write(c, gid);\n"
    "}\n";

static void read_px(const uint8_t *base, uint32_t bpr, uint32_t x, uint32_t y, uint8_t out[4]) {
    const uint8_t *p = base + (size_t)y * bpr + (size_t)x * 4;
    memcpy(out, p, 4);
}

int fb_native_render(uint32_t width, uint32_t height, FbNativeReport *out) {
    if (!out) return FB_BAD_SIZE;
    memset(out, 0, sizeof(*out));
    out->width = width;
    out->height = height;
    size_t row, bytes;
    if (width < 5 || height < 4 || !fb_bgra_layout(width, height, &row, &bytes)) {
        out->status = FB_BAD_SIZE;
        return FB_BAD_SIZE;
    }
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    if (device == nil) {
        out->status = FB_NO_DEVICE;
        return FB_NO_DEVICE;
    }
    CFStringRef keys[5];
    CFTypeRef vals[5];
    int n = 0;
    keys[n] = kIOSurfaceWidth;
    vals[n] = CFNumberCreate(NULL, kCFNumberSInt32Type, &(int){(int)width});
    n++;
    keys[n] = kIOSurfaceHeight;
    vals[n] = CFNumberCreate(NULL, kCFNumberSInt32Type, &(int){(int)height});
    n++;
    int bpe = 4;
    keys[n] = kIOSurfaceBytesPerElement;
    vals[n] = CFNumberCreate(NULL, kCFNumberSInt32Type, &bpe);
    n++;
    int row_bytes = (int)((row + 63u) & ~(size_t)63u);
    if ((size_t)row_bytes > FB_MAX_SURFACE_BYTES / height) {
        for (int i = 0; i < n; i++) CFRelease(vals[i]);
        out->status = FB_BAD_SIZE;
        return FB_BAD_SIZE;
    }
    keys[n] = kIOSurfaceBytesPerRow;
    vals[n] = CFNumberCreate(NULL, kCFNumberSInt32Type, &row_bytes);
    n++;
    unsigned fmt = 'BGRA';
    keys[n] = kIOSurfacePixelFormat;
    vals[n] = CFNumberCreate(NULL, kCFNumberSInt32Type, &fmt);
    n++;
    CFDictionaryRef props = CFDictionaryCreate(NULL, (const void **)keys, (const void **)vals, n,
                                               &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    for (int i = 0; i < n; i++) CFRelease(vals[i]);
    IOSurfaceRef surface = IOSurfaceCreate(props);
    CFRelease(props);
    if (!fb_bgra_surface(surface) ||
        IOSurfaceGetWidth(surface) != width || IOSurfaceGetHeight(surface) != height) {
        if (surface) CFRelease(surface);
        out->status = FB_SURFACE;
        return FB_SURFACE;
    }
    out->width = (uint32_t)IOSurfaceGetWidth(surface);
    out->height = (uint32_t)IOSurfaceGetHeight(surface);
    out->bytes_per_row = (uint32_t)IOSurfaceGetBytesPerRow(surface);
    out->alloc_size = (uint64_t)IOSurfaceGetAllocSize(surface);
    out->surface_id = IOSurfaceGetID(surface);

    MTLTextureDescriptor *desc = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm
                                                                                    width:out->width
                                                                                   height:out->height
                                                                                mipmapped:NO];
    desc.usage = MTLTextureUsageShaderWrite;
    desc.storageMode = MTLStorageModeShared;
    id<MTLTexture> tex = [device newTextureWithDescriptor:desc iosurface:surface plane:0];
    if (tex == nil) {
        CFRelease(surface);
        out->status = FB_TEXTURE;
        return FB_TEXTURE;
    }
    NSError *err = nil;
    id<MTLLibrary> lib = [device newLibraryWithSource:[NSString stringWithUTF8String:SHADER] options:nil error:&err];
    if (lib == nil) {
        CFRelease(surface);
        out->status = FB_LIBRARY;
        return FB_LIBRARY;
    }
    id<MTLFunction> fn = [lib newFunctionWithName:@"paint"];
    id<MTLComputePipelineState> pipe = [device newComputePipelineStateWithFunction:fn error:&err];
    if (pipe == nil) {
        CFRelease(surface);
        out->status = FB_PIPELINE;
        return FB_PIPELINE;
    }
    id<MTLCommandQueue> queue = [device newCommandQueue];
    id<MTLCommandBuffer> cmd = [queue commandBuffer];
    id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
    [enc setComputePipelineState:pipe];
    [enc setTexture:tex atIndex:0];
    uint32_t frame_id = 0;
    [enc setBytes:&frame_id length:sizeof(frame_id) atIndex:0];
    MTLSize grid = MTLSizeMake(out->width, out->height, 1);
    NSUInteger tw = pipe.threadExecutionWidth;
    MTLSize tg = MTLSizeMake(tw, 1, 1);
    [enc dispatchThreads:grid threadsPerThreadgroup:tg];
    [enc endEncoding];
    [cmd commit];
    [cmd waitUntilCompleted];
    if (cmd.status != MTLCommandBufferStatusCompleted) {
        CFRelease(surface);
        out->status = FB_SUBMIT;
        return FB_SUBMIT;
    }
    if (IOSurfaceLock(surface, kIOSurfaceLockReadOnly, NULL) != 0) {
        CFRelease(surface);
        out->status = FB_LOCK;
        return FB_LOCK;
    }
    uint8_t *base = IOSurfaceGetBaseAddress(surface);
    if (!base) {
        IOSurfaceUnlock(surface, kIOSurfaceLockReadOnly, NULL);
        CFRelease(surface);
        out->status = FB_LOCK;
        return FB_LOCK;
    }
    uint32_t w = out->width;
    uint32_t h = out->height;
    uint32_t bpr = out->bytes_per_row;
    read_px(base, bpr, 0, 0, out->tl);
    read_px(base, bpr, w - 1, 0, out->tr);
    read_px(base, bpr, 0, h - 1, out->bl);
    read_px(base, bpr, w - 1, h - 1, out->br);
    read_px(base, bpr, 2, h - 2, out->marker);
    read_px(base, bpr, 3, 1, out->alpha);
    IOReturn unlock = IOSurfaceUnlock(surface, kIOSurfaceLockReadOnly, NULL);
    CFRelease(surface);
    out->status = unlock == 0 ? FB_OK : FB_LOCK;
    return out->status;
}

static int paint_texture(id<MTLDevice> device, id<MTLTexture> tex, uint32_t frame, char *err, uint32_t errcap) {
    NSError *nserr = nil;
    id<MTLLibrary> lib = [device newLibraryWithSource:[NSString stringWithUTF8String:SHADER] options:nil error:&nserr];
    if (lib == nil) {
        snprintf(err, errcap, "library");
        return FB_LIBRARY;
    }
    id<MTLFunction> fn = [lib newFunctionWithName:@"paint"];
    id<MTLComputePipelineState> pipe = [device newComputePipelineStateWithFunction:fn error:&nserr];
    if (pipe == nil) {
        snprintf(err, errcap, "pipeline");
        return FB_PIPELINE;
    }
    id<MTLCommandQueue> queue = [device newCommandQueue];
    if (queue == nil) {
        snprintf(err, errcap, "queue");
        return FB_SUBMIT;
    }
    id<MTLCommandBuffer> cmd = [queue commandBuffer];
    id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
    [enc setComputePipelineState:pipe];
    [enc setTexture:tex atIndex:0];
    uint32_t frame_id = frame;
    [enc setBytes:&frame_id length:sizeof(frame_id) atIndex:0];
    MTLSize grid = MTLSizeMake(tex.width, tex.height, 1);
    NSUInteger tw = pipe.threadExecutionWidth;
    if (tw == 0) tw = 1;
    [enc dispatchThreads:grid threadsPerThreadgroup:MTLSizeMake(tw, 1, 1)];
    [enc endEncoding];
    [cmd commit];
    [cmd waitUntilCompleted];
    if (cmd.status != MTLCommandBufferStatusCompleted) {
        snprintf(err, errcap, "status=%ld", (long)cmd.status);
        return FB_SUBMIT;
    }
    snprintf(err, errcap, "completed");
    return FB_OK;
}

int fb_gpu_private(uint32_t width, uint32_t height, uint32_t frame, uint8_t *packed, uint32_t cap, char *msg, uint32_t msgcap) {
    if (msg && msgcap) msg[0] = 0;
    size_t row, need;
    if (width < 5 || height < 4 || !fb_bgra_layout(width, height, &row, &need)) {
        snprintf(msg, msgcap, "bad_size");
        return FB_BAD_SIZE;
    }
    if (packed == NULL || cap < need) {
        snprintf(msg, msgcap, "bad_size");
        return FB_BAD_SIZE;
    }
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    if (device == nil) {
        snprintf(msg, msgcap, "no_device");
        return FB_NO_DEVICE;
    }
    MTLTextureDescriptor *desc = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm
                                                                                    width:width
                                                                                   height:height
                                                                                mipmapped:NO];
    desc.usage = MTLTextureUsageShaderWrite;
    desc.storageMode = MTLStorageModeShared;
    id<MTLTexture> tex = [device newTextureWithDescriptor:desc];
    if (tex == nil) {
        snprintf(msg, msgcap, "texture");
        return FB_TEXTURE;
    }
    char err[64];
    int rc = paint_texture(device, tex, frame, err, sizeof(err));
    if (rc != FB_OK) {
        snprintf(msg, msgcap, "f1 %s", err);
        return rc;
    }
    [tex getBytes:packed
      bytesPerRow:width * 4
       fromRegion:MTLRegionMake2D(0, 0, width, height)
      mipmapLevel:0];
    snprintf(msg, msgcap, "f1 storage=shared readback=getBytes after_wait path=private_texture frame=%u %s", frame, err);
    return FB_OK;
}

int fb_gpu_surface(uint32_t width, uint32_t height, uint32_t frame, uint8_t *packed, uint32_t cap,
                   uint32_t *out_bpr, uint32_t *out_id, uint64_t *out_alloc, char *msg, uint32_t msgcap) {
    if (msg && msgcap) msg[0] = 0;
    size_t row, need;
    if (width < 5 || height < 4 || !fb_bgra_layout(width, height, &row, &need)) {
        snprintf(msg, msgcap, "bad_size");
        return FB_BAD_SIZE;
    }
    if (packed == NULL || cap < need) {
        snprintf(msg, msgcap, "bad_size");
        return FB_BAD_SIZE;
    }
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    if (device == nil) {
        snprintf(msg, msgcap, "no_device");
        return FB_NO_DEVICE;
    }
    int row_bytes = (int)((row + 63u) & ~(size_t)63u);
    if (row_bytes < 128) row_bytes = 128;
    if ((size_t)row_bytes > FB_MAX_SURFACE_BYTES / height) {
        snprintf(msg, msgcap, "bad_size");
        return FB_BAD_SIZE;
    }
    CFStringRef keys[5];
    CFTypeRef vals[5];
    int n = 0;
    keys[n] = kIOSurfaceWidth;
    vals[n] = CFNumberCreate(NULL, kCFNumberSInt32Type, &(int){(int)width});
    n++;
    keys[n] = kIOSurfaceHeight;
    vals[n] = CFNumberCreate(NULL, kCFNumberSInt32Type, &(int){(int)height});
    n++;
    int bpe = 4;
    keys[n] = kIOSurfaceBytesPerElement;
    vals[n] = CFNumberCreate(NULL, kCFNumberSInt32Type, &bpe);
    n++;
    keys[n] = kIOSurfaceBytesPerRow;
    vals[n] = CFNumberCreate(NULL, kCFNumberSInt32Type, &row_bytes);
    n++;
    unsigned fmt = 'BGRA';
    keys[n] = kIOSurfacePixelFormat;
    vals[n] = CFNumberCreate(NULL, kCFNumberSInt32Type, &fmt);
    n++;
    CFDictionaryRef props = CFDictionaryCreate(NULL, (const void **)keys, (const void **)vals, n,
                                               &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    for (int i = 0; i < n; i++) CFRelease(vals[i]);
    IOSurfaceRef surface = IOSurfaceCreate(props);
    CFRelease(props);
    if (!fb_bgra_surface(surface) ||
        IOSurfaceGetWidth(surface) != width || IOSurfaceGetHeight(surface) != height) {
        if (surface) CFRelease(surface);
        snprintf(msg, msgcap, "surface");
        return FB_SURFACE;
    }
    uint32_t sw = (uint32_t)IOSurfaceGetWidth(surface);
    uint32_t sh = (uint32_t)IOSurfaceGetHeight(surface);
    uint32_t bpr = (uint32_t)IOSurfaceGetBytesPerRow(surface);
    uint64_t alloc = (uint64_t)IOSurfaceGetAllocSize(surface);
    uint32_t sid = IOSurfaceGetID(surface);
    MTLTextureDescriptor *desc = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm
                                                                                    width:sw
                                                                                   height:sh
                                                                                mipmapped:NO];
    desc.usage = MTLTextureUsageShaderWrite;
    desc.storageMode = MTLStorageModeShared;
    id<MTLTexture> tex = [device newTextureWithDescriptor:desc iosurface:surface plane:0];
    if (tex == nil) {
        CFRelease(surface);
        snprintf(msg, msgcap, "texture");
        return FB_TEXTURE;
    }
    char err[64];
    int rc = paint_texture(device, tex, frame, err, sizeof(err));
    if (rc != FB_OK) {
        CFRelease(surface);
        snprintf(msg, msgcap, "f2 %s", err);
        return rc;
    }
    if (IOSurfaceLock(surface, kIOSurfaceLockReadOnly, NULL) != 0) {
        CFRelease(surface);
        snprintf(msg, msgcap, "lock");
        return FB_LOCK;
    }
    uint8_t *base = IOSurfaceGetBaseAddress(surface);
    if (!base) {
        IOSurfaceUnlock(surface, kIOSurfaceLockReadOnly, NULL);
        CFRelease(surface);
        snprintf(msg, msgcap, "lock");
        return FB_LOCK;
    }
    for (uint32_t y = 0; y < sh; y++) {
        memcpy(packed + (size_t)y * sw * 4, base + (size_t)y * bpr, (size_t)sw * 4);
    }
    IOReturn unlock = IOSurfaceUnlock(surface, kIOSurfaceLockReadOnly, NULL);
    CFRelease(surface);
    if (unlock != 0) return FB_LOCK;
    if (out_bpr) *out_bpr = bpr;
    if (out_id) *out_id = sid;
    if (out_alloc) *out_alloc = alloc;
    snprintf(msg, msgcap,
             "f2 path=shader_write_iosurface copy=none bpr=%u alloc=%llu id=%u frame=%u %s",
             bpr, (unsigned long long)alloc, sid, frame, err);
    return FB_OK;
}

#if !TARGET_OS_IPHONE
/* Ordinary display list. Not display ownership and not a replacement backend. */
int fb_macos_main_display(uint32_t *out_id, uint32_t *out_w, uint32_t *out_h) {
    if (!out_id || !out_w || !out_h) return 1;
    uint32_t ids[8];
    uint32_t count = 0;
    if (CGGetOnlineDisplayList(8, ids, &count) != kCGErrorSuccess || count == 0) return 2;
    uint32_t id = CGMainDisplayID();
    *out_id = id;
    *out_w = (uint32_t)CGDisplayPixelsWide(id);
    *out_h = (uint32_t)CGDisplayPixelsHigh(id);
    return 0;
}

/* Called only while Rust's PoolSession keeps the singleton exclusively owned. */
int fb_pool_metal_store(uint32_t surface_id, uint64_t generation, const uint8_t *src, size_t src_len, uint32_t w, uint32_t h, uint32_t src_stride) {
    extern IOSurfaceRef fb_pool_checked_surface(uint32_t surface_id, uint64_t generation);
    extern void fb_pool_note_copied(uint64_t bytes);
    if (!src || !fb_bgra_source(w, h, src_stride, src_len)) {
        return -1;
    }
    IOSurfaceRef surface = fb_pool_checked_surface(surface_id, generation);
    if (surface == NULL) {
        return -1;
    }
    if ((uint32_t)IOSurfaceGetWidth(surface) != w || (uint32_t)IOSurfaceGetHeight(surface) != h) {
        return -1;
    }
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    if (device == nil) {
        return -3;
    }
    MTLTextureDescriptor *desc = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm
                                                                                    width:w
                                                                                   height:h
                                                                                mipmapped:NO];
    desc.usage = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite;
    desc.storageMode = MTLStorageModeShared;
    id<MTLTexture> tex = [device newTextureWithDescriptor:desc iosurface:surface plane:0];
    if (tex == nil) {
        return -3;
    }
    NSUInteger nbytes = (NSUInteger)h * (NSUInteger)src_stride;
    id<MTLBuffer> buf = [device newBufferWithBytes:src length:nbytes options:MTLResourceStorageModeShared];
    id<MTLCommandQueue> queue = [device newCommandQueue];
    id<MTLCommandBuffer> cmd = [queue commandBuffer];
    id<MTLBlitCommandEncoder> blit = [cmd blitCommandEncoder];
    if (buf == nil || queue == nil || cmd == nil || blit == nil) return -3;
    [blit copyFromBuffer:buf
             sourceOffset:0
        sourceBytesPerRow:src_stride
      sourceBytesPerImage:nbytes
               sourceSize:MTLSizeMake(w, h, 1)
                toTexture:tex
         destinationSlice:0
         destinationLevel:0
        destinationOrigin:MTLOriginMake(0, 0, 0)];
    [blit endEncoding];
    [cmd commit];
    [cmd waitUntilCompleted];
    if (cmd.status != MTLCommandBufferStatusCompleted) {
        return -3;
    }
    fb_pool_note_copied((uint64_t)nbytes);
    return 0;
}
#endif
