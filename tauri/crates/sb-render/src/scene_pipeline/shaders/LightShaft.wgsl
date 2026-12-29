#include "FullScreen.wgsl"
#include "ScreenGeometry.wgsl"

// Build the sky mask, spread it in the sun's direction, and add it to the HDR image.
struct Params {
    clip_to_world: mat4x4f,
    settings: vec4f,
    sun: vec4f,
    blur: vec4f,
    multiply: vec4f,
    add: vec4f,
    depth: vec4f,
    to_sun: vec4f,
    eye: vec4f,
    sizes: vec4f,
}
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var a: texture_2d<f32>;
@group(0) @binding(2) var b: texture_2d<f32>;
@group(0) @binding(3) var linear: sampler;
@group(0) @binding(4) var<storage, read> meter: vec4f;
@group(0) @binding(5) var depth_buffer: texture_depth_2d;

fn luminance(color: vec3f) -> f32 {
    return dot(color, vec3f(0.2126, 0.7152, 0.0722));
}

fn sample_a(uv: vec2f) -> vec3f {
    return max(textureSampleLevel(a, linear, uv, 0).rgb, vec3f(0));
}

fn mask(uv: vec2f) -> vec3f {
    let pixel = vec2i(uv * vec2f(textureDimensions(depth_buffer)));
    let stored = read_depth(depth_buffer, pixel);
    if stored > 0.0 && screen_depth(stored, p.depth.xyz) <= p.settings.y { return vec3f(0); }
    let ndc = screen_ndc(uv);
    let near = p.clip_to_world * vec4f(ndc, 1.0, 1.0);
    let far = p.clip_to_world * vec4f(ndc, 0.5, 1.0);
    let ray = normalize(far.xyz / far.w - near.xyz / near.w);
    let angle = dot(ray, p.to_sun.xyz);
    let radial = saturate((angle - p.settings.z) / max(1.0 - p.settings.z, 1e-4));
    let weight = pow(radial, max(p.settings.w, 1e-3));
    if weight <= 0.0 { return vec3f(0); }
    var exposure = 1.0;
    if p.depth.w > 0.5 && meter.w > 0.5 { exposure = exp2(meter.x); }
    var sky = sample_a(uv) * exposure;
    let light = luminance(sky);
    sky *= max(light - p.multiply.w, 0.0) / max(light, 1e-6);
    sky = mix(sky, vec3f(luminance(sky)), saturate(p.add.w));
    return (sky / exposure * p.multiply.rgb + p.add.rgb) * weight;
}

fn blur(uv: vec2f) -> vec3f {
    let radial = (p.sun.xy - uv) * p.blur.z;
    let direction = mix(radial, p.blur.xy, p.sun.z) * p.to_sun.w;
    var total = vec3f(0);
    var weights = 0.0;
    for (var i = 0; i < 16; i++) {
        let t = f32(i) / 16.0;
        let tap = uv + direction * t;
        if any(tap < vec2f(0)) || any(tap > vec2f(1)) { break; }
        let weight = exp(-p.blur.w * t * p.to_sun.w);
        total += sample_a(tap) * weight;
        weights += weight;
    }
    return total / max(weights, 1e-8);
}

@fragment fn fs_main(input: FullScreenVertex) -> @location(0) vec4f {
    // The half-resolution mask samples full-resolution depth on texel boundaries.
    // Interpolating UVs can move those samples into a neighbouring texel.
    let uv = input.position.xy / p.sizes.zw;
    switch i32(p.settings.x) {
        case 0: { return vec4f(mask(uv), 1); }
        case 1: { return vec4f(blur(uv), 1); }
        default: {
            let scene = textureSampleLevel(a, linear, uv, 0);
            let rays = max(textureSampleLevel(b, linear, uv, 0).rgb, vec3f(0));
            return vec4f(scene.rgb + rays * p.sun.w, scene.a);
        }
    }
}
