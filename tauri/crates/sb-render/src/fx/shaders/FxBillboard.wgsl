#include "FxCommon.wgsl"
#include "SceneTextures.wgsl"
#include "FxQuad.wgsl"
#include "FxScreen.wgsl"

fn layer(base: vec4f, extra: vec4f, opacity: bool) -> vec4f {
    if opacity {
        let strength = max(extra.r, max(extra.g, extra.b));
        return vec4f(base.rgb, base.a * strength * extra.a);
    }
    return vec4f(base.rgb * extra.rgb, base.a);
}

@fragment
fn fs_main(input: Quad) -> @location(0) vec4f {
    let material = fxMaterials[input.material];
    let flags = material.params.z;
    let columns = max(material.params.x, 1u);
    let total = max(material.params.y, 1u);
    let frame = input.frame.x;
    let uv1 = input.uv * input.layer1.zw + input.layer1.xy;
    let uv2 = input.uv * input.layer2.zw + input.layer2.xy;
    let uv3 = input.uv * input.layer3.zw + input.layer3.xy;
    let dx = dpdx(uv1);
    let dy = dpdy(uv1);
    let dx2 = dpdx(uv2);
    let dy2 = dpdy(uv2);
    let dx3 = dpdx(uv3);
    let dy3 = dpdy(uv3);
    let ux = dpdx(input.uv);
    let uy = dpdy(input.uv);

    if (flags & (64u | 128u)) != 0u {
        return screenEffect(input, material, dx, dy, ux, uy);
    }

    let tiling = material.params.w == 100u || any(abs(input.layer1.xy) > vec2f(1e-4))
                || any(abs(input.layer1.zw - 1.0) > vec2f(1e-4));
    let tex = material.textures;
    var color = vec4f(1.0);
    if (flags & 32u) == 0u {
        if tex.x == 0u {
            color.a = saturate(1.0 - length(input.uv - 0.5) * 2.0);
        } else {
            color = sampleAtlas(tex.x, uv1, dx, dy, frame, columns, total, !tiling);
            if (flags & 1u) != 0u && total > 1u && fract(frame) > 0.001 {
                let next = sampleAtlas(tex.x, uv1, dx, dy, frame + 1.0, columns, total, !tiling);
                color = mix(color, next, fract(frame));
            }
        }
    }

    if (flags & 8u) != 0u {
        let mode = material.extra.y;
        color *= input.color1;
        if tex.y != 0u {
            let sample = SampleTextureGrad(tex.y, linearSampler, uv2, dx2, dy2) * input.color2;
            color = layer(color, sample, mode == 1u || mode == 2u);
        }
        if tex.z != 0u {
            let sample = SampleTextureGrad(tex.z, linearSampler, uv3, dx3, dy3) * input.color3;
            color = layer(color, sample, mode == 1u);
        }
    }
    if (flags & 4u) != 0u { color = vec4f(color.rgb * color.a, color.a); }
    color *= input.color;
    var alpha = saturate(color.a);
    if (flags & 256u) != 0u { alpha *= flareVisibility(input.layer3); }
    if alpha < input.frame.y { discard; }
    let fade = input.frame.z;
    if fade > 0.0 { alpha = saturate((alpha - fade) / max(1.0 - fade, 1e-4)); }
    if (flags & 2u) != 0u && sceneparam.sceneDepthTexture != 0u && material.tuning.y > 0.0 {
        let stored = textureLoad(sceneDepth, vec2i(input.clip.xy), 0);
        if stored > 0.0 {
            let gap = depthDistance(stored) - depthDistance(input.clip.z);
            alpha *= saturate(gap / material.tuning.y);
        }
    }
    if alpha <= 0.0 { discard; }
    return finishColor(color.rgb * material.tuning.x, alpha, material.extra.x);
}
