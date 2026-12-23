//! Numbers as .NET writes and reads them in the invariant culture. A value is matched by its text, so the text has to
//! be the same.

use std::fmt::Write;

/// Numbers with more digits than this before the point are written in scientific notation.
const F32_DIGITS: i32 = 9;
const F64_DIGITS: i32 = 17;

/// Below this, every whole `f32` is written with all of its digits.
const PLAIN_WHOLE: f32 = 8_388_608.0;

/// `float.ToString`: the shortest text that reads back as the same value.
pub fn push_f32(out: &mut String, value: f32) {
    if is_plain_whole(value) {
        push(out, format_args!("{}", value as i32));
        return;
    }
    let text = format!("{value:e}");
    let even = format!("{value:.*e}", decimals(&text));
    push_number(out, value.into(), if even.parse() == Ok(value) { &even } else { &text }, F32_DIGITS);
}

/// `double.ToString`: the shortest text that reads back as the same value.
pub fn push_f64(out: &mut String, value: f64) {
    let text = format!("{value:e}");
    let even = format!("{value:.*e}", decimals(&text));
    push_number(out, value, if even.parse() == Ok(value) { &even } else { &text }, F64_DIGITS);
}

/// Whether the text of a value is that of an integer, which is much faster to write. Most values in maps are.
pub fn is_plain_whole(value: f32) -> bool {
    value.abs() < PLAIN_WHOLE && value.fract() == 0.0 && !(value == 0.0 && value.is_sign_negative())
}

pub fn push(out: &mut String, text: std::fmt::Arguments) {
    // Writing to a string can't fail
    let _ = out.write_fmt(text);
}

/// The decimals of the shortest text. Rounding to as many gives the same digits, except for a value halfway between two
/// of them: there Rust takes the higher and .NET the one that ends with an even digit.
fn decimals(text: &str) -> usize {
    let mantissa = text.split('e').next().unwrap_or(text);
    mantissa.split_once('.').map_or(0, |(_, decimals)| decimals.len())
}

/// Lays out a number given in Rust's scientific notation as .NET does.
fn push_number(out: &mut String, value: f64, text: &str, max_digits: i32) {
    if value.is_nan() {
        return out.push_str("NaN");
    }
    if value.is_sign_negative() {
        out.push('-');
    }
    if value.is_infinite() {
        return out.push_str("Infinity");
    }
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let before_point = exponent + 1;
    if value == 0.0 {
        out.push('0');
    } else if before_point > max_digits || before_point < -3 {
        let (first, rest) = digits.split_at(1);
        out.push_str(first);
        if !rest.is_empty() {
            push(out, format_args!(".{rest}"));
        }
        let sign = if exponent < 0 { '-' } else { '+' };
        push(out, format_args!("E{sign}{:02}", exponent.abs()));
    } else if before_point <= 0 {
        let zeros = before_point.unsigned_abs() as usize;
        push(out, format_args!("0.{}{digits}", "0".repeat(zeros)));
    } else {
        let before_point = before_point as usize;
        let (whole, rest) = digits.split_at(before_point.min(digits.len()));
        push(out, format_args!("{whole}{}", "0".repeat(before_point - whole.len())));
        if !rest.is_empty() {
            push(out, format_args!(".{rest}"));
        }
    }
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
