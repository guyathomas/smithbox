// Flat particles, with their vertices from -0.5 to 0.5: sprites, the segments of trails and lines, and the flares of a lens. The facing of
// the material says which, see billboards.rs.

#include "SceneParams.wgsl"
#include "SceneTextures.wgsl"
#include "SceneOutput.wgsl"
#include "ScreenSpace.wgsl"
#include "Materials.wgsl"
#include "TexturePools.wgsl"
#include "ParticleSheet.wgsl"

@group(5) @binding(0) var linearSampler: sampler;

// Billboard in billboards.rs
struct fxParticle {
    // xyz: the middle, the first end of a segment, or the source of a flare, w: the turn around the normal
    center: vec4<f32>,
    // xy: the size, z: the frame, w: the bits of the number of the material
    size: vec4<f32>,
    color: vec4<f32>,
    // xy: the turns around its own axes, z: the bits of the two limits of the opacity, w: how far it is moved towards the camera. Of a
    // flare the offset, the reflection, nothing, and how far from the source it is gone.
    turn: vec4<f32>,
    // Offsets in xy, scales in zw. The second is half the width at the first end of a segment. The third is that at its other end, how
    // large the source of a flare is, or how strong an effect is.
    layer1: vec4<f32>,
    layer2: vec4<f32>,
    layer3: vec4<f32>,
    // The first is the colour at the other end of a segment
    layer1Color: vec4<f32>,
    layer2Color: vec4<f32>,
    layer3Color: vec4<f32>,
    // The axes of the node. The first is the other end of a segment.
    right: vec4<f32>,
    up: vec4<f32>,
}

@group(1) @binding(0) var<storage, read> particles: array<fxParticle>;

struct fxMaterial {
    // Of the three layers, 0 for none. The second can be a normal map.
    textures: vec4<u32>,
    // The columns of the first, its frames, the flags below, and one of the facings
    sheet: vec4<u32>,
    // How the layers count for the opacity, how the scene is bent, and how often it is blurred
    mode: vec4<u32>,
    // x: the brightness, y: how far in front of the scene it fades out, or 0
    tuning: vec4<f32>,
}

const BLENDS_FRAMES: u32 = 1u;
const MULTIPLIES_OPACITY: u32 = 2u;
const HAS_LAYERS: u32 = 4u;
const STRETCHES_LAST: u32 = 8u;
const IS_PLAIN: u32 = 16u;
const DISTORTS: u32 = 32u;
const BLURS: u32 = 64u;
const MULTIPLIES: u32 = 128u;
const BULGES: u32 = 256u;

const FACES_SCREEN: u32 = 0u;
const FACES_CAMERA: u32 = 1u;
const FACES_SOUTH: u32 = 2u;
const FACES_EAST: u32 = 3u;
const FACES_NODE_SOUTH: u32 = 4u;
const FACES_YAW: u32 = 5u;
const FACES_NODE_YAW: u32 = 6u;
const SEGMENTS: u32 = 7u;
const FLARES: u32 = 8u;

const OPACITY_OF_BOTH: u32 = 1u;
const OPACITY_OF_SECOND: u32 = 2u;

const STIRS: u32 = 0u;
const TWISTS: u32 = 1u;

fn MaterialOf(number: u32) -> fxMaterial {
    let row = number * 4u;
    return fxMaterial(materials[row], materials[row + 1u], materials[row + 2u], bitcast<vec4<f32>>(materials[row + 3u]));
}

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    // x: the frame, y: below which opacity it isn't drawn, z: where the opacity starts
    @location(2) frame: vec4<f32>,
    @location(3) layer1: vec4<f32>,
    @location(4) layer2: vec4<f32>,
    // Of a flare the place of the source on the screen, its depth, or -1 if it can't be seen, and its radius
    @location(5) layer3: vec4<f32>,
    @location(6) layer1Color: vec4<f32>,
    @location(7) layer2Color: vec4<f32>,
    @location(8) layer3Color: vec4<f32>,
    @location(9) @interpolate(flat) material: u32,
}

// Around a unit axis
fn RotateAround(v: vec3<f32>, axis: vec3<f32>, angle: f32) -> vec3<f32> {
    let c = cos(angle);
    let s = sin(angle);
    return v * c + cross(axis, v) * s + axis * dot(axis, v) * (1.0 - c);
}

