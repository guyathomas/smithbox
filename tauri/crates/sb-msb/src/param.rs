use crate::file::{write_text, Layout, ReadCx, Sections, WriteCx};
use crate::names::{disambiguate, reambiguate, ParamId};
use crate::Shape;
use sb_fields::{FieldError, Object, ObjectValue, TypeRef};
use sb_io::{Error, Reader, Result, Writer};
use std::collections::HashSet;
use std::fmt::Debug;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf16,
    ShiftJis,
    Ascii,
}

/// How the lists of a game's files are stored. The width of offsets is the reader's and writer's varint.
#[derive(Debug, Clone, Copy)]
pub struct Format {
    /// The encoding of the param's name.
    pub encoding: Encoding,
    /// The version of each param is always the same. If not, it is kept.
    pub fixed_versions: bool,
    /// Every entry ends at a multiple of the size of an offset.
    pub align_entries: bool,
    /// A name that several entries have stands for the last of them, and case matters.
    pub last_name_wins: bool,
}

impl Format {
    pub const DEFAULT: Self =
        Self { encoding: Encoding::Utf16, fixed_versions: false, align_entries: false, last_name_wins: false };
}

/// One of the types of entry a param can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    /// The C# class, such as `Enemy`, which is also the enum value.
    pub name: &'static str,
    /// Its full name, such as `SoulsFormats.MSBE+Part+Enemy`.
    pub type_name: &'static str,
    /// The C# property with the entries of this kind, such as `Enemies`.
    pub list: &'static str,
    /// The number in the file.
    pub number: i64,
}

/// Whether entries have names, and what happens to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Names {
    /// Duplicate names are changed when read, so that each stands for one entry.
    Unique,
    /// There can be duplicates, and references mean the first one.
    AsIs,
    None,
}

/// The full name of a kind, which is the entry class itself if that is the only one.
#[doc(hidden)]
pub const fn kind_type_name(entry: &'static str, entry_class: &str, class: &str, nested: &'static str) -> &'static str {
    let (a, b) = (entry_class.as_bytes(), class.as_bytes());
    if a.len() != b.len() {
        return nested;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return nested;
        }
        i += 1;
    }
    entry
}

/// An entry of a param. Its fields are those of its kind in C#.
pub trait Entry: Object + Layout + Clone + Debug + PartialEq {
    const PARAM: ParamId;
    /// The name of the param in the file, such as `PARTS_PARAM_ST`.
    const PARAM_NAME: &'static str;
    /// The version of the param in a new file.
    const VERSION: i32;
    const NAME_ENCODING: Encoding;
    const NAMES: Names;
    /// How many offsets come before that of the name.
    const NAME_AT: i64 = 0;
    /// In the order they are written.
    const KINDS: &'static [Kind];

    /// A new entry of the kind at an index of `KINDS`.
    fn new_of(kind: usize) -> Self;

    /// The index in `KINDS`.
    fn kind_index(&self) -> usize;

    /// Reads the number of the kind of the entry at the reader's position, if there is more than one.
    fn read_kind(r: &mut Reader) -> Result<Option<i64>>;

    /// The fields of the kind at an index of `KINDS`.
    fn describe_kind(kind: usize) -> TypeRef;

    /// Empty if entries have no names.
    fn name(&self) -> &str {
        ""
    }

    fn set_name(&mut self, _name: String) {}

    /// C#'s `ToString`, which messages use.
    fn label(&self) -> String;

    fn model_name(&self) -> Option<&str> {
        None
    }

    fn shape(&self) -> Option<&Shape> {
        None
    }

    /// The sections that the file lacked though the kind has them: a bit for each, and above them the kind, as another
    /// kind may need them. 0 for none.
    fn missing_blocks(&self) -> i64 {
        0
    }

    fn set_missing_blocks(&mut self, _blocks: i64) {}

    fn kind(&self) -> &'static Kind {
        &Self::KINDS[self.kind_index()]
    }

    /// An entry from a copy of its fields, such as [`sb_fields::snapshot`] makes and JSON gives.
    fn from_value(value: &ObjectValue) -> sb_fields::Result<Self> {
        let kind = Self::KINDS.iter().position(|kind| kind.type_name == value.ty.name);
        let kind = kind.ok_or_else(|| FieldError::Mismatch {
            expected: Self::PARAM_NAME.to_string(),
            value: value.ty.name.to_string(),
        })?;
        let mut entry = Self::new_of(kind);
        sb_fields::assign(&mut entry, value)?;
        Ok(entry)
    }

    /// Changes the kind, keeping every field the new one also has.
    fn change_kind(&self, kind: usize) -> Self {
        let mut entry = Self::new_of(kind);
        sb_fields::copy_matching(self, &mut entry);
        entry
    }
}

