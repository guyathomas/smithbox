// Models with their materials. flver_shaders/mod.rs says which variants and entry points there are.

#ifdef WIREFRAME
#include "SceneParams.wgsl"
#include "Wireframe.wgsl"
#endif
#include "FlverVertex.wgsl"
#include "SceneTextures.wgsl"
#include "SceneOutput.wgsl"
#include "FlverMaterial.wgsl"
#include "FlverLayers.wgsl"
#include "FlverCustomize.wgsl"
#include "FlverPaint.wgsl"
#include "FlverDetail.wgsl"
#include "FlverLight.wgsl"
#include "FlverAmbient.wgsl"
#include "FlverShadow.wgsl"
#include "FlverFog.wgsl"
#include "FlverWater.wgsl"
#include "FlverLaser.wgsl"

// In the order of SCENE_FORMATS. Only what is opaque has more than the first written.
struct Written {
    @location(0) color: vec4<f32>,
    @location(1) surface: vec4<f32>,
    @location(2) indirect: vec4<f32>,
    @location(3) reflection: vec4<f32>,
    @location(4) glow: vec4<f32>,
}

const NOTHING: vec4<f32> = vec4<f32>(0.0, 0.0, 0.0, 1.0);

// Values of sceneparam.lightingDebugView. The first three show where the light from around comes from, that light, and how much of
// the sun comes with it.
const VIEW_LIGHT_SOURCE: u32 = 1u;
const VIEW_AMBIENT: u32 = 2u;
const VIEW_SUN_MASK: u32 = 3u;
// Editor mode: only the sun of the view and the environment, without shadows and lights
const VIEW_EDITOR: u32 = 4u;
const VIEW_EDITOR_SURFACE: u32 = 5u;

// A unit vector on an octahedron, laid flat
fn OctahedralEncode(normal: vec3<f32>) -> vec2<f32> {
    let n = normal / (abs(normal.x) + abs(normal.y) + abs(normal.z));
    let folded = (1.0 - abs(n.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), n.xy >= vec2<f32>(0.0));
    return select(folded, n.xy, n.z >= 0.0);
}

// The albedo and opacity with all that changes them, before anything is left out
fn FindAlbedo() -> vec4<f32> {
#ifdef LAYERS
    FindLayerWeights();
#endif
    var albedo = SampleLayers(ALBEDO, true);
    // The texture is how thick a fog is, whose colour is only the material's
    if (UvSetOf(2u) & IS_ALPHA_MASK) != 0u {
        albedo = vec4<f32>(1.0, 1.0, 1.0, albedo.r);
    }
    // Of an instance, as half floats
    if any(pixel.lighting.zw != vec2<u32>(0u)) {
        let tint = vec4<f32>(unpack2x16float(pixel.lighting.z), unpack2x16float(pixel.lighting.w));
        albedo = saturate(albedo * tint);
    }
    if vertexColor == 1u || vertexColor == 2u {
        albedo = vec4<f32>(albedo.rgb * pixel.color.rgb, albedo.a);
    }
    if vertexColor == 2u || vertexColor == 3u {
        albedo.a *= pixel.color.a;
    }
    if customize == CUSTOMIZE_PAINT {
        albedo = PaintAlbedo(albedo);
    } else if customize != 0u {
        albedo = CustomizeAlbedo(albedo);
    }
#ifdef LAYERS
    if IsFur() {
        albedo = FurAlbedo(albedo.rgb);
    }
#endif
    if HasDetail() {
        albedo = vec4<f32>(DetailedAlbedo(albedo.rgb), albedo.a);
    }
    if alphaFromNormal {
        albedo.a = SampleLayer(NORMAL, 0u).a;
    }
    if customize == CUSTOMIZE_BODY_HAIR {
        albedo.a = saturate(SampleLayer(NORMAL, 0u).a * hairDensity);
    }
#ifdef UV3
    // Two textures and the vertex alpha multiply the opacity
    if (UvSetOf(2u) & IS_OPACITY_BLEND) != 0u {
        let tiling = Row(4u, 2u);
        albedo.a *= Sample(BlendMaskTexture(), 1u, tiling.xy).r * Sample(Bits(5u, 2u).w, 2u, tiling.zw).r * saturate(pixel.color.a);
    }
#endif
    return albedo;
}

// What is known of the surface before it is lit
struct Material {
    albedo: vec3<f32>,
    F0: vec3<f32>,
    roughness: f32,
    // In the world, not turned to the side that is seen
    normal: vec3<f32>,
}

// Only requested by the offscreen material oracle. Capture the dry surface
// before metallic energy redistribution, weather and face-normal flipping.
var<private> oracleColor: vec4<f32>;
var<private> oracleSurface: vec4<f32>;

