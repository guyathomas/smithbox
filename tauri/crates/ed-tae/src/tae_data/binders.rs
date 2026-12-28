//! The binders that time acts and animation files are in: a BND, or a BXF of two files, of the version that the game uses.
//! Objects and assets have the anibnd inside of their own binder.

use std::borrow::Cow;

use sb_containers::binder::{BinderFileHeader, Bnd3Reader, Bnd4Reader, Bxf3Reader, Bxf4Reader};
use sb_containers::{
    decompress, decompress_with, read_file_with, write_file, Binder, BinderFile, Bnd3, Bnd4, Bxf3, Bxf4, DcxType,
    ReadOptions,
};
use sb_contract::{AppError, ProjectType, Result};
use sb_edit::SaveFiles;
use sb_io::SoulsFile;
use sb_project::project_model::{containers_game, is_kraken, read_options};
use sb_project::vfs::{FileSystem, VfsPath, WriteReview};
use sb_settings::Settings;

use super::rules::contains_ignoring_case;

/// How the binders of a project are read.
#[derive(Debug, Clone, Copy)]
pub struct BinderFormat {
    /// Version 3 instead of 4.
    is_early: bool,
    options: ReadOptions,
}

impl BinderFormat {
    pub fn options(&self) -> &ReadOptions {
        &self.options
    }

    pub fn new(game: ProjectType, settings: &Settings) -> Self {
        let options =
            containers_game(game).map_or_else(|_| ReadOptions::default(), |game| read_options(game, settings));
        Self { is_early: matches!(game, ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R), options }
    }
}

/// The files of a path that is a binder.
enum Parts {
    One(Vec<u8>),
    Two(Vec<u8>, Vec<u8>),
}

/// The data file of a BXF: only the extension differs, so a folder or name with `bhd` in it stays.
pub(super) fn data_path(header: &VfsPath) -> Result<VfsPath> {
    let text = header.as_str();
    let name = text.rfind('/').map_or(0, |at| at + 1);
    match text.to_ascii_lowercase().rfind("bhd").filter(|at| *at >= name) {
        Some(at) => VfsPath::new(&format!("{}bdt{}", &text[..at], &text[at + 3..])),
        None => Ok(header.clone()),
    }
}

fn is_split(path: &VfsPath) -> Option<bool> {
    let name = path.key().replace(".dcx", "");
    if ["mapbhd", "hkxbhd", "tpfbhd"].iter().any(|end| name.ends_with(end)) {
        Some(true)
    } else {
        name.ends_with("bnd").then_some(false)
    }
}

/// `None` when it isn't there or isn't a binder.
fn read_parts(files: &dyn FileSystem, path: &VfsPath) -> Result<Option<Parts>> {
    let Some(is_split) = is_split(path) else { return Ok(None) };
    let Some(first) = files.try_read(path)? else { return Ok(None) };
    if !is_split {
        return Ok(Some(Parts::One(first.to_vec())));
    }
    let Some(second) = files.try_read(&data_path(path)?)? else { return Ok(None) };
    let is_empty = first.is_empty() || second.is_empty();
    Ok((!is_empty).then(|| Parts::Two(first.to_vec(), second.to_vec())))
}

/// Reads the headers of a binder at once, and its files only when asked.
pub(crate) enum Reader {
    Bnd3(Bnd3Reader),
    Bnd4(Bnd4Reader),
    Bxf3(Bxf3Reader),
    Bxf4(Bxf4Reader),
}

macro_rules! each {
    ($enum:ident, $value:expr, $binder:ident => $result:expr) => {
        match $value {
            $enum::Bnd3($binder) => $result,
            $enum::Bnd4($binder) => $result,
            $enum::Bxf3($binder) => $result,
            $enum::Bxf4($binder) => $result,
        }
    };
}

impl Reader {
    pub fn open(files: &dyn FileSystem, path: &VfsPath, format: &BinderFormat) -> Result<Option<Self>> {
        let options = &format.options;
        Ok(match read_parts(files, path)? {
            None => None,
            Some(Parts::One(data)) => Some(Self::new(data, format)?),
            Some(Parts::Two(header, data)) if format.is_early => {
                Some(Self::Bxf3(Bxf3Reader::new(&header, data, options)?))
            }
            Some(Parts::Two(header, data)) => Some(Self::Bxf4(Bxf4Reader::new(&header, data, options)?)),
        })
    }

    fn new(data: Vec<u8>, format: &BinderFormat) -> Result<Self> {
        Ok(match format.is_early {
            true => Self::Bnd3(Bnd3Reader::new(data, &format.options)?),
            false => Self::Bnd4(Bnd4Reader::new(data, &format.options)?),
        })
    }

