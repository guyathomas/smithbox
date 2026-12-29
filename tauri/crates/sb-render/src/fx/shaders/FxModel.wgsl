#include "FxCommon.wgsl"

@id(51) override uvScale1024: bool = false;

struct ModelVertex {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) color: vec4f,
    @location(2) normal: vec3f,
    @location(3) world: vec3f,
    @location(4) frame: f32,
    @location(5) @interpolate(flat) material: u32,
}

@vertex
fn vs_main(@builtin(instance_index) index: u32, @location(0) position: vec3f,
           @location(1) uv: vec2i, @location(2) normal: vec4i) -> ModelVertex {
    let base = 6u * index;
    let world = mat4x4f(particle(base), particle(base + 1u), particle(base + 2u), particle(base + 3u));
    let point = world * vec4f(position, 1.0);
    let offset = particle(base + 5u);
    var out: ModelVertex;
    out.clip = sceneparam.projection * sceneparam.view * point;
    out.world = point.xyz;
    out.normal = normalize((world * vec4f(vec3f(normal.xyz), 0.0)).xyz);
    out.uv = vec2f(uv) / select(2048.0, 1024.0, uvScale1024) + offset.xy;
    out.color = particle(base + 4u);
    out.frame = offset.z;
    out.material = particles[base + 5u].w;
    return out;
}

@fragment
fn fs_main(input: ModelVertex) -> @location(0) vec4f {
    let material = fxMaterials[input.material];
    let tex = material.textures.x;
    let dx = dpdx(input.uv);
    let dy = dpdy(input.uv);
    var color = input.color;
    if tex != 0u {
        if material.params.y > 1u {
            color *= sampleAtlas(tex, input.uv, dx, dy, input.frame, max(material.params.x, 1u), material.params.y, false);
        } else {
            color *= SampleTextureGrad(tex, linearSampler, input.uv, dx, dy);
        }
    }
    let alpha = saturate(color.a);
    if alpha <= 0.002 { discard; }
    var rgb = color.rgb * material.tuning.x;
    if (material.params.z & 1u) != 0u {
        let facing = abs(dot(normalize(input.normal), SceneViewDirection(input.world)));
        rgb *= 0.45 + 0.55 * facing;
    }
    return finishColor(rgb, alpha, material.extra.x);
}