fn FindMaterial(albedo: vec3<f32>) -> Material {
    let normalSample = SampleLayers(NORMAL, blendNormal);
    var normal = NormalSample(normalSample);
    let specular = SampleLayers(SPECULAR, blendSpecular);
    var F0 = specular.rgb;
#ifdef LAYERS
    if IsFur() {
        normal = FurNormal(normal);
    }
#endif
    if IsWater() {
        normal = WaterNormal(normal);
        F0 = vec3<f32>(0.02);
    }

    var roughness = 1.0 - normal.z;
    if HasShininess() {
        roughness = 1.0 - SampleLayers(SHININESS, blendShininess).r;
    }
    // Numbers of Dark Souls Remastered's specular map: roughness, metallic, reflectance and occlusion
    var packed = vec4<f32>(0.0);
    if dsrSpecular == DSR_SPECULAR_COLOR {
        F0 = saturate(specular.rgb * pow(dsrSpecularScale, 2.2));
        roughness = specular.a;
    } else if dsrSpecular == DSR_SPECULAR_PACKED {
        packed = vec4<f32>(StoredFromSrgb(specular.rgb), specular.a);
        roughness = packed.r;
    }
    if customize == CUSTOMIZE_HAIR {
        roughness = HairRoughness(roughness);
    } else if customize == CUSTOMIZE_PAINT {
        roughness = 1.0 - paintGloss;
    }
    roughness = saturate(roughness);

    var bend = normal.xy * 2.0 - 1.0;
    if HasDetail() {
        bend += DetailNormal();
    }
    var tangentNormal = WithZ(bend);
    if customize == CUSTOMIZE_PAINT {
        tangentNormal = paintNormal;
    }
    var worldNormal = ToWorld(TangentNormal(normalize(tangentNormal)));
#ifdef LAYERS
    if customize == CUSTOMIZE_SKIN {
        worldNormal = SkinRelief(worldNormal);
    }
#endif

    oracleColor = vec4<f32>(albedo, 0.0);
    oracleSurface = vec4<f32>(worldNormal * 0.5 + 0.5, 1.0 - roughness);
    var found = Material(albedo, F0, roughness, worldNormal);
    if sceneparam.wetAlbedo.a > 0.0 || sceneparam.wetShininess.y > 0.0 {
        found = MakeWet(found);
    }
    if isMetallic && !IsWater() {
        // A metal reflects its albedo, and anything else 4%
        var metallic: f32;
        if customize == CUSTOMIZE_PAINT {
            metallic = paintMetallic;
        } else {
            metallic = Metallic();
        }
        found.F0 = mix(vec3<f32>(0.04), found.albedo, metallic);
        oracleColor.a = metallic;
        found.albedo *= 1.0 - metallic;
    }
    if dsrSpecular == DSR_SPECULAR_PACKED && !IsWater() {
        let reflectance = saturate(packed.b * 0.2 * dsrSpecularScale);
        found.F0 = mix(vec3<f32>(reflectance), found.albedo, packed.g) * packed.a;
        oracleColor.a = packed.g;
        found.albedo *= (1.0 - packed.g) * packed.a;
    }
    if surfaceKind == SURFACE_SNOW {
        let covered = CoverWithSnow(SnowCovered(found.albedo, found.F0, found.roughness, found.normal));
        found = Material(covered.albedo, covered.F0, covered.roughness, covered.normal);
    }
    if IsReflectWater() {
        // A mirror, so that the light from around is what it reflects
        found = Material(vec3<f32>(0.0), vec3<f32>(1.0), 0.0, ReflectWaterNormal());
    }
    return found;
}

// In rain what looks up gets darker and glossier, walls half as much, and what is under a roof not at all
fn MakeWet(dry: Material) -> Material {
    if IsWater() || IsUnlit() {
        return dry;
    }
    let normal = FaceNormal();
    var exposed = smoothstep(-0.3, 0.3, normal.y);
    if exposed > 0.0 {
        exposed *= RainExposure(normal);
    }
    var wet = dry;
    wet.albedo = mix(dry.albedo, sceneparam.wetAlbedo.rgb, sceneparam.wetAlbedo.a * exposed);
    let gloss = mix(1.0 - dry.roughness, saturate(sceneparam.wetShininess.x), sceneparam.wetShininess.y * exposed);
    wet.roughness = 1.0 - gloss;
    return wet;
}

struct Lit {
    color: vec3<f32>,
    alpha: f32,
    // The part of the colour that it gives off itself
    glow: vec3<f32>,
}

