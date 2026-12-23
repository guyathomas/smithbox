/// They are everywhere in code and data, so looking for one of them rules out little.
const COMMON: [u8; 5] = [0x00, 0x0F, 0x48, 0x8B, 0xFF];

/// Bytes to look for in the game's code (an AOB): `48 8B ?? 05`, where `??` is any byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern(Vec<Option<u8>>);

impl Pattern {
    /// None when it is empty or has something else in it. Then it could only be found everywhere or nowhere.
    pub fn parse(text: &str) -> Option<Self> {
        let byte = |token: &str| match token.starts_with('?') {
            true => Some(None),
            false => parse_byte(token).map(Some),
        };
        let bytes = text.split_whitespace().map(byte).collect::<Option<Vec<_>>>()?;
        (!bytes.is_empty()).then_some(Self(bytes))
    }

    /// Exactly these bytes. None when there are none.
    pub fn literal(bytes: &[u8]) -> Option<Self> {
        (!bytes.is_empty()).then(|| Self(bytes.iter().copied().map(Some).collect()))
    }

    #[expect(clippy::len_without_is_empty, reason = "There is no empty pattern")]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether these bytes begin with the pattern.
    pub fn matches(&self, bytes: &[u8]) -> bool {
        bytes.len() >= self.0.len()
            && self.0.iter().zip(bytes).all(|(want, byte)| want.is_none_or(|want| want == *byte))
    }

    /// Every place where the pattern is, in order.
    pub fn find_all<'a>(&'a self, bytes: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
        const BLOCK: usize = 64;
        let places = (bytes.len() + 1).saturating_sub(self.0.len());
        let rarest = self.rarest();
        (0..places).step_by(BLOCK).flat_map(move |start| {
            let end = (start + BLOCK).min(places);
            // A whole block is ruled out at once, which the compiler turns into a few vector instructions
            let is_candidate = rarest.is_none_or(|(at, rarest)| {
                bytes[start + at..end + at].iter().fold(false, |found, byte| found | (*byte == rarest))
            });
            let block = if is_candidate { start..end } else { 0..0 };
            block.filter(move |place| self.matches(&bytes[*place..]))
        })
    }

    /// The byte that rules out most places. None when all of them are wildcards.
    fn rarest(&self) -> Option<(usize, u8)> {
        let known = || self.0.iter().enumerate().filter_map(|(at, byte)| byte.map(|byte| (at, byte)));
        known().find(|(_, byte)| !COMMON.contains(byte)).or_else(|| known().next())
    }

    /// The first place in these bytes where the pattern begins at `from` or up to `length` bytes later, for looking
    /// through code that was already read (`GameLink.IndexOf`).
    pub fn index_in(&self, bytes: &[u8], from: usize, length: usize) -> Option<usize> {
        let last = from.saturating_add(length).saturating_add(self.0.len()).saturating_sub(1).min(bytes.len());
        self.find_all(bytes.get(from..last)?).next().map(|at| from + at)
    }
}

/// Bytes such as `48 31 D2`. None when there are none, or something else is in it.
pub fn parse_bytes(text: &str) -> Option<Vec<u8>> {
    let bytes = text.split_whitespace().map(parse_byte).collect::<Option<Vec<_>>>()?;
    (!bytes.is_empty()).then_some(bytes)
}

fn parse_byte(token: &str) -> Option<u8> {
    // from_str_radix would take a sign
    let is_hex = token.bytes().all(|digit| digit.is_ascii_hexdigit());
    is_hex.then(|| u8::from_str_radix(token, 16).ok()).flatten()
}

/// A number in base 16 with or without `0x`, as all numbers in the offset files (`GameLinkOffsets.ParseHex`). None when
/// it is missing or something else.
pub fn parse_hex(text: &str) -> Option<i32> {
    let text = text.trim();
    let digits = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")).unwrap_or(text);
    let is_hex = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    // Eight digits may be a negative number
    is_hex.then(|| u32::from_str_radix(digits, 16).ok()).flatten().map(u32::cast_signed)
}

