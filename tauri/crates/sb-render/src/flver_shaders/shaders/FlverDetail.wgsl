// Small textures that are tiled over a material, and what glows and flows. Entry 8 has the first detail, 15 to 18 those over it, and 19
// what back faces have instead. Detail textures are 1 / 4.55 on average, so that their products are as bright as before.

const NEUTRAL_DETAIL: vec3<f32> = vec3<f32>(1.0 / 4.55);

struct StackLayer {
    color: vec3<f32>,
    // Of the map that weighs the layers: scale, bias, power and channel, with flags above the channel
    weight: vec4<f32>,
    tiling: vec2<f32>,
    albedo: u32,
    normal: u32,
    weightMap: u32,
}

const LAYER_INVERTED: u32 = 4u;
// Over the finished albedo, not over the other details
const LAYER_REPLACES: u32 = 8u;
// Weighed by the alpha of its own albedo
const LAYER_OWN_ALPHA: u32 = 16u;

fn DetailLayer(i: u32) -> StackLayer {
    let last = Bits(15u + i, 2u);
    return StackLayer(Row(15u + i, 0u).rgb, Row(15u + i, 1u), Row(15u + i, 2u).xy, Low(last.z), High(last.z), last.w);
}

fn IsOverAll(layer: StackLayer) -> bool {
    return (u32(layer.weight.w) & LAYER_REPLACES) != 0u;
}

// Bits of entry 8's third number of textures: how the albedo is laid on, how many layers there are, and that entries 15 to 19 are there
fn DetailFlags() -> u32 {
    return Bits(8u, 2u).z;
}

fn DetailLayerCount() -> u32 {
    return min((DetailFlags() >> 8u) & 7u, 4u);
}

fn HasDetail() -> bool {
    return hasDetail && HasFeature(FEATURE_OVERLAYS);
}

// The back of a cloth, with textures of its own
fn IsDetailBack() -> bool {
    return !isFront && (DetailFlags() & 2048u) != 0u && Bits(19u, 2u).z != 0u;
}

fn DetailWeights(count: u32) -> vec4<f32> {
    var weights = vec4<f32>(0.0);
    if count == 0u {
        return weights;
    }
    // Until it is there, layers that it weighs stay away
    let mapTexture = Bits(15u, 2u).w;
    var map = vec4<f32>(0.0);
    if mapTexture != 0u {
        map = Sample(mapTexture, 0u, Row(1u, 1u).zw);
    }
    for (var i = 0u; i < count; i++) {
        let layer = DetailLayer(i);
        let flags = u32(layer.weight.w);
        if (flags & LAYER_OWN_ALPHA) != 0u {
            if layer.albedo != 0u {
                weights[i] = Sample(layer.albedo, 0u, layer.tiling).a;
            }
        } else if mapTexture != 0u {
            let weight = saturate(pow(max(layer.weight.x * map[flags & 3u] + layer.weight.y, 0.0), layer.weight.z));
            weights[i] = select(weight, 1.0 - weight, (flags & LAYER_INVERTED) != 0u);
        }
    }
    return weights;
}

fn DetailedAlbedo(albedo: vec3<f32>) -> vec3<f32> {
    if IsDetailBack() {
        let back = DetailLayer(4u);
        if back.albedo == 0u {
            return albedo;
        }
        return saturate(Sample(back.albedo, 0u, back.tiling).rgb * back.color);
    }
    let textures = Bits(8u, 2u);
    let count = DetailLayerCount();
    if textures.x == 0u && count == 0u {
        return albedo;
    }
    var detail = NEUTRAL_DETAIL;
    if textures.x != 0u {
        detail = Sample(textures.x, 0u, Row(8u, 0u).xy).rgb;
    }
    let isLaidOver = (textures.z & 0xFFu) == 1u;
    // One that is laid over is only tinted with others over it, as in the C#
    if !isLaidOver || count > 0u {
        detail *= Row(8u, 1u).rgb;
    }
    let weights = DetailWeights(count);
    for (var i = 0u; i < count; i++) {
        let layer = DetailLayer(i);
        if !IsOverAll(layer) {
            var color = NEUTRAL_DETAIL;
            if layer.albedo != 0u {
                color = Sample(layer.albedo, 0u, layer.tiling).rgb;
            }
            detail = mix(detail, color * layer.color, weights[i]);
        }
    }
    if isLaidOver {
        // Laid over by a strength, darker where the detail is dark
        let strength = bitcast<f32>(textures.w);
        let gray = pow(max(detail, vec3<f32>(0.0)), vec3<f32>(0.454));
        let over = albedo + strength * (gray - 0.5) * (detail - albedo);
        return saturate(over + strength * (0.5 - gray) * (detail - over));
    }
    var detailed = albedo * detail * 4.55;
    for (var i = 0u; i < count; i++) {
        let layer = DetailLayer(i);
        if IsOverAll(layer) && layer.albedo != 0u {
            detailed = mix(detailed, Sample(layer.albedo, 0u, layer.tiling).rgb * layer.color, weights[i]);
        }
    }
    return saturate(detailed);
}

