// A region icon remains visible when any of the five samples is in front of the opaque scene.
struct Icons {
    count: vec4u,
    points: array<vec4f>,
}
@group(0) @binding(0) var depth: texture_depth_2d;
@group(0) @binding(1) var<storage,read> icons: Icons;
@group(0) @binding(2) var<storage,read_write> results: array<u32>;

fn openAt(size: vec2i, pixel: vec2f, z:f32) -> bool {
    let at=clamp(vec2i(pixel),vec2i(0),size-1);
    return textureLoad(depth,at,0)<=z;
}

@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3u) {
    let index=id.x;
    if index>=icons.count.x {return;}
    let p=icons.points[index];
    let size=vec2i(textureDimensions(depth));
    let center=p.xy*vec2f(size);
    let x=vec2f(p.w,0);
    let y=vec2f(0,p.w);
    let visible=openAt(size,center,p.z) ||
        openAt(size,center+x,p.z) || openAt(size,center-x,p.z) ||
        openAt(size,center+y,p.z) || openAt(size,center-y,p.z);
    results[index]=select(0u,1u,visible);
}
