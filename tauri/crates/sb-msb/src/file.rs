//! What layouts and hooks work with while reading and writing.

use crate::names::{NameIndex, NameList, ParamId, Rule};
use crate::Encoding;
use sb_io::{Error, Reader, Result, Vector2, Vector3, Vector4, Writer};
use std::collections::HashMap;

/// A type with a layout: a whole entry, or a struct inside one.
pub trait Layout {
    fn read(&mut self, r: &mut Reader, cx: &mut ReadCx) -> Result<()>;
    fn write(&self, w: &mut Writer, cx: &mut WriteCx) -> Result<()>;
}

/// The parts of a kind's data, which the layout of the entry puts in their place. `S` is the `Section` of the param.
pub trait Sections<S> {
    /// Whether the kind has a place for it.
    fn can_have(&self, section: S) -> bool;
    /// Whether there is something in it, which some kinds leave open.
    fn has(&self, section: S) -> bool;
    fn read_section(&mut self, section: S, r: &mut Reader, cx: &mut ReadCx) -> Result<()>;
    fn write_section(&self, section: S, w: &mut Writer, cx: &mut WriteCx) -> Result<()>;
}

impl<T: Layout, const N: usize> Layout for [T; N] {
    fn read(&mut self, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        self.iter_mut().try_for_each(|item| item.read(r, cx))
    }

    fn write(&self, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        self.iter().try_for_each(|item| item.write(w, cx))
    }
}

/// What has been read of a file so far.
#[derive(Debug)]
pub struct ReadCx {
    /// The version of the param being read.
    pub version: i32,
    names: [NameList; ParamId::COUNT],
    name: String,
    entry: i64,
    start: i64,
    end: i64,
    offsets: Vec<(&'static str, i64)>,
    text_left: usize,
}

#[doc(hidden)]
#[derive(Debug)]
pub struct Scope<T> {
    start: i64,
    end: i64,
    offsets: Vec<T>,
}

impl ReadCx {
    #[doc(hidden)]
    pub fn new(length: i64) -> Self {
        Self {
            version: 0,
            names: Default::default(),
            name: String::new(),
            entry: 0,
            start: 0,
            end: length,
            offsets: Vec::new(),
            // Far more than the text in a file, unless many entries of a damaged one share it
            text_left: usize::try_from(length).unwrap_or_default().saturating_mul(4),
        }
    }

