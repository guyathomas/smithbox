/// FromSoftware's basic filename hashing algorithm, used in the hash tables of BND4 and BXF4.
pub fn from_path_hash(path: &str) -> u32 {
    // Only A to Z are lowered, as the games do; an accented or full-width capital keeps its own value
    normalized_units(path).fold(0u32, |hash, unit| {
        let unit = if (0x41..=0x5A).contains(&unit) { unit + 32 } else { unit };
        hash.wrapping_mul(37).wrapping_add(unit.into())
    })
}

/// The UTF-16 units of a path with forward slashes, starting with one.
pub(crate) fn normalized_units(path: &str) -> impl Iterator<Item = u16> + '_ {
    let slash = if path.starts_with(['/', '\\']) { None } else { Some(u16::from(b'/')) };
    slash.into_iter().chain(path.encode_utf16().map(|unit| if unit == 0x5C { 0x2F } else { unit }))
}
