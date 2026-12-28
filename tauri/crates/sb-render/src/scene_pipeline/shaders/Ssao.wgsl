#include "FullScreen.wgsl"
#include "ScreenGeometry.wgsl"

// Half resolution ambient visibility. Keep surface depth through two bilateral blur passes.
// The composite removes only the fraction of the indirect lighting hidden from this pixel.
struct Params {
    clip_to_world: mat4x4f,
    settings: vec4f,
    shape: vec4f,
    fade: vec4f,
    depth: vec4f,
    eye: vec4f,
    sizes: vec4f,
    strength: vec4f,
}
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var occlusion: texture_2d<f32>;
@group(0) @binding(2) var surface: texture_2d<f32>;
@group(0) @binding(3) var indirect: texture_2d<f32>;
@group(0) @binding(4) var scene: texture_2d<f32>;
@group(0) @binding(5) var half_depth: texture_2d<f32>;
@group(0) @binding(6) var depth_buffer: texture_depth_2d;

fn world_at(pixel: vec2i, stored: f32) -> vec3f {
    let uv = (vec2f(pixel) + 0.5) / p.sizes.xy;
    let world = p.clip_to_world * vec4f(screen_ndc(uv), stored, 1.0);
    return world.xyz / world.w;
}

fn position_at(pixel: vec2i) -> vec3f {
    return world_at(pixel, read_depth(depth_buffer, pixel));
}

fn depth_normal(pixel: vec2i, center: vec3f) -> vec3f {
    let left = position_at(pixel - vec2i(1, 0));
    let right = position_at(pixel + vec2i(1, 0));
    let up = position_at(pixel - vec2i(0, 1));
    let down = position_at(pixel + vec2i(0, 1));
    let dx = select(right - center, center - left, distance(left, center) < distance(right, center));
    let dy = select(down - center, center - up, distance(up, center) < distance(down, center));
    let normal = normalize(cross(dy, dx));
    return select(normal, -normal, dot(normal, p.eye.xyz - center) < 0.0);
}

fn visibility(half_pixel: vec2i) -> f32 {
    let pixel = half_pixel * 2;
    let stored = read_depth(depth_buffer, pixel);
    if stored <= 0.0 { return 1.0; }
    let depth = screen_depth(stored, p.depth.xyz);
    if depth >= p.fade.z { return 1.0; }
    let center = world_at(pixel, stored);
    let s = textureLoad(surface, pixel, 0);
    var normal = screen_normal(s.xy);
    if p.fade.w <= 0.5 || s.z < 0.0 { normal = depth_normal(pixel, center); }

    let kernel = clamp(p.shape.x / max(depth, 1e-3), p.settings.z, p.settings.w);
    let radius_pixels = max(p.settings.y * kernel, 1.0);
    let orthographic = abs(p.depth.z) < 1e-6;
    let world_per_pixel = 2.0 / (max(p.eye.w, 1e-6) * p.sizes.y) * select(depth, 1.0, orthographic);
    let radius_world = radius_pixels * world_per_pixel;
    let turn = 6.2831853 * fract(52.9829189 * fract(dot(vec2f(half_pixel), vec2f(0.06711056, 0.00583715))));
    var occluded = 0.0;
    for (var i = 0; i < 16; i++) {
        let t = (f32(i) + 0.5) / 16.0;
        let angle = turn + f32(i) * 2.3999632;
        let offset = vec2i(round(vec2f(cos(angle), sin(angle)) * t * radius_pixels));
        if all(offset == vec2i(0)) { continue; }
        let sample_depth = read_depth(depth_buffer, pixel + offset);
        if sample_depth <= 0.0 { continue; }
        let v = world_at(pixel + offset, sample_depth) - center;
        let vv = dot(v, v);
        let falloff = saturate(1.0 - vv / max(radius_world * radius_world, 1e-8));
        occluded += max(dot(v, normal) * inverseSqrt(max(vv, 1e-8)) - 0.05, 0.0) * falloff;
    }
    let raw = saturate(2.0 * occluded / 16.0);
    let ao = saturate(raw * p.shape.y + p.shape.z) * p.strength.x;
    let fade = smoothstep(p.fade.x, p.fade.x + max(p.fade.y, 1e-3), depth);
    return 1.0 - ao * (1.0 - fade);
}

fn blur(pixel: vec2i, direction: vec2i) -> f32 {
    let depth = textureLoad(half_depth, pixel, 0).x;
    let center = textureLoad(occlusion, pixel, 0).x;
    if depth < 0.0 { return center; }
    let tolerance = max(p.shape.w * depth, 1e-8);
    let size = vec2i(p.sizes.zw);
    var total = center;
    var weights = 1.0;
    for (var i = 1; i <= 4; i++) {
        for (var side = -1; side <= 1; side += 2) {
            let tap = clamp(pixel + direction * i * side, vec2i(0), size - 1);
            let tap_depth = textureLoad(half_depth, tap, 0).x;
            if tap_depth < 0.0 { continue; }
            let weight = exp(-f32(i * i) / 8.0) * exp(-abs(tap_depth - depth) / tolerance);
            total += textureLoad(occlusion, tap, 0).x * weight;
            weights += weight;
        }
    }
    return total / weights;
}

fn upsample(pixel: vec2i, depth: f32) -> f32 {
    let position = (vec2f(pixel) + 0.5) * 0.5 - 0.5;
    let base = vec2i(floor(position));
    let fraction = position - vec2f(base);
    let size = vec2i(textureDimensions(occlusion));
    let tolerance = max(p.shape.w * depth, 1e-8);
    var total = 0.0;
    var weights = 0.0;
    for (var y = 0; y < 2; y++) {
        for (var x = 0; x < 2; x++) {
            let tap = clamp(base + vec2i(x, y), vec2i(0), size - 1);
            let w = select(1.0 - fraction, fraction, vec2i(x, y) != vec2i(0));
            let tap_depth = textureLoad(half_depth, tap, 0).x;
            let difference = select(1e6, abs(tap_depth - depth), tap_depth >= 0.0);
            let weight = w.x * w.y * (exp(-difference / tolerance) + 1e-5);
            total += textureLoad(occlusion, tap, 0).x * weight;
            weights += weight;
        }
    }
    return select(1.0, total / weights, weights > 0.0);
}

@fragment fn fs_main(input: FullScreenVertex) -> @location(0) vec4f {
    let pixel = vec2i(input.position.xy);
    switch i32(p.settings.x) {
        case 4: {
            let stored = read_depth(depth_buffer, pixel * 2);
            return vec4f(select(-1.0, screen_depth(stored, p.depth.xyz), stored > 0.0), 0, 0, 1);
        }
        case 0: { return vec4f(visibility(pixel), 0, 0, 1); }
        case 1: { return vec4f(blur(pixel, vec2i(1, 0)), 0, 0, 1); }
        case 2: { return vec4f(blur(pixel, vec2i(0, 1)), 0, 0, 1); }
        default: {
            let color = textureLoad(scene, pixel, 0);
            let stored = read_depth(depth_buffer, pixel);
            if stored <= 0.0 { return color; }
            let visible = upsample(pixel, screen_depth(stored, p.depth.xyz));
            let ambient = textureLoad(indirect, pixel, 0).rgb;
            return vec4f(max(color.rgb - ambient * (1.0 - visible), vec3f(0.0)), color.a);
        }
    }
}
