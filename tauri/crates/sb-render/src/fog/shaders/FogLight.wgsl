// The volumetric fog of a map: how thick it is at a place, and what light it has there. All of it is in the fields of sceneparam that
// begin with fog, see VolumetricFog in volumetric.rs. The colours have the exposure in them.
//
// How the game makes fog of these numbers isn't known. This is a reading of them, but for the density, which is that of the shaders of
// Sekiro and Nightreign.

#include "SceneParams.wgsl"

// For each metre. The part that depends on the height falls off above the offset. Below, it only grows to twice of what it is there.
fn FogDensity(y: f32) -> f32 {
    let z = clamp(sceneparam.fogDensity.z * (y - sceneparam.fogDensity.w), -80.0, 80.0);
    let height = select(2.0 - exp(z), exp(-z), z >= 0.0);
    return max(sceneparam.fogDensity.x + sceneparam.fogDensity.y * height, 0.0);
}

// How much more light is taken away than what the density scatters
fn FogExtinction(density: f32) -> f32 {
    return density * (1.0 + sceneparam.fogExtinction.x);
}

// Henyey-Greenstein, scaled so that it is 1 when looking straight at the light
fn FogPhase(cosAngle: f32, g: f32) -> f32 {
    let gg = g * g;
    let peak = (1.0 - gg) / pow(max(1.0 - g, 1e-3), 3.0);
    return (1.0 - gg) / pow(max(1.0 + gg - 2.0 * g * cosAngle, 1e-6), 1.5) / peak;
}

fn FogHeightAttenuation(y: f32, attenuation: f32) -> f32 {
    return exp(-max(attenuation, 0.0) * max(y - sceneparam.fogDensity.w, 0.0));
}

// Of the sun, as it is seen in this direction
fn FogSunColor(direction: vec3<f32>) -> vec3<f32> {
    let sun = sceneparam.fogSun.xyz;
    var travel = vec3<f32>(0.0, -1.0, 0.0);
    if dot(sun, sun) > 1e-10 {
        travel = normalize(sun);
    }
    return mix(sceneparam.fogOpposite.rgb, sceneparam.fogDirect.rgb, FogPhase(dot(direction, -travel), sceneparam.fogOpposite.w));
}

// Goes `length` further from the eye, through fog of one density in this light
fn FogStep(fog: vec4<f32>, light: vec3<f32>, density: f32, length: f32) -> vec4<f32> {
    let extinction = FogExtinction(density);
    let through = exp(-extinction * length);
    // Less what the fog takes away within the step
    let scattered = light * density * (1.0 - through) / max(extinction, 1e-6);
    return vec4<f32>(fog.rgb + fog.a * scattered, fog.a * through);
}

// What is seen at a place on the screen, `clip`, for each metre ahead of the camera. Only a perspective view has fog.
fn FogRay(clip: vec2<f32>) -> vec3<f32> {
    let projection = sceneparam.projection;
    let ahead = sign(projection[2][3]);
    let across = (clip - projection[2].xy * ahead) / vec2<f32>(projection[0][0], projection[1][1]);
    let view = mat3x3<f32>(sceneparam.view[0].xyz, sceneparam.view[1].xyz, sceneparam.view[2].xyz);
    return transpose(view) * vec3<f32>(across, ahead);
}
