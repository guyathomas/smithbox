//! Binders and TPFs of all games (`FileContainerReader.cs`). What a file is says its content; its name only says whether it is
//! worth looking.

use std::borrow::Cow;
use std::sync::Arc;

use sb_assets::Tpf;
use sb_containers::{
    unwrap_dcx, BinderFileHeader, Bnd3Reader, Bnd4Reader, Bxf3Reader, Bxf4Reader, DcxType, ReadOptions,
};
use sb_contract::{AppError, Project, Result};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_project::vfs::{FileSystem, ProjectFiles, Source, Stored, VfsPath};
use sb_settings::{Localization, Settings};

/// Between the names of an entry's key: `inner.bnd|a.flver` is in a binder that is in the container.
pub const KEY_SEPARATOR: char = '|';

/// Reads files of a project. Cheap to clone, for a task.
#[derive(Clone)]
pub struct Reader {
    pub files: ProjectFiles,
    pub options: ReadOptions,
    pub words: Arc<Localization>,
}

/// A binder with its entries, which are read one by one, or a TPF.
pub struct Container {
    /// What the content begins with, such as `BND4`.
    pub format: &'static str,
    /// The compression around the whole file.
    pub compression: DcxType,
    pub kind: Kind,
}

pub enum Kind {
    Binder(Binder),
    Tpf(Arc<Tpf>),
}

pub enum Binder {
    Bnd3(Bnd3Reader),
    Bnd4(Bnd4Reader),
    Bxf3(Bxf3Reader),
    Bxf4(Bxf4Reader),
}

/// A file without the padding that an archive puts after it.
pub fn try_read_exact(fs: &dyn FileSystem, path: &VfsPath) -> Result<Option<Vec<u8>>> {
    let Some(mut data) = fs.try_read(path)?.map(|data| data.to_vec()) else { return Ok(None) };
    if let Some(Stored { source: Source::Archive(_), size, .. }) = fs.stored(path) {
        data.truncate(size.try_into().unwrap_or(usize::MAX));
    }
    Ok(Some(data))
}

/// The same for one that has to be there.
pub fn read_exact(fs: &dyn FileSystem, path: &VfsPath) -> Result<Vec<u8>> {
    try_read_exact(fs, path)?.map_or_else(|| fs.read(path).map(|data| data.to_vec()), Ok)
}

/// The name without folders and `.dcx`, in lower case.
fn plain_name(path: &str) -> String {
    let name = to_lower_invariant(file_name(path));
    name.strip_suffix(".dcx").map_or(name.clone(), str::to_owned)
}

/// What is after the last slash of either kind.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Whether a name is that of a binder or a TPF.
pub fn may_be_container(path: &str) -> bool {
    let name = plain_name(path);
    ["bnd", "bhd", ".tpf"].iter().any(|end| name.ends_with(end))
}

/// Whether a name is that of the half of a binder that has the names, and not the data.
pub fn is_header(path: &str) -> bool {
    plain_name(path).ends_with("bhd")
}

/// As C# does it, for names in binders: `LocatorUtils.IsTPF`.
pub fn is_tpf(name: &str) -> bool {
    to_lower_invariant(name).contains(".tpf")
}

/// Of `x.chrtpfbhd` the file with the data, `x.chrtpfbdt`.
pub fn data_path(header: &str) -> Option<String> {
    let start = header.len() - file_name(header).len();
    // Lower case letters of ASCII take as much room
    let at = start + header[start..].to_ascii_lowercase().rfind("bhd")?;
    Some(format!("{}bdt{}", &header[..at], &header[at + 3..]))
}

impl Reader {
    pub fn new(project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?;
        let settings = project.shared.get::<Settings>();
        let options = read_options(containers_game(model.descriptor.project_type)?, &settings);
        Ok(Self { files: model.files.clone(), options, words: project.shared.get() })
    }

    /// `None` when the name or the content isn't that of a container.
    pub fn open(&self, path: &VfsPath) -> Result<Option<Container>> {
        if !may_be_container(path.as_str()) {
            return Ok(None);
        }
        let fs = self.files.fs();
        let data = read_exact(fs, path)?;
        self.open_bytes(&data, path.as_str(), &|path| try_read_exact(fs, &VfsPath::new(path)?))
    }

    /// `beside` reads the file with the data when this is the half of a binder that has the names.
    pub fn open_bytes(
        &self,
        data: &[u8],
        name: &str,
        beside: &dyn Fn(&str) -> Result<Option<Vec<u8>>>,
    ) -> Result<Option<Container>> {
        let options = &self.options;
        let (plain, compression) = unwrap_dcx(data, options)?;
        let other_half = || {
            let path = data_path(name);
            let found = path.as_deref().map(beside).transpose()?.flatten();
            found.ok_or_else(|| self.failed(path.as_deref().unwrap_or(name)))
        };
        let (format, kind) = match plain.get(..4) {
            Some(b"BND3") => ("BND3", Kind::Binder(Binder::Bnd3(Bnd3Reader::new(plain.into_owned(), options)?))),
            Some(b"BND4") => ("BND4", Kind::Binder(Binder::Bnd4(Bnd4Reader::new(plain.into_owned(), options)?))),
            Some(b"BHF3") => ("BHF3", Kind::Binder(Binder::Bxf3(Bxf3Reader::new(&plain, other_half()?, options)?))),
            Some(b"BHF4") => ("BHF4", Kind::Binder(Binder::Bxf4(Bxf4Reader::new(&plain, other_half()?, options)?))),
            Some(b"TPF\0") => ("TPF", Kind::Tpf(Arc::new(sb_containers::read_file_with::<Tpf>(&plain, options)?.0))),
            _ => return Ok(None),
        };
        Ok(Some(Container { format, compression, kind }))
    }

