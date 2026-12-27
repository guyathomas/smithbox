// From a pixel back to the scene, for effects over the whole picture

// How far ahead of the camera a depth of the depth buffer is. `parts` are m33, m43 and m34 of the projection.
fn ViewDepth(stored: f32, parts: vec4<f32>) -> f32 {
    // An orthographic projection keeps w at 1
    if abs(parts.z) < 1e-6 {
        return abs((stored - parts.y) / parts.x);
    }
    return abs(parts.y / (stored * parts.z - parts.x));
}

// `uv` is from the top left
fn ToClip(uv: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
}

fn FromClip(clip: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(clip.x * 0.5 + 0.5, 0.5 - clip.y * 0.5);
}

fn WorldPosition(uv: vec2<f32>, stored: f32, clipToWorld: mat4x4<f32>) -> vec3<f32> {
    let world = clipToWorld * vec4<f32>(ToClip(uv), stored, 1.0);
    return world.xyz / world.w;
}

// The normal of a surface as the scene's shaders write it
fn OctahedralDecode(packed: vec2<f32>) -> vec3<f32> {
    var normal = vec3<f32>(packed, 1.0 - abs(packed.x) - abs(packed.y));
    if normal.z < 0.0 {
        let side = select(vec2<f32>(-1.0), vec2<f32>(1.0), normal.xy >= vec2<f32>(0.0));
        normal = vec3<f32>((1.0 - abs(normal.yx)) * side, normal.z);
    }
    return normalize(normal);
}

fn Luminance(color: vec3<f32>) -> f32 {
    return dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
}
