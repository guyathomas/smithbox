// What the pixels of the FLVER shader have in common: the constants, the pixel itself, and its textures.

#include "SceneParams.wgsl"
#include "SceneLighting.wgsl"
#include "TexturePools.wgsl"
#include "FlverVaryings.wgsl"
#include "FlverRecord.wgsl"

// The constants come from flver_materials/build.rs, which says when each is what

@id(0) override gameID: u32 = GAME_DS3;

const GAME_DES: u32 = 1u;
const GAME_DS1_PTDE: u32 = 2u;
const GAME_DS1_REMASTER: u32 = 3u;
const GAME_DS2S: u32 = 4u;
const GAME_DS3: u32 = 5u;
const GAME_BLOODBORNE: u32 = 6u;
const GAME_ER: u32 = 8u;
const GAME_AC6: u32 = 9u;
const GAME_DS2: u32 = 10u;
const GAME_NR: u32 = 15u;

// Lit by Phong, with cubes of the light from around
fn IsLegacy() -> bool {
    return gameID == GAME_DES || gameID == GAME_DS1_PTDE;
}

fn IsDs2() -> bool {
    return gameID == GAME_DS2 || gameID == GAME_DS2S;
}

// The gloss has a texture of its own, or is in the specular one. Elsewhere it is the blue of the normal map.
fn HasShininess() -> bool {
    return IsLegacy() && gameID != GAME_DES || IsDs2() || gameID == GAME_DS1_REMASTER || gameID == GAME_BLOODBORNE;
}

@id(1) override blendNormal: bool = false;
@id(2) override blendSpecular: bool = false;
@id(3) override blendShininess: bool = false;
@id(4) override layerCount: u32 = 2u;
@id(5) override blendFromTexCoord: bool = false;
@id(6) override isTransparent: bool = false;
@id(7) override blendFromRecipe: bool = false;
@id(8) override hasDetail: bool = false;
@id(9) override hasMagma: bool = false;

@id(10) override surfaceKind: u32 = 0u;
const SURFACE_UNLIT: u32 = 1u;
const SURFACE_WATER: u32 = 2u;
const SURFACE_FUR: u32 = 3u;
const SURFACE_SNOW: u32 = 4u;
const SURFACE_REFLECT_WATER: u32 = 5u;
const SURFACE_LASER: u32 = 6u;

@id(11) override blending: u32 = 0u;
const BLENDING_ALPHA: u32 = 1u;
const BLENDING_MULTIPLY: u32 = 4u;

@id(12) override isMetallic: bool = false;
@id(13) override alphaFromNormal: bool = false;

@id(14) override customize: u32 = 0u;
const CUSTOMIZE_HAIR: u32 = 1u;
const CUSTOMIZE_SKIN: u32 = 2u;
const CUSTOMIZE_EYE: u32 = 3u;
const CUSTOMIZE_SHADE: u32 = 4u;
const CUSTOMIZE_BODY_HAIR: u32 = 5u;
const CUSTOMIZE_EYE_PATCH: u32 = 6u;
const CUSTOMIZE_FACE_GEN: u32 = 7u;
const CUSTOMIZE_HAIR_TINT: u32 = 8u;
const CUSTOMIZE_EYE_TINT: u32 = 9u;
const CUSTOMIZE_PAINT: u32 = 10u;

// 1: the vertex colour multiplies the albedo, 2: also the opacity, 3: only that
@id(15) override vertexColor: u32 = 0u;

// How Dark Souls Remastered's specular maps are read, see dsr_specular in flver_materials/mod.rs
@id(16) override dsrSpecular: u32 = 0u;
const DSR_SPECULAR_COLOR: u32 = 1u;
const DSR_SPECULAR_PACKED: u32 = 2u;
@id(17) override dsrSpecularScale: f32 = 1.0;

fn IsUnlit() -> bool {
    return surfaceKind == SURFACE_UNLIT && HasFeature(FEATURE_UNLIT);
}

