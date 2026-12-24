// The ways a material moves its vertices, from its entry 3: x of `params` is how far, y how often in a second.

#include "TexturePools.wgsl"

@id(60) override deformer: u32 = 0u;

const DEFORM_VAT: u32 = 1u;
const DEFORM_SWAY: u32 = 2u;
const DEFORM_WIND_BEND: u32 = 3u;
const DEFORM_WIND_PIVOT: u32 = 4u;
const DEFORM_VAT_LOOP: u32 = 5u;
const DEFORM_SWING: u32 = 6u;
const DEFORM_BIRDS: u32 = 7u;
const DEFORM_DIRECTIONAL_WAVE: u32 = 8u;
const DEFORM_VAT_FRAME: u32 = 9u;
const DEFORM_LASER: u32 = 10u;

const TWO_PI: f32 = 6.2831853;
const WIND_FORCE_SCALE: f32 = 0.05;

struct deformData {
    params: vec4<f32>,
    direction: vec4<f32>,
    // The textures of an animation: positions and normals
    textures: vec2<u32>,
    extra: vec2<f32>,
}

fn DeformEntry() -> deformData {
    // Out of date instances can have any material
    if (firstEntry + 4u) * 3u > arrayLength(&materials) {
        return deformData(vec4<f32>(0.0), vec4<f32>(0.0), vec2<u32>(0u), vec2<f32>(0.0));
    }
    return deformData(Row(3u, 0u), Row(3u, 1u), Bits(3u, 2u).xy, Row(3u, 2u).zw);
}

struct Moved {
    position: vec3<f32>,
    normal: vec3<f32>,
}

// Columns are vertices and rows are frames. The texture may be the default one of a single texel until it is loaded.
fn FetchVat(tex: u32, column: i32, row: i32) -> vec3<f32> {
    let last = vec2<i32>(TextureSize(tex)) - 1;
    return LoadTexture(tex, clamp(vec2<i32>(column, row), vec2<i32>(0), last), 0).xyz;
}

fn VatBetween(tex: u32, column: i32, frame: f32) -> vec3<f32> {
    let row = i32(floor(frame));
    let next = min(row + 1, i32(TextureSize(tex).y) - 1);
    return mix(FetchVat(tex, column, row), FetchVat(tex, column, next), fract(frame));
}

// Two bytes, as vertices that were split when the model was made share a column
fn VatColumn(columnBytes: vec2<f32>) -> i32 {
    return i32(columnBytes.x * 255.0 + columnBytes.y * 65280.0 + 0.5);
}

// The frame of an animation that goes on and on
fn VatFrame(tex: u32, start: f32, rate: f32) -> f32 {
    let height = f32(TextureSize(tex).y);
    return fract((height * fract(start) + sceneparam.materialTime) * rate / height) * height;
}

fn DeformVat(deform: deformData, still: Moved, columnBytes: vec2<f32>, strength: f32, start: f32) -> Moved {
    let positions = deform.textures.x;
    let normals = deform.textures.y;
    // Not loaded yet
    if positions == 0u || normals == 0u {
        return still;
    }
    let frame = VatFrame(positions, start, deform.params.y);
    let column = min(VatColumn(columnBytes), i32(TextureSize(positions).x) - 1);
    return Moved(
        still.position + VatBetween(positions, column, frame) * deform.params.x * strength,
        VatBetween(normals, column, frame) * 2.0 - 1.0,
    );
}

// Of a cutscene, which gives the textures and in params.y how far through it is, from 0 to 1
fn DeformVatFrame(deform: deformData, still: Moved, columnBytes: vec2<f32>) -> Moved {
    let positions = deform.textures.x;
    if positions == 0u {
        return still;
    }
    let size = vec2<i32>(TextureSize(positions));
    // Whole numbers here. One past the texture doesn't move.
    let column = i32(columnBytes.x + columnBytes.y * 256.0 + 0.5);
    if column >= size.x {
        return still;
    }
    let frame = saturate(deform.params.y) * f32(max(size.y - 1, 0));
    var moved = still;
    moved.position += VatBetween(positions, column, frame) * deform.params.x;
    if deform.textures.y != 0u {
        moved.normal = VatBetween(deform.textures.y, column, frame) * 2.0 - 1.0;
    }
    return moved;
}

