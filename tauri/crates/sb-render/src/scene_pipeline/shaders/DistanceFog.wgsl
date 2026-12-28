#include "FullScreen.wgsl"
#include "SceneParams.wgsl"
#include "ScreenGeometry.wgsl"

struct DistanceFog {
    range: vec4f,
    color: vec4f,
}
@group(0) @binding(1) var<uniform> fog: DistanceFog;
@group(0) @binding(2) var depth: texture_depth_2d;

@fragment fn fs_main(input: FullScreenVertex) -> @location(0) vec4f {
    let stored = textureLoad(depth, vec2i(input.position.xy), 0);
    if stored <= 0.0 { discard; }
    let p = sceneparam.projection;
    let d = screen_depth(stored, vec3f(p[2].z, p[3].z, p[2].w));
    var amount = 0.0;
    if fog.range.w > 0.5 {
        amount = clamp(fog.range.z * (1.0 - exp2(-fog.range.y * (d - fog.range.x))), 0.0, 1.0);
    } else {
        amount = clamp((d - fog.range.x) / max(fog.range.y - fog.range.x, 1e-3), 0.0, 1.0) * fog.range.z;
    }
    return vec4f(fog.color.rgb * amount, 1.0 - amount);
}