    pub fn files(&self) -> &[BinderFileHeader] {
        each!(Self, self, reader => &reader.files)
    }

    pub fn read(&self, file: &BinderFileHeader) -> Result<Cow<'_, [u8]>> {
        Ok(each!(Self, self, reader => reader.read_file(file))?)
    }

    /// With the compression of the file, which its header doesn't have.
    pub fn read_compressed(&self, file: &BinderFileHeader, format: &BinderFormat) -> Result<(Cow<'_, [u8]>, DcxType)> {
        if !file.flags.is_compressed() {
            return Ok((self.read(file)?, file.compression_type));
        }
        let (bytes, compression) = decompress_with(self.stored(file)?, &format.options)?;
        Ok((bytes.into(), compression))
    }

    /// Fails when the binder is cut short. A save reads every file of it, so it could never be written.
    pub fn check_length(&self) -> Result<()> {
        self.files().iter().try_for_each(|file| self.stored(file).map(drop))
    }

    pub fn stored(&self, file: &BinderFileHeader) -> Result<&[u8]> {
        Ok(each!(Self, self, reader => reader.stored_bytes(file))?)
    }

    /// The anibnd inside of this binder, or itself.
    pub fn into_anibnd(self, format: &BinderFormat) -> Result<Self> {
        Ok(self.nested_anibnd(format)?.unwrap_or(self))
    }

    pub fn nested_anibnd(&self, format: &BinderFormat) -> Result<Option<Self>> {
        let nested = self.files().iter().find(|file| is_anibnd(file.name.as_deref()));
        let nested = nested.map(|file| self.read(file).map(Cow::into_owned)).transpose()?;
        nested.map(|data| Self::new(data, format)).transpose()
    }
}

fn is_anibnd(name: Option<&str>) -> bool {
    name.is_some_and(|name| contains_ignoring_case(name, ".anibnd"))
}

/// A binder to change and write back.
pub(super) enum AnyBinder {
    Bnd3(Bnd3, DcxType),
    Bnd4(Bnd4, DcxType),
    Bxf3(Bxf3),
    Bxf4(Bxf4),
}

impl AnyBinder {
    pub fn open(files: &dyn FileSystem, path: &VfsPath, format: &BinderFormat) -> Result<Option<Self>> {
        let options = &format.options;
        Ok(match read_parts(files, path)? {
            None => None,
            Some(Parts::One(data)) => Some(Self::new(&data, format)?),
            Some(Parts::Two(header, data)) if format.is_early => {
                Some(Self::Bxf3(Bxf3::read_with(&header, &data, options)?))
            }
            Some(Parts::Two(header, data)) => Some(Self::Bxf4(Bxf4::read_with(&header, &data, options)?)),
        })
    }

    fn new(data: &[u8], format: &BinderFormat) -> Result<Self> {
        Ok(match format.is_early {
            true => {
                let (binder, compression) = read_file_with(data, &format.options)?;
                Self::Bnd3(binder, compression)
            }
            false => {
                let (binder, compression) = read_file_with(data, &format.options)?;
                Self::Bnd4(binder, compression)
            }
        })
    }

    pub fn files(&mut self) -> &mut Vec<BinderFile> {
        match self {
            Self::Bnd3(binder, _) => binder.files_mut(),
            Self::Bnd4(binder, _) => binder.files_mut(),
            Self::Bxf3(binder) => binder.files_mut(),
            Self::Bxf4(binder) => binder.files_mut(),
        }
    }

    /// Changes the files with the time acts: those of the anibnd inside of this binder, or its own.
    /// `damaged` is the error for a file that can't be read back.
    pub fn change(
        &mut self,
        format: &BinderFormat,
        deflate: bool,
        damaged: &dyn Fn() -> AppError,
        change: impl FnOnce(&mut Vec<BinderFile>) -> Result<()>,
    ) -> Result<()> {
        match self.files().iter().position(|file| is_anibnd(file.name.as_deref())) {
            None => change(self.files())?,
            Some(at) => {
                let mut nested = Self::new(&self.files()[at].bytes, format)?;
                change(nested.files())?;
                if deflate {
                    nested.replace_krak();
                }
                self.files()[at].bytes = nested.to_bytes(damaged)?;
            }
        }
        // After the change, because new files have the compression of those beside them
        if deflate {
            self.replace_krak();
        }
        Ok(())
    }

