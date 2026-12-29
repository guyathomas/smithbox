#include "FullScreen.wgsl"
#include "ScreenGeometry.wgsl"

// A hit replaces the environment's reflected light. A miss keeps it. The trace target stores
// premultiplied values so a low-confidence neighbour does not tint the upsampled colour.
struct Params {
    clip_to_world: mat4x4f,
    view_projection: mat4x4f,
    settings: vec4f,
    trace: vec4f,
    mip: vec4f,
    depth: vec4f,
    eye: vec4f,
    sizes: vec4f,
    strength: vec4f,
}
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var color_mips: texture_2d<f32>;
@group(0) @binding(2) var surface: texture_2d<f32>;
@group(0) @binding(3) var reflection: texture_2d<f32>;
@group(0) @binding(4) var scene: texture_2d<f32>;
@group(0) @binding(5) var traced: texture_2d<f32>;
@group(0) @binding(6) var linear: sampler;
@group(0) @binding(7) var depth_buffer: texture_depth_2d;

fn world_at(uv: vec2f, stored: f32) -> vec3f {
    let world = p.clip_to_world * vec4f(screen_ndc(uv), stored, 1.0);
    return world.xyz / world.w;
}

struct Pixel {
    valid: bool,
    position: vec3f,
    normal: vec3f,
    view: vec3f,
    roughness: f32,
    fresnel: f32,
}

fn read_pixel(pixel: vec2i) -> Pixel {
    var out: Pixel;
    let stored = read_depth(depth_buffer, pixel);
    let surface_data = textureLoad(surface, pixel, 0);
    if stored <= 0.0 || surface_data.z < 0.0 { return out; }
    let depth = screen_depth(stored, p.depth.xyz);
    out.position = world_at((vec2f(pixel) + 0.5) / p.sizes.xy, stored);
    out.normal = screen_normal(surface_data.xy);
    out.view = normalize(p.eye.xyz - out.position);
    out.roughness = saturate(surface_data.z);
    let ndotv = clamp(dot(out.normal, out.view), 1e-4, 1.0);
    let gloss = 1.0 - out.roughness;
    let f0 = surface_data.w;
    let edge = pow(1.0 - ndotv, 5.0) * (1.0 - f0);
    out.fresnel = edge * gloss * gloss + f0;
    out.valid = depth <= p.mip.w && gloss >= p.settings.y && edge + f0 >= p.settings.z;
    return out;
}

// Perspective-correct interpolation of the ray between its projected ends.
fn fraction(s: f32, a: f32, b: f32) -> f32 {
    return (s / b) / ((1.0 - s) / a + s / b);
}

fn trace_ray(pixel: vec2i) -> vec4f {
    let data = read_pixel(pixel * 2);
    if !data.valid { return vec4f(0.0); }
    let ray = reflect(-data.view, data.normal);
    let forward = normalize(world_at(vec2f(0.5), 0.5) - world_at(vec2f(0.5), 1.0));
    var weight = 1.0 - smoothstep(p.settings.w, p.settings.w + 0.25, dot(ray, data.view));
    if weight <= 0.0 { return vec4f(0.0); }
    let start_depth = dot(data.position - p.eye.xyz, forward);
    let along = dot(ray, forward);
    var travel = p.trace.z;
    if start_depth + travel * along < 0.2 {
        if abs(along) < 1e-6 { return vec4f(0.0); }
        travel = (0.2 - start_depth) / along * 0.99;
    }
    let end = data.position + ray * travel;
    let a = p.view_projection * vec4f(data.position, 1);
    let b = p.view_projection * vec4f(end, 1);
    let first = screen_uv(a.xy / a.w) * p.sizes.xy;
    let last = screen_uv(b.xy / b.w) * p.sizes.xy;
    let pixels = distance(first, last);
    if pixels < 1.0 { return vec4f(0.0); }
    let end_depth = dot(end - p.eye.xyz, forward);
    var travelled = 0.0;
    var low = 0.0;
    var high = -1.0;
    for (var i = 0; i < 64; i++) {
        travelled += max(mix(p.trace.x, p.trace.y, f32(i) / 63.0), 1.0);
        if travelled >= pixels { break; }
        let s = travelled / pixels;
        let at = mix(first, last, s);
        if any(at < vec2f(0.0)) || any(at >= p.sizes.xy) { break; }
        let stored = read_depth(depth_buffer, vec2i(at));
        if stored > 0.0 {
            let ray_depth = mix(start_depth, end_depth, fraction(s, a.w, b.w));
            let depth = screen_depth(stored, p.depth.xyz);
            if ray_depth > depth && ray_depth < depth * p.trace.w + 0.05 {
                high = s;
                break;
            }
        }
        low = s;
    }
    if high < 0.0 { return vec4f(0); }
    for (var i = 0; i < 5; i++) {
        let s = 0.5 * (low + high);
        let ray_depth = mix(start_depth, end_depth, fraction(s, a.w, b.w));
        let stored = read_depth(depth_buffer, vec2i(mix(first, last, s)));
        if stored > 0.0 && ray_depth > screen_depth(stored, p.depth.xyz) {
            high = s;
        } else {
            low = s;
        }
    }
    let uv = mix(first, last, high) / p.sizes.xy;
    let edge = min(uv, 1.0 - uv);
    weight *= smoothstep(0.0, 0.08, min(edge.x, edge.y));
    weight *= 1.0 - smoothstep(0.5, 1.0, fraction(high, a.w, b.w));
    let mip = clamp(p.mip.y + p.mip.x * 6.5 * data.roughness, 0.0, p.mip.z);
    var color = textureSampleLevel(color_mips, linear, uv, max(0.0, mip - 1.0)).rgb;
    if mip < 1.0 { color = mix(textureSampleLevel(scene, linear, uv, 0.0).rgb, color, mip); }
    return vec4f(max(color, vec3f(0.0)) * weight, weight);
}

@fragment fn fs_main(input: FullScreenVertex) -> @location(0) vec4f {
    let pixel = vec2i(input.position.xy);
    if p.settings.x < 0.5 { return trace_ray(pixel); }
    let color = textureLoad(scene, pixel, 0);
    let data = read_pixel(pixel);
    if !data.valid { return color; }
    let hit = textureSampleLevel(traced, linear, input.position.xy / p.sizes.xy, 0);
    let weight = saturate(hit.a) * p.strength.x;
    if weight <= 0.0 { return color; }
    let reflected = hit.rgb / max(hit.a, 1e-4);
    let environment = textureLoad(reflection, pixel, 0).rgb;
    let swapped = color.rgb + (reflected * data.fresnel - environment) * weight;
    return vec4f(max(swapped, vec3f(0.0)), color.a);
}