fn Rotate(v: vec2<f32>, angle: f32) -> vec2<f32> {
    let c = cos(angle);
    let s = sin(angle);
    return vec2<f32>(c * v.x - s * v.y, s * v.x + c * v.y);
}

fn CameraRight() -> vec3<f32> {
    return vec3<f32>(sceneparam.view[0].x, sceneparam.view[1].x, sceneparam.view[2].x);
}

fn CameraUp() -> vec3<f32> {
    return vec3<f32>(sceneparam.view[0].y, sceneparam.view[1].y, sceneparam.view[2].y);
}

// The right and up of a sprite. toEye: from it to the camera, of any length
fn Axes(facing: u32, particle: fxParticle, toEye: vec3<f32>) -> array<vec3<f32>, 2> {
    let eastward = vec3<f32>(1.0, 0.0, 0.0);
    let upward = vec3<f32>(0.0, 1.0, 0.0);
    switch facing {
        case FACES_SOUTH: {
            return array(eastward, upward);
        }
        case FACES_EAST: {
            return array(vec3<f32>(0.0, 0.0, 1.0), upward);
        }
        case FACES_NODE_SOUTH: {
            return array(particle.right.xyz, particle.up.xyz);
        }
        case FACES_YAW, FACES_NODE_YAW: {
            let up = select(particle.up.xyz, upward, facing == FACES_YAW);
            let level = toEye - up * dot(toEye, up);
            // From right above there is no direction to turn to
            if dot(level, level) <= 1e-8 {
                return array(CameraRight(), up);
            }
            return array(normalize(cross(up, level)), up);
        }
        case FACES_CAMERA: {
            var forward = -CameraUp();
            if dot(toEye, toEye) > 1e-8 {
                forward = normalize(toEye);
            }
            let right = normalize(cross(select(eastward, upward, abs(forward.y) < 0.999), forward));
            return array(right, cross(forward, right));
        }
        default: {
            return array(CameraRight(), CameraUp());
        }
    }
}

// Moves a flare that is at its source on the screen, and finds how much of it is left
fn PlaceFlare(particle: fxParticle, corner: vec2<f32>, out: ptr<function, Varyings>) {
    let toClip = sceneparam.projection * sceneparam.view;
    let source = particle.center.xyz;
    let sourceClip = toClip * vec4<f32>(source, 1.0);
    (*out).layer2 = vec4<f32>(0.0, 0.0, 1.0, 1.0);
    // Behind the camera
    if sourceClip.w <= 1e-4 {
        (*out).color = vec4<f32>(0.0);
        (*out).layer3 = vec4<f32>(0.0, 0.0, -1.0, 0.0);
        (*out).position = vec4<f32>(0.0, 0.0, -1.0, 1.0);
        return;
    }
    let onQuad = CameraRight() * (corner.x * particle.size.x) + CameraUp() * (corner.y * particle.size.y);
    var clip = toClip * vec4<f32>(source + onQuad, 1.0);

    let place = sourceClip.xy / sourceClip.w;
    var reflected = place;
    if particle.turn.y == 1.0 {
        reflected = -place;
    } else if particle.turn.y == 2.0 {
        reflected = vec2<f32>(-place.x, place.y);
    }
    clip = vec4<f32>(clip.xy + (reflected - place) * particle.turn.x * clip.w, clip.zw);

    // How high a metre at the source is on the screen, whose height is 2
    let perMeter = abs(sceneparam.projection[1][1]) / sourceClip.w;
    let aspect = abs(sceneparam.projection[1][1]) / max(abs(sceneparam.projection[0][0]), 1e-6);
    var fade = 1.0;
    if particle.turn.w > 0.0 {
        let fromMiddle = length(vec2<f32>(place.x * aspect, place.y));
        fade = saturate(1.0 - fromMiddle / max(particle.turn.w * perMeter, 1e-6));
    }
    let isOnScreen = all(abs(place) <= vec2<f32>(1.0));
    (*out).color = vec4<f32>(particle.color.rgb, particle.color.a * fade);
    (*out).layer3 = vec4<f32>(
        FromClip(place),
        select(-1.0, sourceClip.z / sourceClip.w, isOnScreen),
        0.25 * particle.layer3.x * perMeter,
    );
    (*out).position = clip;
}

