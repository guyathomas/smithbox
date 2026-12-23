//! Functions of .NET's `MathF`, `Math` and `float` that treat NaN or the two zeros in another way than Rust's.

/// `MathF.Max`: NaN when either is NaN, and +0 above -0.
pub fn max(x: f32, y: f32) -> f32 {
    if y < x || x.is_nan() || (x == y && y.is_sign_negative()) {
        x
    } else {
        y
    }
}

/// `MathF.Min`: NaN when either is NaN, and -0 below +0.
pub fn min(x: f32, y: f32) -> f32 {
    if x < y || x.is_nan() || (x == y && x.is_sign_negative()) {
        x
    } else {
        y
    }
}

/// `Math.Clamp`. NaN stays NaN.
pub fn clamp(value: f32, low: f32, high: f32) -> f32 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

/// `float.Lerp`, which rounds once less than it looks.
pub fn lerp(from: f32, to: f32, amount: f32) -> f32 {
    from.mul_add(1.0 - amount, to * amount)
}

/// `float.DegreesToRadians`
pub fn radians(degrees: f32) -> f32 {
    degrees * std::f32::consts::PI / 180.0
}

/// `float.RadiansToDegrees`
pub fn degrees(radians: f32) -> f32 {
    radians * 180.0 / std::f32::consts::PI
}
