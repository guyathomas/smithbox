//! MapPieceRename. File names can change size. References inside a file may not.
use sb_containers::{is_dcx, read_file_with, unwrap_dcx, write_file, BinderFile, Bnd3, Bnd4, DcxType, ReadOptions};
use sb_contract::Result;

fn replace(text: &str, old: &str, new: &str) -> String {
    debug_assert!(old.is_ascii() && !old.is_empty());
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut start = 0;
    for (at, _) in lower.match_indices(&old.to_ascii_lowercase()) {
        out.push_str(&text[start..at]);
        out.push_str(new);
        start = at + old.len()
    }
    out.push_str(&text[start..]);
    out
}

fn ascii(data: &[u8], at: usize, width: usize) -> Option<u8> {
    if width == 2 && data.get(at + 1) != Some(&0) {
        return None;
    }
    data.get(at).copied().filter(u8::is_ascii)
}

/// Overwrite equal-width ASCII or UTF-16LE references, preserving each character's case.
/// DCX files inside a binder remain byte-identical.
pub fn replace_stem(data: &mut [u8], old: &str, new: &str, whole_word: bool) {
    if old.is_empty() || old.len() != new.len() || !old.is_ascii() || !new.is_ascii() || is_dcx(data) {
        return;
    }
    for width in [2, 1] {
        let size = old.len() * width;
        let mut at = 0;
        while at + size <= data.len() {
            if !data[at].eq_ignore_ascii_case(&old.as_bytes()[0])
                || !old
                    .bytes()
                    .enumerate()
                    .all(|(i, b)| ascii(data, at + width * i, width).is_some_and(|c| c.eq_ignore_ascii_case(&b)))
            {
                at += 1;
                continue;
            }
            let letter = |pos| ascii(data, pos, width).is_some_and(|c| c.is_ascii_alphanumeric());
            if whole_word && ((at >= width && letter(at - width)) || letter(at + size)) {
                at += 1;
                continue;
            }
            for (i, b) in new.bytes().enumerate() {
                let target = &mut data[at + width * i];
                *target = if target.is_ascii_uppercase() { b.to_ascii_uppercase() } else { b.to_ascii_lowercase() };
            }
            at += size
        }
    }
}

pub fn rename(data: &[u8], old: &str, new: &str, from: &str, to: &str, options: &ReadOptions) -> Result<Vec<u8>> {
    if old.is_empty() || from.is_empty() || !old.is_ascii() || !from.is_ascii() {
        return Err(sb_contract::AppError::invalid("Invalid map piece stem"));
    }
    let patch = |files: &mut [BinderFile]| {
        for file in files {
            if let Some(path) = &mut file.name {
                *path = replace(&replace(path, old, new), from, to);
            }
            replace_stem(&mut file.bytes, old, new, true)
        }
    };
    let (raw, compression) = unwrap_dcx(data, options)?;
    match raw.get(..4) {
        Some(b"BND3") => {
            let mut binder = read_file_with::<Bnd3>(&raw, options)?.0;
            patch(&mut binder.files);
            Ok(write_file(&binder, compression)?)
        }
        Some(b"BND4") => {
            let mut binder = read_file_with::<Bnd4>(&raw, options)?.0;
            patch(&mut binder.files);
            Ok(write_file(&binder, compression)?)
        }
        _ => {
            let mut bytes = raw.into_owned();
            replace_stem(&mut bytes, old, new, true);
            if compression == DcxType::None {
                Ok(bytes)
            } else {
                Ok(sb_containers::compress(&bytes, compression)?)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replaces_both_encodings_in_unaligned_payloads() {
        let mut data = b"m0100.M0100 m01000 xm0100_m0100/".to_vec();
        data.extend("M0100_m0100A".encode_utf16().flat_map(u16::to_le_bytes));
        replace_stem(&mut data, "m0100", "m2299", true);
        let mut expected = b"m2299.M2299 m01000 xm0100_m2299/".to_vec();
        expected.extend("M2299_m0100A".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(data, expected);
        replace_stem(&mut data, "m2299", "longer", false);
        assert_eq!(data, expected);
    }
}

#[test]
fn rename_matches_csharp_file_bytes() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/transfer");
    for case in ["loose", "bnd3", "bnd4"] {
        let data = std::fs::read(base.join(format!("{case}.before"))).unwrap();
        let expected = std::fs::read(base.join(format!("{case}.after"))).unwrap();
        assert_eq!(
            rename(
                &data,
                "m10_00_00_00_000007",
                "m12_00_00_00_000123",
                "m10_00_00_00",
                "m12_00_00_00",
                &ReadOptions::default()
            )
            .unwrap(),
            expected,
            "{case}"
        );
    }
}
