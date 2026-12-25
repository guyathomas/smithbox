//! Texts as names.

/// The most characters that a generated name has, as .NET counts them.
const LONGEST: usize = 120;

/// What stands for a character in the texts of the game.
const ENTITIES: [(&str, char); 14] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", '\u{a0}'),
    ("copy", '©'),
    ("reg", '®'),
    ("trade", '™'),
    ("hellip", '…'),
    ("ndash", '–'),
    ("mdash", '—'),
    ("lsquo", '‘'),
    ("rsquo", '’'),
];

/// A text as a name on one line, without the tags that the game's texts have. `None` when nothing is left, or when it is one of
/// those that stand for no name.
pub(super) fn clean(text: &str) -> Option<String> {
    // Tags go first, so that a "&lt;" isn't mistaken for one
    let text = decode(&without_tags(text));
    let text = text.split(char::is_whitespace).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    let is_none = matches!(&*text, "" | "%null%" | "[ERROR]" | "Unnamed Row");
    (!is_none).then_some(text)
}

/// `<img .../>`, `<font color="...">`, `<br>` and so on. A tag has no `<` in it.
fn without_tags(text: &str) -> String {
    let mut left = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(end) = rest.find('>') {
        let (before, after) = (&rest[..end], &rest[end + 1..]);
        match before.rfind('<') {
            Some(start) => left.push_str(&before[..start]),
            None => left.push_str(&rest[..=end]),
        }
        rest = after;
    }
    left + rest
}

fn decode(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        decoded.push_str(&rest[..start]);
        rest = &rest[start..];
        let found = rest[1..].find([';', '&']).filter(|end| rest[1 + end..].starts_with(';'));
        let entity = found.and_then(|end| Some((character(&rest[1..=end])?, end + 2)));
        let (character, length) = entity.unwrap_or(('&', 1));
        decoded.push(character);
        rest = &rest[length..];
    }
    decoded + rest
}

fn character(entity: &str) -> Option<char> {
    if let Some(number) = entity.strip_prefix('#') {
        let number = match number.strip_prefix(['x', 'X']) {
            Some(digits) => u32::from_str_radix(digits, 16),
            None => number.parse(),
        };
        return char::from_u32(number.ok()?).filter(|character| *character != '\0');
    }
    ENTITIES.iter().find(|(name, _)| *name == entity).map(|(_, character)| *character)
}

/// The name, cut off when it is too long.
pub(super) fn cut(name: String) -> String {
    let mut length = 0;
    let end = name.char_indices().find(|(_, character)| {
        length += character.len_utf16();
        length > LONGEST
    });
    match end {
        Some((end, _)) => name[..end].trim_end().to_owned(),
        None => name,
    }
}

/// The last part of a label: `Physical` for `Resist Correct - Physical`.
pub(super) fn short_label(label: &str) -> &str {
    let last = |separator: &str| {
        let at = label.rfind(separator).filter(|at| *at > 0)?;
        Some(&label[at + separator.len()..]).filter(|last| !last.is_empty())
    };
    last(" - ").or_else(|| last(": ")).map_or(label, str::trim)
}

/// The type of damage and the attribute of a field that turns on scaling, from its internal name: `Magic` and `Strength` for
/// `isStrengthCorrect_byMagic`.
pub(super) fn scaling_field(name: &str) -> Option<(&str, &str)> {
    const BETWEEN: &str = "Correct_by";
    let rest = name.strip_prefix("is")?;
    // The attribute has at least one letter
    let at = 1 + rest.get(1..)?.find(BETWEEN)?;
    let (stat, kind) = (&rest[..at], &rest[at + BETWEEN.len()..]);
    let is_word = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == '_');
    (is_word(stat) && is_word(kind)).then_some((kind, stat))
}

/// The first digits of a number without its sign, or the whole of a shorter one.
pub(super) fn first_digits(number: i64, count: usize) -> i64 {
    let digits = number.unsigned_abs().to_string();
    digits.get(..count).unwrap_or(&digits).parse().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_texts() {
        let name = |text| clean(text).unwrap_or_else(|| "-".to_owned());
        assert_eq!(name("  Golden\r\n Rune\u{3000}[1] "), "Golden Rune [1]");
        assert_eq!(name("<font color=\"#fff\">Moon</font>veil<br>"), "Moonveil");
        assert_eq!(name("a < b > c"), "a c");
        assert_eq!(name("1 > 2 <"), "1 > 2 <");
        assert_eq!(
            name("&lt;img&gt; Salt &amp;amp; Iron &#233;&#xe9; &nothing; & x"),
            "<img> Salt &amp; Iron éé &nothing; & x"
        );
        assert_eq!([name(""), name(" <br> "), name("%null%"), name("[ERROR]")].concat(), "----");
    }

    #[test]
    fn parts_of_names() {
        assert_eq!(cut("a".repeat(121)), "a".repeat(120));
        assert_eq!(cut(format!("{} b", "a".repeat(119))), "a".repeat(119));
        assert_eq!(cut("😀".repeat(61)).chars().count(), 60);
        assert_eq!(short_label("Resist Correct - Physical"), "Physical");
        assert_eq!(short_label("Physical Scaling: ARC"), "ARC");
        assert_eq!(short_label("Physical: "), "Physical: ");
        assert_eq!(scaling_field("isStrengthCorrect_byMagic"), Some(("Magic", "Strength")));
        assert_eq!(scaling_field("isCorrect_byMagic"), None);
        assert_eq!(scaling_field("pad"), None);
        assert_eq!((first_digits(-1_034_500, 4), first_digits(12, 4)), (1034, 12));
    }
}
