// A box of fog that a map has at one place, as the row of the GPARAM group "FogVolume ParamEditor" says.
//
// Each pixel goes along its ray, from where that enters the box to where it leaves, or to the scene in front of that, and gathers the light
// and thickness of the fog in steps. How the game makes fog of the numbers isn't known, so this is a reading of them: noise that moves with
// time, thinner at the sides of the box, upwards, above a height map and by the distance from the camera, in the two colours of the sun.
//
// Both sides of the box are drawn, whatever is in front of them, and only the far one is kept: there the pixel is where the ray leaves.

#include "SceneParams.wgsl"
#include "SceneLighting.wgsl"
#include "SceneTextures.wgsl"
#include "SceneOutput.wgsl"
#include "ScreenSpace.wgsl"
#include "InstanceData.wgsl"
#include "Materials.wgsl"
#include "TexturePools.wgsl"

@group(5) @binding(0) var linearSampler: sampler;

// boxes.rs has the same struct. A test compares them.
struct fogBox {
    // To the box from -0.5 to 0.5
    worldToLocal: mat4x4<f32>,
    // xyz: its size, w: how thick the fog is
    sizeDensity: vec4<f32>,
    // Between which distances it appears, and between which it is gone again
    fade: vec4<f32>,
    // x: how far from the sides it is whole, y: the exponent of that, z: how much thinner it is at the top, w: over how much height it
    // is gone above the height map
    shape: vec4<f32>,
    // The frequency, how that and the strength go on with each octave, and what is added
    noise: vec4<f32>,
    // xyz: how fast the noise moves, w: that of the finer octaves, as a share of it
    scroll: vec4<f32>,
    // The light towards the sun, away from it, and from everywhere, with intensities in w
    towardsSun: vec4<f32>,
    awayFromSun: vec4<f32>,
    ambient: vec4<f32>,
    // xy: the angles of a light in place of the sun, if z is 1, w: how much of the colour map is taken
    light: vec4<f32>,
    // xy: how often the colour map repeats
    colorMap: vec4<f32>,
    // The numbers of the height map and of the colour map, how many octaves, and the most steps
    numbers: vec4<u32>,
    // x: how far from the eye it ends, or 0, y: how long a step is as a share of the way, z: how little light is let through where it stops
    march: vec4<f32>,
}

const FOG_BOX_ROWS: u32 = 16u;
const MAX_STEPS: u32 = 64u;

fn Row(row: u32) -> vec4<f32> {
    return bitcast<vec4<f32>>(materials[row]);
}

fn FogBoxOf(material: u32) -> fogBox {
    let row = material * FOG_BOX_ROWS;
    return fogBox(
        mat4x4<f32>(Row(row), Row(row + 1u), Row(row + 2u), Row(row + 3u)),
        Row(row + 4u),
        Row(row + 5u),
        Row(row + 6u),
        Row(row + 7u),
        Row(row + 8u),
        Row(row + 9u),
        Row(row + 10u),
        Row(row + 11u),
        Row(row + 12u),
        Row(row + 13u),
        materials[row + 14u],
        Row(row + 15u),
    );
}

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) worldPos: vec3<f32>,
    @location(1) @interpolate(flat) material: u32,
}

@vertex fn vs_main(@location(0) position: vec3<f32>, @builtin(instance_index) index: u32) -> Varyings {
    let instance = idata[index];
    let world = instance.world * vec4<f32>(position, 1.0);
    return Varyings(sceneparam.projection * sceneparam.view * world, world.xyz, instance.materialID.x);
}

fn Hash3(p: vec3<f32>) -> vec3<f32> {
    let q = vec3<f32>(
        dot(p, vec3<f32>(127.1, 311.7, 74.7)),
        dot(p, vec3<f32>(269.5, 183.3, 246.1)),
        dot(p, vec3<f32>(113.5, 271.9, 124.6)),
    );
    return -1.0 + 2.0 * fract(sin(q) * 43758.5453123);
}

fn Corner(cell: vec3<f32>, f: vec3<f32>, corner: vec3<f32>) -> f32 {
    return dot(Hash3(cell + corner), f - corner);
}

// Gradient noise, from about -1 to 1
fn Perlin(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let near = mix(
        mix(Corner(i, f, vec3<f32>(0.0, 0.0, 0.0)), Corner(i, f, vec3<f32>(1.0, 0.0, 0.0)), u.x),
        mix(Corner(i, f, vec3<f32>(0.0, 1.0, 0.0)), Corner(i, f, vec3<f32>(1.0, 1.0, 0.0)), u.x),
        u.y,
    );
    let far = mix(
        mix(Corner(i, f, vec3<f32>(0.0, 0.0, 1.0)), Corner(i, f, vec3<f32>(1.0, 0.0, 1.0)), u.x),
        mix(Corner(i, f, vec3<f32>(0.0, 1.0, 1.0)), Corner(i, f, vec3<f32>(1.0, 1.0, 1.0)), u.x),
        u.y,
    );
    return mix(near, far, u.z) * 1.4;
}

// From 0 to 1
fn Noise(fog: fogBox, worldPos: vec3<f32>) -> f32 {
    let octaves = clamp(fog.numbers.z, 1u, 6u);
    var frequency = fog.noise.x;
    var amplitude = 1.0;
    var total = 0.0;
    var weight = 0.0;
    for (var i = 0u; i < octaves; i++) {
        let speed = fog.scroll.xyz * select(fog.scroll.w, 1.0, i == 0u);
        total += Perlin((worldPos - speed * sceneparam.materialTime) * frequency) * amplitude;
        weight += amplitude;
        frequency *= fog.noise.y;
        amplitude *= fog.noise.z;
    }
    return saturate(total / max(weight, 1e-4) * 0.5 + 0.5 + fog.noise.w);
}

