// A placed fog volume (FVB). Shade the ray through a centred unit box once at the exit face.
// This also covers a viewer inside the volume, and a wall before the exit face.
#include "TexturePools.wgsl"
#include "SceneParams.wgsl"
#include "SceneLighting.wgsl"
#include "SceneTextures.wgsl"
#include "InstanceData.wgsl"
#include "ScreenGeometry.wgsl"

@id(97) override linearOutput: bool = false;

struct FogMaterial {
    inverse_world: mat4x4f,
    size_density: vec4f,
    fade: vec4f,
    shape: vec4f,
    noise: vec4f,
    scroll: vec4f,
    directional_color: vec4f,
    opposite_color: vec4f,
    ambient_color: vec4f,
    light: vec4f,
    color_map: vec4f,
    textures: vec4u,
    misc: vec4f,
}

@group(4) @binding(0) var<storage,read> volume_materials: array<FogMaterial>;
@group(5) @binding(0) var linear_sampler: sampler;

struct Varyings {
    @builtin(position) position: vec4f,
    @location(0) world: vec3f,
    @location(1) @interpolate(flat) material: u32,
}

@vertex fn vs_main(@location(0) point: vec3f, @builtin(instance_index) index: u32) -> Varyings {
    let instance = idata[index];
    let world = instance.world * vec4f(point,1.0);
    return Varyings(sceneparam.projection * sceneparam.view * world, world.xyz, instance.materialID.x);
}

fn gradient(cell: vec3f) -> vec3f {
    let p = vec3f(dot(cell, vec3f(127.1,311.7,74.7)), dot(cell, vec3f(269.5,183.3,246.1)),
        dot(cell, vec3f(113.5,271.9,124.6)));
    return -1.0 + 2.0 * fract(sin(p) * 43758.5453123);
}

fn contribution(cell: vec3f, partial: vec3f, corner: vec3f) -> f32 {
    return dot(gradient(cell + corner), partial - corner);
}

fn perlin(p: vec3f) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(contribution(cell,f,vec3f(0,0,0)), contribution(cell,f,vec3f(1,0,0)), u.x);
    let b = mix(contribution(cell,f,vec3f(0,1,0)), contribution(cell,f,vec3f(1,1,0)), u.x);
    let c = mix(contribution(cell,f,vec3f(0,0,1)), contribution(cell,f,vec3f(1,0,1)), u.x);
    let d = mix(contribution(cell,f,vec3f(0,1,1)), contribution(cell,f,vec3f(1,1,1)), u.x);
    return mix(mix(a,b,u.y),mix(c,d,u.y),u.z) * 1.4;
}

fn fog_noise(m: FogMaterial, point: vec3f) -> f32 {
    var frequency = m.noise.x;
    var amplitude = 1.0;
    var total = 0.0;
    var weight = 0.0;
    let octaves = clamp(m.textures.z, 1u, 6u);
    for (var i = 0u; i < octaves; i++) {
        let speed = m.scroll.xyz * select(m.scroll.w, 1.0, i == 0u);
        total += perlin((point - speed * sceneparam.materialTime) * frequency) * amplitude;
        weight += amplitude;
        frequency *= m.noise.y;
        amplitude *= m.noise.z;
    }
    return clamp(total / max(weight,1e-4) * 0.5 + 0.5 + m.noise.w, 0.0, 1.0);
}

fn density_at(m: FogMaterial, local: vec3f, world: vec3f) -> f32 {
    let size = m.size_density.xyz;
    let inside = (0.5 - abs(local)) * size;
    let edge = min(inside.x, min(inside.y,inside.z));
    let edge_fade = pow(clamp(edge / max(m.shape.x,1e-3), 0.0, 1.0), max(m.shape.y,1e-3));
    let height = local.y + 0.5;
    let height_fade = exp(-m.shape.z * height);
    var map = 1.0;
    if m.textures.x != 0u {
        let surface = SampleTextureLevel(m.textures.x, linear_sampler, local.xz + 0.5, 0.0).r * size.y;
        let above = height * size.y - surface;
        if m.shape.w > 0.0 {
            map = 1.0 - clamp(above / m.shape.w, 0.0, 1.0);
        } else {
            map = step(above, 0.0);
        }
    }
    return m.size_density.w * fog_noise(m, world) * edge_fade * height_fade * map;
}

