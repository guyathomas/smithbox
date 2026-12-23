//! Numbers in messages, as C# writes them (with the invariant culture), and how it compares texts.

/// As the format `0.###`, with this many digits after the point at most. A float has seven digits then.
pub(crate) fn decimals(value: f32, most: usize) -> String {
    if let Some(text) = not_a_number(value.into()) {
        return text.to_owned();
    }
    let (digits, exponent) = digits(&format!("{:.6e}", value.abs()));
    round(value.is_sign_negative(), digits, exponent, most)
}

/// As the format `0.###` of a double, which has 15 digits then.
pub(crate) fn decimals_f64(value: f64, most: usize) -> String {
    if let Some(text) = not_a_number(value) {
        return text.to_owned();
    }
    let (digits, exponent) = digits(&format!("{:.14e}", value.abs()));
    round(value.is_sign_negative(), digits, exponent, most)
}

/// A float without a format: as few digits as tell it apart.
pub(crate) fn float(value: f32) -> String {
    if let Some(text) = not_a_number(value.into()) {
        return text.to_owned();
    }
    let mut shortest = format!("{:e}", value.abs());
    // Between two that are as short and as near, Rust takes the higher one and C# the even one
    let nearest = format!("{:.1$e}", value.abs(), digits(&shortest).0.len() - 1);
    if nearest.parse() == Ok(value.abs()) {
        shortest = nearest;
    }
    let (digits, exponent) = digits(&shortest);
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if (-4..9).contains(&exponent) || digits == [0] {
        return format!("{sign}{}", plain(&digits, exponent));
    }
    let digits: Vec<char> = digits.iter().map(|digit| char::from(b'0' + digit)).collect();
    let rest: String = digits[1..].iter().collect();
    let point = if rest.is_empty() { "" } else { "." };
    let exponent_sign = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{}{point}{rest}E{exponent_sign}{:02}", digits[0], exponent.abs())
}

/// Equal for texts that C# takes for the same when case doesn't matter (`OrdinalIgnoreCase`).
pub(crate) fn ignoring_case(text: &str) -> String {
    let upper = |c: char| {
        let mut upper = c.to_uppercase();
        match (upper.next(), upper.next()) {
            // The two that would become ASCII letters are left as they are
            (Some(upper), None) if !matches!(c, 'ı' | 'ſ') => upper,
            _ => c,
        }
    };
    text.chars().map(upper).collect()
}

fn not_a_number(value: f64) -> Option<&'static str> {
    match value {
        _ if value.is_nan() => Some("NaN"),
        f64::INFINITY => Some("Infinity"),
        f64::NEG_INFINITY => Some("-Infinity"),
        _ => None,
    }
}

/// Of `1.2345e6`: the digits, and the exponent.
fn digits(text: &str) -> (Vec<u8>, i32) {
    let (digits, exponent) = text.split_once('e').expect("the format has an exponent");
    let digits = digits.bytes().filter(u8::is_ascii_digit).map(|digit| digit - b'0').collect();
    (digits, exponent.parse().expect("the format writes a number"))
}

fn round(is_negative: bool, mut digits: Vec<u8>, mut exponent: i32, most: usize) -> String {
    let kept = exponent + 1 + most as i32;
    if let Some(&next) = usize::try_from(kept).ok().and_then(|kept| digits.get(kept)) {
        digits.truncate(kept as usize);
        if next >= 5 {
            match digits.iter().rposition(|digit| *digit < 9) {
                Some(at) => {
                    digits.truncate(at + 1);
                    digits[at] += 1;
                }
                None => {
                    digits = vec![1];
                    exponent += 1;
                }
            }
        }
    } else if kept < 0 {
        digits.clear();
    }
    while digits.last() == Some(&0) {
        digits.pop();
    }
    let sign = if is_negative { "-" } else { "" };
    format!("{sign}{}", plain(&digits, exponent))
}

fn plain(digits: &[u8], exponent: i32) -> String {
    let digit =
        |at: i32| usize::try_from(at).ok().and_then(|at| digits.get(at)).map_or('0', |digit| char::from(b'0' + digit));
    let mut text: String = (0..=exponent.max(0)).map(|at| digit(at + exponent.min(0))).collect();
    let end = digits.iter().rposition(|digit| *digit != 0).map_or(0, |at| at as i32 + 1);
    if end > 0 && end > exponent + 1 {
        text.push('.');
        text.extend((exponent + 1..end).map(digit));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_in_csharp() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/numbers.json");
        let rows: Vec<(u32, Vec<String>)> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert!(!rows.is_empty());
        for (bits, texts) in rows {
            let value = f32::from_bits(bits);
            let wide = f64::from(value) / 3.0;
            let mut found = vec![float(value)];
            found.extend([0, 2, 3, 4].map(|most| decimals(value, most)));
            found.extend([0, 2, 3].map(|most| decimals_f64(wide, most)));
            assert_eq!(found, texts, "{value:e}");
        }
    }
}
