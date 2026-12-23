//! .NET's view of characters: what `char.IsLetter` and its like say, and upper case. Code that looks at the names in a script
//! must use these. Rust's own answers differ for some characters and follow newer versions of Unicode with every release,
//! while what is a name, a space or a digit in a script must stay as it is in the C#. The tables come from .NET itself
//! (tauri/parity-app, ScriptLuaLang).
//!
//! .NET looks at UTF-16 units, so a character outside the basic plane is two units that are neither letter nor digit.

/// Little-endian u16 pairs in order: the first unit of a run, and the class (`CharClass`) of all in it.
static CLASSES: &[u8] = include_bytes!("char_classes.bin");

/// Little-endian u16 pairs in order: each unit `char.ToUpperInvariant` changes, and what it becomes.
static UPPERCASE: &[u8] = include_bytes!("uppercase.bin");

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CharClass {
    Other,
    Letter,
    Uppercase,
    Lowercase,
    Digit,
    Space,
}

impl CharClass {
    pub(super) fn is_letter(self) -> bool {
        matches!(self, Self::Letter | Self::Uppercase | Self::Lowercase)
    }

    pub(super) fn is_letter_or_digit(self) -> bool {
        self.is_letter() || self == Self::Digit
    }
}

fn pair(entry: &[u8; 4]) -> (u16, u16) {
    let [a, b, c, d] = *entry;
    (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]))
}

/// The class of a UTF-16 unit; `Other` for half a character.
pub(super) fn class(unit: u16) -> CharClass {
    let (runs, _) = CLASSES.as_chunks::<4>();
    let after = runs.partition_point(|run| pair(run).0 <= unit);
    match after.checked_sub(1).and_then(|i| runs.get(i)).map(|run| pair(run).1) {
        Some(1) => CharClass::Letter,
        Some(2) => CharClass::Uppercase,
        Some(3) => CharClass::Lowercase,
        Some(4) => CharClass::Digit,
        Some(5) => CharClass::Space,
        _ => CharClass::Other,
    }
}

/// The class of a whole character; its two units are `Other` outside the basic plane.
fn class_of(c: char) -> CharClass {
    u16::try_from(u32::from(c)).map_or(CharClass::Other, class)
}

/// `char.IsLetter`
pub fn is_letter(c: char) -> bool {
    class_of(c).is_letter()
}

/// `char.IsDigit`, and `\d` in a regular expression: the decimal digits of any script, such as '１'
pub fn is_digit(c: char) -> bool {
    class_of(c) == CharClass::Digit
}

/// `char.IsLetterOrDigit`
pub fn is_letter_or_digit(c: char) -> bool {
    class_of(c).is_letter_or_digit()
}

/// `char.IsWhiteSpace`
pub fn is_white_space(c: char) -> bool {
    class_of(c) == CharClass::Space
}

/// `char.IsUpper`
pub fn is_upper(c: char) -> bool {
    class_of(c) == CharClass::Uppercase
}

/// `char.IsLower`
pub fn is_lower(c: char) -> bool {
    class_of(c) == CharClass::Lowercase
}

/// `char.ToUpperInvariant`
pub(super) fn to_upper_invariant(c: char) -> char {
    let (pairs, _) = UPPERCASE.as_chunks::<4>();
    let Ok(unit) = u16::try_from(u32::from(c)) else { return c };
    match pairs.binary_search_by_key(&unit, |p| pair(p).0) {
        Ok(index) => char::from_u32(pair(&pairs[index]).1.into()).unwrap_or(c),
        Err(_) => c,
    }
}

/// `text.StartsWith(prefix)`, which compares as people sort text rather than unit by unit: a halfwidth voicing mark
/// belongs to the letter before it, so "Getﾞ" doesn't start with "Get". These two marks are the only case Shift-JIS can
/// hold; what .NET ignores or merges in other scripts isn't followed.
pub(super) fn starts_with_culture(text: &str, prefix: &str) -> bool {
    text.strip_prefix(prefix).is_some_and(|rest| !rest.starts_with(['\u{FF9E}', '\u{FF9F}']))
}
