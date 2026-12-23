//! What .NET does with parts of a text, where Rust does something else.

/// `Substring`, which counts UTF-16 units. `None` where that throws. Half a character becomes `U+FFFD`, as it does when C#
/// writes it.
pub(super) fn substring(text: &str, start: usize, length: usize) -> Option<String> {
    let units: Vec<_> = text.encode_utf16().skip(start).take(length).collect();
    (units.len() == length).then(|| String::from_utf16_lossy(&units))
}

/// `Substring` to the end.
pub(super) fn skip(text: &str, units: usize) -> Option<String> {
    substring(text, units, text.encode_utf16().count().checked_sub(units)?)
}

/// `ToUpperInvariant`, but for some Greek letters with an iota below and letters that are newer than .NET's tables.
pub(super) fn to_upper(text: &str) -> String {
    let upper = |c: char| {
        let mut upper = c.to_uppercase();
        match (upper.next(), upper.next()) {
            (Some(upper), None) if c != 'ı' => upper,
            _ => c,
        }
    };
    text.chars().map(upper).collect()
}
