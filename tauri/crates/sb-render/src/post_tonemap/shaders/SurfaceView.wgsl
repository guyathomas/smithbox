// Shows a texture that the effects read, in place of the picture. The end of the picture takes a square root, so what is a display colour is
// squared here first. The others are light, which is shown as that of the scene is.

#include "FullScreen.wgsl"

const NORMALS: u32 = 1u;
const ROUGHNESS: u32 = 2u;
const SPECULAR: u32 = 3u;
const OCCLUSION: u32 = 5u;

// Where nothing is, or nothing was made
const NOTHING: f32 = 0.1;

struct surfaceViewParams {
    view: u32,
    // How many pixels are drawn of each of the texture along a side. 0 without a texture.
    scale: u32,
}

@group(0) @binding(0) var<uniform> params: surfaceViewParams;
@group(0) @binding(1) var shown: texture_2d<f32>;

fn OctahedralDecode(packed: vec2<f32>) -> vec3<f32> {
    var normal = vec3<f32>(packed, 1.0 - abs(packed.x) - abs(packed.y));
    if normal.z < 0.0 {
        let side = select(vec2<f32>(-1.0), vec2<f32>(1.0), normal.xy >= vec2<f32>(0.0));
        normal = vec3<f32>((1.0 - abs(normal.yx)) * side, normal.z);
    }
    return normalize(normal);
}

fn Display(texel: vec4<f32>) -> vec3<f32> {
    if params.view == OCCLUSION {
        return vec3<f32>(texel.r);
    }
    // The roughness is negative where no model is
    if texel.z < 0.0 {
        return vec3<f32>(NOTHING);
    }
    switch params.view {
        case NORMALS: {
            return OctahedralDecode(texel.xy) * 0.5 + 0.5;
        }
        case ROUGHNESS: {
            return vec3<f32>(texel.z);
        }
        default: {
            return vec3<f32>(texel.w);
        }
    }
}

@fragment
fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
    let is_display = params.view <= SPECULAR || params.view == OCCLUSION;
    if params.scale == 0u {
        return vec4<f32>(vec3<f32>(select(0.0, NOTHING * NOTHING, is_display)), 1.0);
    }
    let texel = textureLoad(shown, vec2<i32>(in.position.xy) / i32(params.scale), 0);
    if !is_display {
        return vec4<f32>(texel.rgb, 1.0);
    }
    let display = Display(texel);
    return vec4<f32>(display * display, 1.0);
}