    fn replace_krak(&mut self) {
        // The type that Elden Ring's own files use, which it reads as well as KRAK
        const DEFLATE: DcxType = DcxType::DcxDflt11000_44_9_15;
        if let Self::Bnd3(_, compression) | Self::Bnd4(_, compression) = self {
            if is_kraken(*compression) {
                *compression = DEFLATE;
            }
        }
        for file in self.files().iter_mut().filter(|file| is_kraken(file.compression_type)) {
            file.compression_type = DEFLATE;
        }
    }

    fn to_bytes(&self, damaged: &dyn Fn() -> AppError) -> Result<Vec<u8>> {
        match self {
            Self::Bnd3(binder, compression) => write_checked(binder, *compression, damaged),
            Self::Bnd4(binder, compression) => write_checked(binder, *compression, damaged),
            Self::Bxf3(_) | Self::Bxf4(_) => Err(AppError::internal("A binder inside of another can't be split")),
        }
    }

    pub fn write(
        &self,
        files: &SaveFiles,
        path: &VfsPath,
        review: WriteReview,
        damaged: &dyn Fn() -> AppError,
    ) -> Result<()> {
        let (header, data) = match self {
            Self::Bnd3(..) | Self::Bnd4(..) => {
                return files.write_reviewed(review, &[(path, &self.to_bytes(damaged)?)])
            }
            Self::Bxf3(binder) => binder.write()?,
            Self::Bxf4(binder) => binder.write()?,
        };
        files.write_reviewed(review, &[(path, &header), (&data_path(path)?, &data)])
    }
}

/// KRAK is made by another program's library, so the result is read back.
fn write_checked<T: SoulsFile>(binder: &T, compression: DcxType, damaged: &dyn Fn() -> AppError) -> Result<Vec<u8>> {
    let data = write_file(binder, compression)?;
    if is_kraken(compression) && decompress(&data)?.0 != write_file(binder, DcxType::None)? {
        return Err(damaged());
    }
    Ok(data)
}

/// The folder of a file in a binder, with the separator at its end. Binders have both kinds.
pub(super) fn folder_of(name: &str) -> &str {
    &name[..name.rfind(['\\', '/']).map_or(0, |at| at + 1)]
}

/// Every file that a binder consists of.
pub(super) fn paths_of(path: &VfsPath) -> Result<Vec<VfsPath>> {
    Ok(match is_split(path) {
        Some(true) => vec![path.clone(), data_path(path)?],
        _ => vec![path.clone()],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn krak_becomes_deflate() {
        let file = |id, name: &str, compression| {
            let mut file = BinderFile::new(sb_containers::binder::FileFlags::FLAG1, id, Some(name.to_owned()), vec![1]);
            file.compression_type = compression;
            file
        };
        let binder = Bnd4 {
            files: vec![file(1, "a.hkx", DcxType::DcxKrak), file(2, "b.hkx", DcxType::Zlib)],
            ..Bnd4::default()
        };
        let mut binder = AnyBinder::Bnd4(binder, DcxType::DcxKrakMax);
        let format = BinderFormat::new(ProjectType::ER, &Settings::default());
        let types = |binder: &mut AnyBinder| {
            let AnyBinder::Bnd4(file, compression) = binder else { unreachable!() };
            let files = file.files.iter().map(|file| file.compression_type).collect::<Vec<_>>();
            (*compression, files)
        };
        let damaged = || AppError::internal("");
        // New files take the type of those beside them
        let add = |files: &mut Vec<BinderFile>| {
            files.push(file(3, "c.hkx", DcxType::DcxKrak));
            Ok(())
        };
        binder.change(&format, false, &damaged, add).unwrap();
        assert_eq!(types(&mut binder), (DcxType::DcxKrakMax, vec![DcxType::DcxKrak, DcxType::Zlib, DcxType::DcxKrak]));
        binder.change(&format, true, &damaged, |_| Ok(())).unwrap();
        let deflate = DcxType::DcxDflt11000_44_9_15;
        assert_eq!(types(&mut binder), (deflate, vec![deflate, DcxType::Zlib, deflate]));
    }

    #[test]
    fn data_files_are_beside_their_headers() {
        let data = |path: &str| data_path(&VfsPath::new(path).unwrap()).unwrap().as_str().to_owned();
        assert_eq!(data("/bhd/abhd_1.hkxbhd"), "/bhd/abhd_1.hkxbdt");
        assert_eq!(data("/bhd/a.HKXBHD.dcx"), "/bhd/a.HKXbdt.dcx");
        assert_eq!(data("/bhd/a.anibnd"), "/bhd/a.anibnd");
    }
}
