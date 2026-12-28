// AutoExposure.comp. Each of 256 threads integrates a 4 by 4 patch of the screen.
struct ExposureParams {
    exposure: vec4f, // middle gray in stops, limits and center weight
    adapt: vec4f, // elapsed seconds, speeds, map exposure
    control: vec4f, // jump to target
}
@group(0) @binding(0) var<uniform> params: ExposureParams;
@group(0) @binding(1) var scene: texture_2d<f32>;
@group(0) @binding(2) var lightSampler: sampler;
@group(0) @binding(3) var<storage, read_write> meter: vec4f;
var<workgroup> samples: array<vec2f, 256>;

@compute @workgroup_size(16, 16, 1)
fn cs_main(@builtin(local_invocation_id) id: vec3u, @builtin(local_invocation_index) index: u32) {
    var sum = vec2f(0);
    for (var y = 0u; y < 4u; y++) {
        for (var x = 0u; x < 4u; x++) {
            let cell = id.xy * 4u + vec2u(x, y);
            let uv = (vec2f(cell) + 0.5) / 64.0;
            let light = max(textureSampleLevel(scene, lightSampler, uv, 0.0).rgb, vec3f(0)) / max(params.adapt.w, 1e-6);
            let luminance = max(dot(light, vec3f(0.2126, 0.7152, 0.0722)), 1e-6);
            let center = uv - 0.5;
            let weight = exp(-params.exposure.w * dot(center, center));
            sum += vec2f(log2(luminance), 1.0) * weight;
        }
    }
    samples[index] = sum;
    workgroupBarrier();
    for (var stride = 128u; stride > 0u; stride = stride >> 1u) {
        if index < stride {
            samples[index] += samples[index + stride];
        }
        workgroupBarrier();
    }
    if index == 0u {
        let meanLog = samples[0].x / max(samples[0].y, 1e-6);
        let desired = clamp(params.exposure.x - meanLog, params.exposure.y, params.exposure.z);
        var ev = desired;
        if params.control.x < 0.5 && meter.w > 0.5 {
            let speed = clamp(select(params.adapt.z, params.adapt.y, desired < meter.x), 0.0, 1.0);
            let rate = 1.0 - pow(1.0 - speed, params.adapt.x * 30.0);
            ev = mix(meter.x, desired, rate);
        }
        meter = vec4f(ev, desired, meanLog, 1.0);
    }
}
