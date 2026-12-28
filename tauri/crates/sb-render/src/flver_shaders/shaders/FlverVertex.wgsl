// The vertices of the FLVER shader: skinning, the axes of the normal map, and with DEFORM the ways a material moves its vertices.

#include "SceneParams.wgsl"
#include "InstanceData.wgsl"
#include "Skinning.wgsl"
#include "FlverVaryings.wgsl"
#include "FlverRecord.wgsl"
#ifdef DEFORM
#include "FlverDeform.wgsl"
#endif

struct Attributes {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<i32>,
    @location(2) normal: vec4<i32>,
    @location(3) binormal: vec4<i32>,
    @location(4) bitangent: vec4<i32>,
    @location(5) color: vec4<u32>,
#if defined(LAYERS) || defined(DEFORM)
    @location(6) uv2: vec2<i32>,
#endif
#ifdef UV3
    @location(7) uv3: vec2<i32>,
#endif
#ifdef DEFORM
    @location(7) texcoord1: vec4<f32>,
    @location(8) texcoord2: vec4<f32>,
    @location(9) texcoord3: vec4<f32>,
#endif
}

// materialID.z of an instance that isn't animated can name a lightmap
const SKIN_KIND_MASK: u32 = 0xC0000000u;
const SKIN_KIND_LIGHTMAP: u32 = 0x40000000u;

const NO_SHADOW_MATERIAL: u32 = 0x80000000u;

// Demon's Souls and Dark Souls pack their UVs with 10 bits after the point, others with 11
@id(51) override uvScale1024: bool = false;

fn UnpackUv(packed: vec2<i32>) -> vec2<f32> {
    return vec2<f32>(packed) / select(2048.0, 1024.0, uvScale1024);
}

fn Inverse(m: mat3x3<f32>) -> mat3x3<f32> {
    // The rows of the inverse
    let a = cross(m[1], m[2]);
    let b = cross(m[2], m[0]);
    let c = cross(m[0], m[1]);
    return transpose(mat3x3<f32>(a, b, c)) * (1.0 / dot(m[0], a));
}

fn Place(in: Attributes, vertex: u32, index: u32) -> Varyings {
    let instance = idata[index];
    let world = instance.world;
    let skin = instance.materialID.z;
    let isLightmap = (skin & SKIN_KIND_MASK) == SKIN_KIND_LIGHTMAP;
    firstEntry = instance.materialID.x & ~NO_SHADOW_MATERIAL;

    var position = in.position;
    var normal = vec3<f32>(in.normal.xyz);
#ifdef DEFORM
    let moved = DeformInModel(position, normal, in.normal, UnpackUv(in.uv), in.uv2, in.texcoord1, in.texcoord2, in.texcoord3);
    position = moved.position;
    normal = moved.normal;
#endif

    // A lightmap has no bit of what is skinned
    let bone = GetBoneMatrix(instance.materialID.y, select(skin, 0u, isLightmap), vertex, in.normal.w);
    let animated = world * bone;
    var worldPosition = (animated * vec4<f32>(position, 1.0)).xyz;
#ifdef DEFORM
    worldPosition = DeformInWorld(worldPosition, animated, world[1].xyz, in.texcoord1, in.texcoord2, in.texcoord3);
#endif

    // Static meshes have the bones in their vertices, but their normals are those of the mesh
    let isAnimated = skin != 0u && !isLightmap;
    var toWorld = Rotation(world);
    if isAnimated {
        toWorld = Rotation(animated);
    }
    // So that a normal stays upright where the scale isn't the same in all directions
    var toNormal = toWorld;
    if abs(determinant(toWorld)) > 1e-12 {
        toNormal = transpose(Inverse(toWorld));
    }
    let N = normalize(toNormal * normal);
    var T = toWorld * vec3<f32>(in.bitangent.xyz);
    var B = toWorld * vec3<f32>(in.binormal.xyz);
    // A mesh without tangents gets any that fit
    if dot(T, T) < 1e-8 {
        T = cross(select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(N.y) < 0.99), N);
        B = vec3<f32>(0.0);
    }
    T = normalize(T - N * dot(N, T));
    let across = cross(N, T);
    B = select(across, -across, dot(across, B) < 0.0);

    var out: Varyings;
    out.position = sceneparam.projection * (sceneparam.view * vec4<f32>(worldPosition, 1.0));
    out.uv = UnpackUv(in.uv).xyxy;
    out.worldPosition = worldPosition;
    out.tangent = T;
    out.binormal = B;
    out.normal = N;
    out.color = vec4<f32>(in.color) / 255.0;
    out.ids = vec4<u32>(firstEntry, instance.materialID.w, instance.materialID.x >> 31u, 0u);
    out.lighting = instance.lighting;
    out.origin = world[3].xyz;
#ifdef DEFORM
    out.vertexBlend = vec4<f32>(in.texcoord1.xyz, in.texcoord2.x);
    out.laser = vec4<f32>(in.texcoord3.xyz, length(world[0].xyz));
#endif
#ifdef UV3
    out.uv3 = UnpackUv(in.uv3);
#endif
#ifdef LAYERS
    out.uv = vec4<f32>(UnpackUv(in.uv), UnpackUv(in.uv2));
    out.ids.w = select(0u, (skin & ~SKIN_KIND_MASK) + 1u, isLightmap);
    out.toWorld0 = world[0].xyz;
    out.toWorld1 = world[1].xyz;
    out.toWorld2 = world[2].xyz;
#endif
#ifdef WIREFRAME_CORNERS
    out.edges = TriangleCorner(vertex);
#endif
    // The material oracle uses the UV frame of the comparison renderer.
    // Tangent points along V, and bitangent along U, independent of winding.
    if sceneparam.lightingDebugView == 6u {
        out.position = vec4<f32>(out.uv.xy * 2.0 - 1.0, 0.5, 1.0);
        out.tangent = vec3<f32>(0.0, 1.0, 0.0);
        out.binormal = vec3<f32>(1.0, 0.0, 0.0);
        out.normal = vec3<f32>(0.0, 0.0, 1.0);
    }
    return out;
}

@vertex fn vs_main(in: Attributes, @builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Varyings {
    return Place(in, vertex, index);
}

// The outline of a mesh whose material moves its vertices. Others have that of SimpleFlver.wgsl.
@vertex fn vs_outline(in: Attributes, @builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Varyings {
    var out = Place(in, vertex, index);
    // As wide at any distance
    let outwards = Rotation(sceneparam.projection) * (Rotation(sceneparam.view) * out.normal);
    out.position += vec4<f32>(outwards * out.position.w * 0.005, 0.0);
    return out;
}
