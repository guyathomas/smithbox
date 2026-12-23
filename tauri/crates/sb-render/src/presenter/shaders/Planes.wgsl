// A picture as one plane of brightness and two of colour at half the size, which is 2.7 times smaller than RGBA. The page
// turns it back (ui/src/lib/viewport/canvas/painter.ts). Full range BT.709, with 128 for "no colour" so that greys stay grey.

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> planes: array<u32>;

const GREY = 128.0 / 255.0;

fn brightness(color: vec3<f32>) -> f32 {
    return dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// Each one does 8 x 2 pixels: 4 words of brightness, and one of each colour
@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(picture);
    let blocks = (size.x + 7u) / 8u;
    let rows = (size.y + 1u) / 2u;
    if (id.x >= blocks || id.y >= rows) {
        return;
    }

    var top: array<f32, 8>;
    var bottom: array<f32, 8>;
    var blue: vec4<f32>;
    var red: vec4<f32>;
    for (var i = 0u; i < 4u; i++) {
        let at = vec2<u32>(id.x * 8u + i * 2u, id.y * 2u);
        let last = size - 1u;
        let a = textureLoad(picture, min(at, last), 0).rgb;
        let b = textureLoad(picture, min(at + vec2<u32>(1u, 0u), last), 0).rgb;
        let c = textureLoad(picture, min(at + vec2<u32>(0u, 1u), last), 0).rgb;
        let d = textureLoad(picture, min(at + vec2<u32>(1u, 1u), last), 0).rgb;
        top[i * 2u] = brightness(a);
        top[i * 2u + 1u] = brightness(b);
        bottom[i * 2u] = brightness(c);
        bottom[i * 2u + 1u] = brightness(d);
        let mean = (a + b + c + d) * 0.25;
        blue[i] = (mean.b - brightness(mean)) / 1.8556 + GREY;
        red[i] = (mean.r - brightness(mean)) / 1.5748 + GREY;
    }

    let row = blocks * 2u;
    let first = id.y * 2u * row + id.x * 2u;
    planes[first] = pack4x8unorm(vec4<f32>(top[0], top[1], top[2], top[3]));
    planes[first + 1u] = pack4x8unorm(vec4<f32>(top[4], top[5], top[6], top[7]));
    if (id.y * 2u + 1u < size.y) {
        planes[first + row] = pack4x8unorm(vec4<f32>(bottom[0], bottom[1], bottom[2], bottom[3]));
        planes[first + row + 1u] = pack4x8unorm(vec4<f32>(bottom[4], bottom[5], bottom[6], bottom[7]));
    }
    let colors = row * size.y + id.y * blocks + id.x;
    planes[colors] = pack4x8unorm(blue);
    planes[colors + rows * blocks] = pack4x8unorm(red);
}
