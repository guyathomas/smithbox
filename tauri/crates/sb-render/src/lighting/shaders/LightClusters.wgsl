// The view in clusters. Each lists the map's lights and light volumes that may reach it, so that a pixel only goes through those
// and not through all. LightClusterBuild.wgsl makes the lists in each frame, and SceneLights.wgsl reads them.
//
// They are LIGHT_CLUSTERS_X by Y tiles across the screen, in Z slices of depth that grow by the same factor from the near depth on.
// The first slice also has all that is nearer, the last all that is farther. A cluster is LIGHT_CLUSTER_STRIDE rows: a header
// (x: how many lights, y: how many volumes, either of them LIGHT_CLUSTER_OVERFLOW if there were more than fit), then the numbers of the
// lights and those of the volumes, eight of 16 bits in a row, in the order of the tables. They count from the start of the tables.
//
// clusters.rs has the same numbers. A test compares them.

const LIGHT_CLUSTERS_X: u32 = 16u;
const LIGHT_CLUSTERS_Y: u32 = 9u;
const LIGHT_CLUSTERS_Z: u32 = 24u;
const LIGHT_CLUSTER_COUNT: u32 = LIGHT_CLUSTERS_X * LIGHT_CLUSTERS_Y * LIGHT_CLUSTERS_Z;

const LIGHT_CLUSTER_MAX_LIGHTS: u32 = 128u;
const LIGHT_CLUSTER_MAX_VOLUMES: u32 = 32u;
const LIGHT_CLUSTER_LIGHT_ROWS: u32 = LIGHT_CLUSTER_MAX_LIGHTS / 8u;
const LIGHT_CLUSTER_VOLUME_ROWS: u32 = LIGHT_CLUSTER_MAX_VOLUMES / 8u;
const LIGHT_CLUSTER_STRIDE: u32 = 1u + LIGHT_CLUSTER_LIGHT_ROWS + LIGHT_CLUSTER_VOLUME_ROWS;

// In place of a count: the whole table has to be gone through
const LIGHT_CLUSTER_OVERFLOW: u32 = 0xFFFFFFFFu;

// In place of a cluster: the point is outside of the view
const LIGHT_CLUSTER_NONE: u32 = 0xFFFFFFFFu;

// The slice at a depth. depthParams is sceneparam.lightClusterDepth.
fn LightClusterSlice(viewDepth: f32, depthParams: vec4<f32>) -> u32 {
    let slice = floor(log2(max(viewDepth, depthParams.x) / depthParams.x) * depthParams.y);
    return u32(clamp(slice, 0.0, f32(LIGHT_CLUSTERS_Z - 1u)));
}

// The depth at which a slice begins
fn LightClusterSliceDepth(slice: u32, depthParams: vec4<f32>) -> f32 {
    return depthParams.x * exp2(f32(slice) / depthParams.y);
}

// The cluster of a point of the world, or LIGHT_CLUSTER_NONE. The w of the clip space is the depth, whichever way the view looks.
fn LightClusterOf(projection: mat4x4<f32>, view: mat4x4<f32>, depthParams: vec4<f32>, P: vec3<f32>) -> u32 {
    let clip = projection * (view * vec4<f32>(P, 1.0));
    if clip.w <= 0.0 {
        return LIGHT_CLUSTER_NONE;
    }
    let ndc = clip.xy / clip.w;
    if any(abs(ndc) > vec2<f32>(1.0)) {
        return LIGHT_CLUSTER_NONE;
    }
    let grid = vec2<f32>(f32(LIGHT_CLUSTERS_X), f32(LIGHT_CLUSTERS_Y));
    let tile = vec2<u32>(clamp(floor((ndc * 0.5 + 0.5) * grid), vec2<f32>(0.0), grid - 1.0));
    return (LightClusterSlice(clip.w, depthParams) * LIGHT_CLUSTERS_Y + tile.y) * LIGHT_CLUSTERS_X + tile.x;
}

// One of the eight numbers in a row
fn LightClusterUnpack(row: vec4<u32>, i: u32) -> u32 {
    let word = row[(i >> 1u) & 3u];
    return select(word >> 16u, word & 0xFFFFu, (i & 1u) == 0u);
}