// Birds flap by an animation, roll about their bodies and fly along an ellipse. TEXCOORD3 is the middle of a bird's body, and
// TEXCOORD2.x its own speed.
//   params: x radius, y frames a second, z speed, w offset
//   direction: xyz size of the ellipse, w roll
//   extra: x how much the own speed counts, y how often it bobs, either 0 if it doesn't
fn DeformBirds(deform: deformData, still: vec3<f32>, columnBytes: vec2<f32>, ownSpeed: f32, body: vec3<f32>) -> vec3<f32> {
    var position = still;
    let positions = deform.textures.x;
    if positions != 0u {
        let column = min(VatColumn(columnBytes), i32(TextureSize(positions).x) - 1);
        position += VatBetween(positions, column, VatFrame(positions, ownSpeed, deform.params.y));
    }

    let time = sceneparam.materialTime * deform.params.z;
    var angle = -time - deform.params.w;
    if deform.extra.x != 0.0 {
        angle *= (fract(ownSpeed) + 1.0) * deform.extra.x;
    }
    let sinAngle = sin(angle);
    let cosAngle = cos(angle);
    var height = deform.direction.y;
    var lift = 0.0;
    if deform.extra.y != 0.0 {
        let bob = SmoothTriangle(time * deform.extra.y);
        height *= bob;
        lift = (bob - 0.5) * 2.0;
    }
    let orbit = vec3<f32>(deform.direction.x * cosAngle, height * sinAngle, sinAngle * deform.direction.z) * deform.params.x;
    if dot(orbit, orbit) < 1e-8 {
        return position + orbit;
    }

    // It rolls about the way it flies, through its body
    let heading = orbit.xz * inverseSqrt(dot(orbit, orbit));
    let axis = normalize(vec2<f32>(-heading.y, heading.x));
    let fromBody = position - body;
    let onAxis = body.xz + axis * dot(axis, fromBody.xz);
    let aside = position.xz - onAxis;
    let roll = cosAngle * deform.direction.w;
    let sinRoll = sin(roll);
    let cosRoll = cos(roll);
    let sideways = aside.x * axis.y - aside.y * axis.x;
    let rolled = vec3<f32>(
        onAxis.x + cosRoll * aside.x - sinRoll * axis.y * fromBody.y,
        body.y + cosRoll * fromBody.y + sinRoll * sideways,
        onAxis.y + cosRoll * aside.y + sinRoll * axis.x * fromBody.y,
    );

    // And looks ahead
    let lifted = rolled - lift;
    let sinTurn = sin(-angle);
    let cosTurn = cos(-angle);
    return orbit + lift + vec3<f32>(
        cosTurn * lifted.x + sinTurn * lifted.z,
        lifted.y,
        cosTurn * lifted.z - sinTurn * lifted.x,
    );
}

// An energy effect swells along its normal by TEXCOORD4, which is in the bytes of the second UV set, and more where a noise is
// bright. params: x how much more, y the speed, zw the scroll. extra: the noise's tiling.
fn DeformLaser(deform: deformData, position: vec3<f32>, normal: vec3<f32>, uv: vec2<f32>, uv2: vec2<i32>) -> vec3<f32> {
    let bytes = vec2<u32>(uv2) & vec2<u32>(0xFFFFu);
    let amount = vec3<f32>(vec3<u32>(bytes.x & 0xFFu, bytes.x >> 8u, bytes.y & 0xFFu)) / 255.0;
    let at = (uv + ScrollTime() * deform.params.y * deform.params.zw) * deform.extra;
    var noise = 0.0;
    if deform.textures.x != 0u {
        noise = SampleTextureLevel(deform.textures.x, linearSampler, at, 0.0).r;
        if deform.textures.y != 0u {
            noise = StoredFromSrgb(vec3<f32>(noise)).r;
        }
    }
    return position + amount * normal * deform.direction.xyz * (1.0 + noise * deform.params.x);
}

// What moves in the space of the model
fn DeformInModel(
    position: vec3<f32>,
    normal: vec3<f32>,
    storedNormal: vec4<i32>,
    uv: vec2<f32>,
    uv2: vec2<i32>,
    texcoord1: vec4<f32>,
    texcoord2: vec4<f32>,
    texcoord3: vec4<f32>,
) -> Moved {
    let still = Moved(position, normal);
    let deform = DeformEntry();
    let hasAnimation = HasFeature(FEATURE_VERTEX_ANIMATION);
    if deformer == DEFORM_VAT && hasAnimation {
        return DeformVat(deform, still, texcoord2.xy, texcoord1.z, texcoord3.x);
    }
    if deformer == DEFORM_VAT_LOOP && hasAnimation {
        return DeformVat(deform, still, texcoord1.xy, 1.0, texcoord2.x);
    }
    // Always, as it belongs to a cutscene like the movement of its bones
    if deformer == DEFORM_VAT_FRAME {
        return DeformVatFrame(deform, still, texcoord3.xy);
    }
    if deformer == DEFORM_BIRDS && HasFeature(FEATURE_BIRDS) {
        return Moved(DeformBirds(deform, position, texcoord1.xy, texcoord2.x, texcoord3.xyz), normal);
    }
    if deformer == DEFORM_SWAY && HasFeature(FEATURE_SWAY) {
        let wave = SmoothTriangle(deform.params.y * (sceneparam.materialTime + texcoord1.x * 2.0)) * 2.0 - 1.0;
        return Moved(position + deform.direction.xyz * deform.params.x * texcoord1.z * wave, normal);
    }
    if deformer == DEFORM_LASER {
        return Moved(DeformLaser(deform, position, vec3<f32>(storedNormal.xyz) / 127.0, uv, uv2), normal);
    }
    return still;
}

