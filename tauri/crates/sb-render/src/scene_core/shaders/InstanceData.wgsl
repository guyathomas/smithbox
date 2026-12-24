// The instances that every scene shader draws, laid out as InstanceData in instance_data.rs: 96 bytes. The buffer is
// another one for grass, but always group 1.

struct instanceData {
    world: mat4x4<f32>,

    // x: the material, with NO_SHADOW_MATERIAL in the top bit
    // y: the first bone in the buffer of bones
    // z: how the mesh is skinned, or for one that isn't its lightmap with LIGHTMAP
    // w: the entity, for picking
    materialID: vec4<u32>,

    // x: the lighting set, 0 for the view's own
    // y: how faded it is, 1 - opacity, as the bits of a float
    // zw: a tint, RGBA as half floats, both 0 for none
    lighting: vec4<u32>,
}

@group(1) @binding(0) var<storage, read> idata: array<instanceData>;
