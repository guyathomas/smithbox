//! The sfx binders of every game: what is in them, and how files are added to them and removed.
//!
//! Nothing here knows the project. The bank reads and writes its binders with it, and so does whatever looks at those of
//! a mod folder or another project.

mod ffx;
mod fxr3;
mod resources;
mod table;

use sb_containers::{BinderFile, BinderFileHeader, Bnd3, Bnd3Reader, Bnd4, Bnd4Reader, DcxType, ReadOptions};
use sb_io::Result;
use sb_project::project_model::FileEntry;
use std::borrow::Cow;

pub(super) use ffx::apply_with_records;
pub use ffx::{apply, BinderEdit, EditReport, IdScheme, NewEffect, RecordAdd, TableRecords};
pub use fxr3::{add_effect as add_fxr3_effect, remove_effect as remove_fxr3_effect, resource_list, NewList};
pub(super) use fxr3::{restore_effect as restore_fxr3_effect, take_effect as take_fxr3_effect};
pub use resources::{add_resource, resource_key, NewResource, ResourceKey, KIND_BAND};
pub use table::EffectTable;

use super::text;

/// What a file in a binder is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileKind {
    /// `f000620400.fxr` or `f0000030.ffx`, with its id.
    Effect(i32),
    /// `s88610_a.tpf`, with its name without the extension, as for the next three.
    Texture(String),
    /// `s88300.flver`, or `s000010.flv` in Dark Souls II.
    Model(String),
    /// `s88760.anibnd`
    Animation(String),
    /// `f000620400.ffxreslist`: what the build of the game listed as the resources of an effect.
    ResourceList(String),
    /// `sfxParameter.sfxparam`: see [`EffectTable`].
    EffectTable,
    Other,
}

/// Sorts a file by its name. `effect_extension` is that of the game's effects.
pub fn classify(name: &str, effect_extension: &str) -> FileKind {
    if EffectTable::is_table(name) {
        return FileKind::EffectTable;
    }
    if text::ends_with(name, ".ffxreslist") {
        return FileKind::ResourceList(text::file_stem(name).to_owned());
    }
    let resource = |extensions: &[&str]| resource_stem(name, extensions).map(str::to_owned);
    if let Some(texture) = resource(&[".tpf"]) {
        return FileKind::Texture(texture);
    }
    if let Some(animation) = resource(&[".anibnd"]) {
        return FileKind::Animation(animation);
    }
    if let Some(model) = resource(&[".flver", ".flv"]) {
        return FileKind::Model(model);
    }
    effect_id(name, effect_extension).map_or(FileKind::Other, FileKind::Effect)
}

/// `f000620400.fxr` in any folder as 620400.
pub fn effect_id(name: &str, extension: &str) -> Option<i32> {
    text::parse_int(text::strip_end(text::file_name(name), extension)?.strip_prefix(['f', 'F'])?)
}

/// `s88610_a.tpf` or `s88610_a.tpf.dcx` in any folder as `s88610_a`.
fn resource_stem<'a>(name: &'a str, extensions: &[&str]) -> Option<&'a str> {
    let name = text::file_name(name);
    let name = text::strip_end(name, ".dcx").unwrap_or(name);
    let stem = extensions.iter().find_map(|extension| text::strip_end(name, extension))?;
    (stem.len() > 1 && stem.starts_with(['s', 'S'])).then_some(stem)
}

/// The name of a file beside another: in its folder, with another stem and extension.
pub fn sibling_name(name: &str, stem: &str, extension: &str) -> String {
    let folder = name.rfind(['/', '\\']).map_or("", |slash| &name[..=slash]);
    format!("{folder}{stem}{extension}")
}

