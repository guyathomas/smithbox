#include "FullScreen.wgsl"

@group(0) @binding(0) var<uniform> settings: vec4f;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var linearClamp: sampler;

fn luma(color: vec3f) -> f32 {
    return dot(color, vec3f(0.299, 0.587, 0.114));
}

fn sampleAt(uv: vec2f) -> vec3f {
    return textureSampleLevel(picture, linearClamp, uv, 0.0).rgb;
}

@fragment
fn fs_main(in: FullScreenVertex) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(picture));
    let texel = 1.0 / size;
    let uv = in.position.xy / size;
    let center = sampleAt(uv);
    let nw = luma(sampleAt(uv + vec2f(-1,-1) * texel));
    let ne = luma(sampleAt(uv + vec2f(1,-1) * texel));
    let sw = luma(sampleAt(uv + vec2f(-1,1) * texel));
    let se = luma(sampleAt(uv + vec2f(1,1) * texel));
    let low = min(luma(center), min(min(nw, ne), min(sw, se)));
    let high = max(luma(center), max(max(nw, ne), max(sw, se)));
    let dir = vec2f(-((nw + ne) - (sw + se)), (nw + sw) - (ne + se));
    let reduce = max((nw + ne + sw + se) * 0.25 * settings.z, settings.y);
    let scale = 1.0 / (min(abs(dir.x), abs(dir.y)) + reduce);
    let step = clamp(dir * scale, vec2f(-settings.w), vec2f(settings.w)) * texel;

    let a = 0.5 * (sampleAt(uv - step / 6.0) + sampleAt(uv + step / 6.0));
    let b = a * 0.5 + 0.25 * (sampleAt(uv - step * 0.5) + sampleAt(uv + step * 0.5));
    let filtered = select(b, a, luma(b) < low || luma(b) > high);
    return vec4f(mix(center, filtered, saturate(settings.x)), 1);
}
