// Models without textures, coloured by their normals. With SELECTED they have the look of the selection, with FOCUS they are of
// a map that is out of focus. WIREFRAME is for the wireframe view, with WIREFRAME_CORNERS on some cards (Wireframe.wgsl).
//
// vs_outline and fs_outline draw the outline of any selected model: its back faces, a little larger.

#include "SceneParams.wgsl"
#include "InstanceData.wgsl"
#include "SceneOutput.wgsl"
#include "Skinning.wgsl"
#ifdef WIREFRAME
#include "Wireframe.wgsl"
#endif

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) worldPosition: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) entity: u32,
#ifdef WIREFRAME_CORNERS
    @location(3) @interpolate(linear) edges: vec3<f32>,
#endif
}

struct Placed {
    world: vec4<f32>,
    normal: vec3<f32>,
}

fn Place(instance: instanceData, position: vec3<f32>, normal: vec4<i32>, vertex: u32) -> Placed {
    let skin = instance.materialID.z;
    let animated = instance.world * GetBoneMatrix(instance.materialID.y, skin, vertex, normal.w);
    // Static meshes have the bones in their vertices, but their normals are those of the mesh
    var toWorld = instance.world;
    if skin != 0u {
        toWorld = animated;
    }
    return Placed(animated * vec4<f32>(position, 1.0), normalize(Rotation(toWorld) * vec3<f32>(normal.xyz)));
}

@vertex fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<i32>,
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) index: u32,
) -> Varyings {
    let instance = idata[index];
    let placed = Place(instance, position, normal, vertex);
    let color = (placed.normal + sceneparam.simpleFlverBrightness) * sceneparam.simpleFlverSaturation;
    let onScreen = sceneparam.projection * sceneparam.view * placed.world;
    var out: Varyings;
    out.position = onScreen;
    out.worldPosition = placed.world.xyz;
    out.color = vec4<f32>(color, 1.0);
    out.entity = instance.materialID.w;
#ifdef WIREFRAME_CORNERS
    out.edges = TriangleCorner(vertex);
#endif
    return out;
}

@fragment fn fs_main(
    in: Varyings,
#ifdef WIREFRAME
#ifndef WIREFRAME_CORNERS
    @builtin(barycentric_no_perspective) edges: vec3<f32>,
#endif
#endif
) -> @location(0) vec4<f32> {
#ifdef WIREFRAME
#ifdef WIREFRAME_CORNERS
    let edges = in.edges;
#endif
    let coverage = WireframeCoverage(edges);
    if !WireframeKeeps(coverage) {
        discard;
    }
#endif
    if IsClippedByCamera(in.worldPosition) {
        discard;
    }
    var color = in.color;
#ifdef SELECTED
    if sceneparam.EnableDithering == 1u && sceneparam.ditherOpacity < OrderedDither(in.position) {
        discard;
    }
    if sceneparam.EnableTinting == 1u {
        color = mix(color, sceneparam.selectionColor, 0.5);
    }
#endif
#ifdef FOCUS
    var isDithered = true;
#ifdef WIREFRAME
    // Lines alone stay whole
    isDithered = !WireframeOnly();
#endif
    if isDithered && FOCUS_OPACITY < OrderedDither(in.position) {
        discard;
    }
    color = vec4<f32>(FocusGrey(color.rgb), color.a);
#endif
#ifdef WIREFRAME
    var line = sceneparam.wireframeColor.rgb;
#ifdef SELECTED
    // So that the selection shows without its outline
    line = sceneparam.selectionColor.rgb;
#endif
#ifdef FOCUS
    line = FocusGrey(line);
#endif
    color = vec4<f32>(WireframeOver(color.rgb, line, coverage), color.a);
#endif
    return DisplayColor(color);
}

// The gaps of what is dithered can still be clicked
@fragment fn fs_pick(in: Varyings) -> @location(0) vec2<u32> {
    if IsClippedByCamera(in.worldPosition) {
        discard;
    }
    return vec2<u32>(in.entity, 0u);
}

@vertex fn vs_outline(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<i32>,
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) index: u32,
) -> Varyings {
    let instance = idata[index];
    let placed = Place(instance, position, normal, vertex);
    let onScreen = sceneparam.projection * sceneparam.view * placed.world;
    // As wide at any distance
    let outwards = Rotation(sceneparam.projection) * Rotation(sceneparam.view) * placed.normal * onScreen.w * 0.005;
    var out: Varyings;
    out.position = onScreen + vec4<f32>(outwards, 0.0);
    out.worldPosition = placed.world.xyz;
    return out;
}

@fragment fn fs_outline(in: Varyings) -> @location(0) vec4<f32> {
    if IsClippedByCamera(in.worldPosition) {
        discard;
    }
    return DisplayColor(sceneparam.outlineColor);
}
