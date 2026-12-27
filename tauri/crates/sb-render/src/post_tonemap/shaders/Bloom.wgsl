// One step of the light around what is bright. The game's own filters aren't known, only what it takes for bright and how it adds the
// levels. These are the usual ones of a bloom that is made of smaller and smaller pictures.
//
// It stays in the units of the scene, so that the end of the picture gives both the same exposure.

#include "FullScreen.wgsl"
#include "ExposureState.wgsl"

const PREFILTER: u32 = 0u;
const DOWNSAMPLE: u32 = 1u;
const UPSAMPLE: u32 = 2u;

struct bloomParams {
    step: u32,
    threshold: f32,
    luminance: f32,
    saturateControl: f32,
    // How much of a smaller level is added to the one above
    levelWeight: f32,
    // How far a smaller level is spread
    radius: f32,
    // How much of the sum is added to the picture
    strength: f32,
    // The size of a pixel of the texture that is filtered
    @align(8) texel: vec2<f32>,
    // Of the picture that is drawn
    size: vec2<f32>,
}

@group(0) @binding(0) var<uniform> params: bloomParams;
@group(0) @binding(1) var<uniform> autoExposure: exposureState;
@group(0) @binding(2) var textureA: texture_2d<f32>;
@group(0) @binding(3) var textureB: texture_2d<f32>;
@group(0) @binding(4) var smoothSampler: sampler;

fn Luminance(color: vec3<f32>) -> f32 {
    return dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn A(uv: vec2<f32>) -> vec3<f32> {
    return max(textureSampleLevel(textureA, smoothSampler, uv, 0.0).rgb, vec3<f32>(0.0));
}

fn B(uv: vec2<f32>) -> vec3<f32> {
    return max(textureSampleLevel(textureB, smoothSampler, uv, 0.0).rgb, vec3<f32>(0.0));
}

// 13 places in 4 x 4 pixels: four boxes that overlap, and one in the middle (Jimenez, Call of Duty: Advanced Warfare). `steady` weighs
// them so that a single bright pixel doesn't flicker (Karis).
fn Downsampled(uv: vec2<f32>, steady: bool) -> vec3<f32> {
    let texel = params.texel;
    let a = A(uv + texel * vec2<f32>(-2.0, -2.0));
    let b = A(uv + texel * vec2<f32>(0.0, -2.0));
    let c = A(uv + texel * vec2<f32>(2.0, -2.0));
    let d = A(uv + texel * vec2<f32>(-1.0, -1.0));
    let e = A(uv + texel * vec2<f32>(1.0, -1.0));
    let f = A(uv + texel * vec2<f32>(-2.0, 0.0));
    let g = A(uv);
    let h = A(uv + texel * vec2<f32>(2.0, 0.0));
    let i = A(uv + texel * vec2<f32>(-1.0, 1.0));
    let j = A(uv + texel * vec2<f32>(1.0, 1.0));
    let k = A(uv + texel * vec2<f32>(-2.0, 2.0));
    let l = A(uv + texel * vec2<f32>(0.0, 2.0));
    let m = A(uv + texel * vec2<f32>(2.0, 2.0));
    let boxes = array<vec3<f32>, 5>(
        (d + e + i + j) * 0.25,
        (a + b + f + g) * 0.25,
        (b + c + g + h) * 0.25,
        (f + g + k + l) * 0.25,
        (g + h + l + m) * 0.25,
    );
    var sum = vec3<f32>(0.0);
    var weights = 0.0;
    for (var box = 0; box < 5; box++) {
        var weight = select(0.125, 0.5, box == 0);
        if steady {
            weight /= 1.0 + Luminance(boxes[box]);
        }
        sum += boxes[box] * weight;
        weights += weight;
    }
    return sum / weights;
}

fn Spread(uv: vec2<f32>) -> vec3<f32> {
    let by = params.texel * params.radius;
    var sum = B(uv) * 4.0;
    sum += (B(uv + vec2<f32>(-by.x, 0.0)) + B(uv + vec2<f32>(by.x, 0.0))
        + B(uv + vec2<f32>(0.0, -by.y)) + B(uv + vec2<f32>(0.0, by.y))) * 2.0;
    sum += B(uv - by) + B(uv + vec2<f32>(by.x, -by.y)) + B(uv + vec2<f32>(-by.x, by.y)) + B(uv + by);
    return sum / 16.0;
}

// As the game does it: of the brightness, by the weights of Rec. 601, the share that is over the threshold
fn Bright(color: vec3<f32>) -> vec3<f32> {
    let exposure = exp2(autoExposure.ev);
    let exposed = color * exposure;
    let brightness = dot(exposed, vec3<f32>(0.29891, 0.58661, 0.11448));
    let share = max(brightness - params.threshold, 0.0) / (brightness + 1e-4);
    let bright = exposed * share * params.luminance;
    return mix(bright, vec3<f32>(Luminance(bright)), clamp(params.saturateControl, 0.0, 1.0)) / exposure;
}

@fragment
fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
    let uv = in.position.xy / params.size;
    switch params.step {
        case PREFILTER: {
            return vec4<f32>(Bright(Downsampled(uv, true)), 1.0);
        }
        case DOWNSAMPLE: {
            return vec4<f32>(Downsampled(uv, false), 1.0);
        }
        case UPSAMPLE: {
            return vec4<f32>(A(uv) + params.levelWeight * Spread(uv), 1.0);
        }
        default: {
            return vec4<f32>(A(uv) + B(uv) * params.strength, 1.0);
        }
    }
}
