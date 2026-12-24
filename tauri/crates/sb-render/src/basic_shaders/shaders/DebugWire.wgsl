// Markers of the editor, as lines or as surfaces, in one colour.

#include "SceneParams.wgsl"
#include "InstanceData.wgsl"
#include "SceneOutput.wgsl"
#include "DebugMaterial.wgsl"

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) material: u32,
    @location(1) @interpolate(flat) entity: u32,
}

@vertex fn vs_main(@location(0) position: vec3<f32>, @builtin(instance_index) index: u32) -> Varyings {
    let instance = idata[index];
    let place = sceneparam.projection * sceneparam.view * instance.world * vec4<f32>(position, 1.0);
    return Varyings(place, instance.materialID.x, instance.materialID.w);
}

@fragment fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    return DisplayColor(unpack4x8unorm(debugMaterials[in.material].color));
}

// As far as PICKING_REACH, as lines are hard to hit
@fragment fn fs_pick(in: Varyings) -> @location(0) vec2<u32> {
    return vec2<u32>(in.entity, 4u);
}
