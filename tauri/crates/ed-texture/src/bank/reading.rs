//! Reading containers. Which kind one is says its content, so that it doesn't depend on the game.

use std::borrow::Cow;
use std::sync::Arc;

use rayon::prelude::*;
use sb_assets::Tpf;
use sb_containers::binder::{FileFlags, Format};
use sb_containers::{
    unwrap_dcx, BinderFileHeader, Bnd3, Bnd3Reader, Bnd4, Bnd4Reader, Bxf3, Bxf3Reader, Bxf4, Bxf4Reader, DcxType,
    ReadOptions,
};
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_io::SoulsFile;
use sb_project::project_model::{containers_game, read_options, FileEntry, ProjectModel};
use sb_project::vfs::{FileSystem, ProjectFiles, VfsPath};
use sb_settings::{Localization, Settings};

use super::container::{fingerprint, ContainerKind, ReadContainer, ReadContent, ReadFile};

/// How containers are read. Cheap to clone, for a task.
#[derive(Clone)]
pub struct Reader {
    pub files: ProjectFiles,
    pub options: ReadOptions,
    pub words: Arc<Localization>,
}

/// A binder with TPFs, with the data of its files.
#[derive(Debug, Clone)]
pub(crate) enum AnyBinder {
    Bnd3(Bnd3),
    Bnd4(Bnd4),
    Bxf3(Bxf3),
    Bxf4(Bxf4),
}

// Keep the container metadata without retaining a second copy of its files.
// The reader and writer have different element types for the files vector.
macro_rules! empty_binder {
    ($kind:ident, $reader:ident $(, $field:ident)*) => {
        AnyBinder::$kind($kind {
            files: Vec::new(),
            version: $reader.version.clone(),
            format: $reader.format,
            big_endian: $reader.big_endian,
            bit_big_endian: $reader.bit_big_endian,
            $($field: $reader.$field,)*
        })
    };
}

/// A container with the names of its files, which are read one by one.
pub(crate) enum Opened {
    /// The data of a loose TPF without its compression, which is the other one.
    Loose(Vec<u8>, DcxType),
    Bnd3(Bnd3Reader),
    Bnd4(Bnd4Reader),
    Packed {
        files: Vec<BinderFileHeader>,
        data: Arc<[u8]>,
        template: AnyBinder,
    },
}

/// The files of a container: the data file of a packed one comes with its header file.
pub fn paths_of(path: &VfsPath) -> Vec<VfsPath> {
    [path.clone()].into_iter().chain(data_path(path)).collect()
}

/// The `.tpfbdt` of a `.tpfbhd`.
pub(super) fn data_path(path: &VfsPath) -> Option<VfsPath> {
    let header = path.as_str();
    path.has_extension("tpfbhd").then(|| VfsPath::new(&format!("{}bdt", &header[..header.len() - 3])).ok()).flatten()
}

/// Whether a file in a binder is a TPF, going by its name as C# does.
pub fn is_tpf_name(name: &str) -> bool {
    name.to_ascii_lowercase().contains(".tpf")
}

impl Reader {
    pub fn new(project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?;
        let settings = project.shared.get::<Settings>();
        let options = read_options(containers_game(model.descriptor.project_type)?, &settings);
        Ok(Self { files: model.files.clone(), options, words: project.shared.get() })
    }

    /// An error with a message of the editor, and what went wrong as its details.
    pub(crate) fn failed(&self, key: &str, name: &str, error: AppError) -> AppError {
        let AppError { code, message, details } = error;
        // C# names its only bank, "Primary", as the second argument
        let failed = AppError { code, message: self.words.format(key, &[&name, &"Primary"]), details };
        failed.with_details(message)
    }

    /// One file of a container.
    pub(crate) fn data(&self, fs: &dyn FileSystem, path: &VfsPath) -> Result<Arc<[u8]>> {
        let failed = |key, error| self.failed(key, path.as_str(), error);
        let data = fs.try_read(path).map_err(|error| failed("TEXVIEW_DataSetup_Log_Failed_VFS_Read", error))?;
        data.ok_or_else(|| failed("TEXVIEW_DataSetup_Log_Failed_VFS_Find", fs.missing(path)))
    }