    /// Opens an entry of a binder that is a container itself.
    pub fn open_entry(&self, binder: &Binder, entry: &BinderFileHeader) -> Result<Option<Container>> {
        let data = binder.data(entry)?;
        self.open_bytes(&data, name_of(entry), &|path| {
            let name = file_name(path);
            let is_it = |other: &&BinderFileHeader| file_name(name_of(other)).eq_ignore_ascii_case(name);
            binder.entries().iter().find(is_it).map(|other| Ok(binder.data(other)?.into_owned())).transpose()
        })
    }

    /// The data of the entry at a place: its number in the container, or first that of the binder it is in, and so on.
    pub fn entry_at(&self, container: &Container, place: &[usize]) -> Result<Vec<u8>> {
        let missing = || AppError::not_found("The file has no such entry any more");
        let Kind::Binder(binder) = &container.kind else { return Err(missing()) };
        let (first, rest) = place.split_first().ok_or_else(missing)?;
        let entry = binder.entries().get(*first).ok_or_else(missing)?;
        if rest.is_empty() {
            return Ok(binder.data(entry)?.into_owned());
        }
        let inner = self.open_entry(binder, entry)?.ok_or_else(missing)?;
        self.entry_at(&inner, rest)
    }

    /// The TPF at a place, or the container itself when it is one.
    pub fn tpf_at(&self, container: &Container, place: Option<&[usize]>) -> Result<Arc<Tpf>> {
        match (&container.kind, place) {
            (Kind::Tpf(tpf), _) => Ok(tpf.clone()),
            (Kind::Binder(_), Some(place)) => {
                let data = self.entry_at(container, place)?;
                Ok(Arc::new(sb_containers::read_file_with::<Tpf>(&data, &self.options)?.0))
            }
            (Kind::Binder(_), None) => Err(AppError::not_found("The file isn't a TPF any more")),
        }
    }

    /// `FILE_Data_Failed_Read_File` for a path.
    pub fn failed(&self, path: &str) -> AppError {
        AppError::not_found(self.words.format("FILE_Data_Failed_Read_File", &[&path]))
    }

    /// The same with what went wrong as its details.
    pub fn failed_with(&self, path: &str, error: &AppError) -> AppError {
        let details = match &error.details {
            Some(details) => format!("{}\n{details}", error.message),
            None => error.message.clone(),
        };
        AppError { code: error.code, ..self.failed(path) }.with_details(details)
    }
}

/// The name of an entry, which some binders don't have.
pub fn name_of(entry: &BinderFileHeader) -> &str {
    entry.name.as_deref().unwrap_or_default()
}

impl Binder {
    pub fn entries(&self) -> &[BinderFileHeader] {
        match self {
            Self::Bnd3(reader) => &reader.files,
            Self::Bnd4(reader) => &reader.files,
            Self::Bxf3(reader) => &reader.files,
            Self::Bxf4(reader) => &reader.files,
        }
    }

    pub fn data(&self, entry: &BinderFileHeader) -> Result<Cow<'_, [u8]>> {
        Ok(match self {
            Self::Bnd3(reader) => reader.read_file(entry)?,
            Self::Bnd4(reader) => reader.read_file(entry)?,
            Self::Bxf3(reader) => reader.read_file(entry)?,
            Self::Bxf4(reader) => reader.read_file(entry)?,
        })
    }
}

/// As the C# program names it: `DCX_KRAK`.
pub fn compression_name(compression: DcxType) -> String {
    let name = serde_json::to_value(compression).ok();
    name.and_then(|name| name.as_str().map(str::to_owned)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_containers() {
        for name in ["/chr/c2010.chrbnd.dcx", "a.BND", "/m/x.tpfbhd", "x.tpf", "x.tpf.dcx", r"N:\a\b.anibnd"] {
            assert!(may_be_container(name), "{name}");
        }
        for name in ["/chr/c2010.flver", "x.tpfbdt", "/a.bnd/x.txt", "tpf", ""] {
            assert!(!may_be_container(name), "{name}");
        }
        assert!(is_header("/m/x.tpfbhd") && is_header("x.BHD.dcx") && !is_header("x.chrbnd"));
    }

    #[test]
    fn the_other_half() {
        assert_eq!(data_path("/map/m10/x.tpfbhd").as_deref(), Some("/map/m10/x.tpfbdt"));
        assert_eq!(data_path(r"a\bhd1.ChrTpfBHD.dcx").as_deref(), Some(r"a\bhd1.ChrTpfbdt.dcx"));
        assert_eq!(data_path("/bhd/x.bnd"), None);
    }
}
