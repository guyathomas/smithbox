// The camera has +Y up. Texture coordinates in the viewport are measured from the top left.
// The host writes row vectors as columns of a WGSL matrix.
fn screen_ndc(uv: vec2f) -> vec2f {
    return vec2f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
}

fn screen_uv(ndc: vec2f) -> vec2f {
    return vec2f(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
}

fn screen_normal(encoded: vec2f) -> vec3f {
    var n = vec3f(encoded, 1.0 - abs(encoded.x) - abs(encoded.y));
    if n.z < 0.0 {
        let xy = (vec2f(1.0) - abs(n.yx)) * select(vec2f(-1.0), vec2f(1.0), n.xy >= vec2f(0.0));
        n = vec3f(xy, n.z);
    }
    return normalize(n);
}

fn screen_depth(stored: f32, projection: vec3f) -> f32 {
    if abs(projection.z) < 1e-6 {
        return abs((stored - projection.y) / projection.x);
    }
    return abs(projection.y / (stored * projection.z - projection.x));
}

fn read_depth(depth: texture_depth_2d, pixel: vec2i) -> f32 {
    return textureLoad(depth, clamp(pixel, vec2i(0), vec2i(textureDimensions(depth)) - 1), 0);
}
