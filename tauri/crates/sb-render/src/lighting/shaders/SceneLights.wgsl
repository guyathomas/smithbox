// The light of a map, for shaders: its lights, light volumes and lightmaps, which are in tables among the materials, and the clusters
// of the view that say which of them reach a point.
//
// To go through the lights at P:
//
//     let list = MapLightsAt(P);
//     for (var i = 0u; i < list.count; i++) {
//         let light = MapLightEntry(MapLightInList(list, i));
//
// and the same with LightVolumesAt, LightVolumeInList and LightVolumeEntry. The lists have more than what reaches the point, so test
// the range and the bounds.

#include "SceneParams.wgsl"
#include "LightClusters.wgsl"
#include "Materials.wgsl"

// See LightClusters.wgsl. Without clusters (sceneparam.lightClustersBuilt) it is an empty row.
@group(0) @binding(7) var<storage, read> lightClusters: array<vec4<u32>>;

// tables.rs has the same structs, and says what is in them. A test compares them.
struct mapLight {
    light: sceneLight,
    // rgb: the colour of the highlights, a: their intensity
    specular: vec4<f32>,
    // Of a cone that isn't round, xyz: its horizontal axis, w: the tangent of its horizontal outer angle. Else 0.
    shape: vec4<f32>,
}

struct lightVolume {
    boundsMin: vec4<f32>,
    boundsMax: vec4<f32>,
    worldToLocal: mat4x4<f32>,
    extentsFade: vec4<f32>,
    voxelCountsScale: vec4<f32>,
    // The numbers of the textures X, Y, Z and W in the table of volume textures
    bake0: vec4<u32>,
    bake1: vec4<u32>,
    shLuminance0: vec4<f32>,
    shLuminance1: vec4<f32>,
    info: vec4<f32>,
    params: vec4<f32>,
}

struct lightmapData {
    colorTexture: u32,
    directionTexture: u32,
    uvScaleOffset: vec4<f32>,
    hdrScale: vec4<f32>,
}

const MAP_LIGHT_ROWS: u32 = 6u;
const LIGHT_VOLUME_ROWS: u32 = 16u;
const LIGHTMAP_ROWS: u32 = 3u;

fn TableRow(row: u32) -> vec4<f32> {
    return bitcast<vec4<f32>>(materials[row]);
}

// `i` counts from the start of the table
fn MapLightEntry(i: u32) -> mapLight {
    let row = (sceneparam.mapLightStart + i) * MAP_LIGHT_ROWS;
    let light = sceneLight(TableRow(row), TableRow(row + 1u), TableRow(row + 2u), TableRow(row + 3u));
    return mapLight(light, TableRow(row + 4u), TableRow(row + 5u));
}

fn LightVolumeEntry(i: u32) -> lightVolume {
    let row = (sceneparam.irradianceVolumeStart + i) * LIGHT_VOLUME_ROWS;
    return lightVolume(
        TableRow(row),
        TableRow(row + 1u),
        mat4x4<f32>(TableRow(row + 2u), TableRow(row + 3u), TableRow(row + 4u), TableRow(row + 5u)),
        TableRow(row + 6u),
        TableRow(row + 7u),
        materials[row + 8u],
        materials[row + 9u],
        TableRow(row + 10u),
        TableRow(row + 11u),
        TableRow(row + 12u),
        TableRow(row + 13u),
    );
}

// Whether a light may reach a point, from its first two rows. Most are far away from any given one.
fn MapLightReaches(i: u32, P: vec3<f32>) -> bool {
    let row = (sceneparam.mapLightStart + i) * MAP_LIGHT_ROWS;
    let sphere = TableRow(row);
    let toLight = sphere.xyz - P;
    if sphere.w <= 0.0 || dot(toLight, toLight) <= sphere.w * sphere.w {
        return true;
    }
    return TableRow(row + 1u).w < 0.5;
}