    /// Opens a container without its files.
    pub(crate) fn open(&self, fs: &dyn FileSystem, path: &VfsPath) -> Result<Opened> {
        let opened = if let Some(other) = data_path(path) {
            let [data, packed] = self.files.read_pair(path, &other, |file| self.data(fs, file))?;
            packed_files(&data, packed, &self.options)
        } else {
            self.open_single(self.data(fs, path)?.as_ref())
        };
        opened.map_err(|error| self.failed("TEXVIEW_DataSetup_Log_Failed_BND4_Read", path.as_str(), error))
    }

    fn open_single(&self, data: &[u8]) -> Result<Opened> {
        let (plain, compression) = unwrap_dcx(data, &self.options)?;
        Ok(match plain.get(..4) {
            Some(b"BND3") => Opened::Bnd3(Bnd3Reader::new(data.to_vec(), &self.options)?),
            Some(b"BND4") => Opened::Bnd4(Bnd4Reader::new(data.to_vec(), &self.options)?),
            _ => Opened::Loose(plain.into_owned(), compression),
        })
    }

    /// All TPFs of a container. One that can't be read is in the log and doesn't hide the others, unlike in C#.
    pub(super) fn read(&self, cx: &TaskContext, fs: &dyn FileSystem, entry: &FileEntry) -> Result<ReadContainer> {
        let opened = self.open(fs, &entry.path)?;
        let (kind, template, compression) = match &opened {
            Opened::Loose(data, compression) => {
                let content = match data.is_empty() {
                    true => ReadContent::Other,
                    false => ReadContent::Tpf(self.tpf(&entry.name, data)?, *compression, None),
                };
                let name = entry.name.as_str().into();
                let (flags, compression) = (FileFlags::FLAG1, DcxType::Zlib);
                let file = ReadFile { name, number: 0, flags, compression, content };
                return Ok(ReadContainer { kind: ContainerKind::Loose, template: None, files: vec![file] });
            }
            Opened::Packed { template, .. } => (ContainerKind::Packed, template.clone(), DcxType::None),
            Opened::Bnd3(reader) => (ContainerKind::Binder, empty_binder!(Bnd3, reader, unk18), reader.compression()),
            Opened::Bnd4(reader) => {
                let template = empty_binder!(Bnd4, reader, unk04, unk05, unicode, extended);
                (ContainerKind::Binder, template, reader.compression())
            }
        };
        let files = opened.headers().par_iter().map(|header| {
            cx.check()?;
            let name = header.name.as_deref().unwrap_or_default();
            let (content, compression) = self.content(&opened, header).unwrap_or_else(|error| {
                tracing::error!("{error} {}", error.details.as_deref().unwrap_or_default());
                (ReadContent::Unreadable, header.compression_type)
            });
            Ok(ReadFile { name: name.into(), number: header.id, flags: header.flags, compression, content })
        });
        Ok(ReadContainer { kind, template: Some((template, compression)), files: files.collect::<Result<_>>()? })
    }

    fn content(&self, opened: &Opened, header: &BinderFileHeader) -> Result<(ReadContent, DcxType)> {
        let name = header.name.as_deref().unwrap_or_default();
        if !is_tpf_name(name) {
            return Ok((ReadContent::Other, header.compression_type));
        }
        let failed = |error: AppError| self.failed("TEXVIEW_DataSetup_Log_Failed_TPF_Read", name, error);
        let (data, member_codec) = opened.contents(header, &self.options).map_err(failed)?;
        if data.is_empty() {
            return Ok((ReadContent::Other, member_codec));
        }
        let hash = fingerprint(&data);
        let (data, compression) = unwrap_dcx(&data, &self.options).map_err(|error| failed(error.into()))?;
        Ok((ReadContent::Tpf(self.tpf(name, &data)?, compression, Some(hash)), member_codec))
    }

    /// `data` isn't compressed any more.
    pub(crate) fn tpf(&self, name: &str, data: &[u8]) -> Result<Tpf> {
        let read = sb_containers::read_file_with::<Tpf>(data, &self.options);
        let read = read.map_err(|error| self.failed("TEXVIEW_DataSetup_Log_Failed_TPF_Read", name, error.into()));
        read.map(|(tpf, _)| tpf)
    }

