//! Numbers as text the way .NET writes them.

pub fn double_text(value: f64) -> String {
    let text = format!("{value:e}");
    let even = format!("{value:.*e}", decimals(&text));
    layout(if even.parse() == Ok(value) { &even } else { &text }, 17)
}

pub fn float_text(value: f32) -> String {
    let text = format!("{value:e}");
    let even = format!("{value:.*e}", decimals(&text));
    layout(if even.parse() == Ok(value) { &even } else { &text }, 9)
}

/// How many decimals the shortest digits that give a number back have. Asked for as many, Rust writes the same digits,
/// except where two texts are equally close to the number: .NET takes the even one, but Rust's shortest is the larger.
fn decimals(scientific: &str) -> usize {
    parts(scientific).map_or(0, |(_, digits, _)| digits.len() - 1)
}

/// Lays out a number that Rust wrote with an exponent. Numbers with more than `max_digits` places before the point, or
/// more than four zeros after it, keep one.
fn layout(scientific: &str, max_digits: i32) -> String {
    let Some((sign, digits, exponent)) = parts(scientific) else {
        return special(scientific);
    };
    if (-4..max_digits).contains(&exponent) {
        return format!("{sign}{}", positional(&digits, exponent));
    }
    let (first, rest) = digits.split_at(1);
    let point = if rest.is_empty() { "" } else { "." };
    let exponent_sign = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{first}{point}{rest}E{exponent_sign}{:02}", exponent.abs())
}

/// The format `0.##` with this many places at most: rounded from the first 15 digits, halves away from zero.
pub fn rounded_text(value: f64, places: i32) -> String {
    let scientific = format!("{value:.14e}");
    let Some((sign, digits, exponent)) = parts(&scientific) else {
        return special(&scientific);
    };
    // The digit after the last one kept decides
    let kept = exponent + 1 + places;
    let Ok(kept) = usize::try_from(kept) else {
        return format!("{sign}0");
    };
    let mut digits = format!("0{digits}").into_bytes();
    let round_up = digits.get(kept + 1).is_some_and(|&d| d >= b'5');
    digits.truncate(kept + 1);
    if round_up {
        for digit in digits.iter_mut().rev() {
            if *digit < b'9' {
                *digit += 1;
                break;
            }
            *digit = b'0';
        }
    }
    let digits: String = digits.into_iter().map(char::from).collect();
    format!("{sign}{}", positional(&digits, exponent + 1))
}

/// Sign, digits and exponent of a number as Rust writes it with `e`. None for NaN and infinity.
fn parts(scientific: &str) -> Option<(&str, String, i32)> {
    let (sign, number) = scientific.split_at(scientific.starts_with('-').into());
    let (digits, exponent) = number.split_once('e')?;
    Some((sign, digits.replace('.', ""), exponent.parse().ok()?))
}

fn special(text: &str) -> String {
    text.replace("inf", "Infinity")
}

/// Digits, the first of which counts 10 to the power of `exponent`, without zeros that don't matter.
fn positional(digits: &str, exponent: i32) -> String {
    let (whole, fraction) = match usize::try_from(exponent) {
        Err(_) => (String::new(), format!("{}{digits}", "0".repeat(exponent.unsigned_abs() as usize - 1))),
        Ok(exponent) if exponent + 1 >= digits.len() => (format!("{digits:0<0$}", exponent + 1), String::new()),
        Ok(exponent) => (digits[..=exponent].to_owned(), digits[exponent + 1..].to_owned()),
    };
    let (whole, fraction) = (whole.trim_start_matches('0'), fraction.trim_end_matches('0'));
    let whole = if whole.is_empty() { "0" } else { whole };
    if fraction.is_empty() {
        whole.to_owned()
    } else {
        format!("{whole}.{fraction}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts are .NET 10's.
    #[expect(clippy::excessive_precision, reason = "numbers that are as close to one text as to another")]
    #[test]
    fn numbers_look_as_in_dotnet() {
        for (value, text) in [
            (0.0, "0"),
            (-0.0, "-0"),
            (1.0, "1"),
            (1e16, "10000000000000000"),
            (1e17, "1E+17"),
            (12345678901234568.0, "12345678901234568"),
            (123456789012345680.0, "1.2345678901234568E+17"),
            (0.1, "0.1"),
            (0.0001, "0.0001"),
            (0.00012345, "0.00012345"),
            (0.00001, "1E-05"),
            (0.000012345, "1.2345E-05"),
            (-1e-300, "-1E-300"),
            (f64::MAX, "1.7976931348623157E+308"),
            (999999999999999.9, "999999999999999.9"),
            (f64::NAN, "NaN"),
            (f64::NEG_INFINITY, "-Infinity"),
            // As close to ...313 and ...3, which are odd
            (-22.5452423095703125, "-22.545242309570312"),
            (816114544868469.25, "816114544868469.2"),
            (22.0030059814453125, "22.003005981445312"),
            (0.37109375, "0.37109375"),
            (5e-324, "5E-324"),
        ] {
            assert_eq!(double_text(value), text);
        }
        for (value, text) in [
            (1e8, "100000000"),
            (1e9, "1E+09"),
            (123456789.0, "123456790"),
            (0.1, "0.1"),
            (0.00001, "1E-05"),
            (f32::MAX, "3.4028235E+38"),
            (-1228655.25, "-1228655.2"),
            (-1228655.75, "-1228655.8"),
        ] {
            assert_eq!(float_text(value), text);
        }
    }

    #[test]
    fn rounded_numbers_look_as_in_dotnet() {
        for (value, two, three) in [
            (0.0, "0", "0"),
            (0.125, "0.13", "0.125"),
            (0.005, "0.01", "0.005"),
            (1.005, "1.01", "1.005"),
            (29.97, "29.97", "29.97"),
            (23.976023976, "23.98", "23.976"),
            (-0.004, "-0", "-0.004"),
            (-1.005, "-1.01", "-1.005"),
            (99.995, "100", "99.995"),
            (0.995, "1", "0.995"),
            (30.0, "30", "30"),
            (0.0004, "0", "0"),
            (1e-300, "0", "0"),
            (123456789.985, "123456789.99", "123456789.985"),
            (1234567890123456.0, "1234567890123460", "1234567890123460"),
            (1e20, "100000000000000000000", "100000000000000000000"),
            (f64::NAN, "NaN", "NaN"),
            (f64::INFINITY, "Infinity", "Infinity"),
        ] {
            assert_eq!((&*rounded_text(value, 2), &*rounded_text(value, 3)), (two, three), "{value}");
        }
    }
}
