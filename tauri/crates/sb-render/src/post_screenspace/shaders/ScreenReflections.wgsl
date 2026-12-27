// Puts reflections of what is on the screen in place of those of the environment. A ray from each glossy pixel is followed over the screen
// until it goes behind the scene, in half the size of the picture.
//
// How the game uses the numbers of its files isn't known. This is a reading of them, as in the C#.

#include "FullScreen.wgsl"
#include "ScreenSpace.wgsl"

// The picture in a smaller size, for reflections on what is rough
const SHRINK: u32 = 0u;
const TRACE: u32 = 1u;
const COMPOSITE: u32 = 2u;

const MAX_STEPS: i32 = 64;
const REFINE_STEPS: i32 = 5;
// How many levels of a cube the shaders of models have for the roughness
const MODEL_LEVELS: f32 = 6.5;

struct screenReflectionsParams {
    clipToWorld: mat4x4<f32>,
    worldToClip: mat4x4<f32>,
    // See ViewDepth
    depthParts: vec4<f32>,
    eye: vec3<f32>,
    step: u32,
    // What is rougher, reflects less or is farther away reflects nothing
    shininessReject: f32,
    fresnelReject: f32,
    depthReject: f32,
    // From where on a ray that comes back to the camera counts less
    towardsViewer: f32,
    // In pixels, from the first step to the last
    stepMin: f32,
    stepMax: f32,
    rayLength: f32,
    // How far behind the scene, as a part of its depth, a ray hits it
    crackFactor: f32,
    mipScale: f32,
    mipOffset: f32,
    // How many smaller sizes there are
    lastMip: f32,
    strength: f32,
    // Of the picture
    size: vec2<f32>,
}

@group(0) @binding(0) var<uniform> params: screenReflectionsParams;
@group(0) @binding(1) var sceneDepth: texture_2d<f32>;
@group(0) @binding(2) var surface: texture_2d<f32>;
// Of the environment
@group(0) @binding(3) var reflection: texture_2d<f32>;
@group(0) @binding(4) var scene: texture_2d<f32>;
// From half the size on
@group(0) @binding(5) var smaller: texture_2d<f32>;
@group(0) @binding(6) var traced: texture_2d<f32>;
@group(0) @binding(7) var smoothSampler: sampler;

fn StoredDepth(pixel: vec2<i32>) -> f32 {
    return textureLoad(sceneDepth, clamp(pixel, vec2<i32>(0), vec2<i32>(params.size) - 1), 0).r;
}

// 1 where only the edge is seen
fn Grazing(cosine: f32) -> f32 {
    return pow(1.0 - cosine, 5.0);
}

struct Mirror {
    reflects: bool,
    position: vec3<f32>,
    normal: vec3<f32>,
    toEye: vec3<f32>,
    roughness: f32,
    // How much the shader of the model took of the environment
    fresnel: f32,
}

fn ReadMirror(pixel: vec2<i32>) -> Mirror {
    var mirror: Mirror;
    let stored = StoredDepth(pixel);
    let written = textureLoad(surface, pixel, 0);
    // Without a model there is no roughness
    if stored <= 0.0 || written.z < 0.0 {
        return mirror;
    }
    mirror.position = WorldPosition((vec2<f32>(pixel) + 0.5) / params.size, stored, params.clipToWorld);
    mirror.normal = OctahedralDecode(written.xy);
    mirror.toEye = normalize(params.eye - mirror.position);
    mirror.roughness = clamp(written.z, 0.0, 1.0);
    let gloss = 1.0 - mirror.roughness;
    let grazing = Grazing(clamp(dot(mirror.normal, mirror.toEye), 1e-4, 1.0));
    mirror.fresnel = grazing * gloss * gloss * (1.0 - written.w) + written.w;
    // Without the gloss, which has a limit of its own
    let plainFresnel = grazing * (1.0 - written.w) + written.w;
    mirror.reflects = ViewDepth(stored, params.depthParts) <= params.depthReject && gloss >= params.shininessReject
        && plainFresnel >= params.fresnelReject;
    return mirror;
}

// From the matrix that places are made with, so that both agree
fn CameraForward() -> vec3<f32> {
    let center = vec2<f32>(0.5);
    return normalize(WorldPosition(center, 0.5, params.clipToWorld) - WorldPosition(center, 1.0, params.clipToWorld));
}

// A ray over the screen. How far it is along the screen and along itself are two things.
struct Ray {
    // In pixels
    begins: vec2<f32>,
    ends: vec2<f32>,
    // The depth at both ends, and the w that they are divided by
    depths: vec2<f32>,
    w: vec2<f32>,
}

fn RayAlong(ray: Ray, onScreen: f32) -> f32 {
    let far = onScreen / ray.w.y;
    return far / ((1.0 - onScreen) / ray.w.x + far);
}

fn RayDepth(ray: Ray, onScreen: f32) -> f32 {
    return mix(ray.depths.x, ray.depths.y, RayAlong(ray, onScreen));
}

fn ToPixels(clip: vec4<f32>) -> vec2<f32> {
    return FromClip(clip.xy / clip.w) * params.size;
}

