//! Only the material table of a FLVER, without the meshes that a full read builds (`FlverMaterialNames.cs`). FLVER0 and
//! FLVER2 are the same in what is needed: a header of 0x80 bytes, dummies of 0x40 bytes right after it, and then materials of
//! 0x20 bytes that begin with the offsets of the name and the path.

use sb_io::Reader;

use crate::containers::Wanted;

/// The FLVERs in containers.
pub const FLVERS: Wanted = Wanted { is_one: is_flver, extension: ".flver" };

const HEADER: i64 = 0x80;
const DUMMY: i64 = 0x40;
const MATERIAL: i64 = 0x20;

fn is_flver(data: &[u8]) -> bool {
    data.len() as i64 >= HEADER && data.starts_with(b"FLVER")
}

/// The path of each material in a FLVER. `None` when the file is damaged.
pub fn material_paths(data: &[u8]) -> Option<Vec<String>> {
    if !is_flver(data) {
        return None;
    }
    let length = data.len() as i64;
    let mut br = Reader::new(data[6] == b'B', data);
    let mut number = |offset| br.get_i32(offset).ok().map(i64::from);
    let (dummies, materials) = (number(0x14)?, number(0x18)?);
    if dummies < 0 || !(0..=4096).contains(&materials) {
        return None;
    }
    let is_unicode = data[0x49] != 0;
    let start = HEADER + dummies * DUMMY;
    let mut paths = Vec::with_capacity(materials as usize);
    for index in 0..materials {
        let at = start + index * MATERIAL;
        if at + MATERIAL > length {
            return None;
        }
        let offset = i64::from(br.get_i32(at + 4).ok()?);
        paths.push(match offset {
            offset if offset <= 0 || offset >= length => String::new(),
            offset if is_unicode => br.get_utf16(offset).ok()?,
            offset => br.get_shift_jis(offset).ok()?,
        });
    }
    Some(paths)
}
