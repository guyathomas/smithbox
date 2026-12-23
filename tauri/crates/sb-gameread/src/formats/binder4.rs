//! The archives BND4 and BHF4, the header of a BHD/BDT pair, as DLBinder4 reads them (141ECCBE0). Always little endian,
//! whatever the header says.

use std::borrow::Cow;

use crate::checker::{file_name, without_end};
use crate::formats::binder3;
use crate::havok::cutscene;
use crate::havok::navmesh::is_binder_id;
use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, GameReadSeverity, ReadError};

/// Archives the game searches by ID, halving the list each time (141ECD2D0). The other loaders walk through all files.
const SEARCHED_BY_ID: [&str; 5] = [".anibnd", ".behbnd", ".mapbnd", ".geombnd", ".nvmhktbnd"];

/// A file in an archive of either generation.
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    /// Where the entry is, for messages
    pub offset: i64,
    pub flags: u8,
    pub size: i64,
    /// Where the data is, in this file or in the BDT beside it
    pub data: i64,
    pub id: Option<u32>,
    /// With its folder
    pub name: Option<String>,
}

impl Entry {
    /// The file's name without its folder, for messages.
    pub fn label(&self) -> Cow<'_, str> {
        match (&self.name, self.id) {
            (Some(name), _) => file_name(name).into(),
            (None, Some(id)) => format!("File {id}").into(),
            (None, None) => "File ".into(),
        }
    }

    /// The name, or nothing when it has none.
    fn path(&self) -> &str {
        self.name.as_deref().unwrap_or_default()
    }

    pub fn has_end(&self, end: &str) -> bool {
        has_end(self.path(), end)
    }
}

fn has_end(name: &str, end: &str) -> bool {
    without_end(name, end).is_some()
}

/// Reads the names of an archive's files.
pub(super) struct Names<'a> {
    file: GameFile<'a>,
    is_unicode: bool,
    length: usize,
}

impl<'a> Names<'a> {
    /// More bytes than an archive has. In a damaged one every entry can name the same long text.
    const MOST: usize = 1 << 26;

    pub fn new(file: GameFile<'a>, is_unicode: bool) -> Self {
        Self { file, is_unicode, length: 0 }
    }

    /// The name to which the offset at `field` leads. `index` is the number of the file.
    pub fn read(&mut self, field: i64, index: i64, report: &mut GameReadReport) -> Result<Option<String>, ReadError> {
        let at = i64::from(self.file.u32(field)?);
        if at == 0 {
            report.wrong(
                "BND-Format",
                field,
                format!("File {index} has no name. The game would read the archive header as its name."),
            );
            return Ok(None);
        }
        let name = if self.is_unicode { self.file.utf16(at)? } else { self.file.ascii(at)? };
        self.length += name.len();
        if self.length > Self::MOST {
            return Err(ReadError::Failed("The archive's entries all have the same long name.".to_owned()));
        }
        Ok(Some(name))
    }
}

/// Which fields an entry has, and where. Only the format byte decides that (141F34D70).
struct Layout {
    ids: bool,
    names: bool,
    long_offsets: bool,
    data_at: i64,
    id_at: i64,
    name_at: i64,
    size: i64,
}

impl Layout {
    fn new(format: u8) -> Self {
        let [ids, names, long_offsets, sizes] = [0x40, 0x30, 8, 4].map(|bits| format & bits != 0);
        let data_at = if sizes { 0x18 } else { 0x10 };
        let id_at = data_at + if long_offsets { 8 } else { 4 };
        let name_at = id_at + if ids { 4 } else { 0 };
        let size = name_at + if names { 4 } else { 0 };
        Self { ids, names, long_offsets, data_at, id_at, name_at, size }
    }
}

