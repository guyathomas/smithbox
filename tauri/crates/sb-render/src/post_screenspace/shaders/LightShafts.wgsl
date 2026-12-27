// Shafts of light from the sun: the bright sky around it, in half the size, is smeared away from it and added to the picture.
//
// How the game uses the numbers of its files isn't known. This is a reading of them, as in the C#.

#include "FullScreen.wgsl"
#include "ScreenSpace.wgsl"
#include "ExposureState.wgsl"

const MASK: u32 = 0u;
// Several times, each over a part of the length of the one before
const BLUR: u32 = 1u;
const COMPOSITE: u32 = 2u;

const TAPS: i32 = 16;

struct lightShaftsParams {
    clipToWorld: mat4x4<f32>,
    // See ViewDepth
    depthParts: vec4<f32>,
    toSun: vec3<f32>,
    step: u32,
    // The colour of the sky is multiplied by one and gets the other
    multiply: vec3<f32>,
    // What is darker gives no light
    threshold: f32,
    add: vec3<f32>,
    // How much of the colour is taken away
    grey: f32,
    // Where the sun is on the screen, and the direction to it across the screen for a sun far outside
    sun: vec2<f32>,
    across: vec2<f32>,
    // From the first of those to the second
    parallel: f32,
    // How much of the way to the sun is smeared
    reach: f32,
    falloff: f32,
    // How much of all that this blur covers
    share: f32,
    // What is farther away is sky
    skyDepth: f32,
    // How far around the sun the sky counts, as a cosine, and how fast it falls to there
    maskCosine: f32,
    maskPower: f32,
    strength: f32,
    // Of what is drawn to
    size: vec2<f32>,
}

@group(0) @binding(0) var<uniform> params: lightShaftsParams;
@group(0) @binding(1) var<uniform> exposure: exposureState;
@group(0) @binding(2) var sceneDepth: texture_2d<f32>;
@group(0) @binding(3) var scene: texture_2d<f32>;
// Of the step before
@group(0) @binding(4) var shafts: texture_2d<f32>;
@group(0) @binding(5) var smoothSampler: sampler;

fn SampleShafts(uv: vec2<f32>) -> vec3<f32> {
    return max(textureSampleLevel(shafts, smoothSampler, uv, 0.0).rgb, vec3<f32>(0.0));
}

fn IsSky(uv: vec2<f32>) -> bool {
    let size = vec2<i32>(textureDimensions(sceneDepth));
    let stored = textureLoad(sceneDepth, clamp(vec2<i32>(uv * vec2<f32>(size)), vec2<i32>(0), size - 1), 0).r;
    return stored <= 0.0 || ViewDepth(stored, params.depthParts) > params.skyDepth;
}

fn Mask(uv: vec2<f32>) -> vec3<f32> {
    if !IsSky(uv) {
        return vec3<f32>(0.0);
    }
    let ray = normalize(WorldPosition(uv, 0.5, params.clipToWorld) - WorldPosition(uv, 1.0, params.clipToWorld));
    let near = (dot(ray, params.toSun) - params.maskCosine) / max(1.0 - params.maskCosine, 1e-4);
    let weight = pow(clamp(near, 0.0, 1.0), max(params.maskPower, 1e-3));
    if weight <= 0.0 {
        return vec3<f32>(0.0);
    }
    // The threshold is for what will be seen, but the light stays that of the scene
    let brighter = select(1.0, exp2(exposure.ev), exposure.valid > 0.5);
    var sky = max(textureSampleLevel(scene, smoothSampler, uv, 0.0).rgb, vec3<f32>(0.0)) * brighter;
    let luminance = Luminance(sky);
    sky *= max(luminance - params.threshold, 0.0) / max(luminance, 1e-6);
    sky = mix(sky, vec3<f32>(Luminance(sky)), clamp(params.grey, 0.0, 1.0));
    return (sky / brighter * params.multiply + params.add) * weight;
}

fn Blur(uv: vec2<f32>) -> vec3<f32> {
    let direction = mix((params.sun - uv) * params.reach, params.across, params.parallel) * params.share;
    var total = vec3<f32>(0.0);
    var weights = 0.0;
    for (var i = 0; i < TAPS; i++) {
        let along = f32(i) / f32(TAPS);
        let there = uv + direction * along;
        if any(there < vec2<f32>(0.0)) || any(there > vec2<f32>(1.0)) {
            break;
        }
        let weight = exp(-params.falloff * along * params.share);
        total += SampleShafts(there) * weight;
        weights += weight;
    }
    return select(vec3<f32>(0.0), total / weights, weights > 0.0);
}

@fragment
fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
    let uv = in.position.xy / params.size;
    switch params.step {
        case MASK: {
            return vec4<f32>(Mask(uv), 1.0);
        }
        case BLUR: {
            return vec4<f32>(Blur(uv), 1.0);
        }
        default: {
            let color = textureLoad(scene, vec2<i32>(in.position.xy), 0);
            return vec4<f32>(color.rgb + SampleShafts(uv) * params.strength, color.a);
        }
    }
}