/// Where the distance to another address stands in code, and from where it counts: `0x3/0x7` for
/// `48 8B 05 <4 bytes>`, from the start of a match (`GameLinkOffsets.ParseRelative`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relative {
    pub start: i32,
    pub end: i32,
}

impl Relative {
    pub fn parse(text: &str) -> Option<Self> {
        let (start, end) = text.split_once('/')?;
        Some(Self { start: parse_hex(start)?, end: parse_hex(end)? })
    }

    /// The address that a distance read from there means.
    pub fn target(self, site: u64, distance: i32) -> u64 {
        offset(offset(site, self.end), distance)
    }
}

/// An address some bytes on. The program never relies on it being right: a wrong one can't be read.
pub fn offset(address: u64, by: i32) -> u64 {
    address.wrapping_add_signed(by.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_have_bytes_and_wildcards() {
        let pattern = Pattern::parse(" 48 8b  ?? 05 ?").unwrap();
        assert_eq!(pattern.len(), 5);
        assert!(pattern.matches(&[0x48, 0x8B, 0xFF, 0x05, 0x00, 0x99]));
        assert!(!pattern.matches(&[0x48, 0x8B, 0xFF, 0x06, 0x00]));
        assert!(!pattern.matches(&[0x48, 0x8B, 0xFF, 0x05]), "too short");

        for text in ["", "  ", "48 XY", "48 123", "48 +5"] {
            assert_eq!(Pattern::parse(text), None, "{text}");
        }
    }

    #[test]
    fn finds_every_match_to_the_last_byte() {
        let pattern = Pattern::parse("?? 01 02").unwrap();
        let bytes = [9, 1, 2, 9, 1, 2, 1, 2];
        assert_eq!(pattern.find_all(&bytes).collect::<Vec<_>>(), [0, 3, 5]);
        assert_eq!(pattern.find_all(&[1, 2]).count(), 0);

        let wildcards = Pattern::parse("?? ??").unwrap();
        assert_eq!(wildcards.find_all(&[1, 2, 3]).collect::<Vec<_>>(), [0, 1]);
    }

    #[test]
    fn looks_only_where_a_match_may_begin() {
        let pattern = Pattern::parse("FF 50 50").unwrap();
        let bytes = [0, 0xFF, 0x50, 0x50, 0xFF, 0x50, 0x50];
        assert_eq!(pattern.index_in(&bytes, 0, 7), Some(1));
        assert_eq!(pattern.index_in(&bytes, 2, 7), Some(4));
        assert_eq!(pattern.index_in(&bytes, 0, 1), None);
        // It begins inside and ends outside
        assert_eq!(pattern.index_in(&bytes, 0, 2), Some(1));
        assert_eq!(pattern.index_in(&bytes, 5, usize::MAX), None);
        assert_eq!(pattern.index_in(&bytes, 100, 1), None);
    }

    #[test]
    fn reads_the_numbers_of_the_offset_files() {
        assert_eq!(parse_hex("0x1E678"), Some(0x1E678));
        assert_eq!(parse_hex(" 0Xa "), Some(10));
        assert_eq!(parse_hex("5D"), Some(0x5D));
        assert_eq!(parse_hex("FFFFFFFF"), Some(-1));
        for text in ["", " ", "0x", "-1", "+1", "1FFFFFFFF", "0x5G"] {
            assert_eq!(parse_hex(text), None, "{text}");
        }

        assert_eq!(parse_bytes("48 31 D2"), Some(vec![0x48, 0x31, 0xD2]));
        assert_eq!(parse_bytes("48 ??"), None);
        assert_eq!(parse_bytes(""), None);
    }

    #[test]
    fn a_distance_counts_from_the_end_of_its_instruction() {
        let relative = Relative::parse("0x3/0x7").unwrap();
        assert_eq!(relative, Relative { start: 3, end: 7 });
        assert_eq!(relative.target(0x1000, 0x20), 0x1027);
        assert_eq!(relative.target(0x1000, -0x20), 0xFE7);
        assert_eq!(relative.target(u64::MAX, 0x20), 0x26);
        for text in ["0x3", "0x3/", "0x3/0x7/0x9", ""] {
            assert_eq!(Relative::parse(text), None, "{text}");
        }
    }
}
