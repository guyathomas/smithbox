// The energy effects of Armored Core VI: blades, wings and thrusters. They only give off light. The record has 18 rows from entry 4 on,
// as Writer::laser in record.rs writes them.

const LASER_RIM: u32 = 1u;
const LASER_EXTRA: u32 = 2u;

// How a texture is taken: twice, moved by the distortion at two times, and faded from one to the other so that no jump shows
struct LaserFlow {
    offsets: array<vec2<f32>, 2>,
    between: f32,
    // The bits of the flags that say which textures hold numbers, though the card takes them for colours
    flags: u32,
}

// Black until it is there. `scale` is what the UV was scaled by.
fn LaserTexture(tex: u32, isStored: bool, uv: vec2<f32>, tiling: vec2<f32>, scale: f32) -> vec4<f32> {
    if tex == 0u {
        return vec4<f32>(0.0);
    }
    let size = tiling * scale;
    let c = SampleTextureGrad(tex, anisoLinearSampler, uv * tiling, uvDx[0] * size, uvDy[0] * size);
    if isStored {
        return vec4<f32>(StoredFromSrgb(c.rgb), c.a);
    }
    return c;
}

fn LaserFlowing(flow: LaserFlow, tex: u32, bit: u32, uv: vec2<f32>, tiling: vec2<f32>, scale: f32) -> vec4<f32> {
    let isStored = ((flow.flags >> bit) & 1u) != 0u;
    return mix(
        LaserTexture(tex, isStored, uv + flow.offsets[0], tiling, scale),
        LaserTexture(tex, isStored, uv + flow.offsets[1], tiling, scale),
        flow.between,
    );
}

#ifdef DEFORM
// The light and the opacity
fn LaserSurface() -> vec4<f32> {
    // Edge and core, distortion and flow, mask and extra, and flags
    let textures = Bits(4u, 0u);
    let tilingEdgeCore = Row(4u, 1u);
    let tilingDistortFlow = Row(4u, 2u);
    let tilingMaskExtra = Row(4u, 3u);
    let core = Row(4u, 4u);             // w: intensity
    let edge = Row(4u, 5u);             // w: speed
    let flowColor = Row(4u, 6u);        // w: strength
    let extra = Row(4u, 7u);            // w: how much of the edge is in the opacity
    let rim = Row(4u, 8u);              // w: what is added everywhere
    let vertexTint = Row(4u, 9u);       // w: the strength of the rim
    let pulse = Row(4u, 10u);           // floor, offset and rate, w: strength of the distortion
    let facingCurve = Row(4u, 11u);     // rate of the distortion, power and offset face on, offset at the edge
    let fades = Row(4u, 12u);           // power at the edge, near and far of the fade, depth of the soft contact
    let opacity = Row(4u, 13u);         // opacity, cutoff, middle and contrast of the curve
    let curve = Row(4u, 14u);           // gain, power and offset of the rim
    let scrollMaskEdge = Row(4u, 15u);
    let scrollCoreDistort = Row(4u, 16u);
    let scrollFlowExtra = Row(4u, 17u);
    let hasExtra = (textures.w & LASER_EXTRA) != 0u;

    let time = ScrollTime();
    let moved = edge.w * time;
    let uv = pixel.uv.xy;
    let scale = pixel.laser.w;
    let scaled = uv * scale;

    let isStored = ((textures.w >> 4u) & 1u) != 0u;
    let distortion = LaserTexture(Low(textures.y), isStored, uv + scrollCoreDistort.zw * time, tilingDistortFlow.xy, 1.0);
    let phase = fract(2.0 * time * facingCurve.x);
    let offset = vec2<f32>(-pulse.w, pulse.w) * (distortion.xy * 0.5 - 0.25);
    let offsets = array<vec2<f32>, 2>(offset * phase, offset * fract(2.0 * time * facingCurve.x + 0.5));
    let flow = LaserFlow(offsets, abs(phase * 2.0 - 1.0), textures.w);

    let coreLight = LaserFlowing(flow, High(textures.x), 3u, scaled + moved * scrollCoreDistort.xy, tilingEdgeCore.zw, scale);
    let edgeLight = LaserFlowing(flow, Low(textures.x), 2u, uv + moved * scrollMaskEdge.zw, tilingEdgeCore.xy, 1.0);
    var extraLight = vec3<f32>(0.0);
    var a = coreLight.x;
    if hasExtra {
        let at = scaled + moved * scrollFlowExtra.zw;
        extraLight = LaserFlowing(flow, High(textures.z), 7u, at, tilingMaskExtra.zw, scale).rgb * extra.rgb;
        a = edgeLight.x * extra.w + extraLight.x * coreLight.x;
    }

    // How solid it is, by a curve that the vertex alpha gives its contrast
    a *= curve.x;
    let c = pixel.color.a;
    var k = 2.0 * c * a - 0.5;
    if c >= 0.5 {
        k = 0.5 - 2.0 * (1.0 - c) * (1.0 - a);
    }
    k *= opacity.w;
    k = saturate(opacity.z + k * select(1.0 - opacity.z, opacity.z, k > 0.0));

    // It fades near the camera, at its edges, face on, and where it meets something
    let facing = dot(viewDirection, FaceNormal());
    let away = distance(sceneparam.eye.xyz, pixel.worldPosition);
    let fade = saturate((away - fades.y) / max(fades.z - fades.y, 0.01));
    var shown = k * k * (3.0 - 2.0 * k) * fade
        * PaintPow(1.0 - saturate(facing - facingCurve.w), max(fades.x, 0.001))
        * (1.0 - PaintPow(1.0 - saturate(facing - facingCurve.z), max(facingCurve.y, 0.001)));
    if isTransparent && sceneparam.sceneDepthTexture != 0u {
        shown *= 1.0 - smoothstep(0.0, 1.0, 1.0 - saturate(WaterThickness() / fades.w));
    }
    let coverage = shown * opacity.x * select(0.0, 1.0, pixel.vertexBlend.w < opacity.y);

    // The core, the edge by TEXCOORD3, the colour of the vertices by TEXCOORD1, and the pulse over that where the mask is
    var color = mix(core.rgb * coreLight.rgb, edge.rgb * edgeLight.rgb, pixel.laser.xyz) + extraLight;
    color = mix(color, vertexTint.rgb, pixel.vertexBlend.xyz);
    let beat = saturate((SmoothTriangle(pulse.z * time) - pulse.x) / max(1.0 - pulse.x, 0.001)) - pulse.y;
    let flowLight = LaserFlowing(flow, High(textures.y), 5u, uv + moved * scrollFlowExtra.xy, tilingDistortFlow.zw, 1.0).rgb;
    let mask = LaserFlowing(flow, Low(textures.z), 6u, scaled + moved * scrollMaskEdge.xy, tilingMaskExtra.xy, scale).r;
    color += mask * flowColor.w * (flowLight * flowColor.rgb * beat - color);
    let alpha = saturate(coverage * color.r);
    if (textures.w & LASER_RIM) != 0u {
        let share = PaintPow(1.0 - saturate(facing - curve.z), max(curve.y, 0.001));
        color += mix(vec3<f32>(rim.w), vertexTint.w * rim.rgb, share);
    }
    return vec4<f32>(max(color * core.w * sceneparam.emissiveMapMult, vec3<f32>(0.0)), alpha);
}
#endif