@vertex fn vs_main(@location(0) position: vec3<f32>, @builtin(instance_index) index: u32) -> Varyings {
    let particle = particles[index];
    let corner = position.xy;
    var out: Varyings;
    out.uv = vec2<f32>(corner.x + 0.5, 0.5 - corner.y);
    out.color = particle.color;
    out.frame = vec4<f32>(particle.size.z, unpack2x16unorm(bitcast<u32>(particle.turn.z)), 0.0);
    out.layer1 = particle.layer1;
    out.layer2 = particle.layer2;
    out.layer3 = particle.layer3;
    out.layer1Color = particle.layer1Color;
    out.layer2Color = particle.layer2Color;
    out.layer3Color = particle.layer3Color;
    out.material = bitcast<u32>(particle.size.w);

    let material = MaterialOf(out.material);
    let facing = material.sheet.w;
    if facing == SEGMENTS {
        // x is along the segment, y from one side to the other
        var end = particle.center.xyz;
        var halfWidth = particle.layer2.xyz;
        if corner.x > 0.0 {
            end = particle.right.xyz;
            halfWidth = particle.layer3.xyz;
            out.color = particle.layer1Color;
        }
        let place = end + halfWidth * (corner.y * 2.0);
        out.position = sceneparam.projection * sceneparam.view * vec4<f32>(place, 1.0);
        return out;
    }
    if facing == FLARES {
        PlaceFlare(particle, corner, &out);
        return out;
    }

    let center = particle.center.xyz;
    // A camera without perspective has no place to face to
    var toEye = sceneparam.eye.xyz - center;
    if SceneIsOrthographic() {
        toEye = SceneViewDirection(center);
    }
    let axes = Axes(facing, particle, toEye);
    let size = particle.size.xy;
    var across: vec2<f32>;
    if (material.sheet.z & STRETCHES_LAST) != 0u {
        across = Rotate(corner, particle.center.w) * size;
    } else {
        across = Rotate(corner * size, particle.center.w);
    }
    var offset = axes[0] * across.x + axes[1] * across.y;
    if facing != FACES_SCREEN && facing != FACES_CAMERA {
        offset = RotateAround(offset, normalize(axes[1]), particle.turn.y);
        offset = RotateAround(offset, normalize(axes[0]), particle.turn.x);
    }
    var world = center + offset;
    if particle.turn.w != 0.0 && dot(toEye, toEye) > 1e-8 {
        world += normalize(toEye) * particle.turn.w;
    }
    out.position = sceneparam.projection * sceneparam.view * vec4<f32>(world, 1.0);
    return out;
}

// What is there while a texture isn't loaded, so that the particle can still be seen
fn RoundSpot(uv: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(1.0, 1.0, 1.0, saturate(1.0 - length(uv - 0.5) * 2.0));
}

// How the uv of the particle changes from pixel to pixel
struct Steps {
    x: vec2<f32>,
    y: vec2<f32>,
}

// A texture over the whole particle, moved and scaled by the layer
fn Layer(tex: u32, uv: vec2<f32>, layer: vec4<f32>, steps: Steps) -> vec4<f32> {
    if tex == 0u {
        return RoundSpot(uv);
    }
    return SampleTextureGrad(tex, linearSampler, uv * layer.zw + layer.xy, steps.x * layer.zw, steps.y * layer.zw);
}

// A frame of the first texture. `tiles`: the texture repeats over the particle. Otherwise the uv stays half a texel inside of the frame, at
// the level that is read, so that nothing comes in from the other side of the texture or from the next frame, which would show the edges of
// the particle.
fn Frame(material: fxMaterial, uv: vec2<f32>, steps: Steps, frame: f32, tiles: bool, onParticle: vec2<f32>) -> vec4<f32> {
    let tex = material.textures.x;
    if tex == 0u {
        return RoundSpot(onParticle);
    }
    let sheet = SheetCell(frame, material.sheet.x, material.sheet.y);
    var inCell = fract(uv);
    if !tiles {
        let texels = vec2<f32>(TextureSize(tex)) / sheet.grid;
        let step = max(length(steps.x * texels), length(steps.y * texels));
        let inset = min(vec2<f32>(0.5 * max(step, 1.0)) / max(texels, vec2<f32>(1.0)), vec2<f32>(0.5));
        inCell = clamp(uv, inset, 1.0 - inset);
    }
    return SampleTextureGrad(tex, linearSampler, (sheet.cell + inCell) / sheet.grid, steps.x / sheet.grid, steps.y / sheet.grid);
}