fn missing_mark(kind: usize, section: u32) -> i64 {
    ((kind as i64 + 1) << 32) | (1 << section)
}

/// Remembers that the file lacks a section, if the entry should have it.
#[doc(hidden)]
pub fn note_missing<S>(entry: &mut (impl Entry + Sections<S>), section: S, number: u32) {
    if entry.has(section) {
        entry.set_missing_blocks(entry.missing_blocks() | missing_mark(entry.kind_index(), number));
    }
}

/// Whether the file lacked a section, and nothing was put in it since.
#[doc(hidden)]
pub fn is_missing<S: Copy, E: Entry + Sections<S>>(
    entry: &E,
    section: S,
    number: u32,
    w: &Writer,
    cx: &mut WriteCx,
) -> Result<bool> {
    let (kind, blocks) = (entry.kind_index(), entry.missing_blocks());
    if blocks >> 32 != kind as i64 + 1 || blocks & (1 << number) == 0 {
        return Ok(false);
    }
    cx.try_out(|cx| {
        let mut bytes = |entry: &E| {
            let mut copy = Writer::new(w.big_endian);
            copy.varint_long = w.varint_long;
            entry.write_section(section, &mut copy, cx)?;
            Ok::<_, Error>(copy.data().to_vec())
        };
        Ok(bytes(entry)? == bytes(&E::new_of(kind))?)
    })
}

/// A list of entries of one sort. They are written by kind, in the order of `Entry::KINDS`, whatever their order here.
#[derive(Debug, Clone, PartialEq)]
pub struct Param<E> {
    pub version: i32,
    pub entries: Vec<E>,
}

impl<E: Entry> Default for Param<E> {
    fn default() -> Self {
        Self { version: E::VERSION, entries: Vec::new() }
    }
}

impl<E: Entry> Param<E> {
    /// The entries of one kind, by the name of its C# class.
    pub fn of_kind<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a E> {
        self.entries.iter().filter(move |entry| entry.kind().name == kind)
    }

    /// The first entry with a name.
    pub fn find(&self, name: &str) -> Option<&E> {
        self.entries.iter().find(|entry| entry.name() == name)
    }

    /// In the order they are written, with their index in `entries`.
    fn ordered(&self) -> Vec<(usize, &E)> {
        let mut entries: Vec<_> = self.entries.iter().enumerate().collect();
        entries.sort_by_key(|(_, entry)| entry.kind_index());
        entries
    }
}

/// A param that never has entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmptyParam {
    pub version: i32,
    name: &'static str,
}

impl EmptyParam {
    pub const fn new(version: i32, name: &'static str) -> Self {
        Self { version, name }
    }
}

/// One of the params of a file. All are scanned before any is read, so that references find the names of the others.
pub trait FileParam {
    type Scan;

    /// Reads the header and the names, leaving the reader at the next param.
    fn scan(&mut self, format: &Format, r: &mut Reader, cx: &mut ReadCx) -> Result<Self::Scan>;

    fn read(&mut self, scan: Self::Scan, r: &mut Reader, cx: &mut ReadCx) -> Result<()>;

    /// Tells the context the names that others refer to.
    fn prepare<'a>(&'a self, _cx: &mut WriteCx<'a>) {}

    /// Writes everything but the offset of the next param, which stays reserved as `NextParamOffset`.
    fn write(&self, format: &Format, w: &mut Writer, cx: &mut WriteCx) -> Result<()>;
}

/// Reads the header all games but Demon's Souls and Dark Souls have, and sets how the rest is stored.
pub fn read_file_header(r: &mut Reader) -> Result<()> {
    r.big_endian = false;
    r.varint_long = true;
    r.assert_ascii(&["MSB "])?;
    r.assert_i32(&[1])?;
    r.assert_i32(&[0x10])?;
    r.assert_bool(false)?;
    r.assert_bool(false)?;
    r.assert_u8(&[1])?;
    r.assert_u8(&[0xFF])?;
    Ok(())
}

pub fn write_file_header(w: &mut Writer) {
    w.write_ascii("MSB ", false);
    w.write_i32(1);
    w.write_i32(0x10);
    w.write_bool(false);
    w.write_bool(false);
    w.write_u8(1);
    w.write_u8(0xFF);
}

/// Checks what the last param gives as the offset of the next.
pub fn check_end(offset: i64) -> Result<()> {
    if offset != 0 {
        return Err(Error::invalid_data(format!(
            "There should be nothing after the last param, but it points to {offset:#X}"
        )));
    }
    Ok(())
}

