// Water, and the snow of Dark Souls Remastered. A material has only one of the three, in entries 11 and 12.

// How far the view goes through water where the depth behind it isn't known, in metres
const WATER_ASSUMED_DEPTH: f32 = 2.0;
const WATER_OPAQUE_DEPTH: f32 = 10000.0;
// The share of light that comes back up
const WATER_SCATTER_PHASE: f32 = 0.25;

// The light of the sun with its intensity
fn SunLight() -> vec3<f32> {
    return lightingSets[lightingSet].sun.color.rgb * lightingSets[lightingSet].sun.color.a;
}

// The distance along the view of a value of the depth buffer
fn ViewDepth(depth: f32) -> f32 {
    let projection = sceneparam.projection;
    if SceneIsOrthographic() {
        // Behind the camera it is below 0
        return (depth - projection[3][2]) / projection[2][2];
    }
    return abs(projection[3][2] / (depth * projection[2][3] - projection[2][2]));
}

// How far it is through the water to what is behind
fn WaterThickness() -> f32 {
    if !isTransparent {
        return WATER_OPAQUE_DEPTH;
    }
    if sceneparam.sceneDepthTexture == 0u {
        return WATER_ASSUMED_DEPTH;
    }
    let last = vec2<i32>(textureDimensions(sceneDepth)) - 1;
    let behind = textureLoad(sceneDepth, clamp(vec2<i32>(pixel.position.xy), vec2<i32>(0), last), 0);
    return max(ViewDepth(behind) - ViewDepth(pixel.position.z), 0.0);
}

// Entry 11 of water. 0: tiling and movement of the finer ripples, 1: xy how far the first normal's blue bends them, z their strength,
// w the gloss, 2: a tint, with 1 in w if the colour is that of a volume. 12: what a volume scatters, with how fast it fades in at the
// shore, and what it absorbs.

fn WaterNormal(normal: vec3<f32>) -> vec3<f32> {
    let tiling = Row(11u, 0u);
    let bend = Row(11u, 1u);
    let at = uvs[0] + tiling.zw * ScrollTime() + bend.xy * saturate(normal.z);
    let ripple = SampleNear(LayerTexture(NORMAL, 1u), at, tiling.xy).xy;
    return vec3<f32>(normal.xy + (ripple - 0.5) * bend.z, bend.w);
}

fn IsVolumeWater() -> bool {
    return IsWater() && Row(11u, 2u).w > 0.5;
}

// The colour and opacity of water with what its surface reflects. Blending lets as much through of each colour, so the least of
// them is left to it. The rest of what comes through is added as if the sky were behind, as nothing else is known.
fn WaterVolume(s: Surface, reflection: vec3<f32>, thickness: f32) -> vec4<f32> {
    let scatter = Row(12u, 0u).rgb;
    let extinction = scatter + Row(12u, 1u).rgb;
    let transmitted = exp(-extinction * thickness);
    let fresnel = 0.02 + 0.98 * pow(1.0 - saturate(dot(s.N, s.V)), 5.0);

    let sky = AmbientBase(s.N) * sceneparam.ambientLightMult * sceneparam.indirectLightMult;
    let sun = SunLight() * sceneparam.directLightMult * saturate(dot(s.N, -SunTravel()));
    let light = (sky + sun) * sceneparam.sceneBrightness;
    let albedo = Row(11u, 2u).rgb * scatter / max(extinction, vec3<f32>(1e-4));
    let scattered = albedo * light * WATER_SCATTER_PHASE * (1.0 - transmitted);

    let through = transmitted * (1.0 - fresnel);
    let blended = min(through.r, min(through.g, through.b));
    let color = reflection + scattered * (1.0 - fresnel) + (through - blended) * sky * sceneparam.sceneBrightness;
    let alpha = max(1.0 - blended, 0.001);
    return vec4<f32>(color / alpha, alpha);
}

// Thinner towards the shore
fn WaterEdge(thickness: f32) -> f32 {
    return saturate(thickness * Row(12u, 0u).w);
}