// Along the camera's axis. Without perspective what is behind the camera has a negative one, so that differences are right.
fn SignedDepth(stored: f32) -> f32 {
    let projection = sceneparam.projection;
    if SceneIsOrthographic() {
        return (stored - projection[3][2]) / projection[2][2];
    }
    return ViewDepth(stored, vec4<f32>(projection[2][2], projection[3][2], projection[2][3], 0.0));
}

// A way on the particle, in its uv, as one on the screen. It follows how the particle is turned there.
fn OnScreen(way: vec2<f32>, steps: Steps, size: vec2<f32>) -> vec2<f32> {
    let determinant = steps.x.x * steps.y.y - steps.y.x * steps.x.y;
    if abs(determinant) < 1e-12 {
        return vec2<f32>(0.0);
    }
    let pixels = vec2<f32>(steps.y.y * way.x - steps.y.x * way.y, steps.x.x * way.y - steps.x.y * way.x) / determinant;
    return pixels / size;
}

fn SceneAt(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(sceneColor, linearSampler, saturate(uv), 0.0).rgb;
}

// How far a normal map moves the scene at an intensity of 1, in the uv of the particle. What the game does isn't known.
const NORMAL_MAP_STRENGTH: f32 = 0.1;

const HALF_PI: f32 = 1.5707963;

// The scene behind the particle, bent or blurred inside of an ellipse. Its colour is a tint.
fn ShowScene(in: Varyings, material: fxMaterial, steps: Steps) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(sceneColor, 0));
    let onScreen = in.position.xy / size;
    let intensity = in.layer3.x;
    let fromMiddle = (in.uv - 0.5) * 2.0;
    let distance = length(fromMiddle) / max(in.layer3.y, 1e-3);
    // There is no picture of the scene to show if it is only a texel
    if distance >= 1.0 || all(size == vec2<f32>(1.0)) {
        discard;
    }
    var weight = 1.0 - smoothstep(0.7, 1.0, distance);
    if (material.sheet.z & BULGES) != 0u {
        weight = sqrt(max(1.0 - distance * distance, 0.0));
    }
    var tint = in.color;
    if material.textures.x != 0u {
        tint *= Layer(material.textures.x, in.uv, vec4<f32>(0.0, 0.0, 1.0, 1.0), steps);
    }
    let alpha = saturate(tint.a);
    if alpha < in.frame.y || alpha <= 0.0 {
        discard;
    }

    var scene: vec3<f32>;
    if (material.sheet.z & BLURS) != 0u {
        // From the pixel towards the middle
        let taps = min(6u * clamp(material.mode.z, 1u, 8u), 32u);
        let way = OnScreen((vec2<f32>(0.5) - in.uv) * in.layer3.w * weight, steps, size);
        for (var i = 0u; i < taps; i++) {
            scene += SceneAt(onScreen + way * (f32(i) / f32(taps - 1u)));
        }
        scene /= f32(taps);
    } else {
        let hold = (1.0 - distance) * (1.0 - distance);
        var way: vec2<f32>;
        if material.mode.y == STIRS {
            way = (Rotate(fromMiddle, in.layer3.z * hold * intensity) - fromMiddle) * 0.5;
        } else if material.mode.y == TWISTS {
            way = (Rotate(fromMiddle, intensity * HALF_PI * hold) - fromMiddle) * 0.5;
        } else if material.textures.y != 0u {
            let normal = Layer(material.textures.y, in.uv, in.layer2, steps).rg * 2.0 - 1.0;
            way = normal * intensity * NORMAL_MAP_STRENGTH;
        }
        // The files have intensities up to 200, mostly about 1. Even the strongest take nothing from farther than half the particle.
        way *= weight;
        way *= min(0.5 / max(length(way), 1e-6), 1.0);
        scene = SceneAt(onScreen + OnScreen(way, steps, size));
    }
    scene *= tint.rgb;
    return vec4<f32>(select(saturate(scene), scene, linearOutput), alpha);
}

