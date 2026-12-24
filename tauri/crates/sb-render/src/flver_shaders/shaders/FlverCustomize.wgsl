// The colours of a character on its materials. Entry 3 has the colour (with a number of the kind in w), some numbers, and the tiling
// and texture of the mask with a second texture. Entry 4 has three more rows, 5 and 6 the layers of makeup, and 7 their masks and the
// textures of a decal and a burn. Textures that aren't there are 0.

// The mask, which the gloss of hair needs later
var<private> customizeMask: vec4<f32>;
// How thick body hair is
var<private> hairDensity: f32 = 1.0;

// The iris lies below the cornea by a height map, so what is seen of it moves with the view. In 32 steps down the line of sight.
fn ApplyIrisParallax() {
    let heights = Bits(3u, 2u).w;
    // y: the depth, zw: the tiling of the heights
    let b = Row(4u, 1u);
    if heights == 0u || b.y <= 0.0 {
        return;
    }
    let sight = vec2<f32>(dot(viewDirection, normalize(pixel.binormal)), dot(viewDirection, normalize(pixel.tangent)));
    let offset = b.y * sight / max(dot(viewDirection, normalize(pixel.normal)), 0.05);

    // Where the line is and how high the iris is there, 1 at the top
    var line = 1.0;
    var height = 1.0;
    var lineBefore = 1.0;
    var heightBefore = 1.0;
    for (var i = 1; i <= 32; i++) {
        lineBefore = line;
        heightBefore = height;
        let part = f32(i) / 32.0;
        line = 1.0 - part;
        let h = SampleNear(heights, saturate(uvs[0] - offset * part), b.zw);
        height = 0.8 * h.r + 0.05 * h.a;
        if height > line {
            break;
        }
    }
    // Between the last two steps
    let before = heightBefore - lineBefore;
    let after = height - line;
    var t = 1.0;
    if abs(after - before) > 1e-5 {
        t = saturate(before / (before - after));
    }
    let uv = saturate(uvs[0] - offset * (1.0 - lineBefore + t * (lineBefore - line)));
    uvs[0] = uv;
    uvs[1] = uv;
}

fn SampleCustomizeMask() -> vec4<f32> {
    let mask = Bits(3u, 2u).z;
    if mask != 0u {
        return Sample(mask, 0u, Row(3u, 2u).xy);
    }
    // Until it is there an eye has no iris, and others are as if all of them had the colour
    return vec4<f32>(select(1.0, 0.0, customize == CUSTOMIZE_EYE));
}

fn CustomizeAlbedo(albedo: vec4<f32>) -> vec4<f32> {
    let color = Row(3u, 0u);
    let params = Row(3u, 1u);
    let second = Bits(3u, 2u).w;
    let mask = SampleCustomizeMask();
    customizeMask = mask;
    var rgb = albedo.rgb;
    switch customize {
        case CUSTOMIZE_HAIR: {
            // Darker towards the roots, with white hairs in between
            var root = 1.0;
            if params.z != 0.0 {
                root = select(mask.z, mask.y, params.y < 1.5);
            }
            let hair = saturate(root * pixel.color.rgb + 1.0 - color.w) * color.rgb;
            let white = saturate(pow(max(params.x * 2.5 * mask.x, 0.0), 5.0));
            rgb = saturate(mix(hair, vec3<f32>(0.797109, 0.759483, 0.722847), white));
        }
        case CUSTOMIZE_SKIN: {
            // What the textures have as the colour of skin becomes the chosen one
            let tinted = rgb * color.rgb * vec3<f32>(4.476997, 7.839386, 11.208877);
            rgb = SkinAlbedo(mix(tinted, rgb, mask.z), mask);
        }
        case CUSTOMIZE_EYE: {
            // The white, the pupil, the iris, and the cataract over the pupil
            rgb *= color.rgb;
            rgb = mix(rgb, vec3<f32>(params.w), mask.y);
            rgb = mix(rgb, params.rgb, mask.x);
            rgb = saturate(mix(rgb, Row(4u, 0u).rgb, color.w * mask.y));
        }
        case CUSTOMIZE_SHADE: {
            // The shadow around the eyes
            rgb = mix(color.rgb, vec3<f32>(1.0), rgb);
        }
        case CUSTOMIZE_BODY_HAIR: {
            rgb = color.rgb;
            hairDensity = select(mask.x + params.x, mask.x * (1.0 + 4.0 * params.x), params.x < 0.0);
        }
        case CUSTOMIZE_EYE_PATCH: {
            // Under the cloth or leather, whose texture is 1 / 4.55 on average
            var cloth = vec3<f32>(1.0);
            if second != 0u {
                cloth = Sample(second, 0u, params.yz).rgb * 4.55;
            }
            rgb = saturate(cloth * mix(rgb, rgb * 3.0 * color.rgb, mask.x));
        }
        case CUSTOMIZE_FACE_GEN: {
            rgb = FaceGenAlbedo(albedo, mask.rgb, color.rgb, params, second);
        }
        case CUSTOMIZE_HAIR_TINT: {
            let hair = saturate(sqrt(max(rgb, vec3<f32>(0.0))) * color.rgb);
            rgb = hair * hair;
        }
        case CUSTOMIZE_EYE_TINT: {
            // Alpha is where the iris is
            rgb = mix(rgb, rgb * color.rgb, saturate(albedo.a));
        }
        default: {}
    }
    return vec4<f32>(rgb, albedo.a);
}

