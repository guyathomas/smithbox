//! Numbers as text, as .NET writes them with the invariant culture.

/// `ToString("G9")`: nine digits, which tell any two floats apart.
pub(super) fn g9(value: f64) -> String {
    lay_out(value, &format!("{value:.8e}"), 9)
}

/// `ToString("R")`: the shortest text that reads back as the same number.
pub(super) fn round_trip(value: f64) -> String {
    let text = format!("{value:e}");
    // Of two shortest texts that are equally near, .NET takes the one with an even last digit, as Rust does if it is
    // told how many digits there are
    let decimals = text.split_once('e').and_then(|(mantissa, _)| mantissa.split_once('.')).map_or(0, |(_, d)| d.len());
    let even = format!("{value:.decimals$e}");
    lay_out(value, if even.parse() == Ok(value) { &even } else { &text }, 17)
}

/// A whole number in full, any other as [`round_trip`].
pub(super) fn exact(value: f64) -> String {
    if value == value.floor() && value.abs() < 9e15 {
        (value as i64).to_string()
    } else {
        round_trip(value)
    }
}

/// `Math.Max`: NaN if either is, and zeros have an order.
pub(super) fn max(a: f32, b: f32) -> f32 {
    if a.is_nan() || a > b || a == b && b.is_sign_negative() {
        a
    } else {
        b
    }
}

/// Lays out a number given in scientific notation, which is only kept if it has more digits before the point than
/// `max_digits`, or many zeros after it.
fn lay_out(value: f64, scientific: &str, max_digits: i32) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    if digits.is_empty() {
        return format!("{sign}0");
    }

    if exponent >= max_digits || exponent < -4 {
        let (first, rest) = digits.split_at(1);
        let point = if rest.is_empty() { "" } else { "." };
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        return format!("{sign}{first}{point}{rest}E{exponent_sign}{:02}", exponent.abs());
    }
    if exponent < 0 {
        let zeros = "0".repeat(exponent.unsigned_abs() as usize - 1);
        return format!("{sign}0.{zeros}{digits}");
    }
    let whole = exponent as usize + 1;
    if digits.len() <= whole {
        return format!("{sign}{digits:0<whole$}");
    }
    let (whole, fraction) = digits.split_at(whole);
    format!("{sign}{whole}.{fraction}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_dotnet_does() {
        let numbers = include_str!("../../tests/fixtures/fx_model/numbers.txt");
        for line in numbers.lines() {
            let mut texts = line.split(' ');
            let value = f64::from_bits(u64::from_str_radix(texts.next().unwrap(), 16).unwrap());
            for write in [g9, round_trip, exact] {
                assert_eq!(write(value), texts.next().unwrap(), "{line}");
            }
        }
    }

    #[test]
    fn the_largest_is_as_in_dotnet() {
        assert!(max(f32::NAN, 1.0).is_nan() && max(1.0, f32::NAN).is_nan());
        assert!(max(-0.0, 0.0).is_sign_positive() && max(0.0, -0.0).is_sign_positive());
        assert_eq!((max(1.0, 2.0), max(2.0, 1.0)), (2.0, 2.0));
    }
}