fn illumination(m: FogMaterial, direction: vec3f) -> vec3f {
    var travel = vec3f(0,-1,0);
    let sun = lightingSets[0].sun.direction.xyz;
    if m.light.z > 0.5 {
        let angle = m.light.xy;
        travel = -vec3f(cos(angle.x) * sin(angle.y), sin(angle.x), cos(angle.x) * cos(angle.y));
    } else if dot(sun,sun) > 1e-10 {
        travel = normalize(sun);
    }
    let towards = clamp(dot(direction,-travel) * 0.5 + 0.5, 0.0, 1.0);
    let direct = m.directional_color.rgb * m.directional_color.a;
    let opposite = m.opposite_color.rgb * m.opposite_color.a;
    return m.ambient_color.rgb + mix(opposite, direct, towards);
}

@fragment fn fs_main(input: Varyings) -> @location(0) vec4f {
    if SceneIsOrthographic() { discard; }
    let m = volume_materials[input.material];
    let eye = sceneparam.eye.xyz;
    let to_pixel = input.world - eye;
    let origin = (m.inverse_world * vec4f(eye,1.0)).xyz;
    let direction = (m.inverse_world * vec4f(input.world,1.0)).xyz - origin;
    let inverse = 1.0 / select(direction, vec3f(1e-8), abs(direction) < vec3f(1e-8));
    let t0 = (-0.5 - origin) * inverse;
    let t1 = (0.5 - origin) * inverse;
    let lower = min(t0,t1);
    let upper = max(t0,t1);
    let enter = max(max(lower.x, lower.y), max(lower.z,0.0));
    let leave = min(upper.x, min(upper.y,upper.z));
    if leave > 1.001 { discard; }
    var end = min(leave, 1.0);
    if sceneparam.sceneDepthTexture != 0u {
        let stored = textureLoad(sceneDepth, vec2i(input.position.xy), 0);
        if stored > 0.0 {
            let p = sceneparam.projection;
            let projection = vec3f(p[2].z,p[3].z,p[2].w);
            end = min(end, screen_depth(stored,projection) / max(screen_depth(input.position.z,projection),1e-4));
        }
    }
    let length_to_exit = length(to_pixel);
    if m.misc.x > 0.0 { end = min(end, m.misc.x / max(length_to_exit,1e-4)); }
    if end <= enter { discard; }

    let light = illumination(m, to_pixel / max(length_to_exit,1e-4));
    var steps = clamp(m.textures.w,8u,64u);
    if m.misc.y > 0.0 {
        steps = clamp(min(m.textures.w, u32(ceil(1.0 / m.misc.y))),4u,64u);
    }
    let delta = (end - enter) / f32(steps);
    let distance_per_step = delta * length_to_exit;
    let jitter = fract(sin(dot(input.position.xy, vec2f(12.9898,78.233))) * 43758.5453);
    var transmission = 1.0;
    var scattered = vec3f(0);
    for (var i = 0u; i < steps; i++) {
        let s = enter + (f32(i) + jitter) * delta;
        let local = origin + direction * s;
        let d = s * length_to_exit;
        var density = density_at(m, local, eye + to_pixel * s);
        if m.fade.y > m.fade.x { density *= smoothstep(m.fade.x,m.fade.y,d); }
        if m.fade.w > m.fade.z { density *= 1.0 - smoothstep(m.fade.z,m.fade.w,d); }
        if density <= 0.0 { continue; }
        var color = light;
        if m.textures.y != 0u {
            let uv = (local.xz + 0.5) * m.color_map.xy;
            let tint = SampleTextureLevel(m.textures.y, linear_sampler, uv, 0.0).rgb;
            color *= mix(vec3f(1), tint, clamp(m.light.w,0.0,1.0));
        }
        let next = exp(-density * distance_per_step);
        scattered += transmission * (1.0 - next) * color;
        transmission *= next;
        if transmission < select(0.001,m.misc.z,m.misc.z > 0.0) { break; }
    }
    let alpha = 1.0 - transmission;
    if alpha < 1e-4 { discard; }
    let color = scattered / alpha * sceneparam.sceneBrightness;
    return vec4f(select(color, color*color, linearOutput), alpha);
}
