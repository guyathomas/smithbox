// The light that comes to a pixel of the FLVER shader from all around: from the sky and ground of the map or the environment, from
// light volumes, or from a lightmap.

// What Ambient finds besides the light

// The parts of the light from around, before the multipliers of the scene
var<private> indirectDiffuse: vec3<f32>;
var<private> indirectSpecular: vec3<f32>;
// The share of the sun that light probes and lightmaps let through
var<private> probeSunMask: f32 = 1.0;
// For the views of the lighting. 0: the hemisphere or the environment, 1: volumes, 2: a lightmap, 3: a lightmap that isn't there
var<private> lightSource: u32;
var<private> ambientFound: vec3<f32>;

// From above and below, for light that comes from `D`
fn Hemisphere(D: vec3<f32>) -> vec3<f32> {
    let up = clamp(D.y * 0.5 + 0.5, 0.0, 1.0);
    if isModelLit {
        return mix(lightingSets[lightingSet].modelHemiDown.rgb, lightingSets[lightingSet].modelHemiUp.rgb, up);
    }
    return mix(lightingSets[lightingSet].hemiDown.rgb, lightingSets[lightingSet].hemiUp.rgb, up);
}

// Cubes have the z of the games
fn SampleEnvironment(cube: u32, D: vec3<f32>, level: f32) -> vec3<f32> {
    return SampleCubeTextureLevel(cube, linearSampler, D * vec3<f32>(1.0, 1.0, -1.0), level).rgb;
}

fn AmbientBase(N: vec3<f32>) -> vec3<f32> {
    if MapLighting() {
        return Hemisphere(N);
    }
    return SampleEnvironment(sceneparam.envmap, N, 5.0);
}

// Light volumes

// A volume texture has a band of the spherical harmonics of each colour, around 0.5, with an exponent in alpha
fn DecodeVolumeTexel(t: vec4<f32>) -> vec3<f32> {
    return (t.rgb - 0.5) * (exp2((t.a - 0.5) * 20.0) * 2.0);
}

fn SampleVolume(tex: u32, uvw: vec3<f32>) -> vec4<f32> {
    return SampleVolumeTextureLevel(tex, linearSampler, uvw, 0.0);
}

// Spherical harmonics of the first degree as the games evaluate them: never below 0, and with the contrast of light from one side
fn EvaluateChannel(band0: f32, band1: vec3<f32>, N: vec3<f32>) -> f32 {
    let L0 = max(band0, 0.0);
    let strength = length(band1);
    var direction = vec3<f32>(0.0);
    if strength > 0.0 {
        direction = band1 / strength;
    }
    let q = saturate((dot(N, direction) + 1.0) * 0.5);
    let R1 = saturate(strength / (L0 + 1e-5));
    let p = 1.0 + 2.0 * R1;
    let a = saturate((1.0 - R1) / (1.0 + R1));
    return max(L0 * (a + (1.0 - a) * (p + 1.0) * pow(q, p)), 0.0);
}

struct VolumeLight {
    light: vec3<f32>,
    // What reflections are scaled by
    reflection: f32,
}

// One time of day of a volume. `luminance` is its average light, or has 0 in w.
fn SampleBake(textures: vec4<u32>, uvw: vec3<f32>, N: vec3<f32>, luminance: vec4<f32>) -> VolumeLight {
    let X = DecodeVolumeTexel(SampleVolume(textures.x, uvw)) * 0.5;
    let Y = DecodeVolumeTexel(SampleVolume(textures.y, uvw)) * 0.5;
    let Z = DecodeVolumeTexel(SampleVolume(textures.z, uvw)) * 0.5;
    let W = DecodeVolumeTexel(SampleVolume(textures.w, uvw));

    var reflection = 1.0;
    if luminance.w > 0.0 {
        let here = max(W + X * N.x + Y * N.y + Z * N.z, vec3<f32>(0.0));
        let average = max(dot(luminance, vec4<f32>(0.5 * N, 1.0)), 0.0);
        reflection = dot(here, LUMINANCE) / (average + 1e-5);
    }
    let light = vec3<f32>(
        EvaluateChannel(W.r, vec3<f32>(X.r, Y.r, Z.r), N),
        EvaluateChannel(W.g, vec3<f32>(X.g, Y.g, Z.g), N),
        EvaluateChannel(W.b, vec3<f32>(X.b, Y.b, Z.b), N),
    );
    return VolumeLight(light, reflection);
}

struct VolumesAt {
    light: vec3<f32>,
    // How much of the light comes from volumes
    coverage: f32,
    reflection: f32,
}

