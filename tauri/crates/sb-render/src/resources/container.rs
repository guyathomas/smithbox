use std::path::PathBuf;
use std::sync::Arc;

use sb_containers::binder::BinderFileHeader;
use sb_containers::{unwrap_dcx, Bnd3Reader, Bnd4Reader, Bxf3Reader, Bxf4Reader, ReadOptions};
use sb_contract::AppError;
use sb_project::locators::resource_name::{file_name, nested_split_data_path};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;

use super::classify::{format_of, Format};

/// A file with resources: a binder, a TPF, or one resource by itself. What it is shows in its name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Container {
    /// In the project or the game
    Project(VfsPath),
    /// Anywhere else, as an absolute path
    External(PathBuf),
    /// Handed over as bytes ([`Pool::load_data`](super::Pool::load_data)), with the name they were given
    Memory(String),
}

impl Container {
    /// The path as the names of files are told from: without a slash at the start if it is in the project
    pub fn path(&self) -> String {
        match self {
            Self::Project(path) => path.relative().to_owned(),
            Self::External(path) => path.to_string_lossy().into_owned(),
            Self::Memory(name) => name.clone(),
        }
    }
}

impl std::fmt::Display for Container {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.path())
    }
}

impl From<VfsPath> for Container {
    fn from(path: VfsPath) -> Self {
        Self::Project(path)
    }
}

impl From<&VfsPath> for Container {
    fn from(path: &VfsPath) -> Self {
        Self::Project(path.clone())
    }
}

impl From<PathBuf> for Container {
    fn from(path: PathBuf) -> Self {
        Self::External(path)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ContainerError {
    #[error("there is no such file")]
    Missing,
    #[error("it is neither a container nor a file with a resource")]
    Unsupported,
    #[error(transparent)]
    File(#[from] AppError),
    #[error(transparent)]
    Disk(#[from] std::io::Error),
    #[error(transparent)]
    Format(#[from] sb_io::Error),
}

/// A binder of any kind that is open
pub(super) enum Binder {
    Bnd3(Bnd3Reader),
    Bnd4(Bnd4Reader),
    Bxf3(Bxf3Reader),
    Bxf4(Bxf4Reader),
}

impl Binder {
    pub fn files(&self) -> &[BinderFileHeader] {
        match self {
            Self::Bnd3(binder) => &binder.files,
            Self::Bnd4(binder) => &binder.files,
            Self::Bxf3(binder) => &binder.files,
            Self::Bxf4(binder) => &binder.files,
        }
    }

    pub fn read(&self, file: &BinderFileHeader) -> Result<Vec<u8>, sb_io::Error> {
        let bytes = match self {
            Self::Bnd3(binder) => binder.read_file(file),
            Self::Bnd4(binder) => binder.read_file(file),
            Self::Bxf3(binder) => binder.read_file(file),
            Self::Bxf4(binder) => binder.read_file(file),
        };
        Ok(bytes?.into_owned())
    }
}

/// The bytes of a container, which are only copied where someone else has them too
pub(super) enum Bytes {
    Shared(Arc<[u8]>),
    Own(Vec<u8>),
}

impl std::ops::Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Shared(bytes) => bytes,
            Self::Own(bytes) => bytes,
        }
    }
}

impl Bytes {
    /// Without the compression around it
    pub fn unwrapped(self, options: &ReadOptions) -> Result<Vec<u8>, sb_io::Error> {
        let unwrapped = match unwrap_dcx(&self, options)?.0 {
            std::borrow::Cow::Owned(bytes) => Some(bytes),
            std::borrow::Cow::Borrowed(_) => None,
        };
        Ok(unwrapped.unwrap_or_else(|| match self {
            Self::Shared(bytes) => bytes.to_vec(),
            Self::Own(bytes) => bytes,
        }))
    }
}

/// Reads the files of one container: itself, and those that lie beside it
pub(super) struct Files<'a> {
    pub project: &'a ProjectModel,
    pub container: &'a Container,
    pub options: ReadOptions,
}

impl Files<'_> {
    /// Not for one from memory, whose bytes the caller has
    pub fn read(&self) -> Result<Bytes, ContainerError> {
        match self.container {
            Container::Project(path) => self.read_project(path),
            Container::External(path) => read_external(path.clone()),
            Container::Memory(_) => Err(ContainerError::Missing),
        }
    }

    fn read_project(&self, path: &VfsPath) -> Result<Bytes, ContainerError> {
        self.project.files.fs().try_read(path)?.map(Bytes::Shared).ok_or(ContainerError::Missing)
    }

    /// A split binder: the container has the names, and the data file is beside it with a name like its own
    pub fn open_split(&self, header: &[u8]) -> Result<Binder, ContainerError> {
        self.split_binder(header, split_data_path)
    }

    /// One whose header is in the container, with the data beside that: DS1 keeps a character's textures so. `None` without the
    /// data, as when the container is only in memory.
    pub fn open_nested_split(&self, header: &[u8], name: &str) -> Result<Option<Binder>, ContainerError> {
        match self.split_binder(header, |container| nested_split_data_path(container, name)) {
            Err(ContainerError::Missing) => Ok(None),
            result => result.map(Some),
        }
    }

    /// `data_path` says where the data is by the path of the container
    fn split_binder(&self, header: &[u8], data_path: impl Fn(&str) -> String) -> Result<Binder, ContainerError> {
        let data = match self.container {
            Container::Project(path) => self.read_project(&VfsPath::new(&data_path(path.as_str()))?)?,
            Container::External(path) => read_external(data_path(&path.to_string_lossy()).into())?,
            Container::Memory(_) => return Err(ContainerError::Missing),
        };
        let data = match data {
            Bytes::Shared(bytes) => bytes.to_vec(),
            Bytes::Own(bytes) => bytes,
        };
        Ok(match self.has_old_binders() {
            true => Binder::Bxf3(Bxf3Reader::new(header, data, &self.options)?),
            false => Binder::Bxf4(Bxf4Reader::new(header, data, &self.options)?),
        })
    }

    pub fn open_binder(&self, bytes: Bytes) -> Result<Binder, sb_io::Error> {
        let bytes = bytes.unwrapped(&self.options)?;
        Ok(match self.has_old_binders() {
            true => Binder::Bnd3(Bnd3Reader::new(bytes, &self.options)?),
            false => Binder::Bnd4(Bnd4Reader::new(bytes, &self.options)?),
        })
    }

    fn has_old_binders(&self) -> bool {
        use sb_contract::ProjectType::{DES, DS1, DS1R};
        matches!(self.project.profile.project_type, DES | DS1 | DS1R)
    }

    pub fn format(&self) -> Format {
        format_of(file_name(&self.container.path()))
    }
}

/// `map/x.tpfbdt.dcx` for `map/x.tpfbhd.dcx`
fn split_data_path(header: &str) -> String {
    let mut path = header.to_owned();
    // Only ASCII changes its case here, so the place is the same in both
    if let Some(at) = header.to_ascii_lowercase().rfind("bhd") {
        path.replace_range(at..at + 3, "bdt");
    }
    path
}

fn read_external(path: PathBuf) -> Result<Bytes, ContainerError> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Bytes::Own(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(ContainerError::Missing),
        Err(error) => Err(error.into()),
    }
}
