#import <CoreFoundation/CoreFoundation.h>
#import <IOSurface/IOSurface.h>
#import <Metal/Metal.h>
#include <stdint.h>
#include <string.h>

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
    "  else if (gid.x == 3 && gid.y > 0 && gid.y + 1 < h)\n"
    "    c = float4(0.1, 0.2, 0.3, 0.5);\n"
    "  tex.write(c, gid);\n"
    "}\n";

static void read_px(const uint8_t *base, uint32_t bpr, uint32_t x, uint32_t y, uint8_t out[4]) {
    const uint8_t *p = base + (size_t)y * bpr + (size_t)x * 4;
    memcpy(out, p, 4);
}

int fb_native_render(uint32_t width, uint32_t height, FbNativeReport *out) {
    memset(out, 0, sizeof(*out));
    out->width = width;
    out->height = height;
    if (width < 5 || height < 4) {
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
    int row_bytes = 64;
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
    if (surface == NULL) {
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
    if (IOSurfaceLock(surface, kIOSurfaceLockReadOnly, NULL) != kIOReturnSuccess) {
        CFRelease(surface);
        out->status = FB_LOCK;
        return FB_LOCK;
    }
    uint8_t *base = IOSurfaceGetBaseAddress(surface);
    uint32_t w = out->width;
    uint32_t h = out->height;
    uint32_t bpr = out->bytes_per_row;
    read_px(base, bpr, 0, 0, out->tl);
    read_px(base, bpr, w - 1, 0, out->tr);
    read_px(base, bpr, 0, h - 1, out->bl);
    read_px(base, bpr, w - 1, h - 1, out->br);
    read_px(base, bpr, 2, h - 2, out->marker);
    read_px(base, bpr, 3, 1, out->alpha);
    IOSurfaceUnlock(surface, kIOSurfaceLockReadOnly, NULL);
    CFRelease(surface);
    out->status = FB_OK;
    return FB_OK;
}
