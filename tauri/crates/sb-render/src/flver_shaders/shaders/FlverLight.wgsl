// The light that comes to a pixel of the FLVER shader straight from the sun and from lights.

#include "SceneLights.wgsl"

struct Surface {
    diffuse: vec3<f32>,
    F0: vec3<f32>,
    roughness: f32,
    N: vec3<f32>,
    V: vec3<f32>,
}

// The lighting of the instance: the view's own, unless the map gives this one another
var<private> lightingSet: u32;
// Lit as a character
var<private> isModelLit: bool;
// Lit by the cubes of Demon's Souls, which have the sun in them
var<private> isEnvLit: bool;
// How much of the sun reaches here
var<private> sunShadow: f32;

const LUMINANCE: vec3<f32> = vec3<f32>(0.299, 0.587, 0.114);

// Bits of sceneparam.mapLightingFlags
const MAP_LIGHTING: u32 = 1u;
const HEMISPHERE_IN_VOLUMES: u32 = 2u;
const HAS_MODEL_SET: u32 = 4u;

fn MapLighting() -> bool {
    return (sceneparam.mapLightingFlags & MAP_LIGHTING) != 0u;
}

fn ChooseLighting() {
    let flags = UvSetOf(0u);
    lightingSet = select(0u, pixel.lighting.x, MapLighting());
    isModelLit = MapLighting() && (sceneparam.mapLightingFlags & HAS_MODEL_SET) != 0u && (flags & LIT_AS_MODEL) != 0u;
    isEnvLit = !isModelLit && MapLighting() && (flags & LIT_BY_ENVIRONMENT) != 0u
        && lightingSets[lightingSet].envDiffuseScale.w > 0.5;
    sunShadow = 1.0;
}

// The direction light travels in, or down if there is none
fn Travel(direction: vec3<f32>) -> vec3<f32> {
    if dot(direction, direction) > 1e-10 {
        return normalize(direction);
    }
    return vec3<f32>(0.0, -1.0, 0.0);
}

fn SunTravel() -> vec3<f32> {
    return Travel(lightingSets[lightingSet].sun.direction.xyz);
}

// `L` points to the light. The light of highlights can be another one.
fn ShadeLight(s: Surface, L: vec3<f32>, radiance: vec3<f32>, specularRadiance: vec3<f32>) -> vec3<f32> {
    let LdotN = saturate(dot(s.N, L));
    let halfway = L + s.V;
    var H = s.N;
    if dot(halfway, halfway) > 1e-8 {
        H = normalize(halfway);
    }
    let NdotH = saturate(dot(H, s.N));
    if IsLegacy() {
        let specular = s.F0 * pow(NdotH, 4.0) * select(0.0, 1.0, LdotN > 0.0);
        return s.diffuse * LdotN * radiance + specular * specularRadiance;
    }

    let VdotH = saturate(dot(H, s.V));
    let F = pow(1.0 - VdotH, 5.0) * (1.0 - s.F0) + s.F0;
    var power = exp2((1.0 - s.roughness) * 13.0);
    power = max(1.0, power / (power * 0.01 + 1.0));
    let D = pow(NdotH, power) * (power * 0.125 + 0.25);
    let specular = D * F * pow(LdotN, 0.1);
    let diffuse = s.diffuse * LdotN * (1.0 - s.F0);
    return diffuse * radiance + specular * specularRadiance;
}

const LIGHT_DIRECTIONAL: u32 = 0u;
const LIGHT_SPOT: u32 = 2u;

fn LightKind(light: sceneLight) -> u32 {
    return u32(light.directionType.w + 0.5);
}

struct Arriving {
    // To the light
    L: vec3<f32>,
    amount: f32,
}

