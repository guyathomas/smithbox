// A slice stores the light scattered towards the eye and the fraction of the scene still visible.
#include "FullScreen.wgsl"
#include "SceneParams.wgsl"
#include "ScreenGeometry.wgsl"
#include "FogParams.wgsl"
@group(0) @binding(2) var depth: texture_depth_2d;
@group(0) @binding(3) var volume: texture_3d<f32>;
@group(0) @binding(4) var linear: sampler;

fn from_volume(uv: vec2f, distance_to_eye: f32) -> vec4f {
    let s = log(max(distance_to_eye, fog.range.x) / fog.range.x) / fog.range.z * fog.volume.z;
    let index = clamp(s - 1.0, 0.0, fog.volume.z - 1.0);
    let value = textureSampleLevel(volume, linear, vec3f(uv, (index + 0.5) / fog.volume.z), 0.0);
    return mix(vec4f(0,0,0,1), value, clamp(s, 0.0, 1.0));
}

fn march_far(ndc: vec2f, near: f32, far: f32, initial: vec4f) -> vec4f {
    let ray = ray_at(ndc);
    let step_depth = (far - near) / 8.0;
    var accumulated = initial;
    for (var i = 0u; i < 8u; i++) {
        let d = near + (f32(i) + 0.5) * step_depth;
        let y = ray.origin.y + ray.per_depth.y * d;
        let light = fog.sky.rgb * height_attenuation(y, fog.sky.w)
            + ray.sun_color * height_attenuation(y, fog.direct.w);
        accumulated = integrate(accumulated, density_at(y), light, step_depth * ray.scale);
    }
    return accumulated;
}

@fragment fn fs_main(input: FullScreenVertex) -> @location(0) vec4f {
    let far = fog.range.y;
    var d = select(far, max(far, fog.range.w), fog.flags.y > 0.5);
    let stored = textureLoad(depth, vec2i(input.position.xy), 0);
    if stored > 0.0 {
        let p = sceneparam.projection;
        d = min(d, screen_depth(stored, vec3f(p[2].z, p[3].z, p[2].w)));
    }
    let value = from_volume(input.uv, min(d, far));
    if d > far { return march_far(screen_ndc(input.uv), far, d, value); }
    return value;
}
