// Lays the fog of the older games over what is opaque, by how far ahead of the camera it is. Where nothing is drawn, the sky stays as it
// is. Blended as scene * a + rgb.

#include "FullScreen.wgsl"
#include "SceneParams.wgsl"
#include "SceneTextures.wgsl"
#include "ScreenSpace.wgsl"

struct distanceFogParams {
    // Linear: x: where it begins, y: where it ends, z: how much of it there is at the end
    // Exponential: x: where it begins, y: the density, z: the most there is, and w is 1
    range: vec4<f32>,
    color: vec4<f32>,
}

@group(1) @binding(0) var<uniform> fog: distanceFogParams;

@fragment fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
    let stored = textureLoad(sceneDepth, vec2<i32>(in.position.xy), 0);
    if stored <= 0.0 {
        discard;
    }
    let projection = sceneparam.projection;
    let depth = ViewDepth(stored, vec4<f32>(projection[2][2], projection[3][2], projection[2][3], 0.0));
    var amount = saturate((depth - fog.range.x) / max(fog.range.y - fog.range.x, 1e-3)) * fog.range.z;
    if fog.range.w > 0.5 {
        // As the shaders of Bloodborne have it
        amount = saturate(fog.range.z * (1.0 - exp2(-fog.range.y * (depth - fog.range.x))));
    }
    return vec4<f32>(fog.color.rgb * amount, 1.0 - amount);
}
