//! Colours with an alpha in percent. C#: `ColorHelper.GetTransparencyColor`, which throws for values that a byte can't
//! hold. Here they become the nearest that it can.

use sb_io::{Color, Vector3};

/// `color` has 0 to 1 for each channel.
pub fn transparent(color: Vector3, alpha_percent: f32) -> Color {
    let channel = |value: f32| byte(value * 255.0);
    with_alpha(Color { r: channel(color.x), g: channel(color.y), b: channel(color.z), a: 0 }, alpha_percent)
}

pub fn with_alpha(color: Color, alpha_percent: f32) -> Color {
    Color { a: byte(255.0 * (alpha_percent / 100.0)), ..color }
}

fn byte(value: f32) -> u8 {
    // Rounds down, and turns NaN into 0
    value as u8
}
