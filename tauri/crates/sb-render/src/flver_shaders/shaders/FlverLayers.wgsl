// How much each layer of a material shows, and what they are together. Layer k has weight k, and the first what is left over.

#ifdef LAYERS
// The recipe of a blend is in entries 4 to 7, and for some of them 13 and 14. Each layer has a source: the channel its weight is
// made of (0 to 2 of the mask, 3 to 5 of TEXCOORD1, 6 the vertex colour's red, 7 vertexBlend.w) with these flags.
const SOURCE_CHANNEL_MASK: u32 = 7u;
const SOURCE_INVERT: u32 = 8u;
const SOURCE_SOFT: u32 = 16u;
// The layer has a detail mask of its own, whose number is from bit 16 on. Entry 13: what multiplies its channels. 14: x a bias,
// y the scale of a soft weight, zw the mask's tiling.
const SOURCE_EXTENDED: u32 = 32u;
const SOURCE_DETAIL_SECOND_UV: u32 = 64u;
// Those of a recipe that also adjusts colours. Entry 13 has in x of each layer how much its albedo turns into its tint (y of the first
// row for layer 0), and in yzw of the second row the direction that snow falls from. 14: x how much of the hard weight, y its scale,
// z a detail bias, w a bias for the snow. The flag for that is on the first source.
const SOURCE_ADJUSTED: u32 = 16384u;
const SOURCE_ADD: u32 = 128u;
const SOURCE_ADD_SHIFT: u32 = 8u;
const SOURCE_SCALE_ALPHA: u32 = 2048u;
const SOURCE_MIXED: u32 = 4096u;
const SOURCE_SCALED: u32 = 8192u;
const SOURCE_BIAS: u32 = 32768u;
const SOURCE_FACING: u32 = 65536u;
const SOURCE_FACING_SHIFT: u32 = 17u;

// One of the numbers 3 to 5 of a source
fn VertexChannel(channel: u32) -> f32 {
#ifdef DEFORM
    return pixel.vertexBlend[clamp(channel, 3u, 5u) - 3u];
#else
    return 0.0;
#endif
}

fn RecipeWeights() {
    let maskTiling = Row(4u, 2u);
    let sharpnesses = Row(5u, 0u);
    let details = Row(5u, 1u);
    let sources = Bits(5u, 2u);
    let isAdjusted = (sources.x & SOURCE_ADJUSTED) != 0u;
    let mask = Sample(BlendMaskTexture(), 0u, maskTiling.xy);
    let detailMask = Sample(sources.w, 0u, maskTiling.zw).r;

    for (var i = 1u; i < min(layerCount, MAX_LAYERS); i++) {
        let source = sources[i - 1u];
        let channel = source & SOURCE_CHANNEL_MASK;
        var extra = vec4<f32>(0.0);
        if isAdjusted || (source & SOURCE_EXTENDED) != 0u {
            extra = Row(14u, i - 1u);
        }

        var value = 0.0;
        if channel < 3u {
            value = mask[channel];
        } else if channel == 6u {
            value = pixel.color.r;
        } else if channel == 7u {
#ifdef DEFORM
            value = pixel.vertexBlend.w;
#endif
        } else {
            value = VertexChannel(channel);
        }
        if isAdjusted && (source & SOURCE_FACING) != 0u {
            // Snow lies where the first layer faces up
            let normal = ToWorld(TangentNormal(WithZ(SampleLayer(NORMAL, 0u).xy * 2.0 - 1.0)));
            value = saturate(extra.w + dot(normal, Row(13u, 1u).yzw));
#ifdef DEFORM
            let facing = (source >> SOURCE_FACING_SHIFT) & SOURCE_CHANNEL_MASK;
            if facing >= 3u {
                value *= VertexChannel(facing);
            }
#endif
        }
#ifdef DEFORM
        if (source & SOURCE_ADD) != 0u {
            value = saturate(value + VertexChannel((source >> SOURCE_ADD_SHIFT) & SOURCE_CHANNEL_MASK));
        }
#endif
        if (source & SOURCE_SCALE_ALPHA) != 0u {
            value *= pixel.color.a;
        }
        let asItIs = value;
        if (source & SOURCE_INVERT) != 0u {
            value = 1.0 - value;
        }

        let sharpness = sharpnesses[i - 1u];
        let bias = select(sharpnesses.w, extra.z, isAdjusted && (source & SOURCE_BIAS) != 0u);
        var detail = details[i - 1u] * detailMask + bias;
        var softScale = 1.0;
        var hardScale = details.w;
        if (source & SOURCE_EXTENDED) != 0u {
            let own = Sample(High(source), select(0u, 1u, (source & SOURCE_DETAIL_SECOND_UV) != 0u), extra.zw);
            detail = dot(own, Row(13u, i - 1u)) + extra.x;
            softScale = extra.y;
            // It is in the sharpness already
            hardScale = 1.0;
        }

        var weight = saturate(1.0 - hardScale * sharpness * (2.0 * value - detail));
        if (source & SOURCE_SOFT) != 0u {
            weight = saturate((value - sharpness * (1.0 - value) * (detail + 0.01)) * softScale);
        }
        if isAdjusted && (source & SOURCE_MIXED) != 0u {
            weight = mix(asItIs, weight, extra.x);
        }
        if isAdjusted && (source & SOURCE_SCALED) != 0u {
            weight = saturate(weight * extra.y);
        }

        // The games lay each over those below it
        for (var below = 0u; below < i; below++) {
            layerWeights[below] *= 1.0 - weight;
        }
        layerWeights[i] = weight;
    }
}