// Dark Souls Remastered draws the heights of snow and waves into a target of their own: one texture, three times. In entry 12 are the
// three tilings and weights, and in halves how each moves. `offset` is on the first UV set.
fn LayeredHeight(offset: vec2<f32>) -> f32 {
    let tex = LayerTexture(NORMAL, 2u);
    if tex == TEXTURE_FLAT_NORMAL {
        return 1.0;
    }
    let tilings = Row(12u, 0u);
    let weights = Row(12u, 1u);
    var scrolls = array<vec2<f32>, 3>(
        unpack2x16float(Bits(12u, 0u).w),
        unpack2x16float(Bits(12u, 1u).w),
        unpack2x16float(Bits(12u, 2u).x),
    );
    var height = 0.0;
    for (var i = 0u; i < 3u; i++) {
        if weights[i] != 0.0 {
            let uv = (uvs[0] + offset) * tilings[i] + scrolls[i] * ScrollTime();
            let texel = SampleTextureGrad(tex, anisoLinearSampler, uv, uvDx[0] * tilings[i], uvDy[0] * tilings[i]);
            let stored = StoredFromSrgb(texel.rgb);
            height += (stored.r + stored.g + stored.b) / 3.0 * weights[i];
        }
    }
    return height;
}

// Entry 11 of water that reflects. 0: its colour, 1: power, bias and scale of the fresnel, and the power of highlights, 2: the
// colour of what it reflects, and how high its waves are. y of entry 12's third row: below which vertex alpha it fades out.

// The waves are the slope of the height
fn ReflectWaterNormal() -> vec3<f32> {
    let delta = 1.0 / 1024.0;
    let height = LayeredHeight(vec2<f32>(0.0));
    let beside = vec2<f32>(LayeredHeight(vec2<f32>(delta, 0.0)), LayeredHeight(vec2<f32>(0.0, delta)));
    let slope = (beside - height) / delta * Row(11u, 2u).w;

    let N = normalize(pixel.normal);
    let across = cross(positionDy, N);
    let down = cross(N, positionDx);
    let area = dot(positionDx, across);
    if abs(area) < 1e-12 {
        return N;
    }
    return normalize(N - (dot(slope, uvDx[0]) * across + dot(slope, uvDy[0]) * down) / area);
}

fn ReflectWaterColor(s: Surface, reflection: vec3<f32>) -> vec4<f32> {
    let color = Row(11u, 0u);
    let curve = Row(11u, 1u);
    let p = pow(max(1.0 - max(dot(s.N, s.V), 0.0), 0.0), curve.x);
    let fresnel = saturate((p + curve.y * (1.0 - p)) * curve.z);
    let sun = lightingSets[lightingSet].sun.specColor;
    let highlight = pow(max(dot(reflect(-s.V, s.N), -SunTravel()), 0.0), curve.w) * sun.rgb * sun.a
        * sceneparam.directLightMult * sceneparam.sceneBrightness;
    let tint = saturate(pixel.color.a * color.a);
    let all = (1.0 - fresnel) * tint * color.rgb * sceneparam.sceneBrightness
        + fresnel * reflection * Row(11u, 2u).rgb + highlight;
    // Blending does the share of what is behind
    let alpha = 1.0 - (1.0 - tint) * (1.0 - fresnel);
    let fadeBegin = max(Row(12u, 2u).y, 1e-4);
    let edge = saturate(min(pixel.color.a, fadeBegin) / fadeBegin);
    return vec4<f32>(all * pixel.color.rgb / max(alpha, 1e-4), alpha * edge);
}

struct SnowCovered {
    albedo: vec3<f32>,
    F0: vec3<f32>,
    roughness: f32,
    normal: vec3<f32>,
}

// Entry 11 of snow. 0: its colour and roughness, 1: how much of a metal it is, its F0, and from which height it covers and how fast,
// 2: tiling and strength of its normal.
fn CoverWithSnow(below: SnowCovered) -> SnowCovered {
    let color = Row(11u, 0u);
    let surface = Row(11u, 1u);
    let cover = saturate((pixel.color.a * LayeredHeight(vec2<f32>(0.0)) - surface.z) * surface.w);
    if cover <= 0.0 {
        return below;
    }
    let detail = Row(11u, 2u);
    var bend = vec2<f32>(0.0);
    let tex = LayerTexture(NORMAL, 1u);
    if tex != TEXTURE_FLAT_NORMAL {
        bend = (Sample(tex, 0u, detail.xy).xy * 2.0 - 1.0) * detail.z;
    }
    return SnowCovered(
        mix(below.albedo, color.rgb * (1.0 - surface.x), cover),
        mix(below.F0, mix(vec3<f32>(surface.y), color.rgb, surface.x), cover),
        mix(below.roughness, color.w, cover),
        normalize(mix(below.normal, ToWorld(normalize(vec3<f32>(bend, 1.0))), cover)),
    );
}
