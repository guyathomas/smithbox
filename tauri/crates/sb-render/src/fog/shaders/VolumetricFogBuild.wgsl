// Fills the volume of the fog. Its cells are spread evenly over the screen, and its slices evenly in the logarithm of how far ahead of
// the camera they are. Each thread takes one column of cells from the camera on, and gathers the light that the fog scatters towards the
// camera and how much light it lets through. A cell has both of them for all up to its far side.

#include "SceneLights.wgsl"
#include "SceneTextures.wgsl"
#include "ScreenSpace.wgsl"
#include "FogLight.wgsl"

struct fogVolumeParams {
    // The size in cells, and in w into how many steps each slice is cut
    volume: vec4<u32>,
    // How far from the eye the light of the sky begins, and that of the sun. z and w scale the light of lamps and their range; without
    // lamps z is 0.
    start: vec4<f32>,
}

@group(1) @binding(0) var<uniform> params: fogVolumeParams;
@group(1) @binding(1) var volume: texture_storage_3d<rgba16float, write>;

const LIGHT_DIRECTIONAL: u32 = 0u;
const LIGHT_SPOT: u32 = 2u;

// From 0 up to where a light begins to 1 a metre later
fn StartRamp(distance: f32, start: f32) -> f32 {
    return saturate(distance - start + 1.0);
}

// Whether the sun reaches a place, by one texel of the map of its shadows
fn SunReaches(worldPos: vec3<f32>, depth: f32) -> f32 {
    if sceneparam.fogSun.w < 0.5 || sceneparam.shadowTexture == 0u || sceneparam.shadowCascadeCount == 0u
        || depth >= sceneparam.shadowFadeEnd {
        return 1.0;
    }
    let last = min(sceneparam.shadowCascadeCount, 4u) - 1u;
    var cascade = 0u;
    while cascade < last && depth >= sceneparam.shadowSplits[cascade] {
        cascade++;
    }
    let clip = sceneparam.shadowMatrices[cascade] * vec4<f32>(worldPos, 1.0);
    let ndc = clip.xyz / clip.w;
    if any(abs(ndc.xy) > vec2<f32>(1.0)) || ndc.z > 1.0 {
        return 1.0;
    }
    let size = i32(sceneparam.shadowMapSize) / 2;
    let low = vec2<i32>(i32(cascade % 2u), i32(cascade / 2u)) * size;
    let texel = clamp(vec2<i32>((ndc.xy * 0.5 + 0.5) * f32(size)) + low, low, low + size - 1);
    let mapSize = vec2<i32>(textureDimensions(shadowMap));
    let stored = textureLoad(shadowMap, min(texel, mapSize - 1), 0);
    let bias = sceneparam.shadowTexelSizes[cascade] * sceneparam.shadowDepthScales[cascade];
    var lit = step(stored, ndc.z + bias);
    lit = mix(lit, 1.0, smoothstep(sceneparam.shadowFadeStart, sceneparam.shadowFadeEnd, depth));
    return mix(1.0, lit, sceneparam.shadowStrength);
}

// The light of the map's lamps at a place. The sun isn't one of them.
fn Lamps(worldPos: vec3<f32>) -> vec3<f32> {
    let rangeScale = max(params.start.w, 1e-3);
    // The clusters only know the lamps whose own range reaches the place
    var list = lightList(sceneparam.mapLightCount, LIGHT_CLUSTER_NONE);
    if rangeScale <= 1.0 {
        list = MapLightsAt(worldPos);
    }
    var total = vec3<f32>(0.0);
    for (var i = 0u; i < list.count; i++) {
        let light = MapLightEntry(MapLightInList(list, i));
        let kind = u32(light.light.directionType.w + 0.5);
        let range = light.light.positionRange.w * rangeScale;
        let toLight = light.light.positionRange.xyz - worldPos;
        let squared = dot(toLight, toLight);
        if kind == LIGHT_DIRECTIONAL || (range > 0.0 && squared > range * range) {
            continue;
        }
        let distance = sqrt(squared);
        var amount = 1.0 / (squared + 1.0);
        if range > 0.0 {
            let fade = saturate(1.0 - distance / range);
            let window = saturate(1.0 - pow(distance / range, 4.0));
            amount = select(amount * window * window, fade * fade, light.light.spot.z > 0.5);
        }
        if kind == LIGHT_SPOT {
            amount *= MapSpotCone(light, -toLight);
        }
        total += light.light.colorIntensity.rgb * light.light.colorIntensity.a * amount;
    }
    return total * params.start.z;
}

@compute @workgroup_size(8, 8) fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let cell = id.xy;
    let size = params.volume.xyz;
    if any(cell >= size.xy) {
        return;
    }
    let eye = sceneparam.eye.xyz;
    let ray = FogRay(ToClip((vec2<f32>(cell) + 0.5) / vec2<f32>(size.xy)));
    // In metres along the ray, for each metre ahead of the camera
    let scale = length(ray);
    let sunColor = FogSunColor(ray / scale);
    let hasLamps = params.start.z > 0.0 && sceneparam.mapLightCount > 0u;

    // Each column begins at another part of its steps, so that the slices don't show as bands
    let jitter = fract(52.9829189 * fract(0.06711056 * f32(cell.x) + 0.00583715 * f32(cell.y)));
    let steps = params.volume.w;
    var fog = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    var sliceStart = sceneparam.fogNear;
    for (var slice = 0u; slice < size.z; slice++) {
        let sliceEnd = sceneparam.fogNear * exp(sceneparam.fogLogRatio * f32(slice + 1u) / f32(size.z));
        let stepDepth = (sliceEnd - sliceStart) / f32(steps);
        var lamps = vec3<f32>(0.0);
        if hasLamps {
            lamps = Lamps(eye + ray * 0.5 * (sliceStart + sliceEnd));
        }
        for (var i = 0u; i < steps; i++) {
            let depth = sliceStart + (f32(i) + jitter) * stepDepth;
            let worldPos = eye + ray * depth;
            let density = FogDensity(worldPos.y);
            if density <= 0.0 {
                continue;
            }
            let distance = depth * scale;
            let sky = FogHeightAttenuation(worldPos.y, sceneparam.fogSky.w) * StartRamp(distance, params.start.x);
            let sun = SunReaches(worldPos, depth) * FogHeightAttenuation(worldPos.y, sceneparam.fogDirect.w)
                * StartRamp(distance, params.start.y);
            fog = FogStep(fog, sceneparam.fogSky.rgb * sky + sunColor * sun + lamps, density, stepDepth * scale);
        }
        textureStore(volume, vec3<u32>(cell, slice), fog);
        sliceStart = sliceEnd;
    }
}
