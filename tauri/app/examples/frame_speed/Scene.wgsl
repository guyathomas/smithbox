// Many lit stones on a plain, each with its own place, size and colour

struct Camera {
    view: mat4x4<f32>,
    projection: mat4x4<f32>,
}

struct Stone {
    place: vec4<f32>, // The size in w
    color: vec4<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<storage, read> stones: array<Stone>;

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) local: vec3<f32>,
    @location(2) color: vec3<f32>,
}

@vertex
fn vs_main(@builtin(instance_index) index: u32, @location(0) at: vec3<f32>, @location(1) normal: vec3<f32>) -> Varyings {
    let stone = stones[index];
    var out: Varyings;
    out.position = camera.projection * camera.view * vec4<f32>(at * stone.place.w + stone.place.xyz, 1.0);
    out.normal = normal;
    out.local = at;
    out.color = stone.color.rgb;
    return out;
}

@fragment
fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    let light = max(dot(normalize(in.normal), normalize(vec3<f32>(0.4, 0.8, 0.3))), 0.0) * 0.8 + 0.2;
    // Fine lines, which show a picture that is blurred or shifted
    let lines = fract(in.local * 6.0);
    let line = select(1.0, 0.6, min(min(lines.x, lines.y), lines.z) < 0.08);
    return vec4<f32>(sqrt(in.color * light * line), 1.0);
}
