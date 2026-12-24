// From the light of the scene to the colours on the screen: what later passes left to add, and then the square root. It is what
// Editor mode shows. renderer-post-tonemap adds the exposure, the curves and the grading of Game mode.

#include "FullScreen.wgsl"

struct toneMapParams {
    // x and y: scale what is added, 0 without anything
    additions: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: toneMapParams;
@group(0) @binding(1) var scene: texture_2d<f32>;
@group(0) @binding(2) var additionA: texture_2d<f32>;
@group(0) @binding(3) var additionB: texture_2d<f32>;
@group(0) @binding(4) var additionSampler: sampler;

fn Addition(texture: texture_2d<f32>, uv: vec2<f32>, scale: f32) -> vec3<f32> {
    return max(textureSampleLevel(texture, additionSampler, uv, 0.0).rgb, vec3<f32>(0.0)) * scale;
}

@fragment
fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
    var color = max(textureLoad(scene, vec2<i32>(in.position.xy), 0).rgb, vec3<f32>(0.0));
    if params.additions.x > 0.0 {
        color += Addition(additionA, in.uv, params.additions.x);
    }
    if params.additions.y > 0.0 {
        color += Addition(additionB, in.uv, params.additions.y);
    }
    return vec4<f32>(sqrt(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
}
