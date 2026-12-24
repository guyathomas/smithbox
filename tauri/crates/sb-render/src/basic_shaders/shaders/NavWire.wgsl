// The lines of navmeshes, such as the graph of their costs. They can't be clicked. With FOCUS they are of a map that is out
// of focus.

#include "SceneParams.wgsl"
#include "InstanceData.wgsl"
#include "SceneOutput.wgsl"

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @builtin(instance_index) index: u32,
) -> Varyings {
    // A little nearer than the navmesh that they lie on
    var seen = sceneparam.view * idata[index].world * vec4<f32>(position, 1.0);
    seen.z -= 0.003;
    return Varyings(sceneparam.projection * seen, color);
}

@fragment fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
#ifdef FOCUS
    if FOCUS_OPACITY < OrderedDither(in.position) {
        discard;
    }
    return DisplayColor(vec4<f32>(FocusGrey(in.color.rgb), 0.5));
#else
    return DisplayColor(vec4<f32>(in.color.rgb * 0.5, 0.5));
#endif
}
