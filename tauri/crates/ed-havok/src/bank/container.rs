//! The files that hold Havok files: the binders of every game, those split into a header and a data file, and loose files.

use std::borrow::Cow;
use std::sync::Arc;

use sb_containers::binder::{Binder, FileFlags};
use sb_containers::{read_file_with, unwrap_dcx, BinderFile, Bnd3, Bnd4, Bxf3, Bxf4, DcxType, ReadOptions};
use sb_contract::Result;
use sb_edit::SaveFiles;
use sb_havok::file::read_compendium;
use sb_havok::{HavokCompendium, HavokDocument, HavokFileInfo, HavokProfile};
use sb_io::encoding::{decode_shift_jis, encode_shift_jis};
use sb_io::SoulsFile;
use sb_project::project_model::compress_for_save;
use sb_project::vfs::{FileSystem, Text, VfsPath, WriteReview};

use super::names::file_name;

/// A binder as a whole. A loose file is a binder with one file, which has its name.
#[derive(Debug, Clone)]
pub(super) enum Container {
    Bnd3(Bnd3, DcxType),
    Bnd4(Bnd4, DcxType),
    Bxf3(Bxf3),
    Bxf4(Bxf4),
    Loose(Vec<BinderFile>),
}

/// Demon's Souls and Dark Souls keep the collisions of maps in files of their own.
pub(super) fn is_loose(path: &VfsPath) -> bool {
    path.has_extension(".hkx") || path.has_extension(".hkx.dcx")
}

/// `x.hkxbdt` of `x.hkxbhd`. `None` for a file that isn't split.
pub(super) fn data_path(path: &VfsPath) -> Option<VfsPath> {
    let path = path.has_extension("bhd").then(|| path.as_str())?;
    VfsPath::new(&format!("{}bdt", &path[..path.len() - 3])).ok()
}

/// The files that the container consists of.
pub(super) fn paths(path: &VfsPath) -> Vec<VfsPath> {
    [path.clone()].into_iter().chain(data_path(path)).collect()
}

impl Container {
    /// `None` when there is no such file, or not both of a pair.
    pub fn read(fs: &dyn FileSystem, path: &VfsPath, options: &ReadOptions) -> Result<Option<Self>> {
        let Some(data) = fs.try_read(path)? else { return Ok(None) };
        if is_loose(path) {
            let name = Some(path.file_name().to_owned());
            return Ok(Some(Self::Loose(vec![BinderFile::new(FileFlags::FLAG1, 0, name, data.to_vec())])));
        }
        let Some(data_path) = data_path(path) else { return Self::from_bytes(&data, options).map(Some) };
        let Some(contents) = fs.try_read(&data_path)? else { return Ok(None) };
        Ok(Some(if Bxf3::is_bhd(&data, options) {
            Self::Bxf3(Bxf3::read_with(&data, &contents, options)?)
        } else {
            Self::Bxf4(Bxf4::read_with(&data, &contents, options)?)
        }))
    }

    fn from_bytes(data: &[u8], options: &ReadOptions) -> Result<Self> {
        let (plain, compression) = unwrap_dcx(data, options)?;
        Ok(if Bnd3::is(&plain) {
            Self::Bnd3(read_file_with(&plain, options)?.0, compression)
        } else {
            Self::Bnd4(read_file_with(&plain, options)?.0, compression)
        })
    }

    /// A file that can be a binder or a Havok file, from outside the project. Its name is that of the only file.
    pub fn from_any(data: &[u8], name: &str, options: &ReadOptions) -> Result<Self> {
        let (plain, _) = unwrap_dcx(data, options)?;
        if Bnd3::is(&plain) || Bnd4::is(&plain) {
            return Self::from_bytes(&plain, options);
        }
        let file = BinderFile::new(FileFlags::FLAG1, 0, Some(name.to_owned()), plain.into_owned());
        Ok(Self::Loose(vec![file]))
    }

    pub fn files(&self) -> &[BinderFile] {
        match self {
            Self::Bnd3(binder, _) => binder.files(),
            Self::Bnd4(binder, _) => binder.files(),
            Self::Bxf3(binder) => binder.files(),
            Self::Bxf4(binder) => binder.files(),
            Self::Loose(files) => files,
        }
    }