/// The header of a param.
#[derive(Debug)]
pub struct Header {
    pub version: i32,
    pub entries: Vec<i64>,
}

/// Reads the header of a param with the given name, leaving the reader at the next param.
pub fn read_header(format: &Format, r: &mut Reader, version: i32, name: &str) -> Result<Header> {
    let version = if format.fixed_versions { r.assert_i32(&[version])? } else { r.read_i32()? };
    // The two change places with the size of offsets
    let (name_offset, count) = if !r.varint_long {
        (r.read_varint()?, r.read_i32()?)
    } else {
        let count = r.read_i32()?;
        (r.read_varint()?, count)
    };
    let count = usize::try_from(i64::from(count) - 1)
        .map_err(|_| Error::invalid_data(format!("The param {name} has a count of {count}")))?;
    let entries = r.read_varints(count)?;
    let next = r.read_varint()?;
    let found = r.at(name_offset, |r| match format.encoding {
        Encoding::Utf16 => r.read_utf16(),
        Encoding::ShiftJis => r.read_shift_jis(),
        Encoding::Ascii => r.read_ascii(),
    })?;
    if found != name {
        return Err(Error::invalid_data(format!("Expected param \"{name}\", got param \"{found}\"")));
    }
    r.set_position(next);
    Ok(Header { version, entries })
}

/// Writes the header of a param. Fill in `EntryOffset0` and so on before each entry.
pub fn write_header(format: &Format, w: &mut Writer, version: i32, name: &str, count: usize) -> Result<()> {
    w.write_i32(version);
    if !w.varint_long {
        w.reserve_varint("ParamNameOffset")?;
        w.write_i32(count as i32 + 1);
    } else {
        w.write_i32(count as i32 + 1);
        w.reserve_varint("ParamNameOffset")?;
    }
    for i in 0..count {
        w.reserve_varint(format!("EntryOffset{i}"))?;
    }
    w.reserve_varint("NextParamOffset")?;
    let position = w.position();
    w.fill_varint("ParamNameOffset", position)?;
    write_text(w, format.encoding, name);
    w.pad(w.varint_size())
}

/// The smallest an entry can reasonably be: half a new one.
fn min_size<E: Entry>() -> usize {
    let size = |kind| {
        let mut w = Writer::new(false);
        let written = E::new_of(kind).write(&mut w, &mut WriteCx::new(false, false));
        written.ok().map(|()| w.data().len() / 2)
    };
    (0..E::KINDS.len()).filter_map(size).min().unwrap_or_default()
}

impl<E: Entry> FileParam for Param<E> {
    /// Where each entry starts, its kind and its name, and where the next param starts.
    type Scan = (Vec<(i64, usize, String)>, i64);

    fn scan(&mut self, format: &Format, r: &mut Reader, cx: &mut ReadCx) -> Result<Self::Scan> {
        let header = read_header(format, r, E::VERSION, E::PARAM_NAME)?;
        let next = r.position();
        self.version = header.version;
        // Entries don't overlap, so a damaged file can't make more of them than it has room for
        if header.entries.len().saturating_mul(min_size::<E>()) > r.data().len() {
            return Err(Error::invalid_data(format!("The param {} has too many entries", E::PARAM_NAME)));
        }

        let mut kinds = Vec::with_capacity(header.entries.len());
        let mut names = Vec::with_capacity(header.entries.len());
        for &start in &header.entries {
            r.set_position(start);
            kinds.push(match E::read_kind(r)? {
                None => 0,
                Some(number) => E::KINDS.iter().position(|kind| kind.number == number).ok_or_else(|| {
                    Error::invalid_data(format!("Unknown type {number} of an entry in {}", E::PARAM_NAME))
                })?,
            });
            if E::NAMES == Names::None {
                names.push(String::new());
                continue;
            }
            // Every entry with a name begins with offsets, one of which is that of the name
            r.set_position(start.checked_add(E::NAME_AT * r.varint_size()).unwrap_or(-1));
            let name = r.read_varint()?;
            r.set_position(start.checked_add(name).unwrap_or(-1));
            names.push(cx.text(r, E::NAME_ENCODING)?);
        }
        if E::NAMES == Names::Unique {
            disambiguate(&mut names);
        }
        cx.set_names(E::PARAM, names.iter().cloned().zip(kinds.iter().map(|&kind| E::KINDS[kind].name)).collect());
        if E::NAMES == Names::AsIs && !format.last_name_wins {
            cx.tell_apart(E::PARAM);
        }
        r.set_position(next);
        let entries = header.entries.into_iter().zip(kinds).zip(names);
        Ok((entries.map(|((start, kind), name)| (start, kind, name)).collect(), next))
    }

