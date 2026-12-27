// The nearest surface for each group of things that are to be put on one. The depth was drawn along the direction they move in, with 1
// as the nearest. A workgroup takes one group: of the depths in its rectangle it finds the largest that isn't over its limit. As the bits of
// positive floats have the order of the floats, the threads can agree on it with integers.

struct snapGroup {
    // The first texel and the one after the last, x and y of each
    texels: vec4<u32>,
    // x: the largest depth that counts, which is that of the middle of the group
    limit: vec4<f32>,
}

@group(0) @binding(0) var depthMap: texture_depth_2d;
@group(0) @binding(1) var<storage, read> snapGroups: array<snapGroup>;
// 0 if there is none
@group(0) @binding(2) var<storage, read_write> found: array<atomic<u32>>;

@compute @workgroup_size(16, 16)
fn cs_main(@builtin(workgroup_id) id: vec3<u32>, @builtin(local_invocation_id) thread: vec3<u32>) {
    let texels = snapGroups[id.x].texels;
    let limit = snapGroups[id.x].limit.x;
    var best = 0.0;
    for (var y = texels.y + thread.y; y < texels.w; y += 16u) {
        for (var x = texels.x + thread.x; x < texels.z; x += 16u) {
            let depth = textureLoad(depthMap, vec2<u32>(x, y), 0);
            if depth <= limit {
                best = max(best, depth);
            }
        }
    }
    if best > 0.0 {
        atomicMax(&found[id.x], bitcast<u32>(best));
    }
}
