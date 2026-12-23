//! The text encodings the games use, matching the .NET encodings SoulsFormats reads and writes them with.
//!
//! Shift JIS is .NET's code page 932, not the web's: undefined sequences decode to '・', bytes such as 0xA0 and the
//! user-defined area map to private use characters, and characters it doesn't have are written as a similar one where
//! there is one ('à' as 'a'). The table comes from .NET itself (tauri/parity, IoFixtures).

/// Little-endian u16s: the characters of the 0x100 single bytes, those of the byte pairs from 0x8000, then the bytes
/// of every UTF-16 unit (the first byte in the high half, zero for single bytes).
static SHIFT_JIS: &[u8; (0x100 + 0x8000 + 0x10000) * 2] = include_bytes!("shift_jis.bin");

/// Little-endian u32 pairs in order: each character .NET changes, and its lowercase.
static LOWERCASE: &[u8] = include_bytes!("lowercase.bin");

const PAIRS: usize = 0x100;
const ENCODED: usize = PAIRS + 0x8000;

fn shift_jis_entry(index: usize) -> u16 {
    u16::from_le_bytes([SHIFT_JIS[index * 2], SHIFT_JIS[index * 2 + 1]])
}

fn is_lead_byte(b: u8) -> bool {
    matches!(b, 0x81..=0x9F | 0xE0..=0xFC)
}

/// Bytes above 0x7F decode to '?'.
pub fn decode_ascii(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| if b.is_ascii() { b as char } else { '?' }).collect()
}

/// Every UTF-16 unit outside ASCII is written as '?'.
pub fn encode_ascii(text: &str) -> Vec<u8> {
    text.encode_utf16().map(|u| if u < 0x80 { u as u8 } else { b'?' }).collect()
}

pub fn decode_shift_jis(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len());
    let mut bytes = bytes.iter().copied();
    while let Some(first) = bytes.next() {
        let second = if is_lead_byte(first) { bytes.next() } else { None };
        units.push(match second {
            Some(second) => shift_jis_entry(PAIRS + usize::from(u16::from_be_bytes([first, second])) - 0x8000),
            None => shift_jis_entry(first.into()),
        });
    }
    String::from_utf16_lossy(&units)
}

pub fn encode_shift_jis(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for unit in text.encode_utf16() {
        let [first, second] = shift_jis_entry(ENCODED + usize::from(unit)).to_be_bytes();
        if first != 0 {
            out.push(first);
        }
        out.push(second);
    }
    out
}

/// Unpaired surrogates decode to U+FFFD, as does a trailing odd byte.
pub fn decode_utf16(bytes: &[u8], big_endian: bool) -> String {
    let (pairs, odd) = bytes.as_chunks();
    let units: Vec<u16> =
        pairs.iter().map(|&p| if big_endian { u16::from_be_bytes(p) } else { u16::from_le_bytes(p) }).collect();
    let mut text = String::from_utf16_lossy(&units);
    if !odd.is_empty() {
        text.push('\u{FFFD}');
    }
    text
}

pub fn encode_utf16(text: &str, big_endian: bool) -> Vec<u8> {
    text.encode_utf16().flat_map(|u| if big_endian { u.to_be_bytes() } else { u.to_le_bytes() }).collect()
}

/// .NET's `ToLowerInvariant`, which archive path hashes depend on. Rust's own lowercasing follows newer versions of
/// Unicode with every release, and lowers 'İ' to two characters.
pub fn to_lower_invariant(text: &str) -> String {
    text.chars().map(char_to_lower_invariant).collect()
}

fn char_to_lower_invariant(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    let (pairs, _) = LOWERCASE.as_chunks::<8>();
    let entry = |pair: &[u8; 8]| u64::from_le_bytes(*pair);
    // The first character is in the low half of an entry
    match pairs.binary_search_by_key(&u32::from(c), |pair| entry(pair) as u32) {
        Ok(index) => char::from_u32((entry(&pairs[index]) >> 32) as u32).unwrap_or(c),
        Err(_) => c,
    }
}