fn LightSurface(s: Surface, albedo: vec4<f32>) -> Lit {
    let view = sceneparam.lightingDebugView;
    let isEditor = view == VIEW_EDITOR || view == VIEW_EDITOR_SURFACE;
    if !isEditor {
        sunShadow = SunShadow(FaceNormal(), SunTravel());
    }
    // First, as it also finds how much of the sun comes through
    let ambient = Ambient(s);
    sunShadow *= probeSunMask;
    var direct = LightOfSun(s);
    if !isEditor {
        direct += LightOfLights(s);
    }
    let around = ambient * sceneparam.indirectLightMult * sceneparam.sceneBrightness;
    var color = direct * sceneparam.directLightMult * sceneparam.sceneBrightness + around;

    if view == VIEW_LIGHT_SOURCE {
        var sources = array<vec3<f32>, 4>(
            vec3<f32>(1.0, 0.1, 0.1),
            vec3<f32>(0.15, 0.35, 1.0),
            vec3<f32>(0.1, 1.0, 0.1),
            vec3<f32>(1.0, 0.9, 0.0),
        );
        // A little darker below, so that shapes can be seen
        color = sources[lightSource] * (0.35 + 0.65 * saturate(s.N.y * 0.5 + 0.5));
    } else if view == VIEW_AMBIENT {
        color = ambientFound;
    } else if view == VIEW_SUN_MASK {
        color = vec3<f32>(probeSunMask);
    }

    var alpha = 1.0;
    if isTransparent {
        alpha = albedo.a;
    }
    if IsUnlit() {
        color = albedo.rgb * DiffuseAlpha().rgb * sceneparam.sceneBrightness * sceneparam.emissiveMapMult;
    } else if IsWater() {
        let thickness = WaterThickness();
        if IsVolumeWater() {
            let water = WaterVolume(s, color, thickness);
            color = water.rgb;
            alpha = select(1.0, water.a, isTransparent);
        }
        if isTransparent {
            alpha *= WaterEdge(thickness);
        }
    } else if IsReflectWater() {
        let water = ReflectWaterColor(s, around);
        color = water.rgb;
        alpha = select(1.0, water.a, isTransparent);
    }

    // It would only make the albedo pale without the tone map of Game mode
    var glow = vec3<f32>(0.0);
    let emissive = EmissiveTexture();
    if !isEditor && HasFeature(FEATURE_EMISSIVE) && emissive != TEXTURE_BLACK {
        let tint = Row(2u, 0u);
        let motion = Row(2u, 1u);
        var light = SampleScrolled(emissive, 0u, motion.xy, motion.zw).rgb;
        // The red of a mask
        if tint.w < 0.0 {
            light = light.rrr;
        }
        glow += light * tint.rgb * sceneparam.emissiveMapMult;
    }
    if !isEditor && hasMagma && HasFeature(FEATURE_MAGMA) {
        glow += MagmaGlow() * sceneparam.emissiveMapMult;
    }
    return Lit(color + glow, alpha, glow);
}

// The end of every pixel: selection, fog, and the colour as the target takes it
fn Write(lit: Lit, normal: vec3<f32>, roughness: f32, F0: vec3<f32>, wires: f32) -> Written {
    var color = lit.color;
#ifdef SELECTED
    if sceneparam.EnableTinting == 1u {
        color = mix(color, color * sceneparam.selectionColor.rgb, sceneparam.selectionColor.a);
    }
#endif
    if isTransparent && linearOutput && sceneparam.fogVolumeTexture != 0u {
        // Light that is added would bring the fog's again with each layer
        let fog = FogAt(pixel.worldPosition, pixel.position.xy);
        color = max(color, vec3<f32>(0.0)) * fog.a + select(vec3<f32>(0.0), fog.rgb, blending == BLENDING_ALPHA);
    }
    // As it is shown. The tone map of the scene takes the root itself.
    var shown = sqrt(max(color, vec3<f32>(0.0)));
#ifdef FOCUS
    shown = FocusGrey(shown);
#endif
#ifdef WIREFRAME
    shown = WireframeOver(shown, WireframeColor(), wires);
#endif
    // How faded the instance is
    let alpha = lit.alpha * (1.0 - bitcast<f32>(pixel.lighting.y));

    // Nothing around lights what is unlit
    let share = select(sceneparam.indirectLightMult * sceneparam.sceneBrightness, 0.0, IsUnlit());
    var out: Written;
    out.color = DisplayColor(vec4<f32>(shown, alpha));
    out.surface = vec4<f32>(OctahedralEncode(normal), roughness, max(F0.r, max(F0.g, F0.b)));
    out.indirect = vec4<f32>(max(indirectDiffuse, vec3<f32>(0.0)) * share, 1.0);
    out.reflection = vec4<f32>(max(indirectSpecular, vec3<f32>(0.0)) * share, 1.0);
    out.glow = vec4<f32>(max(lit.glow, vec3<f32>(0.0)), 1.0);
    return out;
}

#ifdef WIREFRAME
fn WireframeColor() -> vec3<f32> {
#ifdef SELECTED
    // So that the selection shows without its outline
    return sceneparam.selectionColor.rgb;
#else
    return sceneparam.wireframeColor.rgb;
#endif
}
#endif

