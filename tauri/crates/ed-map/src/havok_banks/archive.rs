//! The binders and folders on the disk.

use std::sync::Arc;

use sb_containers::binder::{Binder, BinderFileHeader, Bxf3Reader, Bxf4Reader, FileFlags};
use sb_containers::{read_file_with, unwrap_dcx, BinderFile, Bnd4, Bxf3, Bxf4, DcxType, ReadOptions};
use sb_contract::{AppError, Result};
use sb_edit::SaveFiles;
use sb_havok::file::read_compendium;
use sb_havok::{HavokCompendium, HavokDocument, HavokFileInfo, HavokProfile};
use sb_io::SoulsFile;
use sb_navmesh::nav_model::BinderKind;
use sb_project::project_model::compress_for_save;
use sb_project::vfs::{FileSystem, Text, VfsPath, WriteReview};

use super::files::Content;
use crate::companion::Fingerprint;
use crate::session::FileKind;

/// What files are read and written with.
#[derive(Clone)]
pub(super) struct Reading {
    pub profile: &'static HavokProfile,
    pub options: ReadOptions,
    pub text: Text,
}

/// What a file of a binder is called in the program. `None` for one that isn't of the kind, such as a compendium.
pub(super) fn listed_name(kind: FileKind, name: &str) -> Option<&str> {
    if kind == FileKind::Navmesh {
        let name = name.rsplit(['\\', '/']).next().unwrap_or(name);
        return name.contains(".hkx").then(|| name.rsplit_once('.').map_or(name, |(stem, _)| stem));
    }
    let (folder, file) = name.split_once('\\').filter(|_| name.contains(".hkx.dcx"))?;
    (!folder.contains('\\') && !file.contains('\\')).then_some(file)
}

/// `x.hkxbdt` of `x.hkxbhd`. `None` for a binder in one file.
pub(super) fn data_path(path: &VfsPath) -> Option<VfsPath> {
    let path = path.has_extension("bhd").then(|| path.as_str())?;
    VfsPath::new(&format!("{}bdt", &path[..path.len() - 3])).ok()
}

/// A binder with its files.
pub(super) enum Container {
    Bnd4(Bnd4, DcxType),
    Bxf3(Bxf3),
    Bxf4(Bxf4),
}

impl Container {
    /// `None` when it isn't there.
    pub fn read(fs: &dyn FileSystem, path: &VfsPath, options: &ReadOptions) -> Result<Option<Self>> {
        let Some(data) = fs.try_read(path)? else { return Ok(None) };
        let Some(data_path) = data_path(path) else {
            let (binder, compression) = read_file_with(&data, options)?;
            return Ok(Some(Self::Bnd4(binder, compression)));
        };
        let Some(contents) = fs.try_read(&data_path)? else { return Ok(None) };
        Ok(Some(match Bxf3::is_bhd(&data, options) {
            true => Self::Bxf3(Bxf3::read_with(&data, &contents, options)?),
            false => Self::Bxf4(Bxf4::read_with(&data, &contents, options)?),
        }))
    }

    pub fn files(&self) -> &[BinderFile] {
        match self {
            Self::Bnd4(binder, _) => binder.files(),
            Self::Bxf3(binder) => binder.files(),
            Self::Bxf4(binder) => binder.files(),
        }
    }

    pub fn files_mut(&mut self) -> &mut Vec<BinderFile> {
        match self {
            Self::Bnd4(binder, _) => binder.files_mut(),
            Self::Bxf3(binder) => binder.files_mut(),
            Self::Bxf4(binder) => binder.files_mut(),
        }
    }

    pub fn write(&self, files: &SaveFiles, review: WriteReview, path: &VfsPath, text: &Text) -> Result<()> {
        let (header, data) = match self {
            Self::Bnd4(binder, compression) => {
                let packed = compress_for_save(binder.to_bytes()?, *compression, text)?;
                return files.write_reviewed(review, &[(path, &packed)]);
            }
            Self::Bxf3(binder) => binder.write()?,
            Self::Bxf4(binder) => binder.write()?,
        };
        let data_path = data_path(path).ok_or_else(|| AppError::internal(format!("{path} isn't a header")))?;
        files.write_reviewed(review, &[(path, &header), (&data_path, &data)])
    }

    /// The types that the binder's files refer to, if it has any.
    pub fn compendium(&self, reading: &Reading) -> Result<Option<Arc<HavokCompendium>>> {
        let is_compendium = |file: &&BinderFile| file.name.as_deref().is_some_and(|name| name.contains(".compendium"));
        let Some(file) = self.files().iter().find(is_compendium) else { return Ok(None) };
        let (plain, _) = unwrap_dcx(&file.bytes, &reading.options)?;
        Ok(Some(Arc::new(read_compendium(&plain, reading.profile)?)))
    }
}

/// The names and IDs of the files in a binder. Reads only its header, as the data can have hundreds of megabytes. `None`
/// when it isn't there.
pub(super) fn list(
    fs: &dyn FileSystem,
    path: &VfsPath,
    kind: FileKind,
    options: &ReadOptions,
) -> Result<Option<Vec<(String, i32)>>> {
    let listed = |files: &[BinderFileHeader]| {
        let of = |file: &BinderFileHeader| Some((listed_name(kind, file.name.as_deref()?)?.to_owned(), file.id));
        Some(files.iter().filter_map(of).collect())
    };
    let is_whole = data_path(path).is_none_or(|data| fs.exists(&data));
    let Some(header) = fs.try_read(path)?.filter(|_| is_whole) else { return Ok(None) };
    if kind == FileKind::Navmesh {
        let reader = sb_containers::binder::Bnd4Reader::new(header.to_vec(), options)?;
        return Ok(listed(&reader.files));
    }
    // The readers want data with a header of its own
    Ok(match Bxf3::is_bhd(&header, options) {
        true => listed(&Bxf3Reader::new(&header, Bxf3::default().write()?.1, options)?.files),
        false => listed(&Bxf4Reader::new(&header, Bxf4::default().write()?.1, options)?.files),
    })
}

