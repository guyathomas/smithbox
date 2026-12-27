// Lays the fog of the volume over what is opaque. Where nothing is drawn, all of the fog is in front. Blended as scene * a + rgb.

#include "FullScreen.wgsl"
#include "ScreenSpace.wgsl"
#include "FogInFront.wgsl"

@group(1) @binding(0) var linearSampler: sampler;

@fragment fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
    var depth = max(sceneparam.fogRange.x, sceneparam.fogRange.y);
    let stored = textureLoad(sceneDepth, vec2<i32>(in.position.xy), 0);
    if stored > 0.0 {
        let projection = sceneparam.projection;
        depth = min(depth, ViewDepth(stored, vec4<f32>(projection[2][2], projection[3][2], projection[2][3], 0.0)));
    }
    let clip = ToClip(in.position.xy / sceneparam.fogRange.zw);
    return FogInFront(sceneparam.eye.xyz + FogRay(clip) * depth, in.position.xy);
}
