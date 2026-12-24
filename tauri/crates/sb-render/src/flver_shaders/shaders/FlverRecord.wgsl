// The record of a material, which flver_materials/record.rs writes: entries of 3 rows of 16 bytes. That file says what is in each.

#include "Materials.wgsl"

@group(5) @binding(0) var linearSampler: sampler;
@group(5) @binding(1) var anisoLinearSampler: sampler;
// For depth
@group(5) @binding(2) var pointClampSampler: sampler;

// The first entry of the material that is drawn
var<private> firstEntry: u32;

fn Bits(entry: u32, row: u32) -> vec4<u32> {
    return materials[(firstEntry + entry) * 3u + row];
}

fn Row(entry: u32, row: u32) -> vec4<f32> {
    return bitcast<vec4<f32>>(Bits(entry, row));
}

// The two halves of a word
fn Low(word: u32) -> u32 {
    return word & 0xFFFFu;
}

fn High(word: u32) -> u32 {
    return word >> 16u;
}

// What the user has switched on, see frame.rs
const FEATURE_WIND: u32 = 1u;
const FEATURE_VERTEX_ANIMATION: u32 = 2u;
const FEATURE_SWAY: u32 = 4u;
const FEATURE_BIRDS: u32 = 8u;
const FEATURE_LAYER_BLENDING: u32 = 16u;
const FEATURE_OVERLAYS: u32 = 32u;
const FEATURE_MAGMA: u32 = 64u;
const FEATURE_EMISSIVE: u32 = 128u;
const FEATURE_UV_SCROLL: u32 = 256u;
const FEATURE_UNLIT: u32 = 512u;
const FEATURE_WATER: u32 = 1024u;
const FEATURE_FUR: u32 = 2048u;

fn HasFeature(feature: u32) -> bool {
    return (sceneparam.materialFeatures & feature) != 0u;
}

// The time that textures move with
fn ScrollTime() -> f32 {
    return select(0.0, sceneparam.materialTime, HasFeature(FEATURE_UV_SCROLL));
}

// The numbers of a texture that aren't colours, where the card took it for one of sRGB
fn StoredFromSrgb(c: vec3<f32>) -> vec3<f32> {
    let curve = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(curve, c * 12.92, c < vec3<f32>(0.0031308));
}

fn SmoothTriangle(time: f32) -> f32 {
    let t = saturate(abs(fract(time) * 2.0 - 1.0));
    return t * t * (3.0 - 2.0 * t);
}
