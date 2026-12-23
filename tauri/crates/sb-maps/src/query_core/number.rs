//! Numbers as .NET writes and reads them in the invariant culture. A value is matched by its text, so the text has to
//! be the same.

use std::fmt::Write;

use sb_params::format_f32;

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

/// A number, or `true` and `false` as 1 and 0 (`MsbQueryMatcher.TryParseNumber`, `double.TryParse` with
/// `NumberStyles.Float`). There are no thousands separators, and a number that is too large is infinite.
pub fn parse_number(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(flag) = parse_bool(text) {
        return Some(f64::from(u8::from(flag)));
    }
    // .NET ignores null characters at the end
    let number = text.trim_end_matches('\0').trim_end_matches(is_number_blank);
    let unsigned = number.strip_prefix(['+', '-']).unwrap_or(number);
    if unsigned.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        // The rest of what Rust reads as a number is the same
        return number.parse().ok();
    }
    match text.to_ascii_lowercase().as_str() {
        "infinity" | "+infinity" => Some(f64::INFINITY),
        "-infinity" => Some(f64::NEG_INFINITY),
        "nan" | "+nan" | "-nan" => Some(f64::NAN),
        _ => None,
    }
}

/// `bool.TryParse`.
pub fn parse_bool(text: &str) -> Option<bool> {
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    if text.eq_ignore_ascii_case("true") {
        Some(true)
    } else if text.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// The blanks that .NET allows around a number: fewer than around other text.
fn is_number_blank(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ')
}

/// The numbers of a text split by commas, or `None` if any part isn't one (`MsbQueryMatcher.ParseNumbers`).
pub fn parse_numbers(text: &str) -> Option<Vec<f64>> {
    // Almost all text that isn't a number says so at once
    text.split(',').map(parse_number).collect()
}
