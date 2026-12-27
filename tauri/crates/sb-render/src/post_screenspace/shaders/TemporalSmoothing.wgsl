// Smooths edges over time: the camera is moved by another part of a pixel in each frame, and each frame is mixed into those before it.
//
// - This frame is read where the pixel would be without that, so that the picture doesn't shake where little of the others is kept.
// - The others are read where the point of the pixel was then. If something else was there, by the depth, nothing of them is kept. The
//   same goes for what moved.
// - They are held to the colours around the pixel in this frame, so that nothing drags behind.
//
// How the game uses the numbers of its files isn't known. This is a reading of them, as in the C#.

#include "FullScreen.wgsl"
#include "ScreenSpace.wgsl"

// By how much of its depth a point can differ and still be the same
const DEPTH_TOLERANCE: f32 = 0.03;
// How far from the mean the older colours can be, in standard deviations of those around the pixel
const SPREAD: f32 = 1.25;
// The depth of what isn't there
const FAR: f32 = 1e6;

struct temporalSmoothingParams {
    // Both without the part of a pixel
    clipToWorld: mat4x4<f32>,
    previousWorldToClip: mat4x4<f32>,
    // See ViewDepth
    depthParts: vec4<f32>,
    // The depths between four bands, and how much of `feedback` each takes away
    borders: vec3<f32>,
    // How much of the frames before is kept
    feedback: f32,
    cancel: vec4<f32>,
    size: vec2<f32>,
    // By how many pixels this frame was moved
    jitter: vec2<f32>,
    sharpenIntensity: f32,
    sharpenRange: f32,
    // Whether there are frames before, and their depth
    hasHistory: u32,
    hasPreviousDepth: u32,
}

@group(0) @binding(0) var<uniform> params: temporalSmoothingParams;
@group(0) @binding(1) var scene: texture_2d<f32>;
@group(0) @binding(2) var history: texture_2d<f32>;
@group(0) @binding(3) var sceneDepth: texture_2d<f32>;
@group(0) @binding(4) var previousDepth: texture_2d<f32>;
@group(0) @binding(5) var smoothSampler: sampler;

struct Drawn {
    @location(0) color: vec4<f32>,
    // The same, for the next frame to read
    @location(1) history: vec4<f32>,
}

fn DepthOf(stored: f32) -> f32 {
    return select(FAR, ViewDepth(stored, params.depthParts), stored > 0.0);
}

fn SampleHistory(uv: vec2<f32>) -> vec3<f32> {
    return max(textureSampleLevel(history, smoothSampler, uv, 0.0).rgb, vec3<f32>(0.0));
}

// Catmull-Rom, which stays sharp between the pixels. Its 16 places are read in 5 steps. The corners, which weigh least, are left out.
fn SampleHistorySharp(uv: vec2<f32>) -> vec3<f32> {
    let position = uv * params.size;
    let center = floor(position - 0.5) + 0.5;
    let f = position - center;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let uv0 = (center - 1.0) / params.size;
    let uv3 = (center + 2.0) / params.size;
    let uv12 = (center + w2 / w12) / params.size;
    let up = w12.x * w0.y;
    let left = w0.x * w12.y;
    let middle = w12.x * w12.y;
    let right = w3.x * w12.y;
    let down = w12.x * w3.y;
    let sum = SampleHistory(vec2<f32>(uv12.x, uv0.y)) * up + SampleHistory(vec2<f32>(uv0.x, uv12.y)) * left
        + SampleHistory(uv12) * middle + SampleHistory(vec2<f32>(uv3.x, uv12.y)) * right
        + SampleHistory(vec2<f32>(uv12.x, uv3.y)) * down;
    // Next to something bright it can go below 0
    return max(sum / max(up + left + middle + right + down, 1e-6), vec3<f32>(0.0));
}

fn ToYCoCg(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(c, vec3<f32>(0.25, 0.5, 0.25)), dot(c, vec3<f32>(0.5, 0.0, -0.5)), dot(c, vec3<f32>(-0.25, 0.5, -0.25)));
}

fn FromYCoCg(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
}

// Moves a colour to the middle of a box until it is in it. If each channel were limited, its hue would change.
fn ClipToBox(color: vec3<f32>, low: vec3<f32>, high: vec3<f32>) -> vec3<f32> {
    let center = 0.5 * (high + low);
    let extent = 0.5 * (high - low) + 1e-5;
    let by = color - center;
    let units = abs(by / extent);
    let farthest = max(units.x, max(units.y, units.z));
    return select(color, center + by / farthest, farthest > 1.0);
}

