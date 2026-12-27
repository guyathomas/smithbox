// Darkens the light from around where the scene nearby covers it, in five steps. The depth and the occlusion have half the size of the
// picture, and each of their pixels stands for the top left one of four.
//
// How the game uses the numbers of its files isn't known. This is a reading of them, as in the C#.

#include "FullScreen.wgsl"
#include "ScreenSpace.wgsl"

// The depth in half the size, which the steps from the second blur on read in place of the full one
const DEPTH: u32 = 0u;
// How much of the light reaches each place
const OCCLUSION: u32 = 1u;
const BLUR_ACROSS: u32 = 2u;
const BLUR_DOWN: u32 = 3u;
// The picture without the light that doesn't
const COMPOSITE: u32 = 4u;

const TAPS: i32 = 16;
const BLUR_REACH: i32 = 4;
// Where nothing was drawn
const NOTHING: f32 = -1.0;

struct ambientOcclusionParams {
    clipToWorld: mat4x4<f32>,
    // See ViewDepth
    depthParts: vec4<f32>,
    eye: vec3<f32>,
    step: u32,
    // How far it looks around, in pixels, times a scale that falls with the distance and stays between two others
    reach: f32,
    kernelMin: f32,
    kernelMax: f32,
    kernelBaseDistance: f32,
    // What makes the occlusion of what was found
    scale: f32,
    offset: f32,
    strength: f32,
    // Of the depth: what differs by more is another surface
    rejectRate: f32,
    // The occlusion fades out from one depth over a range, and from the last on there is none
    fadeStart: f32,
    fadeRange: f32,
    lastDepth: f32,
    // Else normals come from the depth, as they do where no model is
    usesNormals: u32,
    // Of the picture
    size: vec2<f32>,
    // How many units of the world a pixel is, at a distance of 1. In an orthographic view at any.
    pixelLength: f32,
}

@group(0) @binding(0) var<uniform> params: ambientOcclusionParams;
@group(0) @binding(1) var sceneDepth: texture_2d<f32>;
@group(0) @binding(2) var halfDepth: texture_2d<f32>;
// Of the step before
@group(0) @binding(3) var visibility: texture_2d<f32>;
@group(0) @binding(4) var surface: texture_2d<f32>;
@group(0) @binding(5) var indirect: texture_2d<f32>;
@group(0) @binding(6) var scene: texture_2d<f32>;

// 0 where nothing was drawn
fn StoredDepth(pixel: vec2<i32>) -> f32 {
    return textureLoad(sceneDepth, clamp(pixel, vec2<i32>(0), vec2<i32>(params.size) - 1), 0).r;
}

fn PositionOf(pixel: vec2<i32>, stored: f32) -> vec3<f32> {
    return WorldPosition((vec2<f32>(pixel) + 0.5) / params.size, stored, params.clipToWorld);
}

fn PositionAt(pixel: vec2<i32>) -> vec3<f32> {
    return PositionOf(pixel, StoredDepth(pixel));
}

// From the slope of the depth. On each axis the nearer neighbour counts, so that an edge doesn't bend it.
fn DepthNormal(pixel: vec2<i32>, center: vec3<f32>) -> vec3<f32> {
    let left = PositionAt(pixel - vec2<i32>(1, 0));
    let right = PositionAt(pixel + vec2<i32>(1, 0));
    let up = PositionAt(pixel - vec2<i32>(0, 1));
    let down = PositionAt(pixel + vec2<i32>(0, 1));
    let across = select(right - center, center - left, distance(left, center) < distance(right, center));
    let along = select(down - center, center - up, distance(up, center) < distance(down, center));
    let normal = normalize(cross(along, across));
    return select(normal, -normal, dot(normal, params.eye - center) < 0.0);
}

