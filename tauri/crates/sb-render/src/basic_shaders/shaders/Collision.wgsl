// Map collision, coloured by its type. With SELECTED its edges are orange, with FOCUS it is of a map that is out of focus.

#include "SceneParams.wgsl"
#include "InstanceData.wgsl"
#include "SceneOutput.wgsl"
#include "TriangleEdges.wgsl"

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) worldPosition: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) toViewer: vec3<f32>,
    @location(4) corner: vec2<f32>,
    @location(5) @interpolate(flat) entity: u32,
}

@vertex fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<i32>,
    @location(2) color: vec4<f32>,
    @location(3) corner: vec4<u32>,
    @builtin(instance_index) index: u32,
) -> Varyings {
    let instance = idata[index];
    let place = instance.world * vec4<f32>(position, 1.0);
    var out: Varyings;
    out.worldPosition = place.xyz;
    out.normal = (instance.world * vec4<f32>(vec3<f32>(normal.xyz) / 255.0, 0.0)).xyz;
    // The colour of a part's hit filter, if there is one, is in place of the colour of its type
    out.color = color;
    if any(instance.lighting.zw != vec2<u32>(0u)) {
        out.color = vec4<f32>(unpack2x16float(instance.lighting.z), unpack2x16float(instance.lighting.w));
    }
    out.toViewer = SceneViewDirection(place.xyz);
    out.corner = vec2<f32>(corner.xy);
    out.entity = instance.materialID.w;
    // A little nearer, as it lies on the models
    var seen = sceneparam.view * place;
#ifdef SELECTED
    seen.z -= 0.003;
#else
    seen.z -= 0.001;
#endif
    out.position = sceneparam.projection * seen;
    return out;
}

@fragment fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
#ifdef SELECTED
    let edge = GridFactor(in.corner, 0.5);
#endif
    if IsClippedByCamera(in.worldPosition) {
        discard;
    }
    let facing = clamp(abs(dot(in.toViewer, in.normal)), 0.0, 1.0);
    var color = in.color.rgb * (facing * 0.8 + 0.2);
#ifdef SELECTED
    color = mix(vec3<f32>(1.0, 0.5, 0.0), color, edge);
#endif
#ifdef FOCUS
    if FOCUS_OPACITY < OrderedDither(in.position) {
        discard;
    }
    color = FocusGrey(color);
#endif
    return DisplayColor(vec4<f32>(color, in.color.a * sceneparam.collisionOpacity));
}

// The gaps of a map that is out of focus can still be clicked
@fragment fn fs_pick(in: Varyings) -> @location(0) vec2<u32> {
    if IsClippedByCamera(in.worldPosition) {
        discard;
    }
    return vec2<u32>(in.entity, 0u);
}
