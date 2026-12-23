//! Pixels as four floats, with the comparisons, small floats and curves the conversions are made of.

/// Red, green, blue and alpha.
pub(crate) type Pixel = [f32; 4];

/// The larger number, and `b` if either is NaN, as the processor's own instruction gives.
#[inline(always)]
pub(crate) fn max(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

/// The smaller number, and `b` if either is NaN.
#[inline(always)]
pub(crate) fn min(a: f32, b: f32) -> f32 {
    if a < b {
        a
    } else {
        b
    }
}

/// Limits a number to a range. NaN becomes the lower end.
#[inline(always)]
pub(crate) fn limit(value: f32, low: f32, high: f32) -> f32 {
    min(max(value, low), high)
}

/// Limits a number to a range. NaN stays NaN.
#[inline(always)]
pub(crate) fn limit_number(value: f32, low: f32, high: f32) -> f32 {
    min(high, max(low, value))
}

/// Limits a number to 0 to 1. NaN becomes 0.
#[inline(always)]
pub(crate) fn saturate(value: f32) -> f32 {
    limit(value, 0.0, 1.0)
}

/// Applies a function to red, green and blue.
#[inline(always)]
pub(crate) fn map_color(pixel: &Pixel, map: impl Fn(f32) -> f32) -> Pixel {
    [map(pixel[0]), map(pixel[1]), map(pixel[2]), pixel[3]]
}

pub(crate) fn srgb_to_linear(value: f32) -> f32 {
    let value = saturate(value);
    if value > 0.04045 {
        ((value + 0.055) * (1.0 / 1.055)).powf(2.4)
    } else {
        value * (1.0 / 12.92)
    }
}

pub(crate) fn linear_to_srgb(value: f32) -> f32 {
    let value = saturate(value);
    if value < 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// Reads an unsigned float with the given numbers of bits. The exponent is `bias` less than that of a normal float.
/// The largest exponent isn't special.
pub(crate) fn small_float(bits: u32, exponent_bits: u32, mantissa_bits: u32, bias: u32) -> f32 {
    let mut mantissa = bits & ((1 << mantissa_bits) - 1);
    let mut exponent = ((bits >> mantissa_bits) & ((1 << exponent_bits) - 1)) + bias;
    if exponent == bias {
        if mantissa == 0 {
            return 0.0;
        }
        // The smallest numbers have no leading 1. A normal float has room to give them one.
        let shift = mantissa.leading_zeros() - (31 - mantissa_bits);
        mantissa = (mantissa << shift) & ((1 << mantissa_bits) - 1);
        exponent = bias + 1 - shift;
    }
    f32::from_bits((exponent << 23) | (mantissa << (23 - mantissa_bits)))
}

pub(crate) fn half_to_float(half: u16) -> f32 {
    let sign = u32::from(half & 0x8000) << 16;
    let bits = u32::from(half & 0x7FFF);
    let value = if bits >= 0x7C00 {
        f32::from_bits(0x7F80_0000 | ((bits & 0x3FF) << 13))
    } else {
        small_float(bits, 5, 10, 112)
    };
    f32::from_bits(value.to_bits() | sign)
}

pub(crate) fn float_to_half(value: f32) -> u16 {
    let sign = ((value.to_bits() & 0x8000_0000) >> 16) as u16;
    let bits = value.to_bits() & 0x7FFF_FFFF;
    let half = if bits >= 0x4780_0000 {
        // Too large, infinite or NaN.
        let nan = if bits > 0x7F80_0000 { 0x200 | ((bits >> 13) & 0x3FF) } else { 0 };
        0x7C00 | nan
    } else if bits <= 0x3300_0000 {
        0
    } else if bits < 0x3880_0000 {
        // Too small for a leading 1.
        let shift = 125 - (bits >> 23);
        let bits = 0x80_0000 | (bits & 0x7F_FFFF);
        let half = bits >> (shift + 1);
        let sticky = u32::from(bits & ((1 << shift) - 1) != 0);
        half + ((half | sticky) & (bits >> shift) & 1)
    } else {
        let bits = bits - 0x3800_0000;
        ((bits + 0xFFF + ((bits >> 13) & 1)) >> 13) & 0x7FFF
    };
    half as u16 | sign
}

/// Reads red, green and blue of 11, 11 and 10 bits.
pub(crate) fn unpack_float3(packed: u32) -> [f32; 3] {
    let channel = |bits: u32, mantissa_bits: u32| {
        let mantissa = bits & ((1 << mantissa_bits) - 1);
        if bits >> mantissa_bits == 0x1F {
            // Infinite or NaN. DirectXMath moves the mantissa as far for blue as for the others.
            f32::from_bits(0x7F80_0000 | (mantissa << 17))
        } else {
            small_float(bits, 5, mantissa_bits, 112)
        }
    };
    [channel(packed & 0x7FF, 6), channel((packed >> 11) & 0x7FF, 6), channel(packed >> 22, 5)]
}

pub(crate) fn pack_float3(pixel: &Pixel) -> u32 {
    let channel = |value: f32, mantissa_bits: u32, too_small: u32, largest: u32| {
        let negative = value.is_sign_negative();
        let bits = value.to_bits() & 0x7FFF_FFFF;
        let shift = 23 - mantissa_bits;
        let infinite = 0x1F << mantissa_bits;
        if value.is_nan() {
            infinite | ((1 << mantissa_bits) - 1)
        } else if negative || bits < too_small {
            0
        } else if value.is_infinite() {
            infinite
        } else if bits > largest {
            infinite - 1
        } else {
            let bits = if bits < 0x3880_0000 {
                // The processor moves by the remainder of 32, which makes some of the tiniest blues too bright.
                (0x80_0000 | (bits & 0x7F_FFFF)).wrapping_shr(113 - (bits >> 23))
            } else {
                bits - 0x3800_0000
            };
            (bits + (1 << (shift - 1)) - 1 + ((bits >> shift) & 1)) >> shift
        }
    };
    let red = channel(pixel[0], 6, 0x3580_0000, 0x477E_0000);
    let green = channel(pixel[1], 6, 0x3580_0000, 0x477E_0000);
    let blue = channel(pixel[2], 5, 0, 0x477C_0000);
    red | (green << 11) | (blue << 22)
}

/// Reads red, green and blue of 9 bits that share an exponent.
pub(crate) fn unpack_shared_exponent(packed: u32) -> [f32; 3] {
    let scale = f32::from_bits(0x3380_0000 + ((packed >> 27) << 23));
    [packed, packed >> 9, packed >> 18].map(|bits| scale * (bits & 0x1FF) as f32)
}

pub(crate) fn pack_shared_exponent(pixel: &Pixel) -> u32 {
    const LARGEST: f32 = (0x1FF << 7) as f32;
    let [red, green, blue, _] = pixel.map(|value| if value >= 0.0 { min(value, LARGEST) } else { 0.0 });
    let largest = max(max(max(red, green), blue), 1.0 / 65536.0);
    // Rounds up with 9 bits of the number left, counting its leading 1.
    let exponent = (largest.to_bits() + 0x4000) >> 23;
    let scale = f32::from_bits(0x8300_0000 - (exponent << 23));
    let [red, green, blue] = [red, green, blue].map(|value| (value * scale).round_ties_even() as u32 & 0x1FF);
    red | (green << 9) | (blue << 18) | ((exponent - 0x6F) << 27)
}

/// Writes an unsigned float of 10 bits that the Xbox has, with 7 or 6 of them for the mantissa.
pub(crate) fn pack_xbox_float(value: f32, mantissa_bits: u32) -> u32 {
    let (largest, smallest, exponent) =
        if mantissa_bits == 7 { (0x41FF_73FF, 0x3E80_0000, 125) } else { (0x43FE_FFFF, 0x3C80_0000, 121) };
    let bits = value.to_bits();
    if bits & 0x8000_0000 != 0 {
        return 0;
    }
    if bits > largest {
        return 0x3FF;
    }
    let bits = if bits < smallest {
        (0x80_0000 | (bits & 0x7F_FFFF)) >> (exponent - (bits >> 23)).min(24)
    } else {
        bits - ((exponent - 1) << 23)
    };
    let shift = 23 - mantissa_bits;
    ((bits + (1 << (shift - 1)) - 1 + ((bits >> shift) & 1)) >> shift) & 0x3FF
}