// Each volume fades in over those before it
fn LightOfVolumes(P: vec3<f32>, N: vec3<f32>) -> VolumesAt {
    var found = VolumesAt(vec3<f32>(0.0), 0.0, 1.0);
    let list = LightVolumesAt(P);
    for (var i = 0u; i < list.count; i++) {
        let number = LightVolumeInList(list, i);
        if number >= sceneparam.irradianceVolumeCount || !LightVolumeHolds(number, P) {
            continue;
        }
        let v = LightVolumeEntry(number);
        let local = (v.worldToLocal * vec4<f32>(P, 1.0)).xyz;
        // To the nearest side, in metres
        let inside = (1.0 - abs(local)) * v.extentsFade.xyz;
        let nearest = min(inside.x, min(inside.y, inside.z));
        if nearest < 0.0 {
            continue;
        }
        let fade = smoothstep(0.0, 1.0, nearest * v.extentsFade.w);

        // A voxel out along the normal, so that no light comes from behind a wall
        let counts = max(v.voxelCountsScale.xyz, vec3<f32>(1.0));
        let turn = mat3x3<f32>(v.worldToLocal[0].xyz, v.worldToLocal[1].xyz, v.worldToLocal[2].xyz);
        let uvw = clamp(local * 0.5 + 0.5 + normalize(turn * N) / counts, 0.5 / counts, 1.0 - 0.5 / counts);

        var here: VolumeLight;
        if v.params.y > 0.5 {
            // A grid of light probes (DS3, Bloodborne): plain numbers, with the share of the sun in alpha
            let W = SampleVolume(v.bake0.w, uvw);
            let X = SampleVolume(v.bake0.x, uvw).rgb;
            let Y = SampleVolume(v.bake0.y, uvw).rgb;
            let Z = SampleVolume(v.bake0.z, uvw).rgb;
            let sum = max(W.rgb + X * N.x + Y * N.y + Z * N.z, vec3<f32>(0.0));
            here = VolumeLight(sum * v.voxelCountsScale.w * v.shLuminance0.rgb, 1.0);
            // The hemisphere stands for the game's cubes, so its reflection follows the light of the probes
            if MapLighting() {
                let probes = dot(here.light * sceneparam.irradianceVolumeExposure, LUMINANCE);
                here.reflection = clamp(probes / max(dot(Hemisphere(N), LUMINANCE), 1e-4), 0.0, 2.0);
            }
            probeSunMask = mix(probeSunMask, saturate(W.a), fade);
        } else {
            here = SampleBake(v.bake0, uvw, N, v.shLuminance0);
            // Towards the next time of day
            if v.info.w > 0.0 {
                let next = SampleBake(v.bake1, uvw, N, v.shLuminance1);
                here.light = mix(here.light, next.light, v.info.w);
                here.reflection = mix(here.reflection, next.reflection, v.info.w);
            }
            here.light *= v.voxelCountsScale.w;
            here.reflection *= v.params.x;
        }
        found.light = mix(found.light, here.light, fade);
        found.reflection = mix(found.reflection, here.reflection, fade);
        found.coverage = mix(found.coverage, 1.0, fade);
    }
    found.light *= sceneparam.irradianceVolumeExposure;
    return found;
}

#ifdef LAYERS
// The material has a lightmap, and its part of the map has none (0x3FFFFFFF of the instance, plus 1)
const LIGHTMAP_MISSING: u32 = 0x40000000u;

// Two textures: the light, as its square root, with the share of the sun, and the direction that most of it comes from, with how
// much does. Sets probeSunMask.
fn LightOfLightmap(N: vec3<f32>, F0: vec3<f32>) -> vec3<f32> {
    let lightmap = LightmapEntry(pixel.ids.w - 1u);
    // Of all of the map
    let globals = LightmapEntry(0u);
    let scale = lightmap.uvScaleOffset.xy;
    let uv = uvs[1] * scale + lightmap.uvScaleOffset.zw;
    let color = SampleTextureGrad(lightmap.colorTexture, linearSampler, uv, uvDx[1] * scale, uvDy[1] * scale);
    let direction = SampleTextureGrad(lightmap.directionTexture, linearSampler, uv, uvDx[1] * scale, uvDy[1] * scale);
    probeSunMask = saturate(color.a);

    // Bloodborne's directions are those of the world, the others' those of the model
    let isBloodborne = gameID == GAME_BLOODBORNE;
    var incoming = direction.rgb * 2.0 - 1.0;
    if !isBloodborne {
        incoming = mat3x3<f32>(pixel.toWorld0, pixel.toWorld1, pixel.toWorld2) * incoming;
    }
    if dot(incoming, incoming) > 1e-8 {
        incoming = normalize(incoming);
    } else {
        incoming = N;
    }
    let light = color.rgb * color.rgb * lightmap.hdrScale.rgb * globals.hdrScale.rgb;
    let sharpness = saturate(direction.a + globals.uvScaleOffset.x);
    var directional = light * sharpness * saturate(dot(incoming, N));
    if isBloodborne {
        directional *= 1.0 - F0;
    }
    return (directional + light * (1.0 - sharpness)) * sceneparam.irradianceVolumeExposure;
}
#endif

// The cube of a lighting set, or black if it isn't loaded
fn EnvCube(cube: u32, D: vec3<f32>) -> vec3<f32> {
    if cube == NO_ENV_TEXTURE {
        return vec3<f32>(0.0);
    }
    return SampleEnvironment(cube, D, 0.0);
}