/// Checks what both kinds share, and gives the entries, or `None` when they can't be read.
fn check(file: GameFile, report: &mut GameReadReport, names_looked_up: bool) -> Result<Option<Vec<Entry>>, ReadError> {
    // 141ECCCAE
    if file.u8(4)? != 0 || file.u8(5)? != 0 {
        report.fatal(
            "BND-Closed",
            4,
            "Bytes 4 and 5 of the archive header must be 0. The game refuses to open this archive.",
        );
        return Ok(None);
    }

    let (count, stride) = (i64::from(file.u32(0xC)?), file.i64(0x20)?);
    let format = file.u8(0x31)?;
    let layout = Layout::new(format);
    let need = layout.size;
    if count == 0 {
        return Ok(Some(Vec::new()));
    }
    if stride < need {
        report.fatal(
            "BND-EntrySize",
            0x20,
            format!(
                "The archive says each file entry takes 0x{stride:X} bytes, but its format (0x{format:02X}) needs \
                 0x{need:X}. The game would read parts of other entries."
            ),
        );
        return Ok(None);
    }
    if stride != need {
        report.notice(
            "BND-EntrySize",
            0x20,
            format!(
                "Each file entry takes 0x{stride:X} bytes, more than the 0x{need:X} its format needs. The game skips the \
                 rest."
            ),
        );
    }
    // 141ED0280: entries are always at 0x40
    if !file.has(0x40, count.wrapping_mul(stride)) {
        report.fatal(
            "BND-Entries",
            0xC,
            format!("The archive says it holds {count} files, but their entries do not fit in it."),
        );
        return Ok(None);
    }
    let header_size = file.i64(0x10)?;
    if header_size != 0x40 {
        report.notice(
            "BND-HeaderSize",
            0x10,
            format!(
                "The header size is 0x{header_size:X}. The game ignores this and always reads the entries from 0x40."
            ),
        );
    }
    let is_unicode = file.u8(0x30)? != 0;
    check_format(&layout, is_unicode, report);
    if file.u8(9)? != 0 {
        report.fatal(
            "BND-Endian",
            9,
            "The archive is written in big-endian order (console files). The game reads every archive as little endian, so \
             all values are garbage.",
        );
    }

    if i32::try_from(count).is_err() {
        return Err(ReadError::Failed(format!("{count} files are too many for a list.")));
    }
    let mut names = Names::new(file, is_unicode);
    let mut entries = Vec::new();
    for index in 0..count {
        let entry = 0x40_i64.wrapping_add(index.wrapping_mul(stride));
        entries.push(read_entry(file, entry, index, &layout, &mut names, report)?);
    }
    check_hashes(file, &entries, names_looked_up, report)?;
    Ok(Some(entries))
}

fn check_format(layout: &Layout, is_unicode: bool, report: &mut GameReadReport) {
    if report.game.binder_names {
        // DS2 140912290 takes names of either kind
        if !layout.names {
            report.wrong(
                "BND-Format",
                0x31,
                "The archive has no file names. The game picks the files in it by name, so it finds none.",
            );
        }
        return;
    }
    // 141ECD2D0 returns -5
    if !layout.ids {
        report.wrong(
            "BND-Format",
            0x31,
            "The archive has no file IDs. The game picks most files inside models and animation archives by ID, so it finds \
             none.",
        );
    }
    // 141ED05C0 gives no name. As in the game's own aipbnd files
    if !layout.names || !is_unicode {
        report.notice(
            "BND-Format",
            0x30,
            "The archive has no Unicode file names. Where the game looks its files up by name, it finds none.",
        );
    }
}

fn read_entry(
    file: GameFile,
    entry: i64,
    index: i64,
    layout: &Layout,
    names: &mut Names,
    report: &mut GameReadReport,
) -> Result<Entry, ReadError> {
    let field = |at: i64| entry.wrapping_add(at);
    let name = if layout.names { names.read(field(layout.name_at), index, report)? } else { None };
    let data = field(layout.data_at);
    Ok(Entry {
        offset: entry,
        flags: file.u8(entry)?,
        size: file.i64(field(8))?,
        data: if layout.long_offsets { file.i64(data)? } else { file.u32(data)?.into() },
        id: if layout.ids { Some(file.u32(field(layout.id_at))?) } else { None },
        name,
    })
}