// Without the cone of a spot light
fn LightAt(light: sceneLight, worldPos: vec3<f32>) -> Arriving {
    if LightKind(light) == LIGHT_DIRECTIONAL {
        return Arriving(-normalize(light.directionType.xyz), 1.0);
    }
    let toLight = light.positionRange.xyz - worldPos;
    let range = light.positionRange.w;
    let away = length(toLight);
    let L = toLight / max(away, 1e-4);
    if gameID == GAME_BLOODBORNE && range > 0.0 {
        // With the square of the distance, less what is left at the range
        return Arriving(L, max(0.0, 1.0 / max(away * away, 1e-3) - 1.0 / (range * range)));
    }
    if light.spot.z > 0.5 && range > 0.0 {
        // Whole up to spot.w, from there on fading to the range: in a straight line with 2, else with its square
        let fade = saturate((range - away) / max(range - light.spot.w, 1e-4));
        return Arriving(L, select(fade * fade, fade, light.spot.z > 1.5));
    }
    var amount = 1.0 / (away * away + 1.0);
    if range > 0.0 {
        let window = saturate(1.0 - pow(away / range, 4.0));
        amount *= window * window;
    }
    return Arriving(L, amount);
}

fn ShadeSun(s: Surface, light: ptr<function, directionalLight>) -> vec3<f32> {
    return ShadeLight(s, -Travel((*light).direction.xyz), (*light).color.rgb * (*light).color.a, (*light).specColor.rgb * (*light).specColor.a);
}

fn LightOfSun(s: Surface) -> vec3<f32> {
    if isEnvLit {
        return vec3<f32>(0.0);
    }
    if !isModelLit {
        var sun = directionalLight(
            lightingSets[lightingSet].sun.direction,
            lightingSets[lightingSet].sun.color,
            lightingSets[lightingSet].sun.specColor,
        );
        return ShadeSun(s, &sun) * sunShadow;
    }
    // The first is the sun of the characters
    var sum = vec3<f32>(0.0);
    for (var i = 0u; i < 4u; i++) {
        var light = directionalLight(
            lightingSets[lightingSet].modelLights[i].direction,
            lightingSets[lightingSet].modelLights[i].color,
            lightingSets[lightingSet].modelLights[i].specColor,
        );
        if light.color.a > 0.0 || light.specColor.a > 0.0 {
            sum += ShadeSun(s, &light) * select(1.0, sunShadow, i == 0u);
        }
    }
    return sum;
}

fn LightOfLights(s: Surface) -> vec3<f32> {
    let worldPos = pixel.worldPosition;
    var sum = vec3<f32>(0.0);
    for (var i = 0u; i < min(sceneparam.lightCount, MAX_SCENE_LIGHTS); i++) {
        let light = sceneparam.lights[i];
        let arriving = LightAt(light, worldPos);
        var amount = arriving.amount;
        if LightKind(light) == LIGHT_SPOT {
            amount *= smoothstep(light.spot.y, light.spot.x, dot(-arriving.L, normalize(light.directionType.xyz)));
        }
        let radiance = light.colorIntensity.rgb * light.colorIntensity.a * amount;
        if dot(radiance, radiance) > 0.0 {
            sum += ShadeLight(s, arriving.L, radiance, radiance);
        }
    }

    let list = MapLightsAt(worldPos);
    for (var i = 0u; i < list.count; i++) {
        let number = MapLightInList(list, i);
        if number >= sceneparam.mapLightCount || !MapLightReaches(number, worldPos) {
            continue;
        }
        let light = MapLightEntry(number);
        let arriving = LightAt(light.light, worldPos);
        var amount = arriving.amount;
        if amount > 0.0 && LightKind(light.light) == LIGHT_SPOT {
            amount *= MapSpotCone(light, worldPos - light.light.positionRange.xyz);
        }
        if amount > 0.0 {
            let radiance = light.light.colorIntensity.rgb * light.light.colorIntensity.a * amount;
            sum += ShadeLight(s, arriving.L, radiance, light.specular.rgb * light.specular.a * amount);
        }
    }
    return sum;
}