    /// Everything in a binder, to change it and write it again, with the compression around it.
    pub(crate) fn binder(&self, fs: &dyn FileSystem, path: &VfsPath) -> Result<(AnyBinder, DcxType)> {
        let read = || -> Result<_> {
            if let Some(other) = data_path(path) {
                let [data, packed] = self.files.read_pair(path, &other, |file| self.data(fs, file))?;
                let binder = match Bxf3::is_bhd(&data, &self.options) {
                    true => AnyBinder::Bxf3(Bxf3::read_with(&data, &packed, &self.options)?),
                    false => AnyBinder::Bxf4(Bxf4::read_with(&data, &packed, &self.options)?),
                };
                return Ok((binder, DcxType::None));
            }
            let data = self.data(fs, path)?;
            self.single_binder(&data)
        };
        read().map_err(|error| self.failed("TEXVIEW_DataSetup_Log_Failed_BND4_Read", path.as_str(), error))
    }

    /// Also used to recover an icon layout binder from its last complete project copy.
    pub(crate) fn single_binder(&self, data: &[u8]) -> Result<(AnyBinder, DcxType)> {
        let (plain, compression) = unwrap_dcx(data, &self.options)?;
        let binder = match plain.starts_with(b"BND3") {
            true => AnyBinder::Bnd3(sb_containers::read_file_with(&plain, &self.options)?.0),
            false => AnyBinder::Bnd4(sb_containers::read_file_with(&plain, &self.options)?.0),
        };
        Ok((binder, compression))
    }
}

/// The files that a `.tpfbhd` lists. Only the start of the data file is copied for that.
fn packed_files(header: &[u8], data: Arc<[u8]>, options: &ReadOptions) -> Result<Opened> {
    let start = data[..data.len().min(0x40)].to_vec();
    let (files, template) = if Bxf3::is_bhd(header, options) {
        let mut reader = Bxf3Reader::new(header, start, options)?;
        (std::mem::take(&mut reader.files), empty_binder!(Bxf3, reader))
    } else {
        let mut reader = Bxf4Reader::new(header, start, options)?;
        let template = empty_binder!(Bxf4, reader, unk04, unk05, unicode, extended, pad_header_end);
        (std::mem::take(&mut reader.files), template)
    };
    Ok(Opened::Packed { files, data, template })
}

impl Opened {
    pub fn headers(&self) -> &[BinderFileHeader] {
        match self {
            Self::Loose(..) => &[],
            Self::Bnd3(reader) => &reader.files,
            Self::Bnd4(reader) => &reader.files,
            Self::Packed { files, .. } => files,
        }
    }

    pub fn data_of(&self, header: &BinderFileHeader, options: &ReadOptions) -> Result<Cow<'_, [u8]>> {
        Ok(self.contents(header, options)?.0)
    }

    pub(super) fn contents(
        &self,
        header: &BinderFileHeader,
        options: &ReadOptions,
    ) -> Result<(Cow<'_, [u8]>, DcxType)> {
        Ok(match self {
            Self::Loose(data, compression) => (Cow::Borrowed(data.as_slice()), *compression),
            Self::Bnd3(reader) => header.unpack(reader.stored_bytes(header)?, options)?,
            Self::Bnd4(reader) => header.unpack(reader.stored_bytes(header)?, options)?,
            Self::Packed { data, .. } => header.contents(data, options)?,
        })
    }
}

impl AnyBinder {
    pub(crate) fn has_ids(&self) -> bool {
        self.format().has_ids()
    }

    pub(super) fn format(&self) -> Format {
        match self {
            Self::Bnd3(binder) => binder.format,
            Self::Bnd4(binder) => binder.format,
            Self::Bxf3(binder) => binder.format,
            Self::Bxf4(binder) => binder.format,
        }
    }

    pub fn files_mut(&mut self) -> &mut Vec<sb_containers::BinderFile> {
        match self {
            Self::Bnd3(binder) => &mut binder.files,
            Self::Bnd4(binder) => &mut binder.files,
            Self::Bxf3(binder) => &mut binder.files,
            Self::Bxf4(binder) => &mut binder.files,
        }
    }

    /// Without compression: one file, or a header and its data.
    pub fn write(&self) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
        Ok(match self {
            Self::Bnd3(binder) => (binder.to_bytes()?, None),
            Self::Bnd4(binder) => (binder.to_bytes()?, None),
            Self::Bxf3(binder) => binder.write().map(|(header, data)| (header, Some(data)))?,
            Self::Bxf4(binder) => binder.write().map(|(header, data)| (header, Some(data)))?,
        })
    }
}
