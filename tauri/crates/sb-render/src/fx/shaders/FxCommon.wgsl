#include "TexturePools.wgsl"
#include "SceneParams.wgsl"
#include "SceneOutput.wgsl"

// The CPU retains material and instance indices as integer words. Half-packed
// thresholds and small table indices should never pass through floating point.
@group(1) @binding(0) var<storage, read> particles: array<vec4u>;

struct FxMaterial {
    textures: vec4u,
    params: vec4u,
    extra: vec4u,
    tuning: vec4f,
}
@group(4) @binding(0) var<storage, read> fxMaterials: array<FxMaterial>;
@group(5) @binding(0) var linearSampler: sampler;

fn particle(index: u32) -> vec4f {
    return bitcast<vec4f>(particles[index]);
}

fn finishColor(rgb: vec3f, alpha: f32, blend: u32) -> vec4f {
    let color = select(saturate(rgb), rgb, linearOutput);
    if blend == 3u {
        // A transparent patch of a multiplying particle must leave the target alone.
        return vec4f(mix(vec3f(1.0), color, alpha), 1.0);
    }
    return vec4f(color, alpha);
}

fn sampleAtlas(tex: u32, uv: vec2f, dx: vec2f, dy: vec2f, frame: f32, columns: u32,
               total: u32, clampCell: bool) -> vec4f {
    let cols = select(1u, columns, total > 1u);
    let rows = 1u + (total - 1u) / cols;
    let grid = vec2f(vec2u(cols, rows));
    let index = u32(max(frame, 0.0) % f32(total));
    let cell = vec2f(vec2u(index % cols, index / cols));
    var at = fract(uv);
    if clampCell {
        let pixels = vec2f(textureDimensions(globalTextures[TextureIndex(tex)], 0)) / grid;
        let rho = max(length(dx * pixels), length(dy * pixels));
        let inset = min(0.5 * max(rho, 1.0) / max(pixels, vec2f(1.0)), vec2f(0.5));
        at = clamp(uv, inset, 1.0 - inset);
    }
    return SampleTextureGrad(tex, linearSampler, (cell + at) / grid, dx / grid, dy / grid);
}
