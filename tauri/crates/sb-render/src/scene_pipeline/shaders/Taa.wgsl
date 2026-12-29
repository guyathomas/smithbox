#include "FullScreen.wgsl"
#include "ScreenGeometry.wgsl"

// Project the previous picture onto this one using the two steady cameras. Reject disoccluded
// geometry, then clip the history to the current neighbourhood's YCoCg variance bounds.
struct Params {
    clip_to_world: mat4x4f,
    previous_view_projection: mat4x4f,
    settings: vec4f,
    borders: vec4f,
    cancel: vec4f,
    depth: vec4f,
    sizes: vec4f,
    jitter: vec4f,
}
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var current: texture_2d<f32>;
@group(0) @binding(2) var history: texture_2d<f32>;
@group(0) @binding(3) var linear: sampler;
@group(0) @binding(4) var depth_buffer: texture_depth_2d;
@group(0) @binding(5) var previous_depth: texture_depth_2d;

fn old_color(uv: vec2f) -> vec3f {
    return max(textureSampleLevel(history, linear, uv, 0).rgb, vec3f(0));
}

// Five bilinear taps approximate the sixteen Catmull-Rom samples.
fn catmull_rom(uv: vec2f) -> vec3f {
    let size = p.sizes.xy;
    let position = uv * size;
    let center = floor(position - 0.5) + 0.5;
    let f = position - center;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let uv0 = (center - 1.0) / size;
    let uv3 = (center + 2.0) / size;
    let uv12 = (center + w2 / w12) / size;
    let result = old_color(vec2f(uv12.x, uv0.y)) * (w12.x * w0.y)
        + old_color(vec2f(uv0.x, uv12.y)) * (w0.x * w12.y)
        + old_color(uv12) * (w12.x * w12.y)
        + old_color(vec2f(uv3.x, uv12.y)) * (w3.x * w12.y)
        + old_color(vec2f(uv12.x, uv3.y)) * (w12.x * w3.y);
    let weight = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return max(result / max(weight, 1e-6), vec3f(0));
}

fn ycocg(c: vec3f) -> vec3f {
    return vec3f(dot(c, vec3f(0.25, 0.5, 0.25)), dot(c, vec3f(0.5, 0.0, -0.5)), dot(c, vec3f(-0.25, 0.5, -0.25)));
}

fn rgb(c: vec3f) -> vec3f {
    return vec3f(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
}

fn luminance(c: vec3f) -> f32 {
    return dot(c, vec3f(0.2126, 0.7152, 0.0722));
}

fn clip_to_box(color: vec3f, low: vec3f, high: vec3f) -> vec3f {
    let center = 0.5 * (high + low);
    let extent = 0.5 * (high - low) + 1e-5;
    let offset = color - center;
    let units = abs(offset / extent);
    let furthest = max(units.x, max(units.y, units.z));
    return center + offset / max(furthest, 1.0);
}

fn feedback_scale(depth: f32) -> f32 {
    let edge = max(p.borders.xyz, vec3f(1e-6));
    let t = smoothstep(edge * 0.9, edge * 1.1, vec3f(depth));
    let cancel = mix(mix(mix(p.cancel.x, p.cancel.y, t.x), p.cancel.z, t.y), p.cancel.w, t.z);
    return saturate(1.0 - cancel);
}

fn resolve(pixel: vec2i) -> vec4f {
    let size = vec2i(p.sizes.xy);
    let alpha = textureLoad(current, pixel, 0).a;
    let jitter = vec2f(p.jitter.x, -p.jitter.y) * p.sizes.xy * 0.5;
    var low = vec3f(1e9);
    var high = vec3f(-1e9);
    var first = vec3f(0);
    var second = vec3f(0);
    var mean = vec3f(0);
    var center = vec3f(0);
    var weights = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let tap = clamp(pixel + vec2i(x, y), vec2i(0), size - 1);
            let c = max(textureLoad(current, tap, 0).rgb, vec3f(0));
            let sample_color = ycocg(c);
            low = min(low, sample_color);
            high = max(high, sample_color);
            first += sample_color;
            second += sample_color * sample_color;
            mean += c;
            let offset = vec2f(f32(x), f32(y)) - jitter;
            let weight = exp(-2.29 * dot(offset, offset));
            center += c * weight;
            weights += weight;
        }
    }
    mean /= 9.0;
    center /= max(weights, 1e-6);
    first /= 9.0;
    let deviation = sqrt(max(second / 9.0 - first * first, vec3f(0)));
    low = max(low, first - 1.25 * deviation);
    high = min(high, first + 1.25 * deviation);

    let limit = vec3f(max(p.settings.w, 0.0) * max(luminance(mean), 1e-3));
    let change = clamp((center - mean) * p.settings.z, -limit, limit);
    let sharpened = max(center + change, vec3f(0.0));
    let fresh = vec4f(sharpened, alpha);
    if p.settings.y < 0.5 { return fresh; }

    let stored = read_depth(depth_buffer, pixel);
    let uv = (vec2f(pixel) + 0.5) / p.sizes.xy;
    let world = p.clip_to_world * vec4f(screen_ndc(uv), stored, 1.0);
    if abs(world.w) < 1e-8 { return fresh; }
    let clip = p.previous_view_projection * vec4f(world.xyz / world.w, 1.0);
    if clip.w <= 0.0 { return fresh; }
    let previous = screen_uv(clip.xy / clip.w);
    if any(previous < vec2f(0)) || any(previous > vec2f(1)) { return fresh; }

    let depth = select(1e6, screen_depth(stored, p.depth.xyz), stored > 0.0);
    if p.jitter.w > 0.5 {
        let expected = select(1e6, screen_depth(clip.z / clip.w, p.depth.xyz), stored > 0.0);
        let at = vec2i(previous * p.sizes.xy);
        var nearest = 1e9;
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let old = read_depth(previous_depth, at + vec2i(x, y));
                let old_depth = select(1e6, screen_depth(old, p.depth.xyz), old > 0.0);
                nearest = min(nearest, abs(old_depth - expected));
            }
        }
        if nearest > expected * 0.03 { return fresh; }
    }
    let color = rgb(clip_to_box(ycocg(catmull_rom(previous)), low, high));
    let feedback = clamp(p.settings.x, 0.0, 0.99) * feedback_scale(depth);
    let current_weight = (1.0 - feedback) / (1.0 + luminance(sharpened));
    let history_weight = feedback / (1.0 + luminance(color));
    let blended = (sharpened * current_weight + color * history_weight) / max(current_weight + history_weight, 1e-6);
    return vec4f(blended, alpha);
}

struct Resolved {
    @location(0) color: vec4f,
    @location(1) history: vec4f,
}

@fragment fn fs_main(input: FullScreenVertex) -> Resolved {
    let color = resolve(vec2i(input.position.xy));
    return Resolved(color, color);
}
