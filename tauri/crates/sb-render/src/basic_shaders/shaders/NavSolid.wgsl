// Navmeshes and navigation volumes, with the edges of their triangles. With SELECTED the edges are orange, with FOCUS it is of
// a map that is out of focus.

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
    @location(6) @interpolate(flat) volumeFlags: u32,
}

@vertex fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<i32>,
    @location(2) color: vec4<f32>,
    // z: VOLUME, and VOLUME_WALL
    @location(3) corner: vec4<u32>,
    @builtin(instance_index) index: u32,
) -> Varyings {
    let instance = idata[index];
    let place = instance.world * vec4<f32>(position, 1.0);
    var out: Varyings;
    out.worldPosition = place.xyz;
    out.normal = (instance.world * vec4<f32>(vec3<f32>(normal.xyz) / 255.0, 0.0)).xyz;
    out.color = color;
    out.toViewer = SceneViewDirection(place.xyz);
    out.corner = vec2<f32>(corner.xy);
    out.entity = instance.materialID.w;
    out.volumeFlags = corner.z;
    // A little nearer, as it lies on the models
    var seen = sceneparam.view * place;
    seen.z -= 0.002;
    out.position = sceneparam.projection * seen;
    return out;
}

const VOLUME: u32 = 1u;
// The sides of its grid, which only close the volume, so that the cut has no gaps at its edges
const VOLUME_WALL: u32 = 2u;

const SLICE_ENABLED: u32 = 1u;
const SLICE_CROSS_SECTION: u32 = 2u;

const CROSS_SECTION_COLOR: vec3<f32> = vec3<f32>(1.0, 0.55, 0.15);

// Whether it is the inside of a volume, seen through its cut
fn IsCrossSection(in: Varyings) -> bool {
    // The faces point out of the volume, so those that point away are seen from inside
    return (in.volumeFlags & VOLUME) != 0u
        && (sceneparam.navVolumeSliceFlags & SLICE_ENABLED) != 0u
        && (sceneparam.navVolumeSliceFlags & SLICE_CROSS_SECTION) != 0u
        && sceneparam.eye.y > sceneparam.navVolumeSliceHeight
        && dot(in.normal, in.toViewer) < 0.0;
}

// Whether it is a part of a volume that isn't shown: above the slice, or a wall. That can't be clicked either.
fn IsHidden(in: Varyings) -> bool {
    if (in.volumeFlags & VOLUME) == 0u {
        return false;
    }
    let isSliced = (sceneparam.navVolumeSliceFlags & SLICE_ENABLED) != 0u;
    return (isSliced && in.worldPosition.y > sceneparam.navVolumeSliceHeight)
        || ((in.volumeFlags & VOLUME_WALL) != 0u && !IsCrossSection(in));
}

@fragment fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
#ifndef FOCUS
    let edge = GridFactor(in.corner, 0.5);
#endif
    if IsClippedByCamera(in.worldPosition) || IsHidden(in) {
        discard;
    }
    let isCrossSection = IsCrossSection(in);
    let facing = clamp(abs(dot(in.toViewer, in.normal)), 0.0, 1.0);
    var color = in.color.rgb * (facing * 0.8 + 0.2);
#ifdef FOCUS
    if FOCUS_OPACITY < OrderedDither(in.position) {
        discard;
    }
    color = FocusGrey(select(color, CROSS_SECTION_COLOR, isCrossSection));
#else
#ifdef SELECTED
    color = mix(vec3<f32>(1.0, 0.5, 0.0), color, edge);
    // Lighter, so that the volume that is selected stands out
    let cut = mix(CROSS_SECTION_COLOR, vec3<f32>(1.0), 0.4);
#else
    color *= mix(0.4, 1.0, edge);
    let cut = CROSS_SECTION_COLOR;
#endif
    color = select(color, cut, isCrossSection);
#endif
    return DisplayColor(vec4<f32>(color, in.color.a * sceneparam.collisionOpacity));
}

// The gaps of a map that is out of focus can still be clicked
@fragment fn fs_pick(in: Varyings) -> @location(0) vec2<u32> {
    if IsClippedByCamera(in.worldPosition) || IsHidden(in) {
        discard;
    }
    return vec2<u32>(in.entity, 0u);
}
