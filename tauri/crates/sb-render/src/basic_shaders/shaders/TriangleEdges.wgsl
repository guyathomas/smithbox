// The edges of the triangles of collision and navmeshes, whose vertices say which corner they are.

// 0 on an edge and 1 away from it, `width` pixels wide
fn GridFactor(corner: vec2<f32>, width: f32) -> f32 {
    let edges = vec3<f32>(corner, 1.0 - corner.x - corner.y);
    let pixel = fwidth(edges);
    let away = smoothstep(pixel * (width - 0.5), pixel * (width + 0.5), edges);
    return min(min(away.x, away.y), away.z);
}