/// 141ECB2C0: only A to Z are lowered.
fn hash(name: &str) -> u32 {
    let start = if name.starts_with(['/', '\\']) { 0 } else { u32::from(b'/') };
    name.encode_utf16().fold(start, |hash, unit| {
        let unit = match unit {
            0x41..=0x5A => unit + 0x20,
            0x5C => 0x2F,
            _ => unit,
        };
        hash.wrapping_mul(37).wrapping_add(unit.into())
    })
}

/// The table by which the game finds files by name, if the archive has one.
fn check_hashes(
    file: GameFile,
    entries: &[Entry],
    names_looked_up: bool,
    report: &mut GameReadReport,
) -> Result<(), ReadError> {
    // 141ECCCC4
    if file.u8(0x32)? & 4 == 0 {
        return Ok(());
    }
    let count = entries.len() as i64;
    let table = file.i64(0x38)?;
    let slots = if table >= 0x40 && file.has(table, 0x10) { file.i64(table)? } else { 0 };
    // Read as soon as the archive is opened, whether or not a name is ever looked up (141ECCDAA)
    if slots < 0x40 || !file.has(slots, count * 8) {
        report.fatal(
            "BND-HashTable",
            0x38,
            "The archive says it has a name lookup table, but it points at the wrong place. The game reads it when it opens \
             the archive.",
        );
        return Ok(());
    }
    let (buckets, bucket_count) = (table + i64::from(file.u8(table + 0xC)?), i64::from(file.u32(table + 8)?));
    if bucket_count == 0 || !file.has(buckets, bucket_count * 8) {
        report.fatal(
            "BND-HashTable",
            table + 8,
            format!(
                "The name lookup table has {bucket_count} groups, which the game cannot use. Looking up a file by name \
                 would crash."
            ),
        );
        return Ok(());
    }

    // 141ECE250, 141ECE770. Only archives the game opens as a folder are searched by name
    let severity = if names_looked_up { GameReadSeverity::Wrong } else { GameReadSeverity::Notice };
    for (index, entry) in entries.iter().enumerate() {
        let Some(name) = &entry.name else { continue };
        let hash = hash(name);
        let bucket = buckets + i64::from(hash) % bucket_count * 8;
        let (in_bucket, first) = (i64::from(file.u32(bucket)?), i64::from(file.u32(bucket + 4)?));
        if first + in_bucket > count {
            report.fatal(
                "BND-HashTable",
                bucket,
                "A group in the name lookup table points past its end. The game would read outside the table.",
            );
            return Ok(());
        }
        let bucket = file.span(slots + first * 8, in_bucket * 8)?;
        let slot = ((index as u64) << 32 | u64::from(hash)).to_le_bytes();
        if !bucket.as_chunks::<8>().0.contains(&slot) {
            report.add(
                "BND-HashName",
                severity,
                entry.offset,
                format!(
                    "{name} is not in the name lookup table under the number the game works out for it. Looking it up by \
                     name fails."
                ),
            );
        }
    }
    Ok(())
}

/// An archive with its header, entries and data in one file.
pub(crate) struct Bnd4GameReader;

