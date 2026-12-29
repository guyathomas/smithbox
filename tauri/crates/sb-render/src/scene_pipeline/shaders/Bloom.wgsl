// Bloom.frag. The bloom and glow chain stores linear light throughout.
#include "FullScreen.wgsl"

struct BloomParams {
    settings: vec4f, // mode, luminance threshold, relative weight, glare luminance
    shape: vec4f, // saturation control, blur radius, strength, inverse total weight
    outputSize: vec4f, // output dimensions, whether to use the meter
}
@group(0) @binding(0) var<uniform> params: BloomParams;
@group(0) @binding(1) var imageA: texture_2d<f32>;
@group(0) @binding(2) var imageB: texture_2d<f32>;
@group(0) @binding(3) var linearClamp: sampler;
@group(0) @binding(4) var<storage,read> meter: vec4f;

fn sampleA(uv: vec2f) -> vec3f {
    return max(textureSampleLevel(imageA, linearClamp, uv, 0.0).rgb, vec3f(0));
}
fn sampleB(uv: vec2f) -> vec3f {
    return max(textureSampleLevel(imageB, linearClamp, uv, 0.0).rgb, vec3f(0));
}
fn luminance(color: vec3f) -> f32 {
    return dot(color, vec3f(0.2126, 0.7152, 0.0722));
}

// Four overlapping corner boxes and the centre. Suppress isolated bright samples on the first level.
fn down(uv: vec2f, karis: bool) -> vec3f {
    let texel = 1.0 / vec2f(textureDimensions(imageA));
    let a = sampleA(uv + texel * vec2f(-2, -2));
    let b = sampleA(uv + texel * vec2f( 0, -2));
    let c = sampleA(uv + texel * vec2f( 2, -2));
    let d = sampleA(uv + texel * vec2f(-1, -1));
    let e = sampleA(uv + texel * vec2f( 1, -1));
    let f = sampleA(uv + texel * vec2f(-2,  0));
    let g = sampleA(uv);
    let h = sampleA(uv + texel * vec2f( 2,  0));
    let i = sampleA(uv + texel * vec2f(-1,  1));
    let j = sampleA(uv + texel * vec2f( 1,  1));
    let k = sampleA(uv + texel * vec2f(-2,  2));
    let l = sampleA(uv + texel * vec2f( 0,  2));
    let m = sampleA(uv + texel * vec2f( 2,  2));

    let center = (d + e + i + j) * 0.25;
    let tl = (a + b + f + g) * 0.25;
    let tr = (b + c + g + h) * 0.25;
    let bl = (f + g + k + l) * 0.25;
    let br = (g + h + l + m) * 0.25;
    if !karis {
        return center * 0.5 + (tl + tr + bl + br) * 0.125;
    }
    let wc = 0.5 / (1.0 + luminance(center));
    let w0 = 0.125 / (1.0 + luminance(tl));
    let w1 = 0.125 / (1.0 + luminance(tr));
    let w2 = 0.125 / (1.0 + luminance(bl));
    let w3 = 0.125 / (1.0 + luminance(br));
    return (center * wc + tl * w0 + tr * w1 + bl * w2 + br * w3) / (wc + w0 + w1 + w2 + w3);
}

fn tent(uv: vec2f) -> vec3f {
    let texel = 1.0 / vec2f(textureDimensions(imageB));
    let delta = texel * params.shape.y;
    let x = vec2f(delta.x, 0);
    let y = vec2f(0, delta.y);
    let center = sampleB(uv);
    let sides = sampleB(uv - x) + sampleB(uv + x) + sampleB(uv - y) + sampleB(uv + y);
    let corners = sampleB(uv - delta) + sampleB(uv + x - y) + sampleB(uv - x + y) + sampleB(uv + delta);
    return (4.0 * center + 2.0 * sides + corners) / 16.0;
}

fn bright(color: vec3f) -> vec3f {
    var exposure = 1.0;
    if params.outputSize.z > 0.5 { exposure = exp2(meter.x); }
    let exposed = color * exposure;
    let light = dot(exposed, vec3f(0.29891, 0.58661, 0.11448));
    let contribution = max(light - params.settings.y, 0.0) / (light + 1e-4);
    let lit = exposed * contribution * params.settings.w;
    return mix(lit, vec3f(luminance(lit)), saturate(params.shape.x)) / exposure;
}

@fragment
fn fs_main(in: FullScreenVertex) -> @location(0) vec4f {
    let uv = in.position.xy / params.outputSize.xy;
    var color: vec3f;
    switch u32(params.settings.x) {
        case 0u: { color = bright(down(uv, true)); }
        case 1u: { color = down(uv, false); }
        case 2u: { color = sampleA(uv) + params.settings.z * tent(uv); }
        case 3u: { color = sampleA(uv) + sampleB(uv) * params.shape.z * params.shape.w; }
        default: { color = sampleA(uv); }
    }
    return vec4f(color, 1.0);
}
