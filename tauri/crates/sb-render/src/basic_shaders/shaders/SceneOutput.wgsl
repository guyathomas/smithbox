// How a shader of the scene gives its colour, and how it looks while its map is out of focus.

// True in the scene, which holds linear light, and false on the overlay
@id(97) override linearOutput: bool = false;

// A colour that was chosen by eye, as what is drawn into takes it. The gamma that is applied to linear light later makes the
// same colour of it.
fn DisplayColor(color: vec4<f32>) -> vec4<f32> {
    return select(color, vec4<f32>(color.rgb * color.rgb, color.a), linearOutput);
}

// The share of pixels that are left of a map that is out of focus
const FOCUS_OPACITY: f32 = 0.4;

// From 0 up to 15/16, evenly spread over each square of 4 pixels: leave out those where it is above the opacity
fn OrderedDither(position: vec4<f32>) -> f32 {
    var thresholds = array<f32, 16>(
        0.0, 8.0, 2.0, 10.0,
        12.0, 4.0, 14.0, 6.0,
        3.0, 11.0, 1.0, 9.0,
        15.0, 7.0, 13.0, 5.0,
    );
    let pixel = vec2<u32>(position.xy) % 4u;
    return thresholds[pixel.x * 4u + pixel.y] / 16.0;
}

fn FocusGrey(color: vec3<f32>) -> vec3<f32> {
    return mix(vec3<f32>(dot(color, vec3<f32>(0.299, 0.587, 0.114))), vec3<f32>(0.5), 0.5);
}