impl GameFileReader for Bnd4GameReader {
    fn name(&self) -> &'static str {
        "Bnd4GameReader"
    }

    fn handles(&self, name: &str, file: GameFile) -> Result<bool, ReadError> {
        let is_archive = file.starts_with(b"BND4") || file.starts_with(b"BND3");
        Ok(is_archive && !has_end(name, "tpfbhd") || has_end(name, "bnd"))
    }

    fn check(&self, name: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        if report.game.first_generation {
            return binder3::check_archive(name, file, report);
        }
        // 141ECCC79: -2
        if file.len() < 0x40 || !file.starts_with(b"BND4") {
            report.fatal("BND-Magic", 0, "This is not a BND4 archive. The game refuses it.");
            return Ok(());
        }
        let Some(entries) = check(file, report, false)? else { return Ok(()) };

        if report.game.binder_names {
            // DS2 14092B610 does not look at the flag for no data, and 140AF780C unpacks compressed files
            for entry in &entries {
                check_data(file, entry, report);
            }
            check_model_name(name, &entries, report);
            return Ok(());
        }
        for entry in &entries {
            // 141ED0170 returns null
            if entry.flags & 0x40 == 0 {
                report.fatal(
                    "BND-NoData",
                    entry.offset,
                    format!(
                        "{} is marked as having no data (flags 0x{:02X}), so the game gets nothing when it opens it.",
                        entry.label(),
                        entry.flags
                    ),
                );
            } else {
                check_data(file, entry, report);
            }
            // 141ED0420
            check_not_compressed(entry, report);
        }
        check_ids(name, &entries, report);
        if report.game.cutscenes.is_some() && (has_end(name, ".cutscenebnd") || has_end(name, ".remobnd")) {
            cutscene::check_archive(name, file, &entries, report)?;
        }
        Ok(())
    }
}

pub(super) fn check_data(file: GameFile, entry: &Entry, report: &mut GameReadReport) {
    if !file.has(entry.data, entry.size) {
        report.fatal(
            "BND-Data",
            entry.offset,
            format!("{} (0x{:X} bytes at 0x{:X}) is outside the archive.", entry.label(), entry.size, entry.data),
        );
    }
}

/// The loaders take the stored bytes as they are.
pub(super) fn check_not_compressed(entry: &Entry, report: &mut GameReadReport) {
    if entry.flags & 0x80 != 0 {
        report.wrong(
            "BND-Compressed",
            entry.offset,
            format!(
                "{} is compressed inside the archive. The game passes it on without unpacking it, so it cannot be read.",
                entry.label()
            ),
        );
    }
}

/// DS2 1402FB1F0: asks for the archive's own name with .flv, whatever the case (140C2F418), and gives up without it.
fn check_model_name(name: &str, entries: &[Entry], report: &mut GameReadReport) {
    let Some(name) = without_end(name, ".bnd") else { return };
    let own = format!("{}.flv", file_name(name));
    let mut models = entries.iter().filter(|entry| entry.has_end(".flv")).peekable();
    let Some(&first) = models.peek() else { return };
    if !models.any(|model| own.eq_ignore_ascii_case(model.path())) {
        report.wrong(
            "BND-ModelName",
            first.offset,
            format!(
                "The archive holds {}, but the game looks for {own}, named after the archive. The model will be missing in \
                 game.",
                first.label()
            ),
        );
    }
}

/// The IDs by which the game picks files, for the kinds of archives where that is known.
pub(super) fn check_ids(name: &str, entries: &[Entry], report: &mut GameReadReport) {
    if SEARCHED_BY_ID.iter().any(|end| has_end(name, end)) {
        for pair in entries.windows(2) {
            let (Some(before), Some(id)) = (pair[0].id, pair[1].id) else { continue };
            if id < before {
                report.wrong(
                    "BND-IdOrder",
                    pair[1].offset,
                    format!(
                        "File ID {id} comes after {before}. The game searches this archive as if the IDs were in rising \
                         order, so it can miss files."
                    ),
                );
            }
        }
    }

    if has_end(name, ".nvmhktbnd") && report.game.nav.as_ref().is_some_and(|nav| nav.binder_ids) {
        for entry in entries {
            let Some(id) = entry.id.filter(|id| !is_binder_id(*id)) else { continue };
            report.wrong(
                "BND-FileId",
                entry.offset,
                format!(
                    "{} has the ID {id}. The game looks for navmeshes under 10000 to 29999 and 40000 to 43999, so it does \
                     not use this one.",
                    entry.label()
                ),
            );
        }
    }

    let is_character = has_end(name, ".chrbnd");
    if is_character || has_end(name, ".partsbnd") {
        for entry in entries {
            check_model_id(entry, is_character, report);
        }
    }
}

