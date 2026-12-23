use sb_io::encoding::to_lower_invariant;

/// The same for all spellings that .NET's `OrdinalIgnoreCase` takes for one text. It compares in upper case, which joins
/// some letters that have different lower case and keeps apart some that share theirs.
pub(super) fn ignore_case_key(text: &str) -> String {
    let mut key = String::with_capacity(text.len());
    let mut plain = 0;
    for (at, c) in text.char_indices().filter(|(_, c)| !c.is_ascii()) {
        let Some(other) = exception(c) else { continue };
        key.push_str(&to_lower_invariant(&text[plain..at]));
        key.push(other);
        plain = at + c.len_utf8();
    }
    key.push_str(&to_lower_invariant(&text[plain..]));
    key
}

/// The letters for which lower case isn't the right key, from a comparison of all letters in .NET 10.
fn exception(c: char) -> Option<char> {
    Some(match c {
        'µ' => 'μ',
        '\u{345}' | '\u{1fbe}' => 'ι',
        'ϐ' => 'β',
        'ϵ' => 'ε',
        'ϑ' => 'θ',
        'ϰ' => 'κ',
        'ϖ' => 'π',
        'ϱ' => 'ρ',
        'ς' => 'σ',
        'ϕ' => 'φ',
        'ᲀ' => 'в',
        'ᲁ' => 'д',
        'ᲂ' => 'о',
        'ᲃ' => 'с',
        'ᲄ' | 'ᲅ' => 'т',
        'ᲆ' => 'ъ',
        'ᲇ' => 'ѣ',
        'ᲈ' => 'ꙋ',
        'ẛ' => 'ṡ',
        // Garay, in upper case
        '\u{10d50}'..='\u{10d65}' => return char::from_u32(u32::from(c) + 0x20),
        // The signs for Kelvin, Ångström and Ohm, 'ẞ' and 'ϴ' only equal themselves
        '\u{212a}' | '\u{212b}' | '\u{2126}' | 'ẞ' | 'ϴ' => c,
        _ => return None,
    })
}
