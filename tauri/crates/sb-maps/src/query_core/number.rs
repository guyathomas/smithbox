//! Numbers as .NET writes and reads them in the invariant culture. A value is matched by its text, so the text has to
//! be the same.

use std::fmt::Write;

use sb_params::format_f32;

pub use sb_core::matching::{parse_bool, parse_number, parse_numbers};

/// Below this, every whole `f32` is written with all of its digits.
const PLAIN_WHOLE: f32 = 8_388_608.0;

/// `float.ToString`: the shortest text that reads back as the same value.
pub fn push_f32(out: &mut String, value: f32) {
    if is_plain_whole(value) {
        push(out, format_args!("{}", value as i32));
    } else {
        out.push_str(&format_f32(value));
    }
}

/// Whether the text of a value is that of an integer, which is much faster to write. Most values in maps are.
pub fn is_plain_whole(value: f32) -> bool {
    value.abs() < PLAIN_WHOLE && value.fract() == 0.0 && !(value == 0.0 && value.is_sign_negative())
}

pub fn push(out: &mut String, text: std::fmt::Arguments) {
    // Writing to a string can't fail
    let _ = out.write_fmt(text);
}
