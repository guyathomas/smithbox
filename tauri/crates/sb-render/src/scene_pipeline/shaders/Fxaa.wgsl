// FXAA of the finished picture, in its first version, by Timothy Lottes. It looks for edges in display colours, not in light.

#include "FullScreen.wgsl"

struct fxaaParams {
    // How much of the smoothed picture there is
    alpha: f32,
    // The least that the direction of an edge is reduced by, and the part of the light around by which it is
    reduceMin: f32,
    reduceMul: f32,
    // How far along an edge it looks, in pixels
    spanMax: f32,
}

@group(0) @binding(0) var<uniform> params: fxaaParams;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smoothSampler: sampler;

fn At(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(picture, smoothSampler, uv, 0.0).rgb;
}

fn Luma(color: vec3<f32>) -> f32 {
    return dot(color, vec3<f32>(0.299, 0.587, 0.114));
}

@fragment
fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    let texel = 1.0 / size;
    let uv = in.position.xy / size;

    let middle = At(uv);
    let northWest = Luma(At(uv + vec2<f32>(-1.0, -1.0) * texel));
    let northEast = Luma(At(uv + vec2<f32>(1.0, -1.0) * texel));
    let southWest = Luma(At(uv + vec2<f32>(-1.0, 1.0) * texel));
    let southEast = Luma(At(uv + vec2<f32>(1.0, 1.0) * texel));
    let own = Luma(middle);
    let least = min(own, min(min(northWest, northEast), min(southWest, southEast)));
    let most = max(own, max(max(northWest, northEast), max(southWest, southEast)));

    // Along the edge, so across where the corners differ most
    let along = vec2<f32>(
        -((northWest + northEast) - (southWest + southEast)),
        (northWest + southWest) - (northEast + southEast),
    );
    let around = (northWest + northEast + southWest + southEast) * 0.25;
    let reduce = max(around * params.reduceMul, params.reduceMin);
    let scale = 1.0 / (min(abs(along.x), abs(along.y)) + reduce);
    let step = clamp(along * scale, vec2<f32>(-params.spanMax), vec2<f32>(params.spanMax)) * texel;

    let near = 0.5 * (At(uv + step * (1.0 / 3.0 - 0.5)) + At(uv + step * (2.0 / 3.0 - 0.5)));
    let wide = near * 0.5 + 0.25 * (At(uv + step * -0.5) + At(uv + step * 0.5));
    // The wider one, unless it is brighter or darker than all around, because then it went over another edge
    let luma = Luma(wide);
    let smoothed = select(wide, near, luma < least || luma > most);
    return vec4<f32>(mix(middle, smoothed, clamp(params.alpha, 0.0, 1.0)), 1.0);
}
