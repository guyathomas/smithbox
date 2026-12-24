// Fills the lists of LightClusters.wgsl for one view, with a thread for each cluster. It finds the box in the world around the
// cluster's part of the view, and lists the lights whose range reaches the box and the volumes that overlap it. That is more than what
// lights its pixels, never less. Shaders still test the range and bounds themselves, so the picture is as with whole tables.

#include "LightClusters.wgsl"

struct clusterParams {
    clipToWorld: mat4x4<f32>,
    // The w of the clip space of a point is its dot product with this
    clipW: vec4<f32>,
    eye: vec4<f32>,
    // As sceneparam.lightClusterDepth
    depth: vec4<f32>,
    // The first entry and the number of the map's lights, then of the volumes
    tables: vec4<u32>,
}

@group(0) @binding(0) var<uniform> clusters: clusterParams;
@group(0) @binding(1) var<storage, read_write> clusterdata: array<vec4<u32>>;
@group(1) @binding(0) var<storage, read> tables: array<vec4<f32>>;

const LIGHT_DIRECTIONAL: i32 = 0;
// Rows in an entry of the tables, see SceneLights.wgsl
const MAP_LIGHT_ROWS: u32 = 6u;
const VOLUME_ROWS: u32 = 16u;

// How much larger each box is made. Across the screen it is for the jitter and for rounding at the edge of a tile, along the view
// for the rounding of the slice, as a share of the depth.
const TileMargin: f32 = 0.02;
const DepthMargin: f32 = 0.02;

@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let cluster = id.x;
    if cluster >= LIGHT_CLUSTER_COUNT {
        return;
    }
    let tile = vec2<u32>(cluster % LIGHT_CLUSTERS_X, (cluster / LIGHT_CLUSTERS_X) % LIGHT_CLUSTERS_Y);
    let slice = cluster / (LIGHT_CLUSTERS_X * LIGHT_CLUSTERS_Y);
    let eye = clusters.eye.xyz;

    let grid = vec2<f32>(f32(LIGHT_CLUSTERS_X), f32(LIGHT_CLUSTERS_Y));
    let ndcMin = vec2<f32>(tile) / grid * 2.0 - 1.0 - TileMargin;
    let ndcMax = vec2<f32>(tile + 1u) / grid * 2.0 - 1.0 + TileMargin;

    // The first slice goes back to the eye, the last on to the far depth
    var nearDepth = 0.0;
    if slice > 0u {
        nearDepth = LightClusterSliceDepth(slice, clusters.depth) * (1.0 - DepthMargin);
    }
    var farDepth = clusters.depth.z;
    if slice < LIGHT_CLUSTERS_Z - 1u {
        farDepth = LightClusterSliceDepth(slice + 1u, clusters.depth) * (1.0 + DepthMargin);
    }

    // The corners of the cluster. A point of the screen is a line from the eye, along which the depth grows with the distance.
    var boxMin = vec3<f32>(1e30);
    var boxMax = vec3<f32>(-1e30);
    for (var corner = 0u; corner < 4u; corner++) {
        let ndc = select(ndcMin, ndcMax, vec2<bool>((corner & 1u) != 0u, (corner & 2u) != 0u));
        let point = clusters.clipToWorld * vec4<f32>(ndc, 0.5, 1.0);
        let world = point.xyz / point.w;
        let along = (world - eye) / max(dot(vec4<f32>(world, 1.0), clusters.clipW), 1e-6);
        let a = eye + along * nearDepth;
        let b = eye + along * farDepth;
        boxMin = min(boxMin, min(a, b));
        boxMax = max(boxMax, max(a, b));
    }

    let base = cluster * LIGHT_CLUSTER_STRIDE;

    var lightCount = 0u;
    var row = vec4<u32>(0u);
    for (var i = 0u; i < clusters.tables.y; i++) {
        let entry = (clusters.tables.x + i) * MAP_LIGHT_ROWS;
        let positionRange = tables[entry];
        // One without a range, and a directional one, reach everything
        var reaches = positionRange.w <= 0.0 || i32(tables[entry + 1u].w + 0.5) == LIGHT_DIRECTIONAL;
        if !reaches {
            let away = positionRange.xyz - clamp(positionRange.xyz, boxMin, boxMax);
            reaches = dot(away, away) <= positionRange.w * positionRange.w;
        }
        if !reaches {
            continue;
        }
        if lightCount == LIGHT_CLUSTER_MAX_LIGHTS {
            lightCount = LIGHT_CLUSTER_OVERFLOW;
            break;
        }
        row[(lightCount & 7u) >> 1u] |= (i & 0xFFFFu) << ((lightCount & 1u) * 16u);
        lightCount++;
        if (lightCount & 7u) == 0u {
            clusterdata[base + (lightCount >> 3u)] = row;
            row = vec4<u32>(0u);
        }
    }
    if lightCount != LIGHT_CLUSTER_OVERFLOW && (lightCount & 7u) != 0u {
        clusterdata[base + 1u + (lightCount >> 3u)] = row;
    }

    var volumeCount = 0u;
    row = vec4<u32>(0u);
    let volumeBase = base + LIGHT_CLUSTER_LIGHT_ROWS;
    for (var i = 0u; i < clusters.tables.w; i++) {
        let entry = (clusters.tables.z + i) * VOLUME_ROWS;
        if any(tables[entry].xyz > boxMax) || any(tables[entry + 1u].xyz < boxMin) {
            continue;
        }
        if volumeCount == LIGHT_CLUSTER_MAX_VOLUMES {
            volumeCount = LIGHT_CLUSTER_OVERFLOW;
            break;
        }
        row[(volumeCount & 7u) >> 1u] |= (i & 0xFFFFu) << ((volumeCount & 1u) * 16u);
        volumeCount++;
        if (volumeCount & 7u) == 0u {
            clusterdata[volumeBase + (volumeCount >> 3u)] = row;
            row = vec4<u32>(0u);
        }
    }
    if volumeCount != LIGHT_CLUSTER_OVERFLOW && (volumeCount & 7u) != 0u {
        clusterdata[volumeBase + 1u + (volumeCount >> 3u)] = row;
    }

    clusterdata[base] = vec4<u32>(lightCount, volumeCount, 0u, 0u);
}