fn IsWater() -> bool {
    return surfaceKind == SURFACE_WATER && HasFeature(FEATURE_WATER);
}

fn IsReflectWater() -> bool {
    return surfaceKind == SURFACE_REFLECT_WATER && HasFeature(FEATURE_WATER);
}

fn IsFur() -> bool {
    return surfaceKind == SURFACE_FUR && HasFeature(FEATURE_FUR);
}

// The pixel, set by BeginPixel

var<private> pixel: Varyings;
var<private> isFront: bool;
var<private> viewDirection: vec3<f32>;
// The UV sets, the third only with UV3, and how they change from pixel to pixel. The changes are taken before any branch, and
// textures sampled with them, so that a layer can be left out.
var<private> uvs: array<vec2<f32>, 3>;
var<private> uvDx: array<vec2<f32>, 3>;
var<private> uvDy: array<vec2<f32>, 3>;
var<private> positionDx: vec3<f32>;
var<private> positionDy: vec3<f32>;
var<private> layerWeights: array<f32, 4>;

const MAX_LAYERS: u32 = 4u;

fn BeginPixel(in: Varyings, front: bool) {
    pixel = in;
    isFront = front;
    firstEntry = in.ids.x;
    viewDirection = SceneViewDirection(in.worldPosition);
    uvs[0] = in.uv.xy;
    uvs[1] = in.uv.zw;
#ifdef UV3
    uvs[2] = in.uv3;
#endif
    if customize == CUSTOMIZE_EYE {
        // The scale of the iris scales all of the eye
        let scale = Row(4u, 0u).w;
        uvs[0] = saturate(scale * (uvs[0] - 0.5) + 0.5);
        uvs[1] = saturate(scale * (uvs[1] - 0.5) + 0.5);
    }
    for (var i = 0u; i < 3u; i++) {
        uvDx[i] = dpdx(uvs[i]);
        uvDy[i] = dpdy(uvs[i]);
    }
    positionDx = dpdx(in.worldPosition);
    positionDy = dpdy(in.worldPosition);
    layerWeights = array<f32, 4>(1.0, 0.0, 0.0, 0.0);
}

// The normal of the mesh on the side that is seen
fn FaceNormal() -> vec3<f32> {
    let normal = normalize(pixel.normal);
    return select(-normal, normal, isFront);
}

fn ToWorld(normal: vec3<f32>) -> vec3<f32> {
    return normalize(mat3x3<f32>(pixel.tangent, pixel.binormal, pixel.normal) * normal);
}

// `at` is a place in the first UV set
fn SampleNear(tex: u32, at: vec2<f32>, tiling: vec2<f32>) -> vec4<f32> {
    return SampleTextureGrad(tex, anisoLinearSampler, at * tiling, uvDx[0] * tiling, uvDy[0] * tiling);
}

fn SampleScrolled(tex: u32, uvSet: u32, tiling: vec2<f32>, scroll: vec2<f32>) -> vec4<f32> {
    let uv = (uvs[uvSet] + scroll * ScrollTime()) * tiling;
    return SampleTextureGrad(tex, anisoLinearSampler, uv, uvDx[uvSet] * tiling, uvDy[uvSet] * tiling);
}

fn Sample(tex: u32, uvSet: u32, tiling: vec2<f32>) -> vec4<f32> {
    return SampleTextureGrad(tex, anisoLinearSampler, uvs[uvSet] * tiling, uvDx[uvSet] * tiling, uvDy[uvSet] * tiling);
}

// The textures of the layers, in the first two rows of the record and the start of the third
const ALBEDO: u32 = 0u;
const NORMAL: u32 = 1u;
const SPECULAR: u32 = 2u;
// The offsets of a metallic map take the place of shininess
const SHININESS: u32 = 3u;

fn HalfOf(words: vec4<u32>, i: u32) -> u32 {
    return (words[i >> 1u] >> ((i & 1u) * 16u)) & 0xFFFFu;
}

