// The lines of the wireframe view, for shaders with WIREFRAME. Include it after SceneParams.wgsl. Each fragment needs its
// distances to the edges of its triangle, from 1 at the opposite corner to 0: @builtin(barycentric_no_perspective), or where
// the card doesn't have that, with WIREFRAME_CORNERS, TriangleCorner(vertex) of each corner with @interpolate(linear).

// For a mesh whose triangles share no vertices, and whose first one is a multiple of 3
fn TriangleCorner(vertex: u32) -> vec3<f32> {
    return vec3<f32>(vec3<u32>(vertex % 3u) == vec3<u32>(0u, 1u, 2u));
}

// How much of the pixel the lines cover. Each triangle draws its half of a line along its edges, so the two at an edge make
// one of the full width, in pixels at any distance, with a pixel of fade on either side.
fn WireframeCoverage(edges: vec3<f32>) -> f32 {
    let pixels = edges / max(fwidth(edges), vec3<f32>(1e-6));
    let nearest = min(pixels.x, min(pixels.y, pixels.z));
    return clamp(sceneparam.wireframeParams.x * 0.5 + 0.5 - nearest, 0.0, 1.0);
}

// Whether only the lines are drawn
fn WireframeOnly() -> bool {
    return sceneparam.wireframeParams.y > 0.5;
}

// Whether a pixel is drawn. Lines alone aren't blended, so they have those that they cover most.
fn WireframeKeeps(coverage: f32) -> bool {
    return !WireframeOnly() || coverage >= 0.5;
}

fn WireframeOver(surface: vec3<f32>, line: vec3<f32>, coverage: f32) -> vec3<f32> {
    return select(mix(surface, line, coverage * sceneparam.wireframeColor.a), line, WireframeOnly());
}
