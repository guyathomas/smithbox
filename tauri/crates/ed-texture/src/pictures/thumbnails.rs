//! Small pictures of textures by the path of their container, open or not. Of an open one they show what isn't saved yet.

use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use sb_assets::tpf::Texture;
use sb_assets::Tpf;
use sb_containers::{unwrap_dcx, BinderFileHeader};
use sb_contract::services::thumbnails::{Picture, PictureOf, Thumbnails};
use sb_contract::{AppError, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_texture::{get_dds_bytes, thumbnail};

use crate::bank::{Container, Opened, Reader, TextureBank};
use crate::edit::{same_name, split_name};

/// How many pictures are kept.
const KEPT: usize = 64;
const LARGEST: u32 = 1024;

/// Answers for [`PictureOf::Texture`].
#[derive(Default)]
pub struct TextureThumbnails {
    /// Held while a container is read, one at a time: they can be very large.
    reading: Mutex<()>,
    /// The one used last is at the end.
    kept: Mutex<Vec<Kept>>,
}

struct Kept {
    key: Key,
    /// Also why there is none, so that nothing is read again for that.
    picture: Result<Picture>,
}

#[derive(Clone)]
struct Key {
    subject: PictureOf,
    size: u32,
    source: Source,
}

/// What a picture was made from. When that is another one, so is the picture.
#[derive(Clone)]
enum Source {
    /// The image of an open container.
    Open(Arc<[u8]>),
    /// A file, with the project and the version of its files.
    File(u32, u32),
}

impl Key {
    fn is(&self, other: &Self) -> bool {
        let is_same = match (&self.source, &other.source) {
            (Source::Open(own), Source::Open(other)) => Arc::ptr_eq(own, other),
            (Source::File(..), Source::Open(_)) | (Source::Open(_), Source::File(..)) => false,
            (Source::File(project, version), Source::File(other, other_version)) => {
                (project, version) == (other, other_version)
            }
        };
        is_same && self.size == other.size && self.subject == other.subject
    }
}

impl TextureThumbnails {
    fn find(&self, key: &Key) -> Option<Result<Picture>> {
        let mut kept = self.kept.lock();
        let at = kept.iter().position(|kept| kept.key.is(key))?;
        let found = kept.remove(at);
        let picture = found.picture.clone();
        kept.push(found);
        Some(picture)
    }

    fn keep(&self, key: Key, picture: Result<Picture>) -> Result<Picture> {
        let mut kept = self.kept.lock();
        if kept.len() == KEPT {
            kept.remove(0);
        }
        kept.push(Kept { key, picture: picture.clone() });
        picture
    }
}

impl Thumbnails for TextureThumbnails {
    fn picture(&self, cx: &TaskContext, subject: &PictureOf, size: u32) -> Result<Option<Picture>> {
        let PictureOf::Texture { path, name } = subject else { return Ok(None) };
        let size = size.clamp(1, LARGEST);
        let path = VfsPath::new(path)?;
        let name = name.as_deref();
        let (reader, open, version) = cx.read(|project| {
            // The editor needn't be loaded
            let container = project.parts.get::<TextureBank>().ok().and_then(|bank| bank.find(&path));
            let version = project.parts.get::<ProjectModel>()?.files.status_version();
            Ok((Reader::new(project)?, container.map(|container| in_open(container, name)), version))
        })?;
        let (source, open) = match open {
            Some(found) => {
                let (tpf, texture) = found.ok_or_else(|| missing(name, &path))?;
                (Source::Open(texture.bytes.clone()), Some((tpf, texture)))
            }
            None => (Source::File(cx.project()?.0, version), None),
        };
        let key = Key { subject: subject.clone(), size, source };
        if let Some(picture) = self.find(&key) {
            return picture.map(Some);
        }
        if let Some((tpf, texture)) = open {
            return self.keep(key, picture_of(&tpf, &texture, size)).map(Some);
        }

        let _reading = loop {
            cx.check()?;
            if let Some(reading) = self.reading.try_lock_for(Duration::from_millis(100)) {
                break reading;
            }
        };
        // Another one can have made it while this one waited
        if let Some(picture) = self.find(&key) {
            return picture.map(Some);
        }
        let found = in_file(cx, &reader, &path, name);
        cx.check()?;
        let picture = found.and_then(|(tpf, texture)| picture_of(&tpf, &texture, size));
        self.keep(key, picture).map(Some)
    }
}

fn missing(name: Option<&str>, path: &VfsPath) -> AppError {
    let name = name.map_or("a texture".to_owned(), |name| format!("the texture {name}"));
    AppError::not_found(format!("{} doesn't have {name}", path.as_str()))
}

fn picture_of(tpf: &Tpf, texture: &Texture, size: u32) -> Result<Picture> {
    let failed = |error: sb_texture::CodecError| AppError::invalid(format!("The texture can't be shown ({error})"));
    let dds = get_dds_bytes(Some(tpf), texture)?;
    let texture = sb_texture::dds::Texture::read_dds(&dds).map_err(failed)?;
    let image = thumbnail(&texture, size as usize).map_err(failed)?;
    Ok(Picture { width: image.width() as u32, height: image.height() as u32, rgba: image.into_pixels() })
}

/// The texture with this name, or the first one.
fn in_tpf(tpf: &Tpf, name: Option<&str>) -> Option<Texture> {
    tpf.textures.iter().find(|texture| name.is_none_or(|name| same_name(&texture.name, name))).cloned()
}

fn in_open(container: &Container, name: Option<&str>) -> Option<(Arc<Tpf>, Texture)> {
    container.tpfs().find_map(|(_, content)| Some((content.tpf.clone(), in_tpf(&content.tpf, name)?)))
}

/// Reads only as much of the container as it takes.
fn in_file(cx: &TaskContext, reader: &Reader, path: &VfsPath, name: Option<&str>) -> Result<(Arc<Tpf>, Texture)> {
    let opened = reader.open(reader.files.fs(), path)?;
    let found = |tpf: Tpf| in_tpf(&tpf, name).map(|texture| (Arc::new(tpf), texture));
    if let Opened::Loose(data, _) = &opened {
        return found(reader.tpf(path.file_name(), data)?).ok_or_else(|| missing(name, path));
    }
    let file_name = |file: &BinderFileHeader| file.name.clone().unwrap_or_default();
    // Of the packed ones each texture has a TPF with its name
    let is_named = |file: &&BinderFileHeader| name.is_some_and(|name| same_name(split_name(&file_name(file)).1, name));
    let tpfs = || opened.headers().iter().filter(|file| crate::bank::is_tpf_name(&file_name(file)));
    let (named, others): (Vec<_>, Vec<_>) = tpfs().partition(is_named);
    for file in named.into_iter().chain(others) {
        cx.check()?;
        let data = opened.data_of(file, &reader.options)?;
        // One that can't be read doesn't hide the others
        let Ok((data, _)) = unwrap_dcx(&data, &reader.options) else { continue };
        if data.is_empty() {
            continue;
        }
        if let Some(found) = reader.tpf(&file_name(file), &data).ok().and_then(found) {
            return Ok(found);
        }
    }
    Err(missing(name, path))
}
