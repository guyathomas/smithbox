// Shared extinction and lighting for the logarithmic volume and the analytical tail.
struct FogParams {
    clip_to_world: mat4x4f,
    volume: vec4f,
    range: vec4f,
    density: vec4f,
    extinction: vec4f,
    sky: vec4f,
    direct: vec4f,
    opposite: vec4f,
    start: vec4f,
    sun: vec4f,
    flags: vec4f,
}
@group(0) @binding(1) var<uniform> fog: FogParams;

fn unproject(ndc: vec2f, depth: f32) -> vec3f {
    let world = fog.clip_to_world * vec4f(ndc, depth, 1.0);
    return world.xyz / world.w;
}

fn density_at(y: f32) -> f32 {
    let z = clamp(fog.density.z * (y - fog.density.w), -80.0, 80.0);
    let height = select(2.0 - exp(z), exp(-z), z >= 0.0);
    return max(fog.density.x + fog.density.y * height, 0.0);
}

fn phase(cos_angle: f32, g: f32) -> f32 {
    let gg = g * g;
    let peak = (1.0 - gg) / pow(max(1.0 - g, 1e-3), 3.0);
    return (1.0 - gg) / pow(max(1.0 + gg - 2.0 * g * cos_angle, 1e-6), 1.5) / peak;
}

fn height_attenuation(y: f32, amount: f32) -> f32 {
    return exp(-max(amount, 0.0) * max(y - fog.density.w, 0.0));
}

struct Ray {
    origin: vec3f,
    per_depth: vec3f,
    scale: f32,
    sun_color: vec3f,
}

fn ray_at(ndc: vec2f) -> Ray {
    let a = unproject(ndc, 1.0);
    let b = unproject(ndc, 0.5);
    let depth_a = abs((sceneparam.view * vec4f(a, 1)).z);
    let depth_b = abs((sceneparam.view * vec4f(b, 1)).z);
    let per_depth = (b - a) / max(abs(depth_b - depth_a), 1e-6) * sign(depth_b - depth_a);
    let scale = length(per_depth);
    let direction = per_depth / max(scale, 1e-6);
    var travel = vec3f(0,-1,0);
    if dot(fog.sun.xyz, fog.sun.xyz) > 1e-10 { travel = normalize(fog.sun.xyz); }
    let color = mix(fog.opposite.rgb, fog.direct.rgb, phase(dot(direction, -travel), fog.opposite.w));
    return Ray(a - per_depth * depth_a, per_depth, scale, color);
}

fn integrate(accumulated: vec4f, density: f32, light: vec3f, distance_along_ray: f32) -> vec4f {
    let extinction = density * (1.0 + fog.extinction.x);
    let transmission = exp(-extinction * distance_along_ray);
    let next = accumulated.w * light * density * (1.0 - transmission) / max(extinction, 1e-6);
    return vec4f(accumulated.rgb + next, accumulated.w * transmission);
}
