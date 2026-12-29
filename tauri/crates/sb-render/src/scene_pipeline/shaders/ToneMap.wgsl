// The scene and the deferred light are linear. Correction and grading use display values.
#include "FullScreen.wgsl"

struct ToneMapParams {
    settings: vec4f,
    offset: vec4f,
    grading: vec4f,
    correctionA: vec4f,
    correctionB: vec4f,
    additions: vec4f,
}

@group(0) @binding(0) var<uniform> params: ToneMapParams;
@group(0) @binding(1) var scene: texture_2d<f32>;
@group(0) @binding(2) var additionA: texture_2d<f32>;
@group(0) @binding(3) var additionB: texture_2d<f32>;
@group(0) @binding(4) var linearSampler: sampler;
@group(0) @binding(5) var<storage,read> meter: vec4f;
@group(0) @binding(6) var atlas: texture_2d<f32>;

fn gradeWith(color: vec3f, slot: f32) -> vec3f {
    let cell = saturate(color) * 15.0;
    let blue = floor(cell.b);
    let next = min(blue + 1.0, 15.0);
    let size = vec2f(textureDimensions(atlas));
    let x = slot * 16.0 + cell.r + 0.5;
    let a = textureSampleLevel(atlas, linearSampler, vec2f(x, blue * 16.0 + cell.g + 0.5) / size, 0.0);
    let b = textureSampleLevel(atlas, linearSampler, vec2f(x, next * 16.0 + cell.g + 0.5) / size, 0.0);
    return mix(a.rgb, b.rgb, cell.b - blue);
}

fn luminance(color: vec3f) -> f32 {
    return dot(color, vec3f(0.2126, 0.7152, 0.0722));
}

fn correct(inputColor: vec3f) -> vec3f {
    var color = (inputColor * params.correctionA.xyz - 0.5) * params.correctionB.xyz + 0.5;
    color = mix(vec3f(luminance(color)), color, params.correctionA.w);
    let hue = radians(params.correctionB.w);
    if abs(hue) > 1e-4 {
        let k = vec3f(0.57735);
        color = color * cos(hue) + cross(k, color) * sin(hue) + k * dot(k, color) * (1.0 - cos(hue));
    }
    return saturate(color);
}

fn displayValues(linearColor: vec3f) -> vec3f {
    var color = linearColor;
    switch u32(params.settings.y) {
        case 1u: {
            let luma = luminance(color);
            let white = params.settings.z;
            color *= (1.0 + luma / (white * white)) / (1.0 + luma);
        }
        case 2u: {
            color = color * (2.51 * color + 0.03) / (color * (2.43 * color + 0.59) + 0.14);
        }
        case 3u: {
            let x = max(color - 0.004, vec3f(0));
            return saturate(x * (6.2 * x + 0.5) / (x * (6.2 * x + 1.7) + 0.06));
        }
        case 4u: {
            let t = 1.0 - exp(-params.offset.z * max(color, vec3f(6.1035e-5)));
            let scale = 1.0 + params.offset.w * (t - 1.0);
            let mapped = saturate(t * scale * scale);
            let tinted = mix(vec3f(luminance(mapped)), mapped, params.settings.z);
            return pow(saturate(tinted), vec3f(1.0 / 2.2));
        }
        default: {}
    }
    return sqrt(saturate(color));
}

@fragment
fn fs_main(in: FullScreenVertex) -> @location(0) vec4f {
    var color = max(textureLoad(scene, vec2i(in.position.xy), 0).rgb, vec3f(0));
    let uv = in.position.xy / vec2f(textureDimensions(scene));
    if params.additions.x > 0.0 {
        color += max(textureSampleLevel(additionA, linearSampler, uv, 0.0).rgb, vec3f(0)) * params.additions.x;
    }
    if params.additions.y > 0.0 {
        color += max(textureSampleLevel(additionB, linearSampler, uv, 0.0).rgb, vec3f(0)) * params.additions.y;
    }
    var exposure = params.settings.x;
    if params.settings.w > 0.5 {
        exposure *= exp2(meter.x);
    }
    var result = correct(displayValues(color * exposure));
    if params.grading.x > 0.5 {
        result = mix(gradeWith(result, params.grading.y), gradeWith(result, params.grading.z), params.grading.w);
    }
    return vec4f(result, 1.0);
}