/// Reads a Havok file, which can be compressed. The compendium is only asked for when the file refers to one.
pub(super) fn read_document(
    data: &[u8],
    reading: &Reading,
    compendium: Option<&Arc<HavokCompendium>>,
) -> Result<HavokDocument> {
    let (plain, _) = unwrap_dcx(data, &reading.options)?;
    let compendium = compendium.filter(|_| HavokFileInfo::read(&plain).uses_compendium);
    Ok(HavokDocument::read(&plain, reading.profile, compendium)?)
}

/// The bytes of a file as it was read, compressed as `like`. `None` for a file that has none.
fn to_bytes(content: &Content, like: Option<&[u8]>, reading: &Reading) -> Result<Option<Vec<u8>>> {
    Ok(match content {
        Content::Absent | Content::Stored => None,
        Content::Raw(data) => Some(data.to_vec()),
        Content::Document(document) => {
            let compression = like.map(|data| unwrap_dcx(data, &reading.options)).transpose()?;
            let compression = compression.map_or(DcxType::None, |(_, compression)| compression);
            Some(compress_for_save(document.write()?, compression, &reading.text)?)
        }
    })
}

/// Loose files aren't compressed.
pub(super) fn loose_bytes(content: &Content, reading: &Reading) -> Result<Option<Vec<u8>>> {
    to_bytes(content, None, reading)
}

/// Gives a binder what a file has now, and the answer is its ID. `None` when the file isn't in it afterwards.
pub(super) fn put(
    container: &mut Container,
    kind: FileKind,
    name: &str,
    old_id: Option<i32>,
    content: &Content,
    expected: Fingerprint,
    reading: &Reading,
) -> Result<(Option<i32>, Fingerprint)> {
    let is_same = |file: &BinderFile| {
        let listed = file.name.as_deref().and_then(|name| listed_name(kind, name));
        listed.is_some_and(|listed| listed.eq_ignore_ascii_case(name))
    };
    let files = container.files_mut();
    let mut matching = files.iter().filter(|file| is_same(file));
    let current = matching.next();
    if matching.next().is_some() {
        return Err(Fingerprint::changed(&reading.text, name));
    }
    expected.check(current.map(|file| file.bytes.as_slice()), &reading.text, name)?;
    if let Content::Absent = content {
        files.retain(|file| !is_same(file));
        return Ok((None, Fingerprint::default()));
    }
    if let Some(file) = files.iter_mut().find(|file| is_same(file)) {
        if let Some(bytes) = to_bytes(content, Some(&file.bytes), reading)? {
            file.bytes = bytes;
        }
        return Ok((Some(file.id), Fingerprint::of(&file.bytes)));
    }

    // As the others in the binder are
    let sample = files.iter().find(|file| file.name.as_deref().is_some_and(|name| listed_name(kind, name).is_some()));
    let is_free = |id: &i32| files.iter().all(|file| file.id != *id);
    let new = if kind == FileKind::Navmesh {
        let ids = BinderKind::of_name(name).map(BinderKind::ids).ok_or_else(|| {
            AppError::invalid(format!(
                "{name} isn't a name of a nav mesh file that the game knows (n…, o… or q…_0 to _3)"
            ))
        })?;
        let old = old_id.filter(|id| ids.contains(id) && is_free(id));
        let next = files.iter().map(|file| file.id).filter(|id| ids.contains(id)).max().map_or(ids.start, |id| id + 1);
        let id = old.or(Some(next).filter(|id| ids.contains(id))).ok_or_else(|| {
            AppError::invalid(format!("The binder has no free ID for {name} from {} to {}", ids.start, ids.end - 1))
        })?;
        let sample = sample.or(files.first());
        let folder = sample.and_then(|file| file.name.as_deref()).and_then(|name| name.rsplit_once('\\'));
        let path = folder.map_or_else(|| format!("{name}.hkx"), |(folder, _)| format!("{folder}\\{name}.hkx"));
        let bytes = to_bytes(content, None, reading)?.unwrap_or_default();
        BinderFile::new(sample.map_or(FileFlags::FLAG1, |file| file.flags), id, Some(path), bytes)
    } else {
        let sample = sample.ok_or_else(|| AppError::invalid("The binder has no collision to make another one like"))?;
        let folder = sample.name.as_deref().and_then(|name| name.split_once('\\')).map_or("", |(folder, _)| folder);
        let next = files.iter().map(|file| file.id).max().map_or(0, |id| id + 1);
        let id = old_id.filter(is_free).unwrap_or(next);
        let bytes = to_bytes(content, Some(&sample.bytes), reading)?.unwrap_or_default();
        let mut file = BinderFile::new(sample.flags, id, Some(format!("{folder}\\{name}")), bytes);
        file.compression_type = sample.compression_type;
        file
    };
    let id = new.id;
    let fingerprint = Fingerprint::of(&new.bytes);
    files.push(new);
    Ok((Some(id), fingerprint))
}