// Demon's Souls has four cubes for reflections, each with highlights of another size, and the material names one
fn EnvSpecularCube(slot: u32) -> u32 {
    switch slot {
        case 0u: { return lightingSets[lightingSet].envSpecularTexture0; }
        case 1u: { return lightingSets[lightingSet].envSpecularTexture1; }
        case 2u: { return lightingSets[lightingSet].envSpecularTexture2; }
        default: { return lightingSets[lightingSet].envSpecularTexture3; }
    }
}

// All light from around that the surface gives back
fn Ambient(s: Surface) -> vec3<f32> {
    var ambient = AmbientBase(s.N);
    var reflectionScale = 1.0;
    let scalesReflections = (sceneparam.irradianceVolumeFlags & 1u) != 0u;

    if sceneparam.irradianceVolumeCount > 0u {
        // Bloodborne lights an object as a whole
        let at = select(pixel.worldPosition, pixel.origin, gameID == GAME_BLOODBORNE);
        var volumes = LightOfVolumes(at, s.N);
        if MapLighting() && (sceneparam.mapLightingFlags & HEMISPHERE_IN_VOLUMES) != 0u {
            volumes.light += Hemisphere(s.N);
        }
        ambient = mix(ambient, volumes.light, volumes.coverage);
        if volumes.coverage > 0.5 {
            lightSource = 1u;
        }
        if scalesReflections {
            reflectionScale = volumes.reflection;
        }
    }

#ifdef LAYERS
    // A lightmap has all of the light from around
    let lightmap = pixel.ids.w;
    if lightmap == LIGHTMAP_MISSING {
        lightSource = 3u;
        // Bloodborne has a lightmap of one colour for those
        let missing = LightmapEntry(0u).uvScaleOffset.y;
        if gameID == GAME_BLOODBORNE && missing > 0.0 {
            ambient = vec3<f32>(missing * sceneparam.irradianceVolumeExposure);
        }
    } else if lightmap != 0u {
        ambient = LightOfLightmap(s.N, s.F0);
        lightSource = 2u;
        reflectionScale = 1.0;
        if MapLighting() && scalesReflections {
            let hemisphere = max(dot(Hemisphere(s.N), LUMINANCE), 1e-4);
            reflectionScale = clamp(dot(ambient, LUMINANCE) / hemisphere, 0.0, 2.0);
        }
    }
    // The lightmaps of Demon's Souls are textures of the material
    let ownLightmap = LightmapTexture();
    if gameID == GAME_DES && ownLightmap != 0u {
#ifdef UV3
        let uvSet = 2u;
#else
        let uvSet = 1u;
#endif
        let light = SampleTextureGrad(ownLightmap, linearSampler, uvs[uvSet], uvDx[uvSet], uvDy[uvSet]).rgb;
        ambient = light * light;
        lightSource = 2u;
    }
#endif
    ambientFound = ambient;
    ambient *= sceneparam.ambientLightMult;

    let reflected = reflect(-s.V, s.N);
    if IsLegacy() {
        if isEnvLit {
            let flags = UvSetOf(0u);
            let shadow = mix(1.0, sunShadow, f32((flags >> ENVIRONMENT_SHADOW_SHIFT) & 15u) / 15.0) * sceneparam.ambientLightMult;
            // It is in a lightmap already
            if lightSource != 2u {
                let cube = lightingSets[lightingSet].envDiffuseTexture;
                ambient += EnvCube(cube, s.N) * lightingSets[lightingSet].envDiffuseScale.rgb * shadow;
            }
            let cube = EnvSpecularCube((flags >> ENVIRONMENT_SPECULAR_SHIFT) & 3u);
            indirectSpecular = s.F0 * EnvCube(cube, reflected) * lightingSets[lightingSet].envSpecularScale.rgb * shadow;
        }
        indirectDiffuse = s.diffuse * ambient;
        return indirectDiffuse + indirectSpecular;
    }

    var reflection: vec3<f32>;
    if MapLighting() {
        // In place of the cubes of the map, with what its settings do to the colour of those
        reflection = Hemisphere(reflected);
        let grey = vec3<f32>(dot(reflection, LUMINANCE));
        reflection = mix(grey, reflection, sceneparam.envMapSaturate) * sceneparam.envMapScale.rgb;
    } else {
        reflection = SampleEnvironment(sceneparam.envmap, reflected, min(6.0, s.roughness * 6.5));
    }
    reflection *= sceneparam.ambientLightMult * reflectionScale;

    let NdotV = max(saturate(dot(s.V, s.N)), 0.00001);
    let gloss = 1.0 - s.roughness;
    let fresnel = pow(1.0 - NdotV, 5.0) * gloss * gloss * (1.0 - s.F0) + s.F0;
    let above = saturate(dot(reflected, s.N) + 1.0);
    indirectDiffuse = s.diffuse * ambient * (1.0 - s.F0);
    indirectSpecular = reflection * fresnel * above * above;
    return indirectDiffuse + indirectSpecular;
}
