//! Text conversions as .NET does them with the invariant culture, which Smithbox runs in. Paramdefs, TDFs and the
//! editor's text all go through these, so the same text is accepted and the same text is written.

use sb_io::{Error, Result};

/// The line ending .NET writes text files with on this system.
pub(crate) const NEW_LINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// The whitespace number parsing skips. Narrower than `char::is_whitespace`.
fn is_number_white(b: u8) -> bool {
    matches!(b, b'\t'..=b'\r' | b' ')
}

fn not_a_number(text: &str) -> Error {
    Error::invalid_data(format!("\"{text}\" is not a number."))
}

/// Skips whitespace, then fails unless only null characters are left, which .NET ignores.
fn check_number_end(bytes: &[u8]) -> bool {
    let end = bytes.iter().position(|&b| !is_number_white(b)).unwrap_or(bytes.len());
    bytes[end..].iter().all(|&b| b == 0)
}

/// `int.Parse` and its siblings: surrounding whitespace and a sign are allowed, thousands separators are not.
pub fn parse_integer<T: TryFrom<i128>>(text: &str) -> Result<T> {
    let mut bytes = text.as_bytes();
    while let [first, rest @ ..] = bytes {
        if !is_number_white(*first) {
            break;
        }
        bytes = rest;
    }
    let negative = bytes.first() == Some(&b'-');
    if negative || bytes.first() == Some(&b'+') {
        bytes = &bytes[1..];
    }
    let digits = bytes.iter().position(|b| !b.is_ascii_digit()).unwrap_or(bytes.len());
    if digits == 0 || !check_number_end(&bytes[digits..]) {
        return Err(not_a_number(text));
    }
    let mut value = 0i128;
    for &digit in &bytes[..digits] {
        value = value.saturating_mul(10).saturating_add(i128::from(digit - b'0'));
    }
    T::try_from(if negative { -value } else { value })
        .map_err(|_| Error::invalid_data(format!("{text} is too large or too small for its type.")))
}

/// Rewrites a number as `float.Parse` understands it into what Rust parses: commas are thousands separators anywhere
/// between the digits of the whole part, and an incomplete exponent isn't part of the number.
fn normalize_float(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let at = |i: usize| bytes.get(i).copied().unwrap_or(0);
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0;
    while is_number_white(at(i)) {
        i += 1;
    }
    if matches!(at(i), b'+' | b'-') {
        out.push(at(i).into());
        i += 1;
    }
    let (mut any_digits, mut decimal) = (false, false);
    loop {
        match at(i) {
            digit @ b'0'..=b'9' => {
                any_digits = true;
                out.push(digit.into());
            }
            b'.' if !decimal => {
                decimal = true;
                out.push('.');
            }
            b',' if any_digits && !decimal => {}
            _ => break,
        }
        i += 1;
    }
    if !any_digits {
        return None;
    }
    if matches!(at(i), b'e' | b'E') {
        let sign = usize::from(matches!(at(i + 1), b'+' | b'-'));
        if at(i + 1 + sign).is_ascii_digit() {
            let start = i;
            i += 1 + sign;
            while at(i).is_ascii_digit() {
                i += 1;
            }
            out.push_str(&text[start..i]);
        }
    }
    check_number_end(&bytes[i.min(bytes.len())..]).then_some(out)
}

/// NaN as .NET reads it, whatever its sign in the text. Rust's own has another sign bit, and the bits get into files.
const NAN_F32: f32 = f32::from_bits(0xFFC0_0000);
const NAN_F64: f64 = f64::from_bits(0xFFF8_0000_0000_0000);

/// The names of the values that aren't numbers, in any letter case.
fn parse_non_finite(text: &str) -> Option<f64> {
    let text = text.trim().to_ascii_lowercase();
    match text.as_str() {
        "infinity" | "+infinity" => Some(f64::INFINITY),
        "-infinity" => Some(f64::NEG_INFINITY),
        "nan" | "+nan" | "-nan" => Some(NAN_F64),
        _ => None,
    }
}

/// `float.Parse`. Values out of range become infinite.
pub fn parse_f32(text: &str) -> Result<f32> {
    match normalize_float(text) {
        Some(number) => number.parse().map_err(|_| not_a_number(text)),
        None => parse_non_finite(text)
            .map(|v| if v.is_nan() { NAN_F32 } else { v as f32 })
            .ok_or_else(|| not_a_number(text)),
    }
}

/// `double.Parse`. Values out of range become infinite.
pub(crate) fn parse_f64(text: &str) -> Result<f64> {
    match normalize_float(text) {
        Some(number) => number.parse().map_err(|_| not_a_number(text)),
        None => parse_non_finite(text).ok_or_else(|| not_a_number(text)),
    }
}

