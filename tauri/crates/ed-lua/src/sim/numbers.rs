//! Numbers as the C# writes them.

use sb_params::format_f64;

/// A number as Lua source: integers without a decimal point (`LuaBattleGoal.Format`).
pub fn format_number(value: f64) -> String {
    if value == value.floor() && value.abs() < 1e15 {
        (value as i64).to_string()
    } else {
        format_f64(value)
    }
}

/// A number for an input box, with three decimals at most (`LuaSituation.Format`, .NET's format `0.###`).
pub fn format_input(value: f64) -> String {
    const DECIMALS: i32 = 3;
    if !value.is_finite() {
        return format_f64(value);
    }
    // .NET takes the 15 digits nearest to the value, and rounds those again
    let text = format!("{:.14e}", value.abs());
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let mut digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).map(|digit| digit - b'0').collect();
    let mut whole = exponent.parse::<i32>().unwrap_or(0) + 1;

    let kept = usize::try_from(whole + DECIMALS).ok();
    let is_up = kept.is_some_and(|kept| digits.get(kept).is_some_and(|&digit| digit >= 5));
    digits.truncate(kept.unwrap_or(0));
    if is_up {
        while digits.last() == Some(&9) {
            digits.pop();
        }
        match digits.last_mut() {
            Some(last) => *last += 1,
            None => {
                digits.push(1);
                whole += 1;
            }
        }
    }
    while digits.last() == Some(&0) {
        digits.pop();
    }
    if digits.is_empty() {
        whole = 0;
    }

    // (that of -0 and of what rounds to it, too)
    let mut out = String::from(if value.is_sign_negative() { "-" } else { "" });
    let digit = |at: i32| usize::try_from(at).ok().and_then(|at| digits.get(at)).map_or('0', |&d| char::from(b'0' + d));
    if whole <= 0 {
        out.push('0');
    }
    out.extend((0..whole).map(digit));
    let end = digits.len() as i32;
    if end > whole {
        out.push('.');
        out.extend((whole..end).map(digit));
    }
    out
}

/// `Math.Max`, for which NaN is the greatest and 0 is greater than -0
pub(super) fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || a > b || a == b && b.is_sign_negative() {
        a
    } else {
        b
    }
}
