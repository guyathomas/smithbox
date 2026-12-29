// Depth uses reversed Z. Recover distance in the projection in use, including
// orthographic and oblique views.
fn depthDistance(value: f32) -> f32 {
    let p = sceneparam.projection;
    if abs(p[2].w) < 1e-6 { return (value - p[3].z) / p[2].z; }
    return abs(p[3].z / (value * p[2].w - p[2].z));
}

fn flareVisibility(source: vec4f) -> f32 {
    if source.z < 0.0 { return 0.0; }
    if sceneparam.sceneDepthTexture == 0u { return 1.0; }
    let size = textureDimensions(sceneDepth);
    let center = source.xy * vec2f(size);
    let r = max(source.w * f32(size.y), 1.0);
    let taps = array<vec2f,5>(vec2f(0.0), vec2f(r,0.0), vec2f(-r,0.0), vec2f(0.0,r), vec2f(0.0,-r));
    var seen = 0.0;
    for (var i = 0u; i < 5u; i++) {
        let pixel = clamp(vec2i(center + taps[i]), vec2i(0), vec2i(size) - 1);
        let stored = textureLoad(sceneDepth, pixel, 0);
        if stored <= source.z + 1e-6 { seen += 1.0; }
    }
    return seen * 0.2;
}

fn sceneAt(uv: vec2f) -> vec3f {
    return textureSampleLevel(sceneColor, linearSampler, saturate(uv), 0.0).rgb;
}

// Invert the quad UV gradients to turn an offset on the quad into pixels.
fn onScreen(delta: vec2f, dx: vec2f, dy: vec2f, size: vec2f) -> vec2f {
    let det = dx.x * dy.y - dy.x * dx.y;
    if abs(det) < 1e-12 { return vec2f(0.0); }
    let pixels = vec2f(dy.y * delta.x - dy.x * delta.y, -dx.y * delta.x + dx.x * delta.y) / det;
    return pixels / size;
}

fn screenEffect(input: Quad, material: FxMaterial, dx: vec2f, dy: vec2f, ux: vec2f, uy: vec2f) -> vec4f {
    let size = vec2f(textureDimensions(sceneColor));
    let at = input.clip.xy / size;
    let strength = input.layer3.x;
    let radius = max(input.layer3.y, 1e-3);
    let point = (input.uv - 0.5) * 2.0;
    let d = length(point) / radius;
    if d >= 1.0 { discard; }
    let shape = (material.extra.w >> 4u) & 15u;
    let weight = select(sqrt(max(1.0 - d * d, 0.0)), 1.0 - smoothstep(0.7, 1.0, d), shape == 0u);
    var tint = input.color;
    if material.textures.x != 0u {
        tint *= SampleTextureGrad(material.textures.x, linearSampler, input.uv, ux, uy);
    }
    let alpha = saturate(tint.a);
    if alpha < input.frame.y || alpha <= 0.0 { discard; }

    var rgb = vec3f(0.0);
    if (material.params.z & 128u) != 0u {
        let iterations = clamp((material.extra.w >> 8u) & 255u, 1u, 8u);
        let count = min(6u * iterations, 32u);
        let blur = input.layer3.w * weight;
        for (var i = 0u; i < count; i++) {
            let t = f32(i) / f32(count - 1u);
            let delta = (0.5 - input.uv) * blur * t;
            rgb += sceneAt(at + onScreen(delta, dx, dy, size));
        }
        rgb /= f32(count);
    } else {
        let mode = material.extra.w & 15u;
        var delta = vec2f(0.0);
        if mode == 0u || mode == 2u {
            let fall = (1.0 - d) * (1.0 - d);
            let angle = select(input.layer3.z, 1.5707963, mode == 2u);
            delta = (turn(point, strength * angle * fall) - point) * 0.5;
        } else if material.textures.y != 0u {
            let scale = input.layer2.zw;
            let uv = input.uv * scale + input.layer2.xy;
            let normal = SampleTextureGrad(material.textures.y, linearSampler, uv, ux * scale, uy * scale).rg * 2.0 - 1.0;
            delta = normal * strength * 0.1;
        }
        delta *= weight;
        let distance = length(delta);
        if distance > 0.5 { delta *= 0.5 / distance; }
        rgb = sceneAt(at + onScreen(delta, dx, dy, size));
    }
    rgb *= tint.rgb;
    return vec4f(select(saturate(rgb), rgb, linearOutput), alpha);
}
