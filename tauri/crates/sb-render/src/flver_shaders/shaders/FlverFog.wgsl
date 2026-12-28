// The fog in front of a transparent pixel. The passes of renderer-fog lay it over what is opaque, and here it is found the same way.

const FOG_FAR_STEPS: u32 = 8u;

// Keep the same falloff as density_at in FogParams.wgsl, including below the start height.
fn FogDensity(y: f32) -> f32 {
    let z = clamp(sceneparam.fogDensity.z * (y - sceneparam.fogDensity.w), -80.0, 80.0);
    let height = select(2.0 - exp(z), exp(-z), z >= 0.0);
    return max(sceneparam.fogDensity.x + sceneparam.fogDensity.y * height, 0.0);
}

fn FogPhase(cosAngle: f32, g: f32) -> f32 {
    let gg = g * g;
    let peak = (1.0 - gg) / pow(max(1.0 - g, 1e-3), 3.0);
    return (1.0 - gg) / pow(max(1.0 + gg - 2.0 * g * cosAngle, 1e-6), 1.5) / peak;
}

fn FogHeightAttenuation(y: f32, attenuation: f32) -> f32 {
    return exp(-max(attenuation, 0.0) * max(y - sceneparam.fogDensity.w, 0.0));
}

// rgb: the light that comes from the fog, a: the share of the pixel's that comes through
fn FogAt(worldPos: vec3<f32>, screen: vec2<f32>) -> vec4<f32> {
    let depth = abs((sceneparam.view * vec4<f32>(worldPos, 1.0)).z);
    let far = sceneparam.fogRange.x;
    let slices = max(sceneparam.fogSlices, 1.0);
    let nothing = vec4<f32>(0.0, 0.0, 0.0, 1.0);

    // Each slice has the fog up to its far side, and before the first it fades in. The sampler repeats, so keep half a texel inside.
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
    let sunTravel = Travel(sceneparam.fogSun.xyz);
    let phase = FogPhase(dot(normalize(toPixel), -sunTravel), sceneparam.fogOpposite.w);
    let sun = mix(sceneparam.fogOpposite.rgb, sceneparam.fogDirect.rgb, phase);
    let stepDepth = (min(depth, end) - far) / f32(FOG_FAR_STEPS);
    let stepLength = stepDepth * length(toPixel) / max(depth, 1e-4);
    for (var i = 0u; i < FOG_FAR_STEPS; i++) {
        let y = eye.y + toPixel.y * (far + (f32(i) + 0.5) * stepDepth) / max(depth, 1e-4);
        let density = FogDensity(y);
        let light = sceneparam.fogSky.rgb * FogHeightAttenuation(y, sceneparam.fogSky.w)
            + sun * FogHeightAttenuation(y, sceneparam.fogDirect.w);
        let extinction = density * (1.0 + sceneparam.fogExtinction.x);
        let through = exp(-extinction * stepLength);
        fog = vec4<f32>(
            fog.rgb + fog.a * light * density * (1.0 - through) / max(extinction, 1e-6),
            fog.a * through,
        );
    }
    return fog;
}
