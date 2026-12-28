// Draws what the app icon shows: a fresh coat of blue paint that runs down a dark wall. paint <folder>
// large.png has five runs. small.png is for 32 and 16 points, where only three of them can be told apart.
import AppKit
import Metal

let source = """
#include <metal_stdlib>
using namespace metal;

struct Look { int count; float wide, web, join, top, shine, grain; float ends[5], fat[5], tint[5]; };
constant float SEED = 18.15, PI2 = 6.2831853;
constant float3 INKS[5] = { float3(6, 10, 30), float3(27, 47, 168), float3(47, 91, 255), float3(127, 162, 255), float3(234, 240, 255) };

float sat(float x) { return saturate(x); }
float sq(float x) { return x * x; }
float ss(float from, float to, float x) { float t = sat((x - from) / (to - from)); return t * t * (3 - 2 * t); }
// hash12 by David Hoskins, MIT, shadertoy.com/view/4djSRW
float hash(float2 p) { float3 q = fract(p.xyx * .1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
float noise(float2 p) {
  float2 i = floor(p), f = fract(p), u = f * f * f * (f * (f * 6 - 15) + 10);
  return mix(mix(hash(i), hash(i + float2(1, 0)), u.x), mix(hash(i + float2(0, 1)), hash(i + 1), u.x), u.y);
}
float fbm(float2 p) { return .5 * noise(p) + .25 * noise(float2x2(.8, .6, -.6, .8) * p * 2.03 + 17.1); }
float3 pal(float t) {
  t = sat(t) * 4; int i = min(int(t), 3); float f = t - i; f = f * f * (3 - 2 * f);
  float3 c = mix(pow(INKS[i] / 255, 2.2 / 3), pow(INKS[i + 1] / 255, 2.2 / 3), f); return c * c * c;
}

float high(float2 p) { float2 k = float2(fbm(p * .5 + SEED), fbm(p * .5 + SEED + 4.4)); return fbm(p * .42 + k * 2.3 + SEED * .7); }
// The colour of the paint at a place: long, slow bands from dark to nearly white.
float3 flow(float2 u, float lo, float hi) {
  float2 p = u * .4; float e = .004, h = high(p); float2 g = float2(high(p + float2(e, 0)) - h, high(p + float2(0, e)) - h) / e;
  float3 n = normalize(float3(-g * 1.7, 1)), r = reflect(float3(0, 0, -1), n);
  float t = ss(.02, .98, .5 + .5 * sin((r.x * .9 + r.y * 1.35 + h * 1.9) * PI2 * .62 + .6));
  return pal(mix(lo, hi, t * .94)) * (.74 + .32 * n.z);
}

// The quadratic smooth minimum by Inigo Quilez, iquilezles.org/articles/smin
float melt(float a, float b, float k) { float h = max(k - abs(a - b), 0.) / k; return min(a, b) - h * h * k * .25; }
float mid(constant Look& l, int i) { return (i - (l.count - 1) * .5) * l.wide; }
float thick(constant Look& l, float2 u, int i) { return l.fat[i] * (1 - .20 * ss(.10, .75, u.y - l.ends[i])); }
// One run of paint: thin on the way down, heavy at its end.
float run(constant Look& l, float2 u, int i) { return length(float2(u.x - mid(l, i), min(u.y - l.ends[i], 0.))) - thick(l, u, i); }
// How far it is to the edge of all the paint, less than nothing inside.
float all_(constant Look& l, float2 u) {
  float d = 9;
  for (int i = 0; i < l.count; i++) d = melt(d, run(l, u, i), l.join);
  return melt(d, l.top - u.y + .05 * sin(u.x * 2.3 + .8), l.web);
}
float dome(float d, float r) { float x = sat(-d / r); return r * sqrt(max(1 - (1 - x) * (1 - x), 0.)); }
float tall(constant Look& l, float2 u) {
  float h = 0;
  for (int i = 0; i < l.count; i++) h = max(h, dome(run(l, u, i), thick(l, u, i)));
  float skin = dome(all_(l, u), .17) * .74, k = .07, m = max(k - abs(h - skin), 0.) / k;
  return max(h, skin) + m * m * k * .25;
}

float3 light(constant Look& l, float2 u) {
  float d = all_(l, u), e = .008;
  // The wall behind, with the shadow of the paint on it.
  float x = u.x * 4, f = fract(x) - .5; float3 c = flow(float2((floor(x) + .5 + f * (1 + 5 * f * f) * .5) / 4 + .3, u.y * .8 - .2), 0, .30) * .60;
  c *= .86 + .2 * ss(.5, .3, abs(f));
  c *= 1 - .80 * ss(.16, -.06, all_(l, u + float2(-.030, .075)));
  c *= 1 - .45 * exp(-max(d, 0.) * 16);
  if (d > .02) return c;
  float2 g = float2(tall(l, u + float2(e, 0)) - tall(l, u - float2(e, 0)), tall(l, u + float2(0, e)) - tall(l, u - float2(0, e))) / (2 * e);
  float3 n = normalize(float3(-clamp(g, -6, 6), 1)), r = reflect(float3(0, 0, -1), n);
  // Which run it belongs to, and where across it.
  int near = 0; float best = 9, lift = 0, sum = 0;
  for (int i = 0; i < l.count; i++) {
    float a = run(l, u, i), w = exp(-max(a + .06, 0.) * 14);
    if (a < best) { best = a; near = i; }
    lift += w * l.tint[i]; sum += w;
  }
  lift /= max(sum, 1e-4);
  float across = (u.x - mid(l, near)) / thick(l, u, near), down = u.y - l.ends[near], fat = l.fat[near];
  // Colours are drawn long on the way down.
  float3 k = flow(float2(u.x, u.y * .42) - n.xy * float2(.20, .16) + float2(.02, .06), .16 + max(lift, 0.), 1 + min(lift, 0.));
  k *= .34 + .74 * pow(n.z, .75);
  // Where it turns away it takes the blue of the others.
  k = mix(k, k * pal(.66) * 1.25, .75 * pow(1 - n.z, .9));
  // A long window to the left of every run, a spot on its end, and light that comes back from the wall.
  k += pal(1) * .60 * l.shine * exp(-sq((across + .50) * 7.5)) * ss(-.42 * fat, .16, down) * ss(1.25, .30, down) * ss(.10, -.02, best);
  k += pal(1) * .75 * l.shine * pow(sat(dot(r, normalize(float3(-.50, .46, .73)))), 70) * ss(.10, -.10, down);
  k += pal(.62) * .60 * sq(1 - n.z) * sat(-n.y * .9 + n.x * .35 + .05);
  k *= 1 - .35 * exp(-max(-d, 0.) * 60);
  return mix(c, k, ss(.0045, -.0045, d));
}

kernel void paint(texture2d<float, access::write> out [[texture(0)]], constant Look& l [[buffer(0)]], uint2 at [[thread_position_in_grid]]) {
  float size = out.get_width(); float3 c = 0; float2 px = float2(at);
  for (int y = 0; y < 4; y++) for (int x = 0; x < 4; x++) {
    float2 u = (px + (float2(x, y) + .5) / 4) / size * 2 - 1;
    c += max(light(l, float2(u.x, -u.y)), 0.) / 16;
  }
  float2 v = ((px + .5) / size - .5) * float2(1, .9); c *= 1 - .08 * dot(v, v);
  float m = max3(c.r, c.g, c.b);
  if (m > .8) { float k = .8 + .2 * (1 - exp(-(m - .8) / .2)); c *= k / m; c = mix(c, float3(k), sat((m - 1) * .22)); }
  c = pow(saturate(c), 1 / 2.2);
  c += (hash(px + .37) + hash(px * 1.31 + 9.1) - 1) * l.grain + (hash(px + 3.3) - .5) / 255;
  out.write(float4(saturate(c), 1), at);
}
"""