/// `bool.Parse`: "True" or "False" in any letter case.
pub(crate) fn parse_bool(text: &str) -> Result<bool> {
    let trimmed = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    if trimmed.eq_ignore_ascii_case("true") {
        Ok(true)
    } else if trimmed.eq_ignore_ascii_case("false") {
        Ok(false)
    } else {
        Err(Error::invalid_data(format!("\"{text}\" is not True or False.")))
    }
}

/// `bool.ToString`
pub(crate) fn format_bool(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

/// `Enum.Parse`: a number, or one or more names separated by commas whose values are combined.
pub(crate) fn parse_enum(text: &str, value_of: impl Fn(&str) -> Option<i32>) -> Result<i32> {
    let trimmed = text.trim();
    if trimmed.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+') {
        if let Ok(number) = parse_integer(trimmed) {
            return Ok(number);
        }
    }
    let mut value = 0;
    for name in trimmed.split(',') {
        value |= value_of(name.trim())
            .ok_or_else(|| Error::invalid_data(format!("\"{text}\" is not one of the allowed names.")))?;
    }
    Ok(value)
}

/// Numbers with more digits than this before the decimal point are written in scientific notation.
const F32_DIGITS: i32 = 9;
const F64_DIGITS: i32 = 17;

/// `float.ToString`: the shortest text that reads back as the same value.
pub fn format_f32(value: f32) -> String {
    let text = format!("{value:e}");
    let even = format!("{value:.*e}", decimals(&text));
    format_digits(value.into(), if even.parse() == Ok(value) { &even } else { &text }, F32_DIGITS)
}

/// As `ToString("0.####")` of .NET with as many `#` as there can be decimals: it first rounds to seven digits, and then half
/// up.
pub fn format_f32_short(value: f32, max_decimals: i32) -> String {
    if !value.is_finite() {
        return format_f32(value);
    }
    let text = format!("{:.6e}", value.abs());
    let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let mut digits: u32 = digits.replace('.', "").parse().unwrap_or_default();
    let mut decimals = 6 - exponent.parse::<i32>().unwrap_or_default();
    while decimals > max_decimals && digits > 0 {
        // Only the last one that goes decides
        digits = if decimals == max_decimals + 1 { (digits + 5) / 10 } else { digits / 10 };
        decimals -= 1;
    }
    while decimals > 0 && digits.is_multiple_of(10) {
        digits /= 10;
        decimals -= 1;
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let mut digits = format!("{digits:0>width$}", width = decimals.max(0) as usize + 1);
    match usize::try_from(decimals) {
        Ok(0) => {}
        Ok(decimals) => digits.insert(digits.len() - decimals, '.'),
        Err(_) => digits += &"0".repeat(decimals.unsigned_abs() as usize),
    }
    sign.to_owned() + &digits
}

/// `double.ToString`: the shortest text that reads back as the same value.
pub fn format_f64(value: f64) -> String {
    let text = format!("{value:e}");
    let even = format!("{value:.*e}", decimals(&text));
    format_digits(value, if even.parse() == Ok(value) { &even } else { &text }, F64_DIGITS)
}

/// The number of decimals in the shortest scientific notation. Formatting with exactly that many gives the same text,
/// except for a value halfway between two of them: there the shortest one is the higher, while .NET takes the one with
/// an even last digit.
fn decimals(text: &str) -> usize {
    let mantissa = text.split('e').next().unwrap_or(text);
    mantissa.split_once('.').map_or(0, |(_, decimals)| decimals.len())
}

/// Lays out the digits of a number given in scientific notation.
fn format_digits(value: f64, text: &str, max_digits: i32) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let exponent: i32 = exponent.parse().unwrap_or(0);

    let mut out = String::with_capacity(24);
    if value.is_sign_negative() {
        out.push('-');
    }
    let whole = exponent + 1;
    if value == 0.0 {
        out.push('0');
    } else if whole > max_digits || whole < -3 {
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        let sign = if exponent < 0 { '-' } else { '+' };
        out.push_str(&format!("E{sign}{:02}", exponent.abs()));
    } else if whole <= 0 {
        out.push_str("0.");
        out.extend(std::iter::repeat_n('0', whole.unsigned_abs() as usize));
        out.push_str(&digits);
    } else {
        let whole = whole as usize;
        out.push_str(&digits[..whole.min(digits.len())]);
        out.extend(std::iter::repeat_n('0', whole.saturating_sub(digits.len())));
        if digits.len() > whole {
            out.push('.');
            out.push_str(&digits[whole..]);
        }
    }
    out
}
