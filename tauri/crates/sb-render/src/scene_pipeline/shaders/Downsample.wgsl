#include "FullScreen.wgsl"
@group(0) @binding(0) var input_texture: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;

@fragment fn fs_main(input: FullScreenVertex) -> @location(0) vec4f {
    return textureSampleLevel(input_texture, linear, input.uv, 0.0);
}
