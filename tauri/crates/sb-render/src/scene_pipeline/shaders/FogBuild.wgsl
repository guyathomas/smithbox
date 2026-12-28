// One ray for each screen tile, integrated to the end of every logarithmic depth slice.
#include "SceneParams.wgsl"
#include "MapSpot.wgsl"
#include "ScreenGeometry.wgsl"
#include "FogParams.wgsl"

@group(0) @binding(2) var shadow: texture_depth_2d;
@group(0) @binding(3) var output: texture_storage_3d<rgba16float,write>;
@group(1) @binding(0) var<storage,read> tables: array<vec4f>;

fn sun_shadow(position: vec3f, depth: f32) -> f32 {
    if fog.sun.w < 0.5 || sceneparam.shadowTexture == 0u || sceneparam.shadowCascadeCount == 0u ||
        depth >= sceneparam.shadowFadeEnd {
        return 1.0;
    }
    let count = min(sceneparam.shadowCascadeCount, 4u);
    var cascade = count - 1u;
    for (var i = 0u; i < count; i++) {
        if depth < sceneparam.shadowSplits[i] {
            cascade = i;
            break;
        }
    }
    let clip = sceneparam.shadowMatrices[cascade] * vec4f(position,1.0);
    let ndc = clip.xyz / clip.w;
    if any(abs(ndc.xy) > vec2f(1)) || ndc.z > 1.0 { return 1.0; }

    let size = i32(sceneparam.shadowMapSize) / 2;
    let low = vec2i(i32(cascade) % 2, i32(cascade) / 2) * size;
    let pixel = clamp(vec2i((ndc.xy * 0.5 + 0.5) * f32(size)), vec2i(0), vec2i(size-1));
    let stored = textureLoad(shadow, low + pixel, 0);
    let bias = sceneparam.shadowTexelSizes[cascade] * sceneparam.shadowDepthScales[cascade];
    let lit = select(0.0,1.0,ndc.z + bias >= stored);
    let fade = smoothstep(sceneparam.shadowFadeStart, sceneparam.shadowFadeEnd, depth);
    return mix(1.0, mix(lit, 1.0, fade), sceneparam.shadowStrength);
}

fn map_lights(position: vec3f) -> vec3f {
    var total = vec3f(0);
    let range_scale = max(fog.start.w, 1e-3);
    for (var i = 0u; i < sceneparam.mapLightCount; i++) {
        let row = (sceneparam.mapLightStart + i) * 6u;
        let source = tables[row];
        let axis = tables[row + 1u];
        let kind = u32(axis.w + 0.5);
        if kind == 0u { continue; } // Directional
        let radius = source.w * range_scale;
        let to_light = source.xyz - position;
        let d2 = dot(to_light,to_light);
        if radius > 0.0 && d2 > radius * radius { continue; }
        let color = tables[row + 2u];
        let spot = tables[row + 3u];
        let d = sqrt(d2);
        var attenuation = 1.0 / (d2 + 1.0);
        if spot.z > 0.5 && radius > 0.0 {
            let fade = clamp(1.0 - d / radius, 0.0, 1.0);
            attenuation = fade * fade;
        } else if radius > 0.0 {
            let window = clamp(1.0 - pow(d / radius, 4.0), 0.0, 1.0);
            attenuation *= window * window;
        }
        if kind == 2u {
            let light = mapLight(sceneLight(source, axis, color, spot), tables[row + 4u], tables[row + 5u]);
            attenuation *= MapSpotCone(light, -to_light);
        }
        total += color.rgb * color.a * attenuation;
    }
    return total * fog.start.z;
}

@compute @workgroup_size(8,8)
fn cs_main(@builtin(global_invocation_id) id: vec3u) {
    let size = vec3u(fog.volume.xyz);
    if any(id.xy >= size.xy) { return; }
    let uv = (vec2f(id.xy) + 0.5) / fog.volume.xy;
    let ray = ray_at(screen_ndc(uv));
    let jitter = fract(52.9829189 * fract(0.06711056 * f32(id.x) + 0.00583715 * f32(id.y)));
    let samples = clamp(u32(fog.volume.w), 1u, 16u);
    var accumulated = vec4f(0,0,0,1);
    var start = fog.range.x;
    for (var slice = 0u; slice < size.z; slice++) {
        let end = fog.range.x * exp(fog.range.z * f32(slice + 1u) / fog.volume.z);
        let step_depth = (end - start) / f32(samples);
        var local = vec3f(0);
        if fog.flags.x > 0.5 && sceneparam.mapLightCount > 0u {
            local = map_lights(ray.origin + ray.per_depth * (0.5 * (start + end)));
        }
        for (var i = 0u; i < samples; i++) {
            let depth = start + (f32(i) + jitter) * step_depth;
            let p = ray.origin + ray.per_depth * depth;
            let d = distance(p, sceneparam.eye.xyz);
            let density = density_at(p.y);
            if density <= 0.0 { continue; }
            let ramp = clamp(d + 1.0 - fog.start.xy, vec2f(0), vec2f(1));
            let sky = fog.sky.rgb * height_attenuation(p.y, fog.sky.w) * ramp.x;
            let sun = ray.sun_color * sun_shadow(p,depth) * height_attenuation(p.y, fog.direct.w) * ramp.y;
            accumulated = integrate(accumulated, density, sky + sun + local, step_depth * ray.scale);
        }
        textureStore(output, vec3i(vec3u(id.xy, slice)), accumulated);
        start = end;
    }
}