// Sets layerWeights. Without a call the first layer is alone.
fn FindLayerWeights() {
    // The second layer of fur is its strands, which FurAlbedo puts on the first
    if surfaceKind == SURFACE_FUR {
        return;
    }
    if blendFromRecipe {
        if HasFeature(FEATURE_LAYER_BLENDING) {
            RecipeWeights();
        }
        return;
    }
#ifdef DEFORM
    if blendFromTexCoord {
        let weight = saturate(pixel.vertexBlend.x);
        layerWeights = array<f32, 4>(1.0 - weight, weight, 0.0, 0.0);
        return;
    }
#endif
    let flags = UvSetOf(1u);
    // The outside of a coat, and on its back faces the inside
    if (flags & IS_DOUBLE_FACE) != 0u {
        if !isFront && layerCount > 1u {
            layerWeights = array<f32, 4>(0.0, 1.0, 0.0, 0.0);
        }
        return;
    }
    var channels = pixel.color.arg;
#ifdef BLEND_MASK
#ifdef UV3
    // The vertex alpha goes from the first layer to the second, and the mask pushes the place where it does
    if (flags & IS_MASK_BLEND) != 0u {
        let push = Sample(BlendMaskTexture(), 2u, Row(4u, 2u).xy).r * Row(5u, 0u).x + Row(5u, 1u).x;
        let alpha = saturate(pixel.color.a);
        let weight = smoothstep(0.0, 1.0, select(alpha + push * (1.0 - alpha), alpha * (1.0 + push), push > 0.0));
        if layerCount > 1u {
            layerWeights = array<f32, 4>(1.0 - weight, weight, 0.0, 0.0);
        }
        return;
    }
#endif
    var tiling = vec2<f32>(1.0);
    if (flags & HAS_MASK_TILING) != 0u {
        tiling = Row(4u, 2u).xy;
    }
    channels = Sample(BlendMaskTexture(), 0u, tiling).rgb;
#endif
    channels = saturate(channels);

    // Scaled down if they are more than 1 together
    var total = 0.0;
    for (var i = 1u; i < min(layerCount, MAX_LAYERS); i++) {
        layerWeights[i] = channels[i - 1u];
        total += channels[i - 1u];
    }
    let scale = 1.0 / max(total, 1.0);
    for (var i = 1u; i < MAX_LAYERS; i++) {
        layerWeights[i] *= scale;
    }
    layerWeights[0] = max(1.0 - total * scale, 0.0);
}

// The albedo of a layer of a recipe with its tint
fn Tinted(albedo: vec3<f32>, layer: u32) -> vec3<f32> {
    // Those of layers 1 to 3, with that of layer 0 in the last numbers
    var tint = vec3<f32>(Row(6u, 0u).w, Row(6u, 1u).w, Row(6u, 2u).w);
    if layer > 0u {
        tint = Row(6u, layer - 1u).rgb;
    }
    if (Bits(5u, 2u).x & SOURCE_ADJUSTED) != 0u {
        let adjust = select(Row(13u, max(layer, 1u) - 1u).x, Row(13u, 0u).y, layer == 0u);
        if adjust >= 0.0 {
            return mix(albedo, tint, adjust);
        }
    }
    return albedo * tint;
}
#endif

// The first layer, or if `isBlended` all of them
fn SampleLayers(kind: u32, isBlended: bool) -> vec4<f32> {
#ifdef LAYERS
    if isBlended {
        var sum = vec4<f32>(0.0);
        for (var i = 0u; i < min(layerCount, MAX_LAYERS); i++) {
            if layerWeights[i] > 0.0 {
                var layer = SampleLayer(kind, i);
                if blendFromRecipe && kind == ALBEDO {
                    layer = vec4<f32>(Tinted(layer.rgb, i), layer.a);
                }
                sum += layer * layerWeights[i];
            }
        }
        return sum;
    }
#endif
    return SampleLayer(kind, 0u);
}

fn Metallic() -> f32 {
#ifdef LAYERS
    if blendSpecular {
        var sum = 0.0;
        for (var i = 0u; i < min(layerCount, MAX_LAYERS); i++) {
            if layerWeights[i] > 0.0 {
                sum += MetallicOf(i) * layerWeights[i];
            }
        }
        return sum;
    }
#endif
    return MetallicOf(0u);
}
