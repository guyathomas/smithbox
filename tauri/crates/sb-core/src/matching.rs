//! How the search tools of the editors compare what a person typed with a value: text as `OrdinalIgnoreCase` of .NET, and numbers
//! as `double.TryParse`.

/// A number, or `true` and `false` as 1 and 0 (`TryParseNumber` of the query matchers, `double.TryParse` with
/// `NumberStyles.Float`). There are no thousands separators, and a number that is too large is infinite.
pub fn parse_number(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(flag) = parse_bool(text) {
        return Some(f64::from(u8::from(flag)));
    }
    // .NET ignores null characters at the end
    let number = text.trim_end_matches('\0').trim_end_matches(is_number_blank);
    let unsigned = number.strip_prefix(['+', '-']).unwrap_or(number);
    if unsigned.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        // The rest of what Rust reads as a number is the same
        return number.parse().ok();
    }
    match text.to_ascii_lowercase().as_str() {
        "infinity" | "+infinity" => Some(f64::INFINITY),
        "-infinity" => Some(f64::NEG_INFINITY),
        "nan" | "+nan" | "-nan" => Some(f64::NAN),
        _ => None,
    }
}

/// `bool.TryParse`.
pub fn parse_bool(text: &str) -> Option<bool> {
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    if text.eq_ignore_ascii_case("true") {
        Some(true)
    } else if text.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// The blanks that .NET allows around a number: fewer than around other text.
fn is_number_blank(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ')
}

/// The numbers of a text split by commas, or `None` if any part isn't one (`ParseNumbers` of the query matchers).
pub fn parse_numbers(text: &str) -> Option<Vec<f64>> {
    // Almost all text that isn't a number says so at once
    text.split(',').map(parse_number).collect()
}

/// C#'s `Equals`, for which NaN is NaN.
pub fn is_same(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

/// `Math.Max`: NaN if either is. Rust's gives the other one.
pub fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || a > b || (a == b && a.is_sign_positive()) {
        a
    } else {
        b
    }
}

/// `Math.Min`: NaN if either is.
pub fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// `StringComparison.OrdinalIgnoreCase`: compares character by character in upper case, so that "ß" isn't "SS".
pub fn eq_ignore_case(a: &str, b: &str) -> bool {
    a.chars().map(fold).eq(b.chars().map(fold))
}

/// `Contains` with `StringComparison.OrdinalIgnoreCase`.
pub fn contains_ignore_case(text: &str, part: &str) -> bool {
    if text.is_ascii() && part.is_ascii() {
        let (text, part) = (text.as_bytes(), part.as_bytes());
        return part.is_empty() || text.windows(part.len()).any(|window| window.eq_ignore_ascii_case(part));
    }
    let part: Vec<_> = part.chars().map(fold).collect();
    let text: Vec<_> = text.chars().map(fold).collect();
    part.is_empty() || text.windows(part.len()).any(|window| window == part)
}

/// An input for text (`MatchText` of the query matchers). An empty one matches everything.
#[derive(Debug, Clone, Default)]
pub struct TextTest {
    input: String,
    exact: bool,
}

impl TextTest {
    pub fn new(input: &str, exact: bool) -> Self {
        Self { input: input.trim().to_owned(), exact }
    }

    /// Without the space around it.
    pub fn input(&self) -> &str {
        &self.input
    }

    pub fn is_exact(&self) -> bool {
        self.exact
    }

    /// Whether one of the texts matches.
    pub fn matches(&self, texts: &[&str]) -> bool {
        let is_match = |text: &&str| {
            if self.exact {
                eq_ignore_case(text.trim(), &self.input)
            } else {
                contains_ignore_case(text, &self.input)
            }
        };
        self.input.is_empty() || texts.iter().filter(|text| !text.is_empty()).any(is_match)
    }
}

/// `Regex.Replace` of a text, not of a pattern, with `RegexOptions.IgnoreCase | RegexOptions.CultureInvariant`.
pub fn replace_ignore_case(text: &str, find: &str, with: &str) -> String {
    let find: Vec<_> = find.chars().map(fold).collect();
    if find.is_empty() {
        return text.to_owned();
    }
    let chars: Vec<_> = text.chars().collect();
    let (mut result, mut at) = (String::with_capacity(text.len()), 0);
    while at < chars.len() {
        let is_here = chars.len() - at >= find.len() && chars[at..].iter().zip(&find).all(|(c, f)| fold(*c) == *f);
        match is_here {
            true => {
                result.push_str(with);
                at += find.len();
            }
            false => {
                result.push(chars[at]);
                at += 1;
            }
        }
    }
    result
}

fn fold(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        // For .NET they aren't forms of I and S
        _ if matches!(c, 'ı' | 'ſ') => c,
        (Some(upper), None) => upper,
        // "ᾳ" is "ᾼ" as one character, but Rust only knows "ΑΙ"
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

#[cfg(test)]
mod tests {
    use super::{contains_ignore_case, replace_ignore_case};

    #[test]
    fn contains_as_dotnet_does() {
        assert!(contains_ignore_case("Sea Waves", "WAVE"));
        assert!(contains_ignore_case("x", ""));
        assert!(!contains_ignore_case("a", "ab"));
        assert!(contains_ignore_case("Über alles", "üBER"));
        assert!(!contains_ignore_case("STRASSE", "ß"));
        // The Kelvin sign is no K
        assert!(!contains_ignore_case("k", "\u{212A}"));
    }

    #[test]
    fn replaces_as_dotnet_does() {
        assert_eq!(replace_ignore_case("Sea seas", "SEA", "$0"), "$0 $0s");
        assert_eq!(replace_ignore_case("aaa", "aa", "b"), "ba");
        assert_eq!(replace_ignore_case("Über.", ".", ""), "Über");
        assert_eq!(replace_ignore_case("ab", "abc", "x"), "ab");
        assert_eq!(replace_ignore_case("ab", "", "x"), "ab");
    }
}
