// The volumetric fog between the eye and a place: for the pass that lays it over what is opaque, and for transparent models. Whoever
// includes it has a sampler that filters, linearSampler.

#include "FogLight.wgsl"
#include "SceneTextures.wgsl"

const FOG_FAR_STEPS: u32 = 8u;

// rgb: the light that comes from the fog, a: the share of the place's own that comes through
fn FogInFront(worldPos: vec3<f32>, screen: vec2<f32>) -> vec4<f32> {
    let depth = abs((sceneparam.view * vec4<f32>(worldPos, 1.0)).z);
    let far = sceneparam.fogRange.x;
    let slices = max(sceneparam.fogSlices, 1.0);
    let nothing = vec4<f32>(0.0, 0.0, 0.0, 1.0);

    // Each slice has the fog up to its far side, and before the first it fades in. The sampler may repeat, so keep half a texel inside.
    let into = max(min(depth, far), sceneparam.fogNear) / sceneparam.fogNear;
    let s = log(into) / max(sceneparam.fogLogRatio, 1e-6) * slices;
    let slice = clamp(s - 1.0, 0.0, slices - 1.0);
    let size = vec3<f32>(textureDimensions(fogVolume, 0));
    let uvw = vec3<f32>(screen / max(sceneparam.fogRange.zw, vec2<f32>(1.0)), (slice + 0.5) / slices);
    var fog = textureSampleLevel(fogVolume, linearSampler, clamp(uvw, 0.5 / size, 1.0 - 0.5 / size), 0.0);
    fog = mix(nothing, fog, saturate(s));

    // Past the volume, in steps through the same fog, with the light of the sky and the sun without shadows
    let end = sceneparam.fogRange.y;
    if end <= far || depth <= far {
        return fog;
    }
    let eye = sceneparam.eye.xyz;
    let toPixel = worldPos - eye;
    let sun = FogSunColor(normalize(toPixel));
    let stepDepth = (min(depth, end) - far) / f32(FOG_FAR_STEPS);
    let stepLength = stepDepth * length(toPixel) / max(depth, 1e-4);
    for (var i = 0u; i < FOG_FAR_STEPS; i++) {
        let y = eye.y + toPixel.y * (far + (f32(i) + 0.5) * stepDepth) / max(depth, 1e-4);
        let light = sceneparam.fogSky.rgb * FogHeightAttenuation(y, sceneparam.fogSky.w)
            + sun * FogHeightAttenuation(y, sceneparam.fogDirect.w);
        fog = FogStep(fog, light, FogDensity(y), stepLength);
    }
    return fog;
}