// The games add up to 8 sources of wind. This is one that blows everywhere: a steady force, and a wave that travels along.
fn WindForce(worldPos: vec3<f32>, timeOffset: f32) -> vec3<f32> {
    let direction = sceneparam.wind.xy;
    let time = sceneparam.materialTime + timeOffset;
    let phase = dot(worldPos.xz, direction);
    let wave = sin(TWO_PI / sceneparam.windPeriod * (time - phase));
    // Two slow waves for the gusts, which hardly ever repeat
    let gust = 0.75 + 0.25 * sin(TWO_PI * 0.07 * time - phase * 0.05) * sin(TWO_PI * 0.19 * time - phase * 0.11);
    let force = (sceneparam.wind.z + sceneparam.wind.w * wave) * gust * WIND_FORCE_SCALE;
    return vec3<f32>(direction.x, 0.0, direction.y) * force;
}

fn TurnedAbout(pivot: vec3<f32>, axis: vec3<f32>, angle: f32, position: vec3<f32>) -> vec3<f32> {
    let toPosition = position - pivot;
    let along = axis * dot(axis, toPosition);
    return pivot + along + (toPosition - along) * cos(angle) + cross(axis, toPosition) * sin(angle);
}

// What moves in the world. Of all but the bending, TEXCOORD3 is a pivot in the model.
fn DeformInWorld(
    position: vec3<f32>,
    toWorld: mat4x4<f32>,
    up: vec3<f32>,
    texcoord1: vec4<f32>,
    texcoord2: vec4<f32>,
    texcoord3: vec4<f32>,
) -> vec3<f32> {
    let deform = DeformEntry();
    let pivot = (toWorld * vec4<f32>(texcoord3.xyz, 1.0)).xyz;
    if deformer == DEFORM_WIND_BEND && HasFeature(FEATURE_WIND) {
        // Along the wind, and down as on a sphere
        let strength = texcoord1.y;
        var bend = WindForce(position, 0.0).xz * strength;
        bend /= sqrt(dot(bend, bend) + 1.0);
        let height = sqrt(saturate(1.0 - dot(bend, bend))) - 1.0;
        return position + vec3<f32>(bend.x, height, bend.y) * strength;
    }
    if deformer == DEFORM_WIND_PIVOT && HasFeature(FEATURE_WIND) {
        // Its up tips towards the wind
        let force = WindForce(position, deform.params.y * texcoord1.x);
        let magnitude = length(force);
        if magnitude < 1e-5 {
            return position;
        }
        let axis = cross(normalize(up), force / magnitude);
        if dot(axis, axis) < 1e-8 {
            return position;
        }
        let angle = log(magnitude + 1.0) * deform.params.x;
        return mix(position, TurnedAbout(pivot, normalize(axis), angle, position), 1.0 - texcoord2.z);
    }
    if deformer == DEFORM_SWING && HasFeature(FEATURE_SWAY) {
        let time = (deform.direction.w * texcoord2.x + sceneparam.materialTime) * deform.params.y;
        let angle = (SmoothTriangle(time) * 2.0 - 1.0) * deform.params.x;
        let axis = Rotation(toWorld) * deform.direction.xyz;
        if dot(axis, axis) < 1e-8 {
            return position;
        }
        return mix(position, TurnedAbout(pivot, normalize(axis), angle, position), 1.0 - texcoord1.z);
    }
    if deformer == DEFORM_DIRECTIONAL_WAVE && HasFeature(FEATURE_WIND) {
        // It leans by params.x, and moves by a wave whose phase a noise in the world gives.
        //   params: z how much the noise moves the phase, w its size in the world
        //   direction: xyz axis of the lean, w how far up. extra: how far aside.
        var noise = 0.0;
        if deform.textures.x != 0u && deform.params.w != 0.0 {
            noise = SampleTextureLevel(deform.textures.x, linearSampler, pivot.xz / deform.params.w, 0.0).r;
        }
        let wave = SmoothTriangle((deform.params.z * noise + sceneparam.materialTime) * deform.params.y);
        let free = 1.0 - texcoord1.z;
        var moved = position;
        if dot(deform.direction.xyz, deform.direction.xyz) > 1e-8 {
            let leaned = TurnedAbout(pivot, normalize(deform.direction.xyz), deform.params.x, position);
            moved = mix(position, leaned, free);
        }
        let way = vec3<f32>(deform.extra.x * texcoord1.x, deform.direction.w, deform.extra.y * texcoord1.x);
        return moved + way * free * wave;
    }
    return position;
}