    /// Sets the names of a param in the order of the file, each with the C# class of the entry.
    pub fn set_names(&mut self, param: ParamId, names: Vec<(String, &'static str)>) {
        self.names[param as usize] = NameList::new(names);
    }

    pub(crate) fn tell_apart(&mut self, param: ParamId) {
        self.names[param as usize].tell_apart();
    }

    /// `end` is where the next entry starts, or whatever comes next.
    pub fn begin_entry(&mut self, name: String, start: i64, end: i64) {
        self.name = name;
        self.entry = start;
        self.end = end;
    }

    #[doc(hidden)]
    pub fn enter(&mut self, start: i64) -> Scope<(&'static str, i64)> {
        let offsets = std::mem::take(&mut self.offsets);
        // What the first offset past this one leads to. With two that lead here, there is nothing in one of them
        let places = offsets
            .iter()
            .filter(|(label, _)| !label.starts_with("count of "))
            .filter_map(|(_, offset)| self.start.checked_add(*offset));
        let here = places.clone().filter(|&position| position == start).count();
        let next = places
            .filter(|&position| position > start || here > 1)
            .fold(self.end, |end, position| end.min(position.max(start)));
        Scope { start: std::mem::replace(&mut self.start, start), end: std::mem::replace(&mut self.end, next), offsets }
    }

    #[doc(hidden)]
    pub fn leave(&mut self, scope: Scope<(&'static str, i64)>) {
        self.start = scope.start;
        self.end = scope.end;
        self.offsets = scope.offsets;
    }

    /// Where the entry, struct or section being read starts. Its offsets count from here.
    pub fn start(&self) -> i64 {
        self.start
    }

    /// An offset read by an `offset` step before.
    pub fn offset(&self, label: &str) -> i64 {
        self.offsets.iter().find(|(name, _)| *name == label).map_or(0, |(_, offset)| *offset)
    }

    /// Reads an offset for `offset` to give later. If it is known whether there should be one, checks that.
    pub fn read_offset(&mut self, r: &mut Reader, label: &'static str, expected: Option<bool>) -> Result<()> {
        let offset = r.read_varint()?;
        if !r.ignore_asserts && expected.is_some_and(|expected| expected != (offset != 0)) {
            let problem = if offset == 0 { "must not be 0" } else { "should be 0" };
            return Err(Error::invalid_data(format!("The offset {label} of the entry \"{}\" {problem}", self.name)));
        }
        self.offsets.push((label, offset));
        Ok(())
    }

    #[doc(hidden)]
    pub fn set_count(&mut self, label: &'static str, count: i64) -> Result<()> {
        if count < 0 {
            return Err(Error::invalid_data(format!("{count} is not a count")));
        }
        self.offsets.push((label, count));
        Ok(())
    }

    /// The name of the entry at an index of a param, or at an index among those of one kind. -1 and indices past the
    /// end have none.
    pub fn name_at(&mut self, param: ParamId, kind: Option<&'static str>, index: i32) -> Result<Option<String>> {
        self.names[param as usize].find(kind, index)
    }

    /// The unique name of the entry being read.
    pub fn take_name(&mut self) -> String {
        std::mem::take(&mut self.name)
    }

    /// Everything from here to whatever comes next in the file.
    pub fn rest(&mut self, r: &mut Reader) -> Result<Vec<u8>> {
        // A damaged offset can lead out of the file, or be 0
        let position = r.position();
        let nothing = position < 0 || position == self.entry;
        let size = if nothing { 0 } else { self.end.saturating_sub(position).max(0) as usize };
        self.take_room(size)?;
        Ok(r.read_bytes(size)?.to_vec())
    }

    fn take_room(&mut self, size: usize) -> Result<()> {
        self.text_left = self
            .text_left
            .checked_sub(size)
            .ok_or_else(|| Error::invalid_data("The entries have more in them than the file can hold"))?;
        Ok(())
    }

    /// Reads terminated text.
    pub fn text(&mut self, r: &mut Reader, encoding: Encoding) -> Result<String> {
        let text = match encoding {
            Encoding::Utf16 => r.read_utf16()?,
            Encoding::ShiftJis => r.read_shift_jis()?,
            Encoding::Ascii => r.read_ascii()?,
        };
        self.take_room(text.len() + 1)?;
        Ok(text)
    }
}

/// A name something refers to, which no entry has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingReference {
    /// The entry with the reference, by param, index in the param and what C# calls it.
    pub param: ParamId,
    pub index: usize,
    pub referrer: String,
    pub name: String,
}

impl std::fmt::Display for MissingReference {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "\"{}\" references \"{}\", which does not exist", self.referrer, self.name)
    }
}