    pub fn files_mut(&mut self) -> &mut Vec<BinderFile> {
        match self {
            Self::Bnd3(binder, _) => binder.files_mut(),
            Self::Bnd4(binder, _) => binder.files_mut(),
            Self::Bxf3(binder) => binder.files_mut(),
            Self::Bxf4(binder) => binder.files_mut(),
            Self::Loose(files) => files,
        }
    }

    /// Writes it as it was: with its compression, and both files of a pair.
    pub fn write(&self, files: &SaveFiles, review: WriteReview, path: &VfsPath, text: &Text) -> Result<()> {
        let (plain, compression) = match self {
            Self::Bnd3(binder, compression) => (binder.to_bytes()?, *compression),
            Self::Bnd4(binder, compression) => (binder.to_bytes()?, *compression),
            Self::Bxf3(binder) => return write_pair(files, review, path, binder.write()?),
            Self::Bxf4(binder) => return write_pair(files, review, path, binder.write()?),
            Self::Loose(entries) => {
                let Some(entry) = entries.first() else { return Ok(()) };
                return files.write_reviewed(review, &[(path, &entry.bytes)]);
            }
        };
        let bytes = compress_for_save(plain, compression, text)?;
        files.write_reviewed(review, &[(path, &bytes)])
    }

    /// How a name is after it was written and read. Most binders before Dark Souls III have Shift-JIS, and `?` for what that
    /// doesn't have.
    pub fn written_name<'a>(&self, name: &'a str) -> Cow<'a, str> {
        match self {
            Self::Bnd4(Bnd4 { unicode: true, .. }, _) | Self::Bxf4(Bxf4 { unicode: true, .. }) | Self::Loose(_) => {
                name.into()
            }
            _ if name.is_ascii() => name.into(),
            _ => decode_shift_jis(&encode_shift_jis(name)).into(),
        }
    }

    /// The file with a name, or else with that name in another folder (`HavokBank.ReadBinderDocument`).
    pub fn find(&self, name: &str) -> Option<&BinderFile> {
        let of = |file: &BinderFile, is: &dyn Fn(&str) -> bool| file.name.as_deref().is_some_and(is);
        let short = file_name(name);
        let mut files = self.files().iter();
        let same = files.find(|file| of(file, &|found| found == name));
        same.or_else(|| {
            self.files().iter().find(|file| of(file, &|found| file_name(found).eq_ignore_ascii_case(short)))
        })
    }

    /// The types that the binder's files refer to, if it has any.
    pub fn compendium(
        &self,
        profile: &'static HavokProfile,
        options: &ReadOptions,
    ) -> Result<Option<Arc<HavokCompendium>>> {
        let mut files = self.files().iter();
        let found = files.find(|file| file.name.as_deref().is_some_and(is_compendium));
        found.map(|file| compendium(&file.bytes, profile, options)).transpose()
    }
}

fn write_pair(
    files: &SaveFiles,
    review: WriteReview,
    path: &VfsPath,
    (header, data): (Vec<u8>, Vec<u8>),
) -> Result<()> {
    let data_path = data_path(path).ok_or_else(|| {
        sb_contract::AppError::internal(format!("{path} is split in two, but its name isn't that of a header"))
    })?;
    files.write_reviewed(review, &[(path, &header), (&data_path, &data)])
}

pub(super) fn is_compendium(name: &str) -> bool {
    name.to_ascii_lowercase().contains(".compendium")
}

pub(super) fn compendium(
    data: &[u8],
    profile: &'static HavokProfile,
    options: &ReadOptions,
) -> Result<Arc<HavokCompendium>> {
    let (plain, _) = unwrap_dcx(data, options)?;
    Ok(Arc::new(read_compendium(&plain, profile)?))
}

/// Reads a Havok file of a binder. Tagfiles without types of their own refer to the compendium in it: the collisions and
/// animations of Armored Core VI, animations of Elden Ring, Sekiro. The document keeps it only if the file does.
pub(super) fn read_document(
    data: &[u8],
    profile: &'static HavokProfile,
    options: &ReadOptions,
    compendium: impl FnOnce() -> Result<Option<Arc<HavokCompendium>>>,
) -> Result<HavokDocument> {
    let (plain, _) = unwrap_dcx(data, options)?;
    let compendium = if HavokFileInfo::read(&plain).uses_compendium { compendium()? } else { None };
    Ok(HavokDocument::read(&plain, profile, compendium.as_ref())?)
}
