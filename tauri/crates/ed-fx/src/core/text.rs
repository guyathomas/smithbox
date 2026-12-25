//! Names in binders, as .NET reads and compares them.

use std::cmp::Ordering;

/// The upper case that `OrdinalIgnoreCase` compares by: one character for each, and never ASCII for another.
fn upper(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_uppercase();
    }
    let mut mapped = c.to_uppercase();
    match (mapped.next(), mapped.next()) {
        (Some(single), None) if !single.is_ascii() => single,
        _ => c,
    }
}

/// The same for all spellings of a name that differ only in case.
pub fn fold(text: &str) -> String {
    text.chars().map(upper).collect()
}

pub fn is_same(a: &str, b: &str) -> bool {
    a == b || a.chars().map(upper).eq(b.chars().map(upper))
}

/// `StringComparer.OrdinalIgnoreCase`: by the UTF-16 units of the upper case.
pub fn compare(a: &str, b: &str) -> Ordering {
    let (a, b) = (fold(a), fold(b));
    a.encode_utf16().cmp(b.encode_utf16())
}

/// Whether a name ends with an ASCII text, in any case.
pub fn ends_with(name: &str, end: &str) -> bool {
    let (name, end) = (name.as_bytes(), end.as_bytes());
    name.len() >= end.len() && name[name.len() - end.len()..].eq_ignore_ascii_case(end)
}

/// The name without an ASCII text at its end, in any case.
pub fn strip_end<'a>(name: &'a str, end: &str) -> Option<&'a str> {
    ends_with(name, end).then(|| &name[..name.len() - end.len()])
}

/// The name without the folders, with either kind of slash.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Without folders and the last extension.
pub fn file_stem(path: &str) -> &str {
    let name = file_name(path);
    name.rfind('.').map_or(name, |dot| &name[..dot])
}

/// The extension of a file in lower case with the dot, and that of the file inside when it is a `.dcx`. Empty for none.
pub fn extension(path: &str) -> String {
    let name = file_name(path);
    let name = strip_end(name, ".dcx").unwrap_or(name);
    match name.rfind('.') {
        Some(dot) if dot + 1 < name.len() => sb_io::encoding::to_lower_invariant(&name[dot..]),
        _ => String::new(),
    }
}

/// `int.TryParse` and `long.TryParse`: spaces around the number and a sign are fine.
pub fn parse_int<T: std::str::FromStr>(text: &str) -> Option<T> {
    let is_space = |c: char| matches!(c, '\t'..='\r' | ' ');
    let text = text.trim_start_matches(is_space).trim_end_matches('\0').trim_end_matches(is_space);
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// `G4`, `G6` and the like of .NET.
pub fn general(number: f64, digits: usize) -> String {
    if number == 0.0 || !number.is_finite() {
        return sb_params::format_f64(number);
    }
    // One digit, the others, and the exponent: rounded to them
    let (more, wanted) = (digits.saturating_sub(1), digits as i32);
    let rounded = format!("{number:.more$e}");
    let (digits, exponent) = rounded.split_once('e').unwrap_or((&rounded, "0"));
    let exponent: i32 = exponent.parse().unwrap_or_default();
    if !(-4..wanted).contains(&exponent) {
        let digits = digits.trim_end_matches('0').trim_end_matches('.');
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{digits}E{sign}{:02}", exponent.abs());
    }
    let decimals = usize::try_from(wanted - 1 - exponent).unwrap_or_default();
    let text = format!("{number:.decimals$}");
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text,
    }
}

/// `FxNames.Pretty`: `particleSpeed2` as `Particle Speed 2`.
pub fn pretty_name(name: &str) -> String {
    let mut pretty = String::with_capacity(name.len() + 4);
    let mut last: Option<char> = None;
    for c in name.chars() {
        let Some(before) = last.replace(c) else {
            pretty.extend(c.to_uppercase());
            continue;
        };
        let is_word = c.is_uppercase() && !before.is_uppercase();
        let is_number = c.is_numeric() && !before.is_numeric() && before != '_';
        if is_word || is_number {
            pretty.push(' ');
        }
        pretty.push(c);
    }
    pretty
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_equal_in_any_case() {
        assert!(is_same("Sfx\\S00010_A.TPF", "sfx\\s00010_a.tpf"));
        assert!(is_same("ä", "Ä"));
        assert!(!is_same("ı", "I"));
        assert!(!is_same("ſ", "s"));
        assert_eq!(compare("sfx_a", "SFXA"), Ordering::Greater, "an underscore comes after the capitals");
        assert_eq!(compare("sfx1", "SFXA"), Ordering::Less);
    }

    #[test]
    fn numbers_are_read_as_dotnet_does() {
        assert_eq!(parse_int::<i32>(" 12 "), Some(12));
        assert_eq!(parse_int::<i32>("-0012"), Some(-12));
        assert_eq!(parse_int::<i32>("+7"), Some(7));
        assert_eq!(parse_int::<i32>("7\0\0"), Some(7));
        assert_eq!(parse_int::<i32>("2147483648"), None);
        assert_eq!(parse_int::<i64>("2147483648"), Some(2_147_483_648));
        for wrong in ["", "-", "1 2", "1_0", "0x10", "１"] {
            assert_eq!(parse_int::<i32>(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn parts_of_paths() {
        assert_eq!(file_name("N:\\sfx/tex\\s1.tpf"), "s1.tpf");
        assert_eq!(file_stem("a\\s1.tpf.dcx"), "s1.tpf");
        assert_eq!(extension("a\\S1.FLVER.dcx"), ".flver");
        assert_eq!(extension("a.b\\s1"), "");
        assert_eq!(extension("s1."), "");
        assert_eq!(strip_end("é.tpf", ".TPF"), Some("é"));
        assert_eq!(strip_end("é", "xx.tpf"), None);
    }

    #[test]
    fn numbers_have_four_digits() {
        for (number, text) in [
            (0.0, "0"),
            (1.0, "1"),
            (0.123_456, "0.1235"),
            (12.0, "12"),
            (-3.140_15, "-3.14"),
            (9999.6, "1E+04"),
            (12345.0, "1.234E+04"),
            (1234.4, "1234"),
            (0.000_123_45, "0.0001234"),
            (0.000_01, "1E-05"),
            (0.000_012_345, "1.234E-05"),
            (1235.5, "1236"),
            (123_456.0, "1.235E+05"),
        ] {
            assert_eq!(general(number, 4), text);
        }
    }

    #[test]
    fn names_are_made_readable() {
        assert_eq!(pretty_name("particleSpeed2"), "Particle Speed 2");
        assert_eq!(pretty_name("unk_ds3_p1_2"), "Unk_ds 3_p 1_2");
        assert_eq!(pretty_name("RGBColor"), "RGBColor");
    }
}
