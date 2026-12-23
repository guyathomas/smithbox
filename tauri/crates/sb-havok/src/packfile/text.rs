//! Packfile strings are bytes: ASCII mostly, Shift JIS in some (DeS scene and node names). They decode as Shift JIS
//! where that gives the same bytes back, else as Latin-1, so every string writes back as it was read.

use sb_io::encoding::{decode_shift_jis, encode_shift_jis};

/// The characters above 0xFF that .NET's Latin-1 writes as a similar one ('Ā' as 'A'): little-endian code unit, then
/// the byte, sorted. Written by tauri/parity (HavokFixtures).
static LATIN1_BEST_FIT: &[u8] = include_bytes!("latin1_best_fit.bin");

pub(super) fn decode(bytes: &[u8]) -> String {
    if !bytes.is_ascii() {
        let text = decode_shift_jis(bytes);
        if encode_shift_jis(&text) != bytes {
            return bytes.iter().map(|&b| char::from(b)).collect();
        }
        return text;
    }
    bytes.iter().map(|&b| char::from(b)).collect()
}

pub(super) fn encode(text: &str) -> Vec<u8> {
    if text.is_ascii() {
        return text.as_bytes().to_vec();
    }
    let bytes = encode_shift_jis(text);
    if decode_shift_jis(&bytes) == text {
        return bytes;
    }
    text.encode_utf16().map(encode_latin1).collect()
}

fn encode_latin1(unit: u16) -> u8 {
    if let Ok(byte) = u8::try_from(unit) {
        return byte;
    }
    let (entries, _) = LATIN1_BEST_FIT.as_chunks::<3>();
    let found = entries.binary_search_by_key(&unit, |e| u16::from_le_bytes([e[0], e[1]]));
    found.map_or(b'?', |i| entries[i][2])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compares with a fixture written by the C# library (tauri/parity, HavokFixtures).
    #[test]
    fn text_matches_csharp() {
        let json: serde_json::Value = serde_json::from_slice(include_bytes!("../../tests/fixtures/text.json")).unwrap();
        let entries = |key: &str| -> Vec<(String, Vec<u8>)> {
            let entry = |e: &serde_json::Value| {
                let bytes = e["Bytes"].as_array().unwrap().iter().map(|b| b.as_u64().unwrap() as u8);
                (e["Text"].as_str().unwrap().to_owned(), bytes.collect())
            };
            json[key].as_array().unwrap().iter().map(entry).collect()
        };
        for (text, bytes) in entries("Encode") {
            assert_eq!(encode(&text), bytes, "{text}");
        }
        for (text, bytes) in entries("Decode") {
            assert_eq!(decode(&bytes), text, "{bytes:02X?}");
        }

        // Every one and two bytes and every character, with a digest for each first byte
        let expected = |key: &str, i: u8| json[key][usize::from(i)].as_str().unwrap().to_owned();
        for first in 0..=255 {
            let mut decoded = Vec::new();
            let mut encoded = Vec::new();
            for second in 0..=255 {
                let text = decode(&[first, second]) + &decode(&[0x82, 0xA0, first]) + "\n";
                decoded.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
                if let Some(character) = char::from_u32(u32::from_be_bytes([0, 0, first, second])) {
                    encoded.extend(encode(&character.to_string()));
                    encoded.extend(encode(&format!("{character}a")));
                    encoded.push(b'\n');
                }
            }
            assert_eq!(digest(&decoded), expected("DecodeAll", first), "bytes that start with {first:02X}");
            assert_eq!(digest(&encoded), expected("EncodeAll", first), "characters from U+{first:02X}00");
        }
    }

    fn digest(data: &[u8]) -> String {
        let hash =
            data.iter().fold(0xCBF29CE484222325u64, |hash, &b| (hash ^ u64::from(b)).wrapping_mul(0x100000001B3));
        format!("{:08X}", (hash ^ (hash >> 32)) as u32)
    }
}
