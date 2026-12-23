//! The archives of the first generation, BND3 and the BHF3 half of a BHD/BDT pair, as Dark Souls Remastered reads them
//! (140D9D8E0, 140D9F1F0). Called by the readers for the newer ones, which know the games apart.

use crate::checker::file_name;
use crate::formats::binder4::{self, Entry, Names};
use crate::{GameFile, GameReadReport, ReadError};

pub(super) fn check_archive(name: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
    // 140D9D971: -2
    if file.len() < 0x20 || !file.starts_with(b"BND3") {
        report.fatal("BND-Magic", 0, "This is not a BND3 archive. The game refuses it.");
        return Ok(());
    }
    let Some(entries) = check(file, report)? else { return Ok(()) };
    for entry in &entries {
        binder4::check_data(file, entry, report);
        binder4::check_not_compressed(entry, report);
    }
    binder4::check_ids(name, &entries, report);
    Ok(())
}

pub(super) fn check_header(file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
    if file.len() < 0x20 || !file.starts_with(b"BHF3") {
        report.fatal("BHD-Magic", 0, "This is not a BHF3 archive header. The game refuses it.");
        return Ok(());
    }
    if let Some(entries) = check(file, report)? {
        binder4::check_ranges(&entries, 0x10, report);
    }
    Ok(())
}

/// Checks what both kinds share, and gives the entries, or `None` when they can't be read.
fn check(file: GameFile, report: &mut GameReadReport) -> Result<Option<Vec<Entry>>, ReadError> {
    // 140D9D9B5: -14
    if file.u8(0xD)? != 0 || file.u8(0xE)? != 0 {
        report.fatal(
            "BND-Endian",
            0xD,
            "The archive is written in the byte order of console files. The game refuses to open it.",
        );
        return Ok(None);
    }

    let count = i64::from(file.u32(0x10)?);
    let format = file.u8(0xC)?;
    let [ids, has_names, long_offsets, sizes] = [0x40, 0x30, 8, 4].map(|bits| format & bits != 0);
    // 140DA5740: the format byte alone decides how long an entry is and where its fields are
    let id_at = if long_offsets { 0x10 } else { 0xC };
    let name_at = id_at + if ids { 4 } else { 0 };
    let stride = name_at + if has_names { 4 } else { 0 } + if sizes { 4 } else { 0 };
    if count == 0 {
        return Ok(Some(Vec::new()));
    }
    if !file.has(0x20, count * stride) {
        report.fatal(
            "BND-Entries",
            0x10,
            format!("The archive says it holds {count} files, but their entries do not fit in it."),
        );
        return Ok(None);
    }
    // 140D9E090: -5
    if !ids {
        report.wrong(
            "BND-Format",
            0xC,
            "The archive has no file IDs. The game picks most files inside models and animation archives by ID, so it finds \
             none.",
        );
    }
    if !has_names {
        report.notice(
            "BND-Format",
            0xC,
            "The archive has no file names. Where the game looks its files up by name, it finds none.",
        );
    }

    let mut names = Names::new(file, false);
    let mut entries = Vec::with_capacity(count as usize);
    for index in 0..count {
        let entry = 0x20 + index * stride;
        let name = if has_names { names.read(entry + name_at, index, report)? } else { None };
        entries.push(Entry {
            offset: entry,
            flags: file.u8(entry)?,
            size: file.u32(entry + 4)?.into(),
            data: if long_offsets { file.i64(entry + 8)? } else { file.u32(entry + 8)?.into() },
            id: if ids { Some(file.u32(entry + id_at)?) } else { None },
            name,
        });
    }
    Ok(Some(entries))
}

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
