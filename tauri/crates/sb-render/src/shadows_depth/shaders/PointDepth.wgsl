// Which points of a view are in front of what is opaque, whose depth has 1 as the nearest and 0 where nothing is

@group(0) @binding(0) var depthMap: texture_depth_2d;
// xy: where it is in the picture, from 0 to 1, z: its depth, w: how many pixels away it is looked for too
@group(0) @binding(1) var<storage, read> points: array<vec4<f32>>;
// 1 if it is visible
@group(0) @binding(2) var<storage, read_write> visible: array<u32>;

fn IsVisibleAt(pixel: vec2<f32>, depth: f32) -> bool {
    let last = vec2<i32>(textureDimensions(depthMap)) - 1;
    return textureLoad(depthMap, clamp(vec2<i32>(pixel), vec2<i32>(0), last), 0) <= depth;
}

@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&points) {
        return;
    }
    let point = points[id.x];
    let pixel = point.xy * vec2<f32>(textureDimensions(depthMap));
    let right = vec2<f32>(point.w, 0.0);
    let down = vec2<f32>(0.0, point.w);
    let is = IsVisibleAt(pixel, point.z) || IsVisibleAt(pixel + right, point.z) || IsVisibleAt(pixel - right, point.z)
        || IsVisibleAt(pixel + down, point.z) || IsVisibleAt(pixel - down, point.z);
    visible[id.x] = u32(is);
}