/// The model or the textures of a character, or else of armor and weapons.
///
/// 140205380, 140235880: only the IDs themselves. 1402326A0: ID / 100 is the kind of file, and ID % 100 must be 0 (parts:
/// below 4, 140233450). AC6 14042240E: a character has four places for models, ID % 100
fn check_model_id(entry: &Entry, is_character: bool, report: &mut GameReadReport) {
    let (Some(id), Some(_)) = (entry.id, &entry.name) else { return };
    let models = report.game.chr_models;
    let is_model = if is_character {
        (200..200 + i64::from(models)).contains(&i64::from(id))
    } else {
        matches!(id, 200..204 | 1100..1104)
    };
    if entry.has_end(".flver") && !is_model {
        report.wrong(
            "BND-FileId",
            entry.offset,
            format!(
                "{} has the ID {id}. The game looks for the model under {}, so it does not load this one.",
                entry.label(),
                if is_character && models == 1 { "200" } else { "200 to 203" }
            ),
        );
    } else if !is_character && entry.has_end(".tpf") && !(100..104).contains(&id) {
        report.wrong(
            "BND-FileId",
            entry.offset,
            format!(
                "{} has the ID {id}. The game looks for textures under 100 to 103, so it does not load this one.",
                entry.label()
            ),
        );
    }
}

/// The BHD half of a BHD/BDT pair. The BDT is another file, so only what the header says is checked.
pub(crate) struct Bhf4GameReader;

impl GameFileReader for Bhf4GameReader {
    fn name(&self) -> &'static str {
        "Bhf4GameReader"
    }

    fn handles(&self, name: &str, file: GameFile) -> Result<bool, ReadError> {
        Ok(file.starts_with(b"BHF4") || file.starts_with(b"BHF3") || has_end(name, "tpfbhd"))
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        if report.game.first_generation {
            return binder3::check_header(file, report);
        }
        // DS2 140910AC0 takes either magic, and some of its own headers say BND4
        let is_header = file.starts_with(b"BHF4") || report.game.binder_names && file.starts_with(b"BND4");
        if file.len() < 0x40 || !is_header {
            report.fatal("BHD-Magic", 0, "This is not a BHF4 archive header. The game refuses it.");
            return Ok(());
        }
        // 140206340 asks for each texture by name, through the mounted archive
        if let Some(entries) = check(file, report, true)? {
            check_ranges(&entries, 0x30, report);
        }
        Ok(())
    }
}

/// Where the files are in the BDT file, whose own header takes the bytes before `first`.
pub(super) fn check_ranges(entries: &[Entry], first: i64, report: &mut GameReadReport) {
    let mut entries: Vec<_> = entries.iter().filter(|entry| entry.size > 0).collect();
    entries.sort_by_key(|entry| entry.data);
    // The file that ends last so far, and where that is
    let mut last: Option<(i64, &Entry)> = None;
    for entry in entries {
        if entry.data < first {
            report.wrong(
                "BHD-Data",
                entry.offset,
                format!(
                    "{} starts at 0x{:X}, inside the header of the BDT file. The game would load the wrong bytes.",
                    entry.path(),
                    entry.data
                ),
            );
        } else if let Some((_, other)) = last.filter(|(end, other)| entry.data < *end && entry.data != other.data) {
            report.wrong(
                "BHD-Data",
                entry.offset,
                format!("{} and {} overlap in the BDT file, so one of them is damaged.", entry.path(), other.path()),
            );
        }
        let end = entry.data.wrapping_add(entry.size);
        if end > last.map_or(0, |(end, _)| end) {
            last = Some((end, entry));
        }
    }
}
