// The box that is drawn over a viewport to select what is in it: a line around its edge, and a fill over both

struct boxParams {
    // The corners in pixels
    min: vec2<f32>,
    max: vec2<f32>,
    line: vec4<f32>,
    fill: vec4<f32>,
    // The picture in pixels, half the width of the line, and nothing
    size: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: boxParams;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let place = mix(params.min - params.size.z, params.max + params.size.z, corner);
    return vec4<f32>(place.x / params.size.x * 2.0 - 1.0, 1.0 - place.y / params.size.y * 2.0, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    // How far inside the box it is
    let inside = min(position.xy - params.min, params.max - position.xy);
    let depth = min(inside.x, inside.y);
    var color = vec4<f32>(0.0);
    if depth < params.size.z {
        color = vec4<f32>(params.line.rgb * params.line.a, params.line.a);
    }
    if depth > 0.0 {
        let fill = vec4<f32>(params.fill.rgb * params.fill.a, params.fill.a);
        color = fill + color * (1.0 - fill.a);
    }
    return color;
}
