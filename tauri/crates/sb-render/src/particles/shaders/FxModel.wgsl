// Particles that are the mesh of a model, see models.rs. They have one texture and no light, only a little shade.

#include "SceneParams.wgsl"
#include "SceneOutput.wgsl"
#include "Materials.wgsl"
#include "TexturePools.wgsl"
#include "ParticleSheet.wgsl"

@group(5) @binding(0) var linearSampler: sampler;

// ModelParticle in models.rs
struct fxModelParticle {
    world: mat4x4<f32>,
    color: vec4<f32>,
    // xy: moves the texture, z: the frame, w: the bits of the number of the material
    uv: vec4<f32>,
}

@group(1) @binding(0) var<storage, read> particles: array<fxModelParticle>;

struct fxModelMaterial {
    // The texture or 0, its columns, its frames, and the flags below
    sheet: vec4<u32>,
    // x: the brightness
    tuning: vec4<f32>,
}

const IS_SHADED: u32 = 1u;
const MULTIPLIES: u32 = 2u;

// How the UVs are stored: as 1024 or 2048 to a whole
@id(51) override uvScale1024: bool = false;

fn MaterialOf(number: u32) -> fxModelMaterial {
    return fxModelMaterial(materials[number * 2u], bitcast<vec4<f32>>(materials[number * 2u + 1u]));
}

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) worldPos: vec3<f32>,
    @location(4) frame: f32,
    @location(5) @interpolate(flat) material: u32,
}

@vertex fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<i32>,
    @location(2) normal: vec4<i32>,
    @builtin(instance_index) index: u32,
) -> Varyings {
    let particle = particles[index];
    let world = particle.world * vec4<f32>(position, 1.0);
    var out: Varyings;
    out.position = sceneparam.projection * sceneparam.view * world;
    out.uv = vec2<f32>(uv) * select(1.0 / 2048.0, 1.0 / 1024.0, uvScale1024) + particle.uv.xy;
    out.color = particle.color;
    out.normal = normalize((particle.world * vec4<f32>(vec3<f32>(normal.xyz), 0.0)).xyz);
    out.worldPos = world.xyz;
    out.frame = particle.uv.z;
    out.material = bitcast<u32>(particle.uv.w);
    return out;
}

@fragment fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    let stepX = dpdx(in.uv);
    let stepY = dpdy(in.uv);
    let material = MaterialOf(in.material);
    let flags = material.sheet.w;
    var color = in.color;
    if material.sheet.x != 0u {
        let sheet = SheetCell(in.frame, material.sheet.y, material.sheet.z);
        let uv = (sheet.cell + fract(in.uv)) / sheet.grid;
        color *= SampleTextureGrad(material.sheet.x, linearSampler, uv, stepX / sheet.grid, stepY / sheet.grid);
    }
    let alpha = saturate(color.a);
    if alpha <= 0.002 {
        discard;
    }
    var rgb = color.rgb * material.tuning.x;
    if (flags & IS_SHADED) != 0u {
        rgb *= 0.45 + 0.55 * abs(dot(normalize(in.normal), SceneViewDirection(in.worldPos)));
    }
    rgb = select(saturate(rgb), rgb, linearOutput);
    // The target is multiplied by all of it, so what is transparent is white
    if (flags & MULTIPLIES) != 0u {
        return vec4<f32>(mix(vec3<f32>(1.0), rgb, alpha), 1.0);
    }
    return vec4<f32>(rgb, alpha);
}
