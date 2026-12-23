//! What the compiler needs of lobject.c.

/// The longest a chunk's name gets in a message, with the zero that ends it in C (llex.c).
const MAXSRC: usize = 80;

/// An integer as a "floating point byte" (mmmmmxxx), rounded up: the real value is xxx * 2^mmmmm.
pub(super) fn int2fb(x: i32) -> i32 {
    let mut x = x;
    let mut m = 0;
    while x >= 1 << 3 {
        x = (x + 1) >> 1;
        m += 1;
    }
    (m << 3) | x
}

/// The logarithm rounded down, and -1 for 0.
pub(super) fn log2(x: i32) -> i32 {
    x.checked_ilog2().map_or(-1, |log| log as i32)
}

/// The digits the DLL's strtod looks at; it takes the rest for zeros.
const MAX_DIGITS: usize = 768;
/// Beyond this exponent the DLL's strtod gives zero or infinity, even if thousands of digits make up for it.
const MAX_EXPONENT: f64 = 5200.0;

/// A numeral's value, or `None` where strtod stops before its end. The lexer only lets digits, a point and an exponent
/// through, so this never sees the hexadecimal numbers, infinities and NaNs that strtod reads as well.
///
/// Rust and the C runtime in the DLL both give the nearest number, except for what only shows in odd numerals.
pub(super) fn str2d(s: &[u8]) -> Option<f64> {
    let text = std::str::from_utf8(s).ok()?;
    let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    // The lexer lets a second point through after one that comes first
    if fraction.contains('.') {
        return None;
    }
    let exponent: f64 = exponent.parse().ok()?;
    let digits = [whole, fraction].concat();
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return Some(0.0);
    }
    if exponent.abs() > MAX_EXPONENT {
        return Some(if exponent > 0.0 { f64::INFINITY } else { 0.0 });
    }
    // The number is digits / 10^decimals
    let kept = digits[..digits.len().min(MAX_DIGITS)].trim_end_matches('0');
    let decimals = fraction.len() as i64 - exponent as i64 - (digits.len() - kept.len()) as i64;
    round_halfway_up(kept, decimals).or_else(|| format!("{kept}e{}", -decimals).parse().ok())
}

/// A number halfway between two others goes to the even one. The C runtime sees that it is halfway when dividing the
/// fraction by its power of ten leaves nothing, but where that power has 32 bits and the numerator more, it takes the
/// nothing for something and rounds up. This gives the number for these cases.
fn round_halfway_up(digits: &str, decimals: i64) -> Option<f64> {
    // Fewer decimals never make the numerator that long, and more make the power longer
    let bits @ 8..=9 = decimals else { return None };
    let number: u128 = digits.parse().ok()?;
    let power = 10u128.pow(bits as u32);
    let (whole, numerator) = (number / power, (number % power) << bits);
    if numerator < 1 << 32 || numerator % power != 0 {
        return None;
    }
    // Halfway takes one bit more than the 53 of a number
    let halfway = (whole << bits) | (numerator / power);
    (halfway.checked_ilog2() == Some(53)).then(|| (halfway + 1) as f64 / f64::from(1 << bits))
}

/// How messages name a chunk: "=name" and "@name" without the first character, the latter shortened at the front, and
/// anything else as the source itself.
pub(super) fn chunkid(source: &[u8]) -> Vec<u8> {
    match source {
        [b'=', name @ ..] => name[..name.len().min(MAXSRC - 1)].to_vec(),
        [b'@', name @ ..] => {
            let room = MAXSRC - " `...' \0".len();
            match name.len().checked_sub(room) {
                None | Some(0) => name.to_vec(),
                Some(cut) => [b"...", &name[cut..]].concat(),
            }
        }
        _ => {
            let room = MAXSRC - " [string \"...\"] \0".len();
            // Stops at the first newline
            let line = source.split(|&b| b == b'\n').next().unwrap_or_default();
            let line = &line[..line.len().min(room)];
            let dots: &[u8] = if line.len() < source.len() { b"..." } else { b"" };
            [b"[string \"", line, dots, b"\"]"].concat()
        }
    }
}
