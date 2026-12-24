// What the vertex stage of the FLVER shader gives to the pixels. Without an attribute: read only what the variant has.
//
// LAYERS: the mesh has a second UV set. UV3: also a third. DEFORM: it has a second set and TEXCOORD1 to 3.

struct Varyings {
    @invariant @builtin(position) position: vec4<f32>,
    // xy: the first UV set, zw: the second
    @location(0) uv: vec4<f32>,
    @location(1) worldPosition: vec3<f32>,
    // The axes of the normal map, in the world
    @location(2) tangent: vec3<f32>,
    @location(3) binormal: vec3<f32>,
    @location(4) normal: vec3<f32>,
    @location(5) color: vec4<f32>,
    // x: the material, y: the entity, z: 1 if it receives no shadows, w: with LAYERS its lightmap plus 1, or 0
    @location(6) @interpolate(flat) ids: vec4<u32>,
    // lighting of InstanceData.wgsl
    @location(7) @interpolate(flat) lighting: vec4<u32>,
    // Where the instance is in the world
    @location(8) @interpolate(flat) origin: vec3<f32>,
#ifdef DEFORM
    // xyz: TEXCOORD1, w: the x of TEXCOORD2, or of what a recipe reads instead
    @location(9) vertexBlend: vec4<f32>,
    // Of an energy effect. xyz: TEXCOORD3, w: the scale of the instance
    @location(10) laser: vec4<f32>,
#endif
#ifdef UV3
    @location(9) uv3: vec2<f32>,
#endif
#ifdef LAYERS
    // From the space of the model to the world, for the direction of a lightmap
    @location(11) @interpolate(flat) toWorld0: vec3<f32>,
    @location(12) @interpolate(flat) toWorld1: vec3<f32>,
    @location(13) @interpolate(flat) toWorld2: vec3<f32>,
#endif
#ifdef WIREFRAME_CORNERS
    @location(14) @interpolate(linear) edges: vec3<f32>,
#endif
}