// What the details add to the x and y of the normal
fn DetailNormal() -> vec2<f32> {
    if IsDetailBack() {
        let back = DetailLayer(4u);
        if back.normal == 0u {
            return vec2<f32>(0.0);
        }
        return Sample(back.normal, 0u, back.tiling).xy * 2.0 - 1.0;
    }
    let texture = Bits(8u, 2u).y;
    let count = DetailLayerCount();
    if texture == 0u && count == 0u {
        return vec2<f32>(0.0);
    }
    var normal = vec2<f32>(0.5);
    if texture != 0u {
        normal = Sample(texture, 0u, Row(8u, 0u).zw).xy;
    }
    let weights = DetailWeights(count);
    for (var i = 0u; i < count; i++) {
        let layer = DetailLayer(i);
        var own = vec2<f32>(0.5);
        if layer.normal != 0u {
            own = Sample(layer.normal, 0u, layer.tiling).xy;
        }
        normal = mix(normal, own, weights[i]);
    }
    return (normal * 2.0 - 1.0) * Row(8u, 1u).w;
}

// Lava and the like, of entries 9 and 10: one texture that flows two ways, where the red of one bends a third sample
fn MagmaGlow() -> vec3<f32> {
    let info = Bits(10u, 2u);
    if info.x == 0u {
        return vec3<f32>(0.0);
    }
    // xy: the way it flows, zw: its scale
    let flow0 = Row(9u, 0u);
    let flow1 = Row(9u, 1u);
    // xy: tiling, z: strength, w: power
    let tiling = Row(9u, 2u);
    let sample0 = SampleScrolled(info.x, 0u, tiling.xy * flow0.zw, flow0.xy);
    let sample1 = SampleScrolled(info.x, 0u, tiling.xy * flow1.zw, flow1.xy);
    let red = select(sample1.r, sample0.r, info.y == 0u);
    let green = select(sample0.g, sample1.g, info.y == 0u);
    let blue = SampleNear(info.x, uvs[0] + Row(10u, 0u).xy * red, tiling.xy).b;
    let glow = red * green * pow(max(tiling.z * blue, 0.001), (green + 0.5) * tiling.w);
    let color = Row(10u, 1u);
    return min(glow * color.rgb, vec3<f32>(color.w));
}

#ifdef LAYERS
// Fur as shells: the second layer has the strands, whose alpha is what is left out. `albedo` is the first.
fn FurAlbedo(albedo: vec3<f32>) -> vec4<f32> {
    let strands = SampleLayer(ALBEDO, 1u);
    var fur = albedo * strands.rgb * 4.55;
    // A third layer may show where a mask says
    let mask = BlendMaskTexture();
    let third = LayerTexture(ALBEDO, 2u);
    if mask > 3u && third > 3u {
        let tiling = Row(1u, 1u).xy;
        fur *= 4.55 * mix(0.2196, Sample(third, 0u, tiling).r, Sample(mask, 0u, tiling).r);
    }
    let dither = (OrderedDither(pixel.position) - 0.5) * Row(2u, 0u).w;
    return vec4<f32>(saturate(fur), strands.a * pixel.color.a + dither);
}

// Each strand bends the normal below it, and says how glossy it is. Many only have the normals of the strands.
fn FurNormal(below: vec3<f32>) -> vec3<f32> {
    var normal = below;
    if LayerTexture(NORMAL, 0u) == TEXTURE_FLAT_NORMAL {
        normal = vec3<f32>(0.5, 0.5, normal.z);
    }
    if LayerTexture(NORMAL, 1u) != TEXTURE_FLAT_NORMAL {
        let strands = SampleLayer(NORMAL, 1u).xyz;
        normal = vec3<f32>(normal.xy + strands.xy - 0.5, strands.z);
    }
    return normal;
}
#endif