/// The binders to read, in the order of their paths. Demon's Souls and Dark Souls II have some twice, compressed and not:
/// with `is_ffx` only the compressed one of such a pair is there.
pub fn read_order(binders: &[FileEntry], is_ffx: bool) -> Vec<FileEntry> {
    let mut sorted: Vec<_> = binders.to_vec();
    sorted.sort_by_cached_key(|binder| text::fold(binder.path.as_str()).encode_utf16().collect::<Vec<_>>());
    if is_ffx {
        let paths: std::collections::HashSet<_> = binders.iter().map(|binder| binder.path.key()).collect();
        sorted.retain(|binder| {
            !(binder.path.has_extension(".ffxbnd") && paths.contains(format!("{}.dcx", binder.path.key()).as_str()))
        });
    }
    sorted
}

/// The name of a file, empty if the binder has none.
fn name(file: &BinderFile) -> &str {
    file.name.as_deref().unwrap_or_default()
}

/// Whether each id is one more than the last.
fn is_in_a_row<'a>(files: impl Iterator<Item = &'a BinderFile>) -> bool {
    let mut last = None;
    files.map(|file| file.id).all(|id| last.replace(id).is_none_or(|last: i32| last.wrapping_add(1) == id))
}

/// An open binder whose files are read one by one.
pub enum SfxReader {
    Bnd3(Bnd3Reader),
    Bnd4(Bnd4Reader),
}

impl SfxReader {
    /// The older games (`is_ffx`) have both kinds of binders, the others only BND4.
    pub fn open(data: Vec<u8>, is_ffx: bool, options: &ReadOptions) -> Result<Self> {
        if !is_ffx {
            return Ok(Self::Bnd4(Bnd4Reader::new(data, options)?));
        }
        let data = if sb_containers::is_dcx(&data) { sb_containers::decompress_with(&data, options)?.0 } else { data };
        Ok(match data.starts_with(b"BND3") {
            true => Self::Bnd3(Bnd3Reader::new(data, options)?),
            false => Self::Bnd4(Bnd4Reader::new(data, options)?),
        })
    }

    pub fn files(&self) -> &[BinderFileHeader] {
        match self {
            Self::Bnd3(reader) => &reader.files,
            Self::Bnd4(reader) => &reader.files,
        }
    }

    pub fn read(&self, file: &BinderFileHeader) -> Result<Cow<'_, [u8]>> {
        match self {
            Self::Bnd3(reader) => reader.read_file(file),
            Self::Bnd4(reader) => reader.read_file(file),
        }
    }
}

/// A binder that is read whole, to be written again.
#[derive(Debug, Clone)]
pub enum SfxBinder {
    Bnd3(Bnd3),
    Bnd4(Bnd4),
}

impl SfxBinder {
    /// Gives the compression too. For `is_ffx` see [`SfxReader::open`].
    pub fn read(data: &[u8], is_ffx: bool, options: &ReadOptions) -> Result<(Self, DcxType)> {
        let (plain, compression) = sb_containers::unwrap_dcx(data, options)?;
        Ok((Self::read_plain(&plain, is_ffx, options)?, compression))
    }

    pub(super) fn read_plain(plain: &[u8], is_ffx: bool, options: &ReadOptions) -> Result<Self> {
        Ok(match is_ffx && plain.starts_with(b"BND3") {
            true => Self::Bnd3(sb_containers::read_file_with(plain, options)?.0),
            false => Self::Bnd4(sb_containers::read_file_with(plain, options)?.0),
        })
    }

    pub fn files(&self) -> &[BinderFile] {
        match self {
            Self::Bnd3(binder) => &binder.files,
            Self::Bnd4(binder) => &binder.files,
        }
    }

    pub fn files_mut(&mut self) -> &mut Vec<BinderFile> {
        match self {
            Self::Bnd3(binder) => &mut binder.files,
            Self::Bnd4(binder) => &mut binder.files,
        }
    }

    /// Not compressed.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        match self {
            Self::Bnd3(binder) => sb_containers::write_file(binder, DcxType::None),
            Self::Bnd4(binder) => sb_containers::write_file(binder, DcxType::None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_beside_another() {
        assert_eq!(sibling_name("N:\\sfx/a\\f1.fxr", "f2", ".fxr"), "N:\\sfx/a\\f2.fxr");
        assert_eq!(sibling_name("f1.fxr", "f2", ".x"), "f2.x");
    }
}
