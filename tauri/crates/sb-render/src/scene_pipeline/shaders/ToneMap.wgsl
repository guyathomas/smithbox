// From the light of the scene to the colours on the screen: what later passes left to add, the exposure, a curve, the correction of the
// older games, and the tables that grade the colours. In Editor mode only the square root is left of it.

#include "FullScreen.wgsl"
#include "ExposureState.wgsl"

const CURVE_REINHARD: u32 = 1u;
const CURVE_FILMIC: u32 = 2u;
const CURVE_YEBIS_FILMIC: u32 = 3u;
const CURVE_BLOODBORNE: u32 = 4u;

struct toneMapParams {
    exposure: f32,
    curve: u32,
    whitePoint: f32,
    // 1 to grade
    grades: u32,
    // xyz: brightness, w: saturation
    brightness: vec4<f32>,
    // xyz: contrast, w: how far the hue is turned, in degrees
    contrast: vec4<f32>,
    // The places of two tables, and how far it is from the first to the second
    luts: vec2<u32>,
    lutBlend: f32,
    // Of the curve of Bloodborne
    steepness: f32,
    // Scale what is added, 0 without anything
    additions: vec2<f32>,
    // 1 to follow the auto exposure
    adapts: f32,
}

@group(0) @binding(0) var<uniform> params: toneMapParams;
@group(0) @binding(1) var<uniform> autoExposure: exposureState;
@group(0) @binding(2) var scene: texture_2d<f32>;
@group(0) @binding(3) var additionA: texture_2d<f32>;
@group(0) @binding(4) var additionB: texture_2d<f32>;
@group(0) @binding(5) var luts: texture_2d<f32>;
@group(0) @binding(6) var smoothSampler: sampler;

fn Luminance(color: vec3<f32>) -> f32 {
    return dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn Addition(texture: texture_2d<f32>, uv: vec2<f32>, scale: f32) -> vec3<f32> {
    return max(textureSampleLevel(texture, smoothSampler, uv, 0.0).rgb, vec3<f32>(0.0)) * scale;
}

// Of the luminance, so that the hue stays. White is at the white point.
fn Reinhard(color: vec3<f32>) -> vec3<f32> {
    let luminance = Luminance(color);
    if luminance <= 0.0 {
        return vec3<f32>(0.0);
    }
    let mapped = luminance * (1.0 + luminance / (params.whitePoint * params.whitePoint)) / (1.0 + luminance);
    return color * (mapped / luminance);
}

// ACES, as fitted by Krzysztof Narkowicz
fn Filmic(color: vec3<f32>) -> vec3<f32> {
    return (color * (2.51 * color + 0.03)) / (color * (2.43 * color + 0.59) + 0.14);
}

// The curve of Hejl and Burgess-Dawson, which Dark Souls 3 makes a table of. It gives display colours.
fn YebisFilmic(color: vec3<f32>) -> vec3<f32> {
    let x = max(color - 0.004, vec3<f32>(0.0));
    return (x * (6.2 * x + 0.5)) / (x * (6.2 * x + 1.7) + 0.06);
}

// Gives display colours
fn Bloodborne(color: vec3<f32>) -> vec3<f32> {
    const TOE: f32 = 0.46387;
    const SATURATION: f32 = 0.9;
    let t = 1.0 - exp(-params.steepness * max(color, vec3<f32>(6.1035e-5)));
    let toe = 1.0 + TOE * (t - 1.0);
    let mapped = clamp(t * toe * toe, vec3<f32>(0.0), vec3<f32>(1.0));
    let saturated = mix(vec3<f32>(Luminance(mapped)), mapped, SATURATION);
    return pow(clamp(saturated, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
}

// The correction of Demon's Souls: brightness, contrast around the middle grey, saturation, and the hue, which is turned around the
// axis of the greys. It goes by the names in the files, not by the shader of the game.
fn Correct(display: vec3<f32>) -> vec3<f32> {
    var color = (display * params.brightness.xyz - 0.5) * params.contrast.xyz + 0.5;
    color = mix(vec3<f32>(Luminance(color)), color, params.brightness.w);
    let hue = radians(params.contrast.w);
    if abs(hue) > 1e-4 {
        let axis = vec3<f32>(0.57735);
        color = color * cos(hue) + cross(axis, color) * sin(hue) + axis * dot(axis, color) * (1.0 - cos(hue));
    }
    return clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
}

// Between the colours of a table, which is 16 along each side: red goes across, green down a slice, and blue from slice to slice
fn Graded(display: vec3<f32>, lut: u32) -> vec3<f32> {
    const SIDE: f32 = 16.0;
    let cell = clamp(display, vec3<f32>(0.0), vec3<f32>(1.0)) * (SIDE - 1.0);
    let slice = floor(cell.b);
    let nextSlice = min(slice + 1.0, SIDE - 1.0);
    let size = vec2<f32>(textureDimensions(luts));
    let x = f32(lut) * SIDE + cell.r + 0.5;
    let before = textureSampleLevel(luts, smoothSampler, vec2<f32>(x, slice * SIDE + cell.g + 0.5) / size, 0.0).rgb;
    let after = textureSampleLevel(luts, smoothSampler, vec2<f32>(x, nextSlice * SIDE + cell.g + 0.5) / size, 0.0).rgb;
    return mix(before, after, cell.b - slice);
}

@fragment
fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
    var light = max(textureLoad(scene, vec2<i32>(in.position.xy), 0).rgb, vec3<f32>(0.0));
    let uv = in.position.xy / vec2<f32>(textureDimensions(scene));
    if params.additions.x > 0.0 {
        light += Addition(additionA, uv, params.additions.x);
    }
    if params.additions.y > 0.0 {
        light += Addition(additionB, uv, params.additions.y);
    }
    light *= params.exposure * exp2(autoExposure.ev * params.adapts);

    var display: vec3<f32>;
    switch params.curve {
        case CURVE_REINHARD: {
            display = sqrt(clamp(Reinhard(light), vec3<f32>(0.0), vec3<f32>(1.0)));
        }
        case CURVE_FILMIC: {
            display = sqrt(clamp(Filmic(light), vec3<f32>(0.0), vec3<f32>(1.0)));
        }
        case CURVE_YEBIS_FILMIC: {
            display = clamp(YebisFilmic(light), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case CURVE_BLOODBORNE: {
            display = Bloodborne(light);
        }
        default: {
            display = sqrt(clamp(light, vec3<f32>(0.0), vec3<f32>(1.0)));
        }
    }
    display = Correct(display);
    if params.grades != 0u {
        display = mix(Graded(display, params.luts.x), Graded(display, params.luts.y), params.lutBlend);
    }
    return vec4<f32>(display, 1.0);
}
