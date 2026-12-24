// The paint of Armored Core VI: a mask gives each place of a part a colour of the player and a kind of metal, and up to four layers of
// wear and dirt lie over that. The record has 45 rows from entry 3 on, as Writer::paint in record.rs writes them.

// What PaintAlbedo finds besides the albedo
var<private> paintNormal: vec3<f32>;
var<private> paintGloss: f32;
var<private> paintMetallic: f32;

// As the graphics card of the game does it, which has 0 for the power of 0 and of what is below
fn PaintPow(x: f32, p: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    return exp2(log2(x) * p);
}

fn SampleOr(tex: u32, tiling: vec2<f32>, other: vec4<f32>) -> vec4<f32> {
    if tex == 0u {
        return other;
    }
    return Sample(tex, 0u, tiling);
}

const FLAT_PAINT: vec4<f32> = vec4<f32>(0.5, 0.5, 0.0, 1.0);

// How much of a layer shows. `bits`: what it is made of, its curve, and what comes after. w: factor, power, scale, and the power again.
fn PaintWeight(bits: u32, w: vec4<f32>, own: vec4<f32>, ownAlpha: f32, wear: f32, painted: f32) -> f32 {
    var x: f32;
    switch bits & 0xFFu {
        case 0u: { return 0.0; }
        case 1u: { x = 1.0 - w.x * wear * own.b; }
        case 2u: { x = 1.0 - w.x * wear * wear * own.b; }
        case 3u: { x = 1.0 - w.x * own.b * PaintPow(1.0 - ownAlpha, w.y); }
        case 4u: { x = w.x * ownAlpha; }
        case 5u: { x = w.x * own.b; }
        case 6u: { x = w.x * (1.0 - own.b); }
        default: { x = w.x * own.a; }
    }
    var weight: f32;
    if ((bits >> 8u) & 0xFFu) == 0u {
        weight = saturate(PaintPow(w.z * x, w.w));
    } else {
        weight = saturate(PaintPow(x, w.w) * w.z);
    }
    switch (bits >> 16u) & 0xFFu {
        case 1u: { return mix(own.a, weight, painted); }
        case 2u: { return weight * painted; }
        case 3u: { return 1.0 - weight; }
        default: { return weight; }
    }
}

// The number of one of eight codes in a texture
fn PaintCode(value: f32) -> f32 {
    return (value - 0.025) * 8.0;
}

fn PaintAlbedo(own: vec4<f32>) -> vec4<f32> {
    let ownNormal = SampleLayer(NORMAL, 0u);
    let textures = Bits(3u, 0u);
    let more = Bits(3u, 1u);
    let values = Row(3u, 2u);
    let maskTiling = Row(3u, 3u);

    // Red: which colour, and counted the other way which metal. Green: how much paint there is.
    var mask = SampleOr(Low(textures.x), maskTiling.xy, vec4<f32>(0.0));
    if (more.z & 2u) != 0u {
        mask = vec4<f32>(StoredFromSrgb(mask.rgb), mask.a);
    }
    let code = PaintCode(mask.r);
    let slot = u32(clamp(round(code), 0.0, 5.0));
    let metal = u32(clamp(round(5.0 - code), 0.0, 4.0));

    let unpainted = Row(3u, 9u);
    let wear = 1.0 - unpainted.w * PaintPow(ownNormal.a, Row(3u, 10u).x);
    let color = Row(3u, 27u + slot);
    var paint = color.rgb;
    if (more.z & 1u) != 0u && High(textures.x) != 0u {
        var camo = Sample(High(textures.x), 0u, maskTiling.zw).rgb;
        if (more.z & 4u) != 0u {
            camo = StoredFromSrgb(camo);
        }
        let which = u32(clamp(round(PaintCode(camo.r)), 0.0, 5.0));
        paint = mix(paint, Row(3u, 33u + which).rgb, values.w * color.w);
    }

    let baseTiling = Row(3u, 4u);
    let base = SampleOr(Low(textures.y), baseTiling.xy, vec4<f32>(1.0));
    let baseNormal = SampleOr(High(textures.y), baseTiling.zw, FLAT_PAINT);
    // 5 numbers for the metals, then 5 for their gloss
    let glossAt = metal + 5u;
    var rgb = mix(unpainted.rgb, paint, mask.g) * base.rgb;
    var metallic = Row(3u, 11u + (metal >> 2u))[metal & 3u];
    var gloss = baseNormal.b + Row(3u, 11u + (glossAt >> 2u))[glossAt & 3u];
    var normal = baseNormal.rg;

    let kinds = Bits(3u, 25u);
    let layerGloss = Row(3u, 19u);
    var layerTextures = array<u32, 4>(textures.z, textures.w, more.x, more.y);
    for (var i = 0u; i < 4u; i++) {
        let weight = PaintWeight(kinds[i], Row(3u, 21u + i), ownNormal, own.a, wear, mask.g);
        if weight > 0.0 {
            let tiling = Row(3u, 5u + i);
            let layerColor = Row(3u, 15u + i);
            let albedo = SampleOr(Low(layerTextures[i]), tiling.xy, vec4<f32>(1.0));
            let layerNormal = SampleOr(High(layerTextures[i]), tiling.zw, FLAT_PAINT);
            rgb = mix(rgb, layerColor.rgb * albedo.rgb, weight);
            metallic = mix(metallic, layerColor.w, weight);
            gloss = mix(gloss, layerGloss[i] + layerNormal.b, weight);
            normal = mix(normal, layerNormal.rg, weight);
        }
        // After the dirt
        if i == 1u {
            gloss = mix(gloss, 2.0 * ownNormal.b * gloss, values.z);
        }
    }

    // Its z is that of the layers alone
    let xyz = WithZ(normal * 2.0 - 1.0);
    paintNormal = vec3<f32>(xyz.xy + values.y * (ownNormal.rg * 2.0 - 1.0), xyz.z);
    paintGloss = saturate(gloss);
    paintMetallic = saturate(metallic);
    let glow = Row(3u, 39u + slot).rgb;
    return vec4<f32>(saturate(glow * mask.g + values.x * own.rgb * rgb), 1.0);
}