fn PictureAt(uv: vec2<f32>, mip: f32) -> vec3<f32> {
    // The first level is the picture itself, which isn't in the same texture as the others
    if mip >= 1.0 {
        return textureSampleLevel(smaller, smoothSampler, uv, mip - 1.0).rgb;
    }
    let sharp = textureSampleLevel(scene, smoothSampler, uv, 0.0).rgb;
    return mix(sharp, textureSampleLevel(smaller, smoothSampler, uv, 0.0).rgb, mip);
}

// The light that was found, times how much it counts, and that
fn Trace(pixel: vec2<i32>) -> vec4<f32> {
    let mirror = ReadMirror(pixel);
    if !mirror.reflects {
        return vec4<f32>(0.0);
    }
    let direction = reflect(-mirror.toEye, mirror.normal);
    // What is behind the camera isn't on the screen
    let back = dot(direction, mirror.toEye);
    var weight = 1.0 - smoothstep(params.towardsViewer, params.towardsViewer + 0.25, back);
    if weight <= 0.0 {
        return vec4<f32>(0.0);
    }

    let forward = CameraForward();
    let begins = dot(mirror.position - params.eye, forward);
    let ahead = dot(direction, forward);
    // It ends in front of the camera, so that its end is on the screen
    const NEAREST: f32 = 0.2;
    var length = params.rayLength;
    if begins + length * ahead < NEAREST {
        length = (NEAREST - begins) / ahead * 0.99;
    }
    let end = mirror.position + direction * length;
    let clipBegin = params.worldToClip * vec4<f32>(mirror.position, 1.0);
    let clipEnd = params.worldToClip * vec4<f32>(end, 1.0);
    let depths = vec2<f32>(begins, dot(end - params.eye, forward));
    let ray = Ray(ToPixels(clipBegin), ToPixels(clipEnd), depths, vec2<f32>(clipBegin.w, clipEnd.w));
    let screenLength = distance(ray.begins, ray.ends);
    if screenLength < 1.0 {
        return vec4<f32>(0.0);
    }

    var travelled = 0.0;
    var low = 0.0;
    var high = -1.0;
    for (var i = 0; i < MAX_STEPS; i++) {
        travelled += max(mix(params.stepMin, params.stepMax, f32(i) / f32(MAX_STEPS - 1)), 1.0);
        if travelled >= screenLength {
            break;
        }
        let onScreen = travelled / screenLength;
        let at = mix(ray.begins, ray.ends, onScreen);
        if any(at < vec2<f32>(0.0)) || any(at >= params.size) {
            break;
        }
        let stored = StoredDepth(vec2<i32>(at));
        if stored > 0.0 {
            let own = RayDepth(ray, onScreen);
            let there = ViewDepth(stored, params.depthParts);
            if own > there && own < there * params.crackFactor + 0.05 {
                high = onScreen;
                break;
            }
        }
        low = onScreen;
    }
    if high < 0.0 {
        return vec4<f32>(0.0);
    }
    // Back to where it went behind
    for (var i = 0; i < REFINE_STEPS; i++) {
        let middle = 0.5 * (low + high);
        let stored = StoredDepth(vec2<i32>(mix(ray.begins, ray.ends, middle)));
        if stored > 0.0 && RayDepth(ray, middle) > ViewDepth(stored, params.depthParts) {
            high = middle;
        } else {
            low = middle;
        }
    }

    let uv = mix(ray.begins, ray.ends, high) / params.size;
    // Less at the edge of the screen and in the second half of the ray
    let edge = min(uv, 1.0 - uv);
    weight *= smoothstep(0.0, 0.08, min(edge.x, edge.y));
    weight *= 1.0 - smoothstep(0.5, 1.0, RayAlong(ray, high));
    let mip = clamp(params.mipOffset + params.mipScale * MODEL_LEVELS * mirror.roughness, 0.0, params.lastMip);
    return vec4<f32>(max(PictureAt(uv, mip), vec3<f32>(0.0)) * weight, weight);
}

fn Composite(pixel: vec2<i32>) -> vec4<f32> {
    let color = textureLoad(scene, pixel, 0);
    let mirror = ReadMirror(pixel);
    if !mirror.reflects {
        return color;
    }
    // Its light is multiplied by its weight, so that places next to it without a hit don't darken it
    let found = textureSampleLevel(traced, smoothSampler, (vec2<f32>(pixel) + 0.5) / params.size, 0.0);
    let weight = clamp(found.a, 0.0, 1.0) * params.strength;
    if weight <= 0.0 {
        return color;
    }
    let environment = textureLoad(reflection, pixel, 0).rgb;
    let own = found.rgb / max(found.a, 1e-4) * mirror.fresnel;
    return vec4<f32>(max(color.rgb + (own - environment) * weight, vec3<f32>(0.0)), color.a);
}

@fragment
fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(in.position.xy);
    switch params.step {
        case SHRINK: {
            return textureSampleLevel(scene, smoothSampler, in.uv, 0.0);
        }
        case TRACE: {
            return Trace(pixel * 2);
        }
        default: {
            return Composite(pixel);
        }
    }
}