fn LayerTexture(kind: u32, layer: u32) -> u32 {
    return HalfOf(Bits(0u, kind >> 1u), (kind & 1u) * 4u + layer);
}

fn BlendMaskTexture() -> u32 {
    return Low(Bits(0u, 2u).x);
}

fn EmissiveTexture() -> u32 {
    return High(Bits(0u, 2u).x);
}

fn LightmapTexture() -> u32 {
    return Low(Bits(0u, 2u).y);
}

// Each layer's UV set, and flags that have nothing to do with the layer
fn UvSetOf(layer: u32) -> u32 {
    return HalfOf(Bits(0u, 2u), 4u + layer);
}

// Of the first
const LIT_AS_MODEL: u32 = 0x100u;
const LIT_BY_ENVIRONMENT: u32 = 0x200u;
const ENVIRONMENT_SPECULAR_SHIFT: u32 = 10u;
const ENVIRONMENT_SHADOW_SHIFT: u32 = 12u;
// Of the second
const HAS_MASK_TILING: u32 = 0x100u;
const IS_MASK_BLEND: u32 = 0x200u;
const IS_DOUBLE_FACE: u32 = 0x400u;
// Of the third
const IS_OPACITY_BLEND: u32 = 0x100u;
const IS_ALPHA_MASK: u32 = 0x200u;

// The textures that a place without one has, see TextureTables
const TEXTURE_FLAT_NORMAL: u32 = 1u;
const TEXTURE_BLACK: u32 = 2u;

// xyz multiplies the albedo, and a pixel whose alpha is below w is left out
fn DiffuseAlpha() -> vec4<f32> {
    return Row(1u, 0u);
}

// xy of what follows the albedo, zw of the normal map
fn OfKind(both: vec4<f32>, kind: u32) -> vec2<f32> {
    return select(both.xy, both.zw, kind == NORMAL);
}

fn LayerTiling(kind: u32, layer: u32) -> vec2<f32> {
    if layer < 2u {
        return OfKind(Row(1u, 1u + layer), kind);
    }
    if blendFromRecipe {
        return OfKind(Row(4u, layer - 2u), kind);
    }
    return vec2<f32>(1.0);
}

fn LayerScroll(kind: u32, layer: u32) -> vec2<f32> {
    if layer == 0u {
        return OfKind(Row(2u, 2u), kind);
    }
    if blendFromRecipe {
        return OfKind(Row(7u, layer - 1u), kind);
    }
    return vec2<f32>(0.0);
}

fn SampleLayer(kind: u32, layer: u32) -> vec4<f32> {
    let uvSet = min(UvSetOf(layer) & 0xFFu, 1u);
    return SampleScrolled(LayerTexture(kind, layer), uvSet, LayerTiling(kind, layer), LayerScroll(kind, layer));
}

// The games turn the metallic map up or down by a number of the material
fn MetallicOf(layer: u32) -> f32 {
    let offset = unpack2x16float(LayerTexture(SHININESS, layer)).x;
    return saturate(SampleLayer(SPECULAR, layer).r + offset);
}

// The x and y of a normal map to the ends of the axes of the vertex. ER, AC6, NR and DS2 have x along the binormal: their
// tangents run along V.
fn TangentNormal(n: vec3<f32>) -> vec3<f32> {
    if gameID == GAME_ER || gameID == GAME_AC6 || gameID == GAME_NR || IsDs2() {
        return n.yxz;
    }
    return n;
}

// DS2's normal maps have x in alpha and 1 in red, but for a few with x in red and 1 in alpha
fn NormalSample(c: vec4<f32>) -> vec3<f32> {
    if IsDs2() {
        return vec3<f32>(c.x * c.w, c.yz);
    }
    return c.xyz;
}

fn WithZ(xy: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(xy, sqrt(1.0 - min(dot(xy, xy), 1.0)));
}