// Dark Souls 3's face and body, each moved by the colour, meet where the vertex alpha says. The first is a texture that the
// FaceGen Editor draws.
fn FaceGenAlbedo(albedo: vec4<f32>, drawn: vec3<f32>, color: vec3<f32>, params: vec4<f32>, second: u32) -> vec3<f32> {
    var face = albedo.rgb;
    if Bits(3u, 2u).z != 0u {
        face = drawn;
    }
    // Only the iris of an eye has the colour
    let offset = color * select(1.0, albedo.a, params.x > 0.5);
    let faceSkin = saturate(sqrt(max(face, vec3<f32>(0.0))) + offset);
    if second == 0u {
        return faceSkin * faceSkin;
    }
    var body = face;
#ifdef LAYERS
    body = Sample(second, 1u, params.yz).rgb;
#endif
    let bodySkin = saturate(sqrt(max(body, vec3<f32>(0.0))) + offset);
    return mix(faceSkin * faceSkin, bodySkin * bodySkin, saturate(pixel.color.a));
}

fn SkinAlbedo(plain: vec3<f32>, mask: vec4<f32>) -> vec3<f32> {
    var skin = plain;
    let info = Bits(7u, 0u);
    let tiling = Row(7u, 1u);
    var masks = array<vec4<f32>, 2>(vec4<f32>(0.0), vec4<f32>(0.0));
    if info.x != 0u {
        masks[0] = Sample(info.x, 0u, tiling.xy);
    }
    if info.y != 0u {
        masks[1] = Sample(info.y, 0u, tiling.zw);
    }
    for (var i = 0u; i < min(info.w, 6u); i++) {
        // 5 bits for each layer: which mask, its channel, and how the layer is laid on
        let bits = (info.z >> (5u * i)) & 31u;
        let layer = Row(5u, i);
        let amount = layer.w * masks[bits & 1u][(bits >> 1u) & 3u];
        switch bits >> 3u {
            case 0u: { skin *= mix(vec3<f32>(1.0), layer.rgb, saturate(amount)); }
            case 1u: { skin = mix(skin, layer.rgb, saturate(amount)); }
            // With sharp edges, for lines
            default: { skin = mix(skin, layer.rgb, saturate(pow(max(amount, 0.0), 8.0))); }
        }
    }

    let stubble = Bits(3u, 2u).w;
    if stubble != 0u {
        let params = Row(3u, 1u);
        skin *= mix(vec3<f32>(1.0), Sample(stubble, 0u, params.yz).rgb, saturate(params.x) * mask.y);
    }
#ifdef LAYERS
    let textures = Bits(7u, 2u);
    let relief = Row(4u, 2u);
    if textures.x != 0u {
        skin = mix(skin, Row(4u, 0u).rgb, saturate(DecalMask(textures.y, relief.xy) * SampleDecal(textures.x, PlaceDecal()).a));
    }
    if textures.z != 0u && textures.w != 0u {
        let shape = Sample(textures.w, 1u, relief.zw).a;
        skin = mix(skin, Sample(textures.z, 1u, relief.xy).rgb, saturate(shape * Row(4u, 1u).y));
    }
#endif
    return saturate(skin);
}