// How much of the source of a flare the scene doesn't hide, by five points of it
fn FlareVisibility(source: vec4<f32>) -> f32 {
    if source.z < 0.0 {
        return 0.0;
    }
    if sceneparam.sceneDepthTexture == 0u {
        return 1.0;
    }
    let size = vec2<f32>(textureDimensions(sceneDepth, 0));
    let radius = max(source.w * size.y, 1.0);
    var points = array(vec2(0.0), vec2(radius, 0.0), vec2(-radius, 0.0), vec2(0.0, radius), vec2(0.0, -radius));
    var seen = 0.0;
    for (var i = 0; i < 5; i++) {
        let pixel = clamp(vec2<i32>(source.xy * size + points[i]), vec2<i32>(0), vec2<i32>(size) - 1);
        // What is nearer has a larger one
        if textureLoad(sceneDepth, pixel, 0) <= source.z + 1e-6 {
            seen += 1.0;
        }
    }
    return seen / 5.0;
}

// The brightness of a texture without an opacity, taken as one
fn AsOpacity(layer: vec4<f32>) -> f32 {
    return max(layer.r, max(layer.g, layer.b)) * layer.a;
}

@fragment fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    let steps = Steps(dpdx(in.uv), dpdy(in.uv));
    let material = MaterialOf(in.material);
    let flags = material.sheet.z;
    if (flags & (DISTORTS | BLURS)) != 0u {
        return ShowScene(in, material, steps);
    }

    let uv = in.uv * in.layer1.zw + in.layer1.xy;
    let steps1 = Steps(steps.x * in.layer1.zw, steps.y * in.layer1.zw);
    let isMoved = any(abs(in.layer1 - vec4<f32>(0.0, 0.0, 1.0, 1.0)) > vec4<f32>(1e-4));
    let tiles = material.sheet.w == SEGMENTS || isMoved;
    let frame = in.frame.x;
    var color = Frame(material, uv, steps1, frame, tiles, in.uv);
    if (flags & BLENDS_FRAMES) != 0u && material.sheet.y > 1u && fract(frame) > 0.001 {
        color = mix(color, Frame(material, uv, steps1, frame + 1.0, tiles, in.uv), fract(frame));
    }
    if (flags & IS_PLAIN) != 0u {
        color = vec4<f32>(1.0);
    }

    if (flags & HAS_LAYERS) != 0u {
        let mode = material.mode.x;
        color *= in.layer1Color;
        if material.textures.y != 0u {
            let second = Layer(material.textures.y, in.uv, in.layer2, steps) * in.layer2Color;
            if mode == OPACITY_OF_BOTH || mode == OPACITY_OF_SECOND {
                color.a *= AsOpacity(second);
            } else {
                color = vec4<f32>(color.rgb * second.rgb, color.a);
            }
        }
        if material.textures.z != 0u {
            let third = Layer(material.textures.z, in.uv, in.layer3, steps) * in.layer3Color;
            if mode == OPACITY_OF_BOTH {
                color.a *= AsOpacity(third);
            } else {
                color = vec4<f32>(color.rgb * third.rgb, color.a);
            }
        }
    }
    if (flags & MULTIPLIES_OPACITY) != 0u {
        color = vec4<f32>(color.rgb * color.a, color.a);
    }
    color *= in.color;

    var alpha = saturate(color.a);
    if material.sheet.w == FLARES {
        alpha *= FlareVisibility(in.layer3);
    }
    if alpha < in.frame.y {
        discard;
    }
    let start = in.frame.z;
    if start > 0.0 {
        alpha = saturate((alpha - start) / max(1.0 - start, 1e-4));
    }
    if material.tuning.y > 0.0 && sceneparam.sceneDepthTexture != 0u {
        let stored = textureLoad(sceneDepth, vec2<i32>(in.position.xy), 0);
        // Nothing is behind it at 0
        if stored > 0.0 {
            alpha *= saturate((SignedDepth(stored) - SignedDepth(in.position.z)) / material.tuning.y);
        }
    }
    if alpha <= 0.0 {
        discard;
    }

    // Colours above 1 stay as they are: by how much brighter one is than another, the parts of an effect are told apart
    var rgb = color.rgb * material.tuning.x;
    rgb = select(saturate(rgb), rgb, linearOutput);
    // The target is multiplied by all of it, so what is transparent is white
    if (flags & MULTIPLIES) != 0u {
        return vec4<f32>(mix(vec3<f32>(1.0), rgb, alpha), 1.0);
    }
    return vec4<f32>(rgb, alpha);
}