// How much of `feedback` is left at a depth
fn FeedbackAt(depth: f32) -> f32 {
    let bands = smoothstep(params.borders * 0.9, params.borders * 1.1, vec3<f32>(depth));
    let near = mix(params.cancel.x, params.cancel.y, bands.x);
    let taken = mix(mix(near, params.cancel.z, bands.y), params.cancel.w, bands.z);
    return params.feedback * clamp(1.0 - taken, 0.0, 1.0);
}

// What the 9 pixels around one are
struct Around {
    // The pixel without the jitter: each counts by how near it is to where the point was drawn
    center: vec3<f32>,
    mean: vec3<f32>,
    // The box of colours that older frames are held to, in YCoCg
    low: vec3<f32>,
    high: vec3<f32>,
}

fn ReadAround(pixel: vec2<i32>, last: vec2<i32>) -> Around {
    var around = Around(vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(1e9), vec3<f32>(-1e9));
    var sum = vec3<f32>(0.0);
    var squares = vec3<f32>(0.0);
    var weights = 0.0;
    for (var i = 0; i < 9; i++) {
        let by = vec2<i32>(i % 3 - 1, i / 3 - 1);
        let color = max(textureLoad(scene, clamp(pixel + by, vec2<i32>(0), last), 0).rgb, vec3<f32>(0.0));
        let other = ToYCoCg(color);
        around.low = min(around.low, other);
        around.high = max(around.high, other);
        sum += other;
        squares += other * other;
        around.mean += color;
        let far = vec2<f32>(by) - params.jitter;
        // Close to the filter of Blackman and Harris
        let weight = exp(-2.29 * dot(far, far));
        around.center += color * weight;
        weights += weight;
    }
    around.mean /= 9.0;
    around.center /= max(weights, 1e-6);
    let mean = sum / 9.0;
    let deviation = sqrt(max(squares / 9.0 - mean * mean, vec3<f32>(0.0)));
    around.low = max(around.low, mean - SPREAD * deviation);
    around.high = min(around.high, mean + SPREAD * deviation);
    return around;
}

// The change is limited, so that edges don't get a rim
fn Sharpen(around: Around) -> vec3<f32> {
    if params.sharpenIntensity <= 0.0 {
        return around.center;
    }
    let range = vec3<f32>(params.sharpenRange * max(Luminance(around.mean), 1e-3));
    let change = clamp((around.center - around.mean) * params.sharpenIntensity, -range, range);
    return max(around.center + change, vec3<f32>(0.0));
}

// Whether the depth of a point was anywhere around a place. One place more on each side, because each frame moves the edges.
fn WasThere(uv: vec2<f32>, expected: f32, last: vec2<i32>) -> bool {
    let place = vec2<i32>(uv * params.size);
    var nearest = 1e9;
    for (var i = 0; i < 9; i++) {
        let there = clamp(place + vec2<i32>(i % 3 - 1, i / 3 - 1), vec2<i32>(0), last);
        nearest = min(nearest, abs(DepthOf(textureLoad(previousDepth, there, 0).r) - expected));
    }
    return nearest <= expected * DEPTH_TOLERANCE;
}

fn Resolve(pixel: vec2<i32>) -> vec3<f32> {
    let last = vec2<i32>(params.size) - 1;
    let around = ReadAround(pixel, last);
    let own = Sharpen(around);
    if params.hasHistory == 0u {
        return own;
    }

    // Where nothing was drawn it is as far away as can be
    let stored = textureLoad(sceneDepth, pixel, 0).r;
    let world = WorldPosition((vec2<f32>(pixel) + 0.5) / params.size, stored, params.clipToWorld);
    let before = params.previousWorldToClip * vec4<f32>(world, 1.0);
    let uv = FromClip(before.xy / max(abs(before.w), 1e-6) * sign(before.w));
    if before.w <= 0.0 || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) {
        return own;
    }
    if params.hasPreviousDepth != 0u {
        let expected = select(FAR, ViewDepth(before.z / before.w, params.depthParts), stored > 0.0);
        if !WasThere(uv, expected, last) {
            return own;
        }
    }

    let older = FromYCoCg(ClipToBox(ToYCoCg(SampleHistorySharp(uv)), around.low, around.high));
    let feedback = FeedbackAt(DepthOf(stored));
    // What is bright counts less, or one bright pixel would flicker for a long time
    let ownWeight = (1.0 - feedback) / (1.0 + Luminance(own));
    let olderWeight = feedback / (1.0 + Luminance(older));
    return (own * ownWeight + older * olderWeight) / max(ownWeight + olderWeight, 1e-6);
}

@fragment
fn fs_main(in: FullScreenVertex) -> Drawn {
    let pixel = vec2<i32>(in.position.xy);
    let color = vec4<f32>(Resolve(pixel), textureLoad(scene, pixel, 0).a);
    return Drawn(color, color);
}
