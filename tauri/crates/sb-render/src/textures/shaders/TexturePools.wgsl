// The tables of every texture that is loaded, bound by TextureTables as groups 2 and 3. Slot 0 of each is its default
// texture.
//
// Only as many textures are bound as there are, and reading past them is undefined: nothing checks it, and some cards are
// lost. Freed material and lighting data can hold any value. So every index goes through the functions below, checked by a
// test.

enable wgpu_binding_array;

@group(2) @binding(0) var globalTextures: binding_array<texture_2d<f32>>;
@group(2) @binding(1) var<storage, read> globalTextureCount: u32;
@group(3) @binding(0) var globalTexturesCube: binding_array<texture_cube<f32>>;
@group(3) @binding(1) var globalTexturesVolume: binding_array<texture_3d<f32>>;
// Cubes, then volumes
@group(3) @binding(2) var<storage, read> globalCubeAndVolumeCount: vec2<u32>;

fn TextureIndex(tex: u32) -> u32 {
    return select(0u, tex, tex < globalTextureCount);
}

fn CubeTextureIndex(tex: u32) -> u32 {
    return select(0u, tex, tex < globalCubeAndVolumeCount.x);
}

fn VolumeTextureIndex(tex: u32) -> u32 {
    return select(0u, tex, tex < globalCubeAndVolumeCount.y);
}

// Fragment shaders only: the level comes from the pixels around
fn SampleTexture(tex: u32, samp: sampler, uv: vec2<f32>) -> vec4<f32> {
    return textureSample(globalTextures[TextureIndex(tex)], samp, uv);
}

fn SampleTextureGrad(tex: u32, samp: sampler, uv: vec2<f32>, ddx: vec2<f32>, ddy: vec2<f32>) -> vec4<f32> {
    return textureSampleGrad(globalTextures[TextureIndex(tex)], samp, uv, ddx, ddy);
}

fn SampleTextureLevel(tex: u32, samp: sampler, uv: vec2<f32>, level: f32) -> vec4<f32> {
    return textureSampleLevel(globalTextures[TextureIndex(tex)], samp, uv, level);
}

// One texel. Outside the texture it is the nearest edge or black, depending on the card.
fn LoadTexture(tex: u32, texel: vec2<i32>, level: i32) -> vec4<f32> {
    return textureLoad(globalTextures[TextureIndex(tex)], texel, level);
}

// Of the first level
fn TextureSize(tex: u32) -> vec2<u32> {
    return textureDimensions(globalTextures[TextureIndex(tex)], 0);
}

fn SampleCubeTextureLevel(tex: u32, samp: sampler, direction: vec3<f32>, level: f32) -> vec4<f32> {
    return textureSampleLevel(globalTexturesCube[CubeTextureIndex(tex)], samp, direction, level);
}

fn SampleVolumeTextureLevel(tex: u32, samp: sampler, uvw: vec3<f32>, level: f32) -> vec4<f32> {
    return textureSampleLevel(globalTexturesVolume[VolumeTextureIndex(tex)], samp, uvw, level);
}

fn VolumeTextureSize(tex: u32) -> vec3<u32> {
    return textureDimensions(globalTexturesVolume[VolumeTextureIndex(tex)], 0);
}