/// What is needed of a file to write part of it.
#[derive(Debug)]
pub struct WriteCx<'a> {
    /// The version of the param being written.
    pub version: i32,
    /// The number of the entry among those of its kind.
    pub id: i32,
    names: [NameIndex<'a>; ParamId::COUNT],
    last_name_wins: bool,
    instances: HashMap<&'a str, i32>,
    start: i64,
    offsets: Vec<(&'static str, Option<i64>)>,
    depth: usize,
    bone_names: Vec<String>,
    unresolved: Vec<String>,
    collect_missing: bool,
    missing: Vec<MissingReference>,
    too_large: Option<i32>,
}

impl<'a> WriteCx<'a> {
    /// With `collect_missing`, names that no entry has don't fail an entry, but are all noted.
    #[doc(hidden)]
    pub fn new(last_name_wins: bool, collect_missing: bool) -> Self {
        Self {
            version: 0,
            id: 0,
            names: Default::default(),
            last_name_wins,
            instances: HashMap::new(),
            start: 0,
            offsets: Vec::new(),
            depth: 0,
            bone_names: Vec::new(),
            unresolved: Vec::new(),
            collect_missing,
            missing: Vec::new(),
            too_large: None,
        }
    }

    /// Sets the names of a param in the order they are written, each with the C# class of the entry.
    pub fn set_names(&mut self, param: ParamId, names: Vec<(&'a str, &'static str)>) {
        self.names[param as usize] = NameIndex::new(names);
    }

    pub(crate) fn tell_apart(&mut self, param: ParamId) {
        if !self.last_name_wins {
            self.names[param as usize].tell_apart();
        }
    }

    pub(crate) fn count_instances(&mut self, models: impl Iterator<Item = &'a str>) {
        for model in models {
            *self.instances.entry(model).or_default() += 1;
        }
    }

    /// Fails if a name wasn't found since the last call, or notes it if all are being collected. Also fails if an index
    /// was too large for its place.
    pub fn end_entry(&mut self, param: ParamId, index: usize, referrer: impl Fn() -> String) -> Result<()> {
        if let Some(index) = self.too_large.take() {
            return Err(Error::invalid_operation(format!(
                "\"{}\" references entry {index}, which is more than the file can store there",
                referrer()
            )));
        }
        for name in std::mem::take(&mut self.unresolved) {
            let missing = MissingReference { param, index, referrer: referrer(), name };
            if !self.collect_missing {
                return Err(Error::invalid_operation(missing.to_string()));
            }
            self.missing.push(missing);
        }
        Ok(())
    }

    #[doc(hidden)]
    pub fn into_missing(self) -> Vec<MissingReference> {
        self.missing
    }

    #[doc(hidden)]
    pub fn enter(&mut self, start: i64) -> Scope<(&'static str, Option<i64>)> {
        self.depth += 1;
        Scope { start: std::mem::replace(&mut self.start, start), end: 0, offsets: std::mem::take(&mut self.offsets) }
    }

    #[doc(hidden)]
    pub fn leave(&mut self, scope: Scope<(&'static str, Option<i64>)>) {
        self.depth -= 1;
        self.start = scope.start;
        self.offsets = scope.offsets;
    }

    /// Where the entry, struct or section being written starts. Its offsets count from here.
    pub fn start(&self) -> i64 {
        self.start
    }

    // A struct inside an entry can have offsets with the same labels
    fn key(&self, label: &str) -> String {
        format!("{label}@{}", self.depth)
    }

    /// Holds the place of an offset.
    pub fn reserve_offset(&mut self, w: &mut Writer, label: &'static str) -> Result<()> {
        self.offsets.push((label, None));
        w.reserve_varint(self.key(label))
    }

    /// Fills an offset in with the current position, or with 0 for something that isn't there.
    pub fn fill_offset(&mut self, w: &mut Writer, label: &'static str, present: bool) -> Result<()> {
        let position = w.position();
        if let Some((_, filled)) = self.offsets.iter_mut().find(|(name, _)| *name == label) {
            *filled = Some(position);
        }
        w.fill_varint(self.key(label), if present { position - self.start } else { 0 })
    }

    /// Fills an offset in with a value as it was in the file.
    pub fn fill_offset_value(&mut self, w: &mut Writer, label: &'static str, value: i64) -> Result<()> {
        w.fill_varint(self.key(label), value)
    }

    /// Runs something that writes elsewhere to look at the result, and forgets what it noted of missing names.
    pub(crate) fn try_out<T>(&mut self, action: impl FnOnce(&mut Self) -> T) -> T {
        let (unresolved, bones, too_large) = (self.unresolved.len(), self.bone_names.len(), self.too_large);
        let result = action(self);
        self.unresolved.truncate(unresolved);
        self.bone_names.truncate(bones);
        self.too_large = too_large;
        result
    }

    /// The position an offset was filled in with.
    pub fn position_of(&self, label: &str) -> Option<i64> {
        self.offsets.iter().find(|(name, _)| *name == label).and_then(|(_, position)| *position)
    }

    /// The index of a name in a param, or among the entries of one kind; -1 for none and for a name that no entry has,
    /// which fails the entry later.
    pub fn index_of(&mut self, param: ParamId, kind: Option<&'static str>, name: Option<&str>) -> i32 {
        self.find(param, kind, name, if self.last_name_wins { Rule::Last } else { Rule::Exact })
    }

    fn find(&mut self, param: ParamId, kind: Option<&'static str>, name: Option<&str>, rule: Rule) -> i32 {
        let name = match name {
            Some(name) if !name.is_empty() || rule == Rule::Last => name,
            _ => {
                // C# gives a bone without a name a blank one, but doesn't refer to it. In Dark Souls II it fails
                if param == ParamId::BoneNames
                    && rule != Rule::Last
                    && !self.bone_names.iter().any(|bone| bone.is_empty())
                {
                    self.bone_names.push(String::new());
                }
                return -1;
            }
        };
        if param == ParamId::BoneNames {
            // Written after everything that refers to them, so they are made as needed
            let index = self.bone_names.iter().position(|bone| bone == name).unwrap_or_else(|| {
                self.bone_names.push(name.to_string());
                self.bone_names.len() - 1
            });
            return index as i32;
        }
        self.names[param as usize].find(kind, name, rule).unwrap_or_else(|| {
            self.unresolved.push(name.to_string());
            -1
        })
    }

    /// C# cuts such an index off, so that the reference silently leads to another entry.
    #[doc(hidden)]
    pub fn check_index<I: TryFrom<i32>>(&mut self, index: i32) {
        if index != -1 && I::try_from(index).is_err() {
            self.too_large = Some(index);
        }
    }

    /// C# cuts such a count off, so that the rest of the entry is read from the wrong place.
    #[doc(hidden)]
    pub fn check_count<C: TryFrom<usize>>(&self, count: usize) -> Result<()> {
        match C::try_from(count) {
            Ok(_) => Ok(()),
            Err(_) => Err(Error::invalid_operation(format!("A list has {count} items, more than the file can store"))),
        }
    }

    pub(crate) fn bone_names(&self) -> &[String] {
        &self.bone_names
    }

    /// How many parts use a model.
    pub fn instances(&self, model: &str) -> i32 {
        self.instances.get(model).copied().unwrap_or_default()
    }
}

/// Writes terminated text.
pub fn write_text(w: &mut Writer, encoding: Encoding, text: &str) {
    match encoding {
        Encoding::Utf16 => w.write_utf16(text, true),
        Encoding::ShiftJis => w.write_shift_jis(text, true),
        Encoding::Ascii => w.write_ascii(text, true),
    }
}

// ---- Values ----

/// A value as it is in the file.
pub trait FileValue: Sized {
    fn read(r: &mut Reader) -> Result<Self>;
    fn write(&self, w: &mut Writer);
}

/// A number the reader can check.
pub trait FileNumber: FileValue + Copy {
    fn assert(r: &mut Reader, options: &[Self]) -> Result<Self>;
}

/// A number that is stored as another type. Whatever doesn't fit is cut off, as in C#.
pub trait FileCast<T> {
    fn from_file(value: T) -> Self;
    fn to_file(&self) -> T;
}

macro_rules! number {
    ($($type:ty: $read:ident $write:ident $assert:ident),*) => {$(
        impl FileValue for $type {
            fn read(r: &mut Reader) -> Result<Self> {
                r.$read()
            }

            fn write(&self, w: &mut Writer) {
                w.$write(*self);
            }
        }

        impl FileNumber for $type {
            fn assert(r: &mut Reader, options: &[Self]) -> Result<Self> {
                r.$assert(options)
            }
        }

        cast!($type: i8 u8 i16 u16 i32 u32 i64 u64);
    )*};
}

macro_rules! cast {
    ($type:ty: $($file:ty)*) => {
        $(impl FileCast<$file> for $type {
            fn from_file(value: $file) -> Self {
                value as Self
            }

            fn to_file(&self) -> $file {
                *self as $file
            }
        })*
    };
}

number! {
    i8: read_i8 write_i8 assert_i8, u8: read_u8 write_u8 assert_u8, i16: read_i16 write_i16 assert_i16,
    u16: read_u16 write_u16 assert_u16, i32: read_i32 write_i32 assert_i32, u32: read_u32 write_u32 assert_u32,
    i64: read_i64 write_i64 assert_i64, u64: read_u64 write_u64 assert_u64, f32: read_f32 write_f32 assert_f32,
    f64: read_f64 write_f64 assert_f64
}

macro_rules! value {
    ($($type:ty: $read:ident $write:ident),*) => {
        $(impl FileValue for $type {
            fn read(r: &mut Reader) -> Result<Self> {
                r.$read()
            }

            fn write(&self, w: &mut Writer) {
                w.$write(*self);
            }
        })*
    };
}

value! {
    bool: read_bool write_bool, Vector2: read_vector2 write_vector2, Vector3: read_vector3 write_vector3,
    Vector4: read_vector4 write_vector4
}

impl FileNumber for bool {
    fn assert(r: &mut Reader, options: &[Self]) -> Result<Self> {
        r.assert_bool(options[0])
    }
}

impl<T: FileValue + Copy + Default, const N: usize> FileValue for [T; N] {
    fn read(r: &mut Reader) -> Result<Self> {
        let mut values = [T::default(); N];
        for value in &mut values {
            *value = T::read(r)?;
        }
        Ok(values)
    }

    fn write(&self, w: &mut Writer) {
        self.iter().for_each(|value| value.write(w));
    }
}

/// Reads as many structs as a `count` step before said. The label of the count is other than that of an offset.
pub fn read_items<T: Layout + Default>(count: &str, r: &mut Reader, cx: &mut ReadCx) -> Result<Vec<T>> {
    let mut items = Vec::new();
    for _ in 0..cx.offset(count) {
        let mut item = T::default();
        item.read(r, cx)?;
        items.push(item);
    }
    Ok(items)
}

/// Reads a count, then that many values.
pub fn read_list<C: FileValue + Into<i64>, T: FileValue>(r: &mut Reader) -> Result<Vec<T>> {
    let count = C::read(r)?.into();
    // Not reserved: a damaged count ends at the end of the file
    (0..u64::try_from(count).map_err(|_| Error::invalid_data(format!("{count} is not a count")))?)
        .map(|_| T::read(r))
        .collect()
}

pub fn write_list<C: FileValue, T: FileValue>(w: &mut Writer, values: &[T])
where
    i64: FileCast<C>,
{
    (values.len() as i64).to_file().write(w);
    values.iter().for_each(|value| value.write(w));
}

/// The integer type of an index.
pub trait FileIndex: FileValue {
    /// An unsigned -1 is past the end of any list.
    fn to_index(self) -> i32;
    fn from_index(index: i32) -> Self;
}

macro_rules! index {
    ($($type:ty),*) => {
        $(impl FileIndex for $type {
            fn to_index(self) -> i32 {
                self.into()
            }

            // `check_index` refuses those that don't fit
            fn from_index(index: i32) -> Self {
                index as Self
            }
        })*
    };
}

index!(i8, u8, i16, u16, i32);

/// A name, or an array of them, stored as indices.
pub trait NameField {
    fn set_names(&mut self, next: impl FnMut() -> Result<Option<String>>) -> Result<()>;
    fn for_names(&self, each: impl FnMut(Option<&str>));
}

impl NameField for Option<String> {
    fn set_names(&mut self, mut next: impl FnMut() -> Result<Option<String>>) -> Result<()> {
        *self = next()?;
        Ok(())
    }

    fn for_names(&self, mut each: impl FnMut(Option<&str>)) {
        each(self.as_deref());
    }
}

impl<const N: usize> NameField for [Option<String>; N] {
    fn set_names(&mut self, mut next: impl FnMut() -> Result<Option<String>>) -> Result<()> {
        self.iter_mut().try_for_each(|name| name.set_names(&mut next))
    }

    fn for_names(&self, mut each: impl FnMut(Option<&str>)) {
        self.iter().for_each(|name| each(name.as_deref()));
    }
}

impl NameField for Vec<Option<String>> {
    fn set_names(&mut self, mut next: impl FnMut() -> Result<Option<String>>) -> Result<()> {
        self.iter_mut().try_for_each(|name| name.set_names(&mut next))
    }

    fn for_names(&self, mut each: impl FnMut(Option<&str>)) {
        self.iter().for_each(|name| each(name.as_deref()));
    }
}

/// An index that stays visible beside the name it stands for, or an array of them.
pub trait IndexField {
    fn put(&mut self, position: usize, index: i32);
}

macro_rules! index_field {
    ($($type:ty),*) => {
        $(impl IndexField for $type {
            fn put(&mut self, _position: usize, index: i32) {
                *self = index as Self;
            }
        })*
    };
}

index_field!(i8, u8, i16, u16, i32);

impl<T: IndexField, const N: usize> IndexField for [T; N] {
    fn put(&mut self, position: usize, index: i32) {
        if let Some(slot) = self.get_mut(position) {
            slot.put(0, index);
        }
    }
}

/// Text that may be absent, which is written as if it were empty.
pub trait TextField: From<String> {
    fn as_text(&self) -> &str;
}

impl TextField for String {
    fn as_text(&self) -> &str {
        self
    }
}

impl TextField for Option<String> {
    fn as_text(&self) -> &str {
        self.as_deref().unwrap_or_default()
    }
}

/// Reads indices as the names they stand for.
pub fn read_names<I: FileIndex>(
    field: &mut impl NameField,
    r: &mut Reader,
    cx: &mut ReadCx,
    param: ParamId,
    kind: Option<&'static str>,
) -> Result<()> {
    field.set_names(|| {
        let index = I::read(r)?.to_index();
        cx.name_at(param, kind, index)
    })
}

/// The same with the other search of C#, which counts up to the index and so doesn't mind a negative one.
pub fn read_names_in<I: FileIndex>(
    field: &mut impl NameField,
    r: &mut Reader,
    cx: &mut ReadCx,
    param: ParamId,
    kind: Option<&'static str>,
) -> Result<()> {
    field.set_names(|| {
        let index = I::read(r)?.to_index();
        cx.name_at(param, kind, index.max(-1))
    })
}

/// Reads indices as the names they stand for, and keeps the indices as well.
pub fn read_shown_names<I: FileIndex>(
    field: &mut impl NameField,
    indices: &mut impl IndexField,
    r: &mut Reader,
    cx: &mut ReadCx,
    param: ParamId,
    kind: Option<&'static str>,
) -> Result<()> {
    let mut position = 0;
    field.set_names(|| {
        let index = I::read(r)?.to_index();
        indices.put(position, index);
        position += 1;
        cx.name_at(param, kind, index)
    })
}

/// Reads a count, then that many indices, as the names they stand for.
pub fn read_name_list<C: FileValue + Into<i64>, I: FileIndex>(
    r: &mut Reader,
    cx: &mut ReadCx,
    param: ParamId,
) -> Result<Vec<Option<String>>> {
    let indices = read_list::<C, I>(r)?;
    indices.into_iter().map(|index| cx.name_at(param, None, index.to_index())).collect()
}