// Whether a point is in the bounds of a volume, from its first two rows
fn LightVolumeHolds(i: u32, P: vec3<f32>) -> bool {
    let row = (sceneparam.irradianceVolumeStart + i) * LIGHT_VOLUME_ROWS;
    return all(P >= TableRow(row).xyz) && all(P <= TableRow(row + 1u).xyz);
}

// Entry 0 has what the map says of all its lightmaps, see LightmapGlobals in tables.rs
fn LightmapEntry(i: u32) -> lightmapData {
    let row = (sceneparam.lightmapStart + i) * LIGHTMAP_ROWS;
    let textures = materials[row];
    return lightmapData(textures.x, textures.y, TableRow(row + 1u), TableRow(row + 2u));
}

// Entries of a table that may reach a point
struct lightList {
    count: u32,
    // The row of the cluster's first number, or LIGHT_CLUSTER_NONE if the list is the whole table
    row: u32,
}

fn MapLightsAt(P: vec3<f32>) -> lightList {
    return ListAt(P, 0u, sceneparam.mapLightCount, 1u);
}

fn MapLightInList(list: lightList, i: u32) -> u32 {
    return InList(list, i);
}

fn LightVolumesAt(P: vec3<f32>) -> lightList {
    return ListAt(P, 1u, sceneparam.irradianceVolumeCount, 1u + LIGHT_CLUSTER_LIGHT_ROWS);
}

fn LightVolumeInList(list: lightList, i: u32) -> u32 {
    return InList(list, i);
}

// `kind` is the place of the count in the header, and `rows` where the numbers are after it
fn ListAt(P: vec3<f32>, kind: u32, all: u32, rows: u32) -> lightList {
    if all == 0u || sceneparam.lightClustersBuilt == 0u {
        return lightList(all, LIGHT_CLUSTER_NONE);
    }
    let cluster = LightClusterOf(sceneparam.projection, sceneparam.view, sceneparam.lightClusterDepth, P);
    if cluster == LIGHT_CLUSTER_NONE {
        return lightList(all, LIGHT_CLUSTER_NONE);
    }
    let base = cluster * LIGHT_CLUSTER_STRIDE;
    let count = lightClusters[base][kind];
    if count == LIGHT_CLUSTER_OVERFLOW {
        return lightList(all, LIGHT_CLUSTER_NONE);
    }
    return lightList(count, base + rows);
}

fn InList(list: lightList, i: u32) -> u32 {
    if list.row == LIGHT_CLUSTER_NONE {
        return i;
    }
    return LightClusterUnpack(lightClusters[list.row + (i >> 3u)], i & 7u);
}

// How much of a spot light reaches a point, which is `toPoint` away from it. A round cone fades from its inner to its outer angle.
// One that is wider one way than the other is an ellipse: what is across the axis is divided by the tangent of each way's outer angle,
// so that the edge is at 1 all around, and it fades from the inner angle's share of that.
fn MapSpotCone(light: mapLight, toPoint: vec3<f32>) -> f32 {
    let axis = normalize(light.light.directionType.xyz);
    if light.shape.w <= 0.0 {
        return smoothstep(light.light.spot.y, light.light.spot.x, dot(normalize(toPoint), axis));
    }
    let along = dot(toPoint, axis);
    if along <= 0.0 {
        return 0.0;
    }
    let cosOuter = max(light.light.spot.y, 1e-3);
    let cosInner = max(light.light.spot.x, 1e-3);
    let tanVertical = max(sqrt(max(1.0 - cosOuter * cosOuter, 0.0)) / cosOuter, 1e-4);
    let tanInner = sqrt(max(1.0 - cosInner * cosInner, 0.0)) / cosInner;
    let horizontal = light.shape.xyz;
    let vertical = cross(axis, horizontal);
    let across = vec2<f32>(dot(toPoint, horizontal) / light.shape.w, dot(toPoint, vertical) / tanVertical) / along;
    return 1.0 - smoothstep(min(tanInner / tanVertical, 0.999), 1.0, length(across));
}