typealias Five = (Float, Float, Float, Float, Float)
struct Look {
    var count: Int32
    var wide, web, join, top, shine, grain: Float
    var ends, fat, tint: Five
}

let looks = [
    "large": Look(
        count: 5, wide: 0.405, web: 0.26, join: 0.07, top: 0.60, shine: 1, grain: 0.0012,
        ends: (-0.10, -0.50, 0.20, -0.64, -0.18), fat: (0.165, 0.185, 0.150, 0.190, 0.165), tint: (0, 0, 0, 0, 0)
    ),
    "small": Look(
        count: 3, wide: 0.66, web: 0.30, join: 0.126, top: 0.62, shine: 0, grain: 0,
        ends: (-0.02, -0.56, 0.20, 0, 0), fat: (0.24, 0.27, 0.24, 0, 0), tint: (-0.45, 0.55, -0.30, 0, 0)
    ),
]

let folder = URL(fileURLWithPath: CommandLine.arguments[1]), side = 1024
let device = MTLCreateSystemDefaultDevice()!, queue = device.makeCommandQueue()!
let program = try device.makeComputePipelineState(function: device.makeLibrary(source: source, options: nil).makeFunction(name: "paint")!)
let kind = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rgba8Unorm, width: side, height: side, mipmapped: false)
kind.usage = .shaderWrite
kind.storageMode = .shared

for (name, look) in looks {
    var look = look
    let picture = device.makeTexture(descriptor: kind)!, work = queue.makeCommandBuffer()!, pass = work.makeComputeCommandEncoder()!
    pass.setComputePipelineState(program)
    pass.setTexture(picture, index: 0)
    pass.setBytes(&look, length: MemoryLayout<Look>.stride, index: 0)
    pass.dispatchThreads(MTLSize(width: side, height: side, depth: 1), threadsPerThreadgroup: MTLSize(width: 16, height: 16, depth: 1))
    pass.endEncoding()
    work.commit()
    work.waitUntilCompleted()
    if let error = work.error { throw error }

    let context = CGContext(
        data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: side * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
        bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue
    )!
    picture.getBytes(context.data!, bytesPerRow: side * 4, from: MTLRegionMake2D(0, 0, side, side), mipmapLevel: 0)
    let file = CGImageDestinationCreateWithURL(folder.appendingPathComponent("\(name).png") as CFURL, "public.png" as CFString, 1, nil)!
    CGImageDestinationAddImage(file, context.makeImage()!, nil)
    guard CGImageDestinationFinalize(file) else { fatalError("\(name).png wasn't written") }
}
