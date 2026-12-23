// The vertex stage of passes that cover the whole target: one triangle, drawn with draw(0..3, 0..1) and no vertex buffer.

struct FullScreenVertex {
    @builtin(position) position: vec4<f32>,
    // 0 to 1 from the top left, as textures are read
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_full_screen(@builtin(vertex_index) index: u32) -> FullScreenVertex {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return FullScreenVertex(vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}