fn IsLaser() -> bool {
#ifdef DEFORM
    return surfaceKind == SURFACE_LASER && HasFeature(FEATURE_UNLIT);
#else
    return false;
#endif
}

@fragment fn fs_main(
    in: Varyings,
    @builtin(front_facing) front: bool,
#ifdef WIREFRAME
#ifndef WIREFRAME_CORNERS
    @builtin(barycentric_no_perspective) edges: vec3<f32>,
#endif
#endif
) -> Written {
    BeginPixel(in, front);
    var wires = 0.0;
#ifdef WIREFRAME
#ifdef WIREFRAME_CORNERS
    let edges = in.edges;
#endif
    wires = WireframeCoverage(edges);
#endif
    if IsClippedByCamera(in.worldPosition) {
        discard;
    }
#ifdef WIREFRAME
    if WireframeOnly() {
        if !WireframeKeeps(wires) {
            discard;
        }
        var line = WireframeColor();
#ifdef FOCUS
        line = FocusGrey(line);
#endif
        let surface = vec4<f32>(OctahedralEncode(normalize(in.normal)), 1.0, 0.0);
        return Written(DisplayColor(vec4<f32>(line, 1.0)), surface, NOTHING, NOTHING, NOTHING);
    }
#endif
    ChooseLighting();
#ifdef DEFORM
    if IsLaser() {
        if sceneparam.lightingDebugView == 6u { discard; }
        let laser = LaserSurface();
        return Write(Lit(laser.rgb, laser.a, laser.rgb), normalize(in.normal), 1.0, vec3<f32>(0.0), wires);
    }
#endif
    if customize == CUSTOMIZE_EYE {
        ApplyIrisParallax();
    }

    let albedo = FindAlbedo();
    let diffuse = DiffuseAlpha();
    if albedo.a < diffuse.a {
        discard;
    }
#ifdef SELECTED
    if sceneparam.EnableDithering == 1u && sceneparam.ditherOpacity < OrderedDither(in.position) {
        discard;
    }
#endif
#ifdef FOCUS
    if FOCUS_OPACITY < OrderedDither(in.position) {
        discard;
    }
#endif
    if blending == BLENDING_MULTIPLY {
        // What is behind is multiplied by it. Without linear light that is shown as its root, so this is one too.
        let multiplier = saturate(albedo.rgb * diffuse.rgb);
        return Written(vec4<f32>(select(sqrt(multiplier), multiplier, linearOutput), 1.0), NOTHING, NOTHING, NOTHING, NOTHING);
    }

    let material = FindMaterial(albedo.rgb * diffuse.rgb);
    var surface = Surface(material.albedo, material.F0, material.roughness, material.normal, viewDirection);
    if !front {
        surface.N = -surface.N;
    }
    if IsVolumeWater() {
        // Its colour comes from below, so only what it reflects is lit
        surface.diffuse = vec3<f32>(0.0);
    }
    let lit = LightSurface(surface, albedo);
    if sceneparam.lightingDebugView == 6u {
        return Written(oracleColor, oracleSurface, vec4<f32>(1.0, 0.0, 0.0, 1.0), NOTHING,
            vec4<f32>(max(lit.glow, vec3<f32>(0.0)), 1.0));
    }
    return Write(lit, surface.N, surface.roughness, surface.F0, wires);
}

// Whether the material has nothing at a pixel
fn IsLeftOut() -> bool {
    let limit = DiffuseAlpha().a;
    if limit <= 0.0 {
        return false;
    }
    if customize == CUSTOMIZE_EYE {
        ApplyIrisParallax();
    }
    return FindAlbedo().a < limit;
}

// The gaps of what is out of focus can still be clicked, and those of what is selected can't
@fragment fn fs_pick(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec2<u32> {
    BeginPixel(in, front);
    if IsClippedByCamera(in.worldPosition) {
        discard;
    }
    if !IsLaser() {
        if IsLeftOut() {
            discard;
        }
#ifdef SELECTED
        if sceneparam.EnableDithering == 1u && sceneparam.ditherOpacity < OrderedDither(in.position) {
            discard;
        }
#endif
    }
    return vec2<u32>(in.ids.y, 0u);
}

// For passes that only take the depth, such as shadows. A material without a limit for its opacity needs no fragment shader there, but
// then the limit can't be changed.
@fragment fn fs_depth(in: Varyings, @builtin(front_facing) front: bool) {
    BeginPixel(in, front);
    if IsClippedByCamera(in.worldPosition) || IsLaser() || IsLeftOut() {
        discard;
    }
}

@fragment fn fs_outline(in: Varyings) -> @location(0) vec4<f32> {
    if IsClippedByCamera(in.worldPosition) {
        discard;
    }
    return DisplayColor(sceneparam.outlineColor);
}
