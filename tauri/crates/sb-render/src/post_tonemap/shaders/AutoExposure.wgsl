// Measures the mean of the light over 64 x 64 places of the picture, more of it in the middle, and moves the exposure towards it.
//
// How the game uses the values of the auto exposure isn't known. Here the exposure of the map is taken to be right for a mean of the
// middle grey, and is moved by the difference, within the limits. That fits the values that maps have.

#include "ExposureState.wgsl"

struct autoExposureParams {
    // All in stops. The first is the mean at which nothing is moved.
    middleGray: f32,
    adaptionMin: f32,
    adaptionMax: f32,
    centerWeight: f32,
    // Since the last picture
    seconds: f32,
    // How much of the way is gone in a thirtieth of a second, when it gets darker and brighter
    lightAdaptSpeed: f32,
    darkAdaptSpeed: f32,
    // Of the map, which is in the picture
    exposure: f32,
    // 1 to be there at once
    jumps: f32,
}

@group(0) @binding(0) var<uniform> params: autoExposureParams;
@group(0) @binding(1) var scene: texture_2d<f32>;
@group(0) @binding(2) var smoothSampler: sampler;
@group(0) @binding(3) var<storage, read_write> state: exposureState;

const THREADS: u32 = 16u;
const PER_THREAD: u32 = 4u;

// x: the sum of the light, y: that of the weights
var<workgroup> sums: array<vec2<f32>, 256>;

@compute @workgroup_size(16, 16)
fn cs_main(@builtin(local_invocation_id) thread: vec3<u32>, @builtin(local_invocation_index) index: u32) {
    var sum = vec2<f32>(0.0);
    for (var place = 0u; place < PER_THREAD * PER_THREAD; place++) {
        let cell = thread.xy * PER_THREAD + vec2<u32>(place % PER_THREAD, place / PER_THREAD);
        let uv = (vec2<f32>(cell) + 0.5) / f32(THREADS * PER_THREAD);
        let color = max(textureSampleLevel(scene, smoothSampler, uv, 0.0).rgb, vec3<f32>(0.0));
        let light = dot(color / max(params.exposure, 1e-6), vec3<f32>(0.2126, 0.7152, 0.0722));
        let away = uv - 0.5;
        let weight = exp(-params.centerWeight * dot(away, away));
        sum += vec2<f32>(log2(max(light, 1e-6)), 1.0) * weight;
    }
    sums[index] = sum;
    workgroupBarrier();
    for (var half = 128u; half > 0u; half >>= 1u) {
        if index < half {
            sums[index] += sums[index + half];
        }
        workgroupBarrier();
    }
    if index != 0u {
        return;
    }

    let mean = sums[0].x / max(sums[0].y, 1e-6);
    let goal = clamp(params.middleGray - mean, params.adaptionMin, params.adaptionMax);
    var ev = goal;
    if params.jumps < 0.5 && state.valid > 0.5 {
        let speed = clamp(select(params.darkAdaptSpeed, params.lightAdaptSpeed, goal < state.ev), 0.0, 1.0);
        ev = mix(state.ev, goal, 1.0 - pow(1.0 - speed, params.seconds * 30.0));
    }
    state = exposureState(ev, goal, mean, 1.0);
}