fn Visibility(half: vec2<i32>) -> f32 {
    let pixel = half * 2;
    let stored = StoredDepth(pixel);
    if stored <= 0.0 {
        return 1.0;
    }
    let depth = ViewDepth(stored, params.depthParts);
    if depth >= params.lastDepth {
        return 1.0;
    }
    let center = PositionOf(pixel, stored);
    let written = textureLoad(surface, pixel, 0);
    var normal: vec3<f32>;
    if params.usesNormals != 0u && written.z >= 0.0 {
        normal = OctahedralDecode(written.xy);
    } else {
        normal = DepthNormal(pixel, center);
    }
    let kernel = clamp(params.kernelBaseDistance / max(depth, 1e-3), params.kernelMin, params.kernelMax);
    let reach = max(params.reach * kernel, 1.0);
    let isOrthographic = abs(params.depthParts.z) < 1e-6;
    let worldReach = reach * params.pixelLength * select(depth, 1.0, isOrthographic);

    // A spiral that is turned by another angle in each pixel. The blur takes out the noise of that.
    let turn = 6.2831853 * fract(52.9829189 * fract(dot(vec2<f32>(half), vec2<f32>(0.06711056, 0.00583715))));
    var occluded = 0.0;
    for (var i = 0; i < TAPS; i++) {
        let along = (f32(i) + 0.5) / f32(TAPS);
        // By the golden angle each
        let angle = turn + f32(i) * 2.3999632;
        let by = vec2<i32>(round(vec2<f32>(cos(angle), sin(angle)) * along * reach));
        if all(by == vec2<i32>(0)) {
            continue;
        }
        let there = StoredDepth(pixel + by);
        if there <= 0.0 {
            continue;
        }
        let to = PositionOf(pixel + by, there) - center;
        let squared = dot(to, to);
        // What is farther away than it looks counts less, so that an edge doesn't darken a wall far behind it
        let near = clamp(1.0 - squared / max(worldReach * worldReach, 1e-8), 0.0, 1.0);
        occluded += max(dot(to, normal) * inverseSqrt(max(squared, 1e-8)) - 0.05, 0.0) * near;
    }
    let found = clamp(2.0 * occluded / f32(TAPS), 0.0, 1.0);
    let occlusion = clamp(found * params.scale + params.offset, 0.0, 1.0) * params.strength;
    return 1.0 - occlusion * (1.0 - smoothstep(params.fadeStart, params.fadeStart + params.fadeRange, depth));
}

fn HalfDepth(half: vec2<i32>) -> f32 {
    return textureLoad(halfDepth, half, 0).r;
}

fn Blur(half: vec2<i32>, direction: vec2<i32>) -> f32 {
    let depth = HalfDepth(half);
    var total = textureLoad(visibility, half, 0).r;
    if depth < 0.0 {
        return total;
    }
    let tolerance = params.rejectRate * depth;
    let last = vec2<i32>(textureDimensions(visibility)) - 1;
    var weights = 1.0;
    for (var by = -BLUR_REACH; by <= BLUR_REACH; by++) {
        let there = clamp(half + direction * by, vec2<i32>(0), last);
        let depthThere = HalfDepth(there);
        if by == 0 || depthThere < 0.0 {
            continue;
        }
        let weight = exp(-f32(by * by) / 8.0) * exp(-abs(depthThere - depth) / tolerance);
        total += textureLoad(visibility, there, 0).r * weight;
        weights += weight;
    }
    return total / weights;
}

// At a pixel of the picture, from the four places around it, of which only those at its depth count
fn Upsample(pixel: vec2<i32>, depth: f32) -> f32 {
    let position = (vec2<f32>(pixel) + 0.5) * 0.5 - 0.5;
    let first = floor(position);
    let part = position - first;
    let last = vec2<i32>(textureDimensions(visibility)) - 1;
    let tolerance = params.rejectRate * depth;
    var total = 0.0;
    var weights = 0.0;
    for (var i = 0; i < 4; i++) {
        let corner = vec2<i32>(i & 1, i >> 1u);
        let there = clamp(vec2<i32>(first) + corner, vec2<i32>(0), last);
        let shares = select(1.0 - part, part, corner == vec2<i32>(1));
        let share = shares.x * shares.y;
        let depthThere = HalfDepth(there);
        let differs = select(1e6, abs(depthThere - depth), depthThere >= 0.0);
        // So that something is left if none is at its depth
        let weight = share * exp(-differs / tolerance) + 1e-5 * share;
        total += textureLoad(visibility, there, 0).r * weight;
        weights += weight;
    }
    return select(1.0, total / weights, weights > 0.0);
}

fn Composite(pixel: vec2<i32>) -> vec4<f32> {
    let color = textureLoad(scene, pixel, 0);
    let stored = StoredDepth(pixel);
    if stored <= 0.0 {
        return color;
    }
    let covered = 1.0 - Upsample(pixel, ViewDepth(stored, params.depthParts));
    let around = textureLoad(indirect, pixel, 0).rgb;
    return vec4<f32>(max(color.rgb - around * covered, vec3<f32>(0.0)), color.a);
}

@fragment
fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(in.position.xy);
    var value: f32;
    switch params.step {
        case DEPTH: {
            let stored = StoredDepth(pixel * 2);
            value = select(NOTHING, ViewDepth(stored, params.depthParts), stored > 0.0);
        }
        case OCCLUSION: {
            value = Visibility(pixel);
        }
        case BLUR_ACROSS: {
            value = Blur(pixel, vec2<i32>(1, 0));
        }
        case BLUR_DOWN: {
            value = Blur(pixel, vec2<i32>(0, 1));
        }
        default: {
            return Composite(pixel);
        }
    }
    return vec4<f32>(value, 0.0, 0.0, 1.0);
}
