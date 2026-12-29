// One workgroup per rectangle. Positive reversed depths maintain their order as unsigned bits.
struct Group {
    rect: vec4u,
    limit: vec4f,
}
@group(0) @binding(0) var depth: texture_depth_2d;
@group(0) @binding(1) var<storage,read> groups: array<Group>;
@group(0) @binding(2) var<storage,read_write> results: array<atomic<u32>>;

@compute @workgroup_size(16,16,1)
fn cs_main(@builtin(workgroup_id) id:vec3u, @builtin(local_invocation_id) cell:vec3u) {
    let g=groups[id.x];
    var best=0.0;
    for(var y=g.rect.y+cell.y; y<g.rect.w; y+=16u) {
        for(var x=g.rect.x+cell.x; x<g.rect.z; x+=16u) {
            let value=textureLoad(depth,vec2u(x,y),0);
            if value>0.0 && value<=g.limit.x {best=max(best,value);}
        }
    }
    if best>0.0 {atomicMax(&results[id.x],bitcast<u32>(best));}
}
