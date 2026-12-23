use crate::checker::file_name;
use crate::{GameFile, ReadError};

/// A file in an anibnd.
#[derive(Debug, Clone)]
pub(crate) struct AnibndFile {
    pub id: i32,
    pub data: i64,
    pub size: i64,
    pub path: String,
}

impl AnibndFile {
    /// More bytes of names than an archive has. In a damaged one every entry can name the same long text.
    const MOST_NAMES: usize = 1 << 26;

    /// The name without its folder.
    pub fn name(&self) -> &str {
        file_name(&self.path)
    }

    /// BND4 with the fields the newer games' own anibnds have, or any BND3. Others are not for the anibnd readers.
    pub fn handles(name: &str, file: GameFile) -> Result<bool, ReadError> {
        if !name.to_ascii_lowercase().contains(".anibnd") || file.len() < 0x20 {
            return Ok(false);
        }
        let is_bnd4 = file.starts_with(b"BND4") && file.len() >= 0x40;
        Ok(file.starts_with(b"BND3") || is_bnd4 && file.u8(0x31)? == 0x74 && file.i64(0x20)? == 0x24)
    }

    /// The files, as far as they can be read. The binder's own reader reports the rest.
    pub fn read(file: GameFile) -> Result<Vec<Self>, ReadError> {
        let is_bnd4 = file.starts_with(b"BND4");
        let (entries, count, stride) = if is_bnd4 {
            (0x40, i64::from(file.u32(0xC)?), 0x24)
        } else {
            let format = file.u8(0xC)?;
            // Every one of the game's own has names and IDs, and 32-bit offsets
            if !matches!(format & 0x78, 0x70 | 0x50 | 0x60) || file.u8(0xD)? != 0 {
                return Ok(Vec::new());
            }
            (0x20, file.u32(0x10)?.into(), if format & 4 != 0 { 0x18 } else { 0x14 })
        };
        if !file.has(entries, count * stride) {
            return Ok(Vec::new());
        }

        let mut names = 0;
        let mut files = Vec::with_capacity(count as usize);
        for index in 0..count {
            let entry = entries + index * stride;
            let found = if is_bnd4 {
                let name = i64::from(file.u32(entry + 0x20)?);
                Self {
                    id: file.i32(entry + 0x1C)?,
                    data: file.u32(entry + 0x18)?.into(),
                    size: file.i64(entry + 0x10)?,
                    path: if file.has(name, 2) { file.utf16(name)? } else { format!("File {index}") },
                }
            } else {
                let name = i64::from(file.u32(entry + 0x10)?);
                Self {
                    id: file.i32(entry + 0xC)?,
                    data: file.u32(entry + 8)?.into(),
                    size: file.u32(entry + 4)?.into(),
                    path: if file.has(name, 1) { file.ascii(name)? } else { format!("File {index}") },
                }
            };
            names += found.path.len();
            if names > Self::MOST_NAMES {
                return Err(ReadError::Failed("The archive's entries all have the same long name.".to_owned()));
            }
            files.push(found);
        }
        Ok(files)
    }
}
