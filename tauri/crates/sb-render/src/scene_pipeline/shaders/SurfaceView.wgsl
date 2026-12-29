#include "FullScreen.wgsl"

@group(0) @binding(0) var<uniform> settings: vec4f;
@group(0) @binding(1) var surface: texture_2d<f32>;
@group(0) @binding(2) var indirect: texture_2d<f32>;
@group(0) @binding(3) var occlusion: texture_2d<f32>;
@group(0) @binding(4) var reflection: texture_2d<f32>;
@group(0) @binding(5) var trace: texture_2d<f32>;
@group(0) @binding(6) var glow: texture_2d<f32>;

fn normal(e: vec2f) -> vec3f {
    var n = vec3f(e, 1.0 - abs(e.x) - abs(e.y));
    if n.z < 0.0 {
        let side = select(vec2f(-1), vec2f(1), n.xy >= vec2f(0));
        n = vec3f((1.0 - abs(n.yx)) * side, n.z);
    }
    return normalize(n);
}

@fragment
fn fs_main(in: FullScreenVertex) -> @location(0) vec4f {
    let pixel = vec2i(in.position.xy);
    let view = i32(settings.x);
    switch view {
        case 4: { return vec4f(textureLoad(indirect, pixel, 0).rgb, 1); }
        case 5: {
            var value = 0.1;
            if settings.y > 0.5 { value = textureLoad(occlusion, min(pixel / 2, vec2i(textureDimensions(occlusion)) - 1), 0).r; }
            return vec4f(vec3f(value * value), 1);
        }
        case 6: { return vec4f(textureLoad(reflection, pixel, 0).rgb, 1); }
        case 7: {
            var color = vec3f(0);
            if settings.z > 0.5 { color = textureLoad(trace, min(pixel / 2, vec2i(textureDimensions(trace)) - 1), 0).rgb; }
            return vec4f(color, 1);
        }
        case 8: { return vec4f(textureLoad(glow, pixel, 0).rgb, 1); }
        default: {}
    }
    let properties = textureLoad(surface, pixel, 0);
    var display = vec3f(0.1);
    if properties.z >= 0.0 {
        if view == 1 {
            display = normal(properties.xy) * 0.5 + 0.5;
        } else {
            display = vec3f(select(properties.w, properties.z, view == 2));
        }
    }
    return vec4f(display * display, 1);
}
