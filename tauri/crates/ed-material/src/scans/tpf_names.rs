//! Only the names of the textures in a TPF, without their data (`TpfTextureNames.cs`).

use sb_containers::{Bxf3Reader, Bxf4Reader};
use sb_io::Reader;

use crate::containers::{Containers, Wanted};

/// The TPFs in containers.
pub const TPFS: Wanted = Wanted { is_one: is_tpf, extension: ".tpf" };

const PC: u8 = 0;
const XBOX_360: u8 = 1;
const PS3: u8 = 2;
const PS4: u8 = 4;
const XBOX_ONE: u8 = 5;
const PS5: u8 = 8;
const SWITCH_2: u8 = 0xA;

fn is_tpf(data: &[u8]) -> bool {
    data.len() >= 0x10 && data.starts_with(b"TPF\0")
}

/// `None` when the file is damaged. The table has 20 bytes for a texture on a PC and more on a console, and floats after an
/// entry that says so.
pub fn texture_names(data: &[u8]) -> Option<Vec<String>> {
    if !is_tpf(data) {
        return None;
    }
    let (platform, flag, encoding) = (data[0xC], data[0xD], data[0xE]);
    let mut br = Reader::new(matches!(platform, XBOX_360 | PS3), data);
    let mut number = |offset| br.get_i32(offset).ok().map(i64::from);
    let count = number(8)?;
    if !(0..=100_000).contains(&count) {
        return None;
    }
    let mut offsets = Vec::new();
    let mut at = 0x10;
    for _ in 0..count {
        // The offset and size of the data, the format, the type, the number of mipmaps and the flags
        at += 12;
        if platform != PC {
            // Width and height, and what each console adds
            at += 4 + match platform {
                XBOX_360 => 4,
                PS3 if flag != 0 => 8,
                PS3 => 4,
                PS4 | XBOX_ONE | PS5 => 8,
                SWITCH_2 => 12,
                _ => 0,
            };
        }
        offsets.push(number(at).filter(|offset| *offset > 0 && *offset < data.len() as i64)?);
        let has_floats = number(at + 4)? == 1;
        at += 8;
        if matches!(platform, PS4 | XBOX_ONE | PS5 | SWITCH_2) {
            at += 4;
        }
        if has_floats {
            at += 8 + number(at + 4).filter(|length| *length >= 0)?;
        }
    }
    let name = |offset: i64| if encoding == 1 { br.get_utf16(offset) } else { br.get_shift_jis(offset) };
    offsets.into_iter().map(name).collect::<Result<_, _>>().ok()
}

/// The names of the files that a `.tpfbhd` lists, which are those of the textures in them in every game. Its large
/// `.tpfbdt` isn't needed. `None` for anything else.
pub fn packed_names(header: &[u8], containers: &Containers) -> Option<Vec<String>> {
    let files = match header.get(..4)? {
        b"BHF3" => {
            // The reader looks at the header of the data file first
            let mut data = vec![0; 0x10];
            data[..4].copy_from_slice(b"BDF3");
            Bxf3Reader::new(header, data, &containers.options).ok()?.files.clone()
        }
        magic if magic.starts_with(b"BHF") => {
            let mut data = vec![0; 0x30];
            data[..4].copy_from_slice(b"BDF4");
            data[0x10] = 0x30;
            Bxf4Reader::new(header, data, &containers.options).ok()?.files.clone()
        }
        _ => return None,
    };
    Some(files.into_iter().map(|file| file.name.unwrap_or_default()).collect())
}