#ifdef LAYERS
// How the second UV set is turned, scaled and maybe mirrored about its middle to that of a decal
struct DecalPlace {
    turn: mat2x2<f32>,
    scale: vec2<f32>,
    offset: vec2<f32>,
}

fn PlaceDecal() -> DecalPlace {
    let scale = Row(4u, 0u).w;
    // xy: offset, z: angle, w: -1 if it is mirrored
    let place = Row(4u, 1u);
    let s = sin(place.z);
    let c = cos(place.z);
    return DecalPlace(mat2x2<f32>(c, s, -s, c), vec2<f32>(place.w * scale, scale), place.xy);
}

fn SampleDecal(tex: u32, place: DecalPlace) -> vec4<f32> {
    let tiling = Row(4u, 2u).zw;
    let uv = saturate(place.turn * (place.scale * (uvs[1] - 0.5 + place.offset)) + 0.5) * tiling;
    let dx = place.turn * (place.scale * uvDx[1]) * tiling;
    let dy = place.turn * (place.scale * uvDy[1]) * tiling;
    return SampleTextureGrad(tex, anisoLinearSampler, uv, dx, dy);
}

fn DecalMask(tex: u32, tiling: vec2<f32>) -> f32 {
    if tex == 0u {
        return 1.0;
    }
    return Sample(tex, 0u, tiling).x;
}

// The normals of a skin's burn and decal. They are on the second UV set, whose axes no vertex has, so these come from how it changes
// between the pixels.
fn SkinRelief(normal: vec3<f32>) -> vec3<f32> {
    let textures = Bits(7u, 2u);
    let hasDecal = textures.x != 0u;
    let hasBurn = textures.z != 0u && textures.w != 0u;
    if !hasDecal && !hasBurn {
        return normal;
    }
    var N = normal;
    let across = cross(positionDy, N);
    let down = cross(N, positionDx);
    var T = across * uvDx[1].x + down * uvDy[1].x;
    var B = across * uvDx[1].y + down * uvDy[1].y;
    let lengthSquared = max(dot(T, T), dot(B, B));
    if lengthSquared <= 1e-20 {
        return N;
    }
    let scale = inverseSqrt(lengthSquared);
    T *= scale;
    B *= scale;
    let relief = Row(4u, 2u);
    if hasBurn {
        let burn = Sample(textures.w, 1u, relief.zw);
        let xyz = WithZ(burn.xy * 2.0 - 1.0);
        let burnt = normalize(xyz.x * T + xyz.y * B + xyz.z * N);
        N = normalize(mix(N, burnt, saturate(burn.a * Row(4u, 1u).y)));
    }
    if hasDecal {
        let place = PlaceDecal();
        let decal = SampleDecal(textures.x, place);
        // Back into the space of the UV set
        var xy = transpose(place.turn) * (decal.xy * 2.0 - 1.0);
        xy.x *= Row(4u, 1u).w;
        N = normalize(N + saturate(DecalMask(textures.y, relief.xy) * decal.a) * (xy.x * T + xy.y * B));
    }
    return N;
}
#endif

// The gloss of hair: less where the mask's blue is
fn HairRoughness(roughness: f32) -> f32 {
    let shininess = Row(4u, 1u).x;
    if shininess < 0.0 {
        return roughness;
    }
    let scale = select(5.0, 2.0, Row(3u, 1u).y < 1.5);
    return 1.0 - saturate(scale * (1.0 - customizeMask.z)) * shininess;
}