fn Density(fog: fogBox, local: vec3<f32>, worldPos: vec3<f32>) -> f32 {
    let size = fog.sizeDensity.xyz;
    // In metres from the nearest side
    let inside = (0.5 - abs(local)) * size;
    let edge = min(inside.x, min(inside.y, inside.z));
    let edgeFade = pow(saturate(edge / max(fog.shape.x, 1e-3)), max(fog.shape.y, 1e-3));
    let height = local.y + 0.5;
    var amount = edgeFade * exp(-fog.shape.z * height);
    if fog.numbers.x != 0u {
        // The surface of the fog, as it is seen from above
        let surface = SampleTextureLevel(fog.numbers.x, linearSampler, local.xz + 0.5, 0.0).r * size.y;
        let above = height * size.y - surface;
        amount *= select(step(above, 0.0), 1.0 - saturate(above / fog.shape.w), fog.shape.w > 0.0);
    }
    if amount <= 0.0 {
        return 0.0;
    }
    return fog.sizeDensity.w * Noise(fog, worldPos) * amount;
}

@fragment fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    // Only a perspective view has an eye that the rays begin at
    if SceneIsOrthographic() {
        discard;
    }
    let fog = FogBoxOf(in.material);
    let eye = sceneparam.eye.xyz;
    let toPixel = in.worldPos - eye;

    // The ray within the box, from 0 at the eye to 1 at this pixel
    let origin = (fog.worldToLocal * vec4<f32>(eye, 1.0)).xyz;
    let ray = (fog.worldToLocal * vec4<f32>(in.worldPos, 1.0)).xyz - origin;
    let slope = 1.0 / select(ray, vec3<f32>(1e-8), abs(ray) < vec3<f32>(1e-8));
    let first = (vec3<f32>(-0.5) - origin) * slope;
    let second = (vec3<f32>(0.5) - origin) * slope;
    let near = min(first, second);
    let far = max(first, second);
    let start = max(max(near.x, near.y), max(near.z, 0.0));
    let leaves = min(min(far.x, far.y), far.z);
    if leaves > 1.001 {
        discard;
    }
    var end = min(leaves, 1.0);
    if sceneparam.sceneDepthTexture != 0u {
        let stored = textureLoad(sceneDepth, vec2<i32>(in.position.xy), 0);
        if stored > 0.0 {
            let projection = sceneparam.projection;
            let parts = vec4<f32>(projection[2][2], projection[3][2], projection[2][3], 0.0);
            end = min(end, ViewDepth(stored, parts) / max(ViewDepth(in.position.z, parts), 1e-4));
        }
    }
    let rayLength = length(toPixel);
    if fog.march.x > 0.0 {
        end = min(end, fog.march.x / max(rayLength, 1e-4));
    }
    if end <= start {
        discard;
    }

    let sun = lightingSets[0].sun.direction.xyz;
    var travel = vec3<f32>(0.0, -1.0, 0.0);
    if fog.light.z > 0.5 {
        let angle = fog.light.xy;
        travel = -vec3<f32>(cos(angle.x) * sin(angle.y), sin(angle.x), cos(angle.x) * cos(angle.y));
    } else if dot(sun, sun) > 1e-10 {
        travel = normalize(sun);
    }
    let towardsSun = saturate(dot(toPixel / max(rayLength, 1e-4), -travel) * 0.5 + 0.5);
    let light = fog.ambient.rgb
        + mix(fog.awayFromSun.rgb * fog.awayFromSun.a, fog.towardsSun.rgb * fog.towardsSun.a, towardsSun);

    var steps = clamp(fog.numbers.w, 8u, MAX_STEPS);
    if fog.march.y > 0.0 {
        steps = clamp(min(fog.numbers.w, u32(ceil(1.0 / fog.march.y))), 4u, MAX_STEPS);
    }
    let step = (end - start) / f32(steps);
    // Each pixel begins at another part of its first step, so that the steps don't show as bands
    let jitter = fract(sin(dot(in.position.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    let least = select(0.001, fog.march.z, fog.march.z > 0.0);
    var through = 1.0;
    var scattered = vec3<f32>(0.0);
    for (var i = 0u; i < steps; i++) {
        let s = start + (f32(i) + jitter) * step;
        let local = origin + ray * s;
        let distance = s * rayLength;
        var density = Density(fog, local, eye + toPixel * s);
        if fog.fade.y > fog.fade.x {
            density *= smoothstep(fog.fade.x, fog.fade.y, distance);
        }
        if fog.fade.w > fog.fade.z {
            density *= 1.0 - smoothstep(fog.fade.z, fog.fade.w, distance);
        }
        if density <= 0.0 {
            continue;
        }
        var color = light;
        if fog.numbers.y != 0u {
            let uv = (local.xz + 0.5) * fog.colorMap.xy;
            let map = SampleTextureLevel(fog.numbers.y, linearSampler, uv, 0.0).rgb;
            color *= mix(vec3<f32>(1.0), map, saturate(fog.light.w));
        }
        let stepThrough = exp(-density * step * rayLength);
        scattered += through * (1.0 - stepThrough) * color;
        through *= stepThrough;
        if through < least {
            break;
        }
    }
    let alpha = 1.0 - through;
    if alpha < 1e-4 {
        discard;
    }
    // The blending multiplies it by alpha again
    return DisplayColor(vec4<f32>(scattered / alpha * sceneparam.sceneBrightness, alpha));
}
