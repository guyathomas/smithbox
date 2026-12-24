// What the sun and the rain reach. The maps of their depths are drawn by renderer-shadows-depth, with 1 as the nearest.

// One of the four quarters of the shadow map, over 3 texels with soft edges: 4 by 4 of them, the outer ones by how much of them is in
fn SampleCascade(cascade: u32, worldPos: vec3<f32>, bias: f32) -> f32 {
    let clip = sceneparam.shadowMatrices[cascade] * vec4<f32>(worldPos, 1.0);
    let ndc = clip.xyz / clip.w;
    // Nothing is known of what is outside
    if any(abs(ndc.xy) > vec2<f32>(1.0)) || ndc.z > 1.0 {
        return 1.0;
    }
    let size = i32(sceneparam.shadowMapSize) / 2;
    let low = vec2<i32>(vec2<u32>(cascade % 2u, cascade / 2u)) * size;
    let high = low + size - 1;
    let mapSize = vec2<i32>(textureDimensions(shadowMap));

    let coord = (ndc.xy * 0.5 + 0.5) * f32(size) + vec2<f32>(low) - 0.5;
    let base = vec2<i32>(floor(coord));
    let part = coord - vec2<f32>(base);
    var across = array<f32, 4>(1.0 - part.x, 1.0, 1.0, part.x);
    var down = array<f32, 4>(1.0 - part.y, 1.0, 1.0, part.y);
    let depth = ndc.z + bias;
    var lit = 0.0;

    // Four at once, where all are in the quarter
    if all(base - 1 >= low) && all(base + 2 <= high) && all(high < mapSize) {
        for (var i = 0; i < 4; i++) {
            let first = vec2<i32>(i & 1, i >> 1u) * 2;
            // Where the four meet. They come as those below left, below right, above right and above left.
            let corner = vec2<f32>(base + first) / vec2<f32>(mapSize);
            let near = step(textureGather(shadowMap, pointClampSampler, corner), vec4<f32>(depth));
            let x = first.x;
            let y = first.y;
            lit += across[x] * down[y] * near.w + across[x + 1] * down[y] * near.z;
            lit += across[x] * down[y + 1] * near.x + across[x + 1] * down[y + 1] * near.y;
        }
        return lit / 9.0;
    }
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let texel = clamp(base + vec2<i32>(x - 1, y - 1), low, high);
            let stored = textureLoad(shadowMap, clamp(texel, vec2<i32>(0), mapSize - 1), 0);
            lit += across[x] * down[y] * step(stored, depth);
        }
    }
    return lit / 9.0;
}

// Moved off the surface, more where the sun only grazes it
fn ShadowInCascade(cascade: u32, worldPos: vec3<f32>, normal: vec3<f32>, slope: f32) -> f32 {
    let texel = sceneparam.shadowTexelSizes[cascade] * 0.5;
    let bias = texel * sceneparam.shadowSlopeBias * slope * sceneparam.shadowDepthScales[cascade];
    return SampleCascade(cascade, worldPos + normal * texel * sceneparam.shadowDepthBias, bias);
}

// The tangent of an angle by its cosine, up to 8
fn SlopeOf(cosine: f32) -> f32 {
    return clamp(sqrt(1.0 - cosine * cosine) / max(cosine, 0.05), 0.0, 8.0);
}

// How much of the sun reaches the pixel, from 1 - shadowStrength to 1
fn SunShadow(normal: vec3<f32>, sunTravel: vec3<f32>) -> f32 {
    let receivesNone = pixel.ids.z != 0u;
    if sceneparam.shadowTexture == 0u || sceneparam.shadowCascadeCount == 0u || receivesNone {
        return 1.0;
    }
    let worldPos = pixel.worldPosition;
    let depth = (sceneparam.view * vec4<f32>(worldPos, 1.0)).z;
    if depth >= sceneparam.shadowFadeEnd {
        return 1.0;
    }
    let last = min(sceneparam.shadowCascadeCount, 4u) - 1u;
    var cascade = 0u;
    while cascade < last && depth >= sceneparam.shadowSplits[cascade] {
        cascade++;
    }

    let slope = SlopeOf(saturate(dot(normal, -sunTravel)));
    var lit = ShadowInCascade(cascade, worldPos, normal, slope);
    // The end of each goes over into the next, so that no line shows
    if cascade < last && sceneparam.shadowCascadeFade > 0.0 {
        var start = 0.0;
        if cascade > 0u {
            start = sceneparam.shadowSplits[cascade - 1u];
        }
        let end = sceneparam.shadowSplits[cascade];
        let fadeStart = end - (end - start) * sceneparam.shadowCascadeFade;
        if depth > fadeStart {
            let next = ShadowInCascade(cascade + 1u, worldPos, normal, slope);
            lit = mix(lit, next, saturate((depth - fadeStart) / max(end - fadeStart, 1e-4)));
        }
    }
    lit = mix(lit, 1.0, smoothstep(sceneparam.shadowFadeStart, sceneparam.shadowFadeEnd, depth));
    return mix(1.0, lit, sceneparam.shadowStrength);
}

fn RainReaches(texel: vec2<i32>, last: vec2<i32>, depth: f32) -> f32 {
    return step(textureLoad(rainMap, clamp(texel, vec2<i32>(0), last), 0), depth);
}

// How much rain reaches the pixel, from 0 under a roof to 1. It is known in a square around the camera.
fn RainExposure(normal: vec3<f32>) -> f32 {
    if sceneparam.rainTexture == 0u {
        return 1.0;
    }
    // In front of a wall, not on top of it
    let at = pixel.worldPosition + normal * sceneparam.rainTexelSize * 1.5;
    let map = (sceneparam.rainMatrix * vec4<f32>(at, 1.0)).xyz;
    let edge = max(abs(map.x), abs(map.y));
    if edge >= 1.0 || map.z > 1.0 || map.z < 0.0 {
        return 1.0;
    }
    // And a little above the surface, so that it doesn't cover itself
    let above = 0.5 + sceneparam.rainTexelSize * SlopeOf(saturate(normal.y));
    let depth = map.z + above * sceneparam.rainDepthScale;
    let coord = (map.xy * 0.5 + 0.5) * sceneparam.rainMapSize - 0.5;
    let base = vec2<i32>(floor(coord));
    let part = coord - vec2<f32>(base);
    let last = min(vec2<i32>(i32(sceneparam.rainMapSize)), vec2<i32>(textureDimensions(rainMap))) - 1;
    let exposed = mix(
        mix(RainReaches(base, last, depth), RainReaches(base + vec2<i32>(1, 0), last, depth), part.x),
        mix(RainReaches(base + vec2<i32>(0, 1), last, depth), RainReaches(base + vec2<i32>(1, 1), last, depth), part.x),
        part.y,
    );
    return mix(exposed, 1.0, smoothstep(0.9, 1.0, edge));
}