    fn read(&mut self, (scan, next): Self::Scan, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        cx.version = self.version;
        self.entries = Vec::with_capacity(scan.len());
        let mut ends: Vec<_> = scan.iter().map(|(start, ..)| *start).chain([next, r.length()]).collect();
        ends.sort_unstable();
        for (start, kind, name) in scan {
            r.set_position(start);
            let end = ends.get(ends.partition_point(|&end| end <= start)).copied().unwrap_or(start);
            cx.begin_entry(name, start, end);
            let mut entry = E::new_of(kind);
            entry.read(r, cx)?;
            self.entries.push(entry);
        }
        self.entries.sort_by_key(|entry| entry.kind_index());
        Ok(())
    }

    fn prepare<'a>(&'a self, cx: &mut WriteCx<'a>) {
        cx.set_names(
            E::PARAM,
            self.ordered().into_iter().map(|(_, entry)| (entry.name(), entry.kind().name)).collect(),
        );
        if E::NAMES == Names::AsIs {
            cx.tell_apart(E::PARAM);
        }
        cx.count_instances(self.entries.iter().filter_map(|entry| entry.model_name()));
    }

    fn write(&self, format: &Format, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        cx.version = self.version;
        write_header(format, w, self.version, E::PARAM_NAME, self.entries.len())?;
        let mut previous = None;
        for (i, (index, entry)) in self.ordered().into_iter().enumerate() {
            let kind = entry.kind_index();
            cx.id = if previous == Some(kind) { cx.id + 1 } else { 0 };
            previous = Some(kind);
            let position = w.position();
            w.fill_varint(format!("EntryOffset{i}"), position)?;
            entry.write(w, cx)?;
            cx.end_entry(E::PARAM, index, || entry.label())?;
            if format.align_entries {
                w.pad(w.varint_size())?;
            }
        }
        Ok(())
    }
}

impl FileParam for EmptyParam {
    type Scan = ();

    fn scan(&mut self, format: &Format, r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        let header = read_header(format, r, self.version, self.name)?;
        self.version = header.version;
        if !header.entries.is_empty() {
            return Err(Error::invalid_data(format!("Expected param \"{}\" to be empty, but it wasn't.", self.name)));
        }
        Ok(())
    }

    fn read(&mut self, _scan: (), _r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        Ok(())
    }

    fn write(&self, format: &Format, w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        write_header(format, w, self.version, self.name, 0)
    }
}

/// The names of bones that poses refer to by index. They are written in the order of their use. Must come after the poses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoneNames {
    name: &'static str,
    reambiguate: bool,
    /// The names in the file. Those that no bone uses are written last, where C# loses them.
    pub names: Vec<String>,
}

impl BoneNames {
    /// `reambiguate` says whether the ` {2}` of a name is removed when writing.
    pub const fn new(name: &'static str, reambiguate: bool) -> Self {
        Self { name, reambiguate, names: Vec::new() }
    }
}

impl FileParam for BoneNames {
    type Scan = ();

    fn scan(&mut self, format: &Format, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        let header = read_header(format, r, 0, self.name)?;
        let next = r.position();
        let mut names = Vec::new();
        for start in header.entries {
            r.set_position(start);
            names.push(cx.text(r, Encoding::Utf16)?);
        }
        disambiguate(&mut names);
        self.names = names.clone();
        cx.set_names(ParamId::BoneNames, names.into_iter().map(|name| (name, "BoneName")).collect());
        r.set_position(next);
        Ok(())
    }

    fn read(&mut self, _scan: (), _r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        Ok(())
    }

    fn write(&self, format: &Format, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        let mut names = cx.bone_names().to_vec();
        // The name of a bone without one is the first blank one, not another
        let mut blank = names.iter().any(|name| name.is_empty());
        let used: HashSet<_> = cx.bone_names().iter().collect();
        for name in self.names.iter().filter(|name| !used.contains(name)) {
            if blank && reambiguate(name).is_empty() {
                blank = false;
                continue;
            }
            names.push(name.clone());
        }
        write_header(format, w, 0, self.name, names.len())?;
        for (i, name) in names.iter().enumerate() {
            let position = w.position();
            w.fill_varint(format!("EntryOffset{i}"), position)?;
            write_text(w, Encoding::Utf16, &if self.reambiguate { reambiguate(name) } else { name.clone() });
            w.pad(w.varint_size())?;
        }
        Ok(())
    }
}
