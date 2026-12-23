//! Small pictures of textures (`MaterialTexturePreviews.cs`). The index says where a texture is, and only that file is
//! read.

use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use sb_assets::tpf::DxgiFormat;
use sb_assets::Tpf;
use sb_containers::{unwrap_dcx, BinderFileHeader, Bxf3Reader, Bxf4Reader};
use sb_contract::{AppError, Part, Result, TaskContext};
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{FileSystem, VfsPath};
use sb_settings::{Localization, Settings};
use sb_texture::dds::Texture;
use sb_texture::{convert, decompress, is_compressed, is_srgb, resize, write_image_file, ExportFormat, Image};

use super::textures::{texture_name, TextureIndex};
use super::tpf_names::{texture_names, TPFS};
use crate::bank::text_of;
use crate::containers::Containers;
use crate::material::{name_key, same_name};

/// How many pictures are kept.
const KEPT: usize = 48;
const SMALLEST: u32 = 16;
const LARGEST: u32 = 1024;

const RGBA8: DxgiFormat = DxgiFormat(28);
const RGBA8_SRGB: DxgiFormat = DxgiFormat(29);

/// The pictures that were made last.
#[derive(Default)]
pub struct TexturePreviews(Arc<Inner>);

impl Part for TexturePreviews {}

#[derive(Default)]
struct Inner {
    /// Held while a container is read, one at a time: those with textures can be very large.
    reading: Mutex<()>,
    /// The one used last is at the end.
    kept: Mutex<Vec<Preview>>,
}

struct Preview {
    name: Vec<u16>,
    size: u32,
    /// Also that there is none, so that nothing is read again for that.
    picture: Result<Arc<Vec<u8>>>,
}

impl Inner {
    fn find(&self, name: &[u16], size: u32) -> Option<Result<Arc<Vec<u8>>>> {
        let mut kept = self.kept.lock();
        let at = kept.iter().position(|preview| preview.name == name && preview.size == size)?;
        let preview = kept.remove(at);
        let picture = preview.picture.clone();
        kept.push(preview);
        Some(picture)
    }

    fn keep(&self, preview: Preview) {
        let mut kept = self.kept.lock();
        if kept.len() == KEPT {
            kept.remove(0);
        }
        kept.push(preview);
    }
}

/// A picture of a texture, not larger than `size` pixels in either direction and never enlarged: the width and height of the
/// texture itself, as two little-endian numbers of 32 bits, and a PNG file after them.
pub(super) fn preview(cx: &TaskContext, name: &str, size: u32, reload: bool) -> Result<Vec<u8>> {
    let size = size.clamp(SMALLEST, LARGEST);
    let name = texture_name(name);
    let (previews, paths, model, settings, text) = cx.read(|project| {
        let parts = &project.parts;
        let paths: Vec<_> = parts.get::<TextureIndex>()?.containers(name).map(str::to_owned).collect();
        let shared = &project.shared;
        Ok((
            parts.get::<TexturePreviews>()?.0.clone(),
            paths,
            parts.get::<ProjectModel>()?.clone(),
            shared.get::<Settings>(),
            text_of(shared.get::<Localization>()),
        ))
    })?;
    let key = name_key(name);
    if reload {
        previews.kept.lock().retain(|preview| preview.name != key);
    }
    if paths.is_empty() {
        return Err(AppError::not_found(text("MAT_Texture_Preview_Not_Found", &[])));
    }
    let _reading = loop {
        // Another one can have made it while this one waited
        if let Some(picture) = previews.find(&key, size) {
            return Ok(picture?.to_vec());
        }
        cx.check()?;
        if let Some(reading) = previews.reading.try_lock_for(Duration::from_millis(100)) {
            break reading;
        }
    };
    if let Some(picture) = previews.find(&key, size) {
        return Ok(picture?.to_vec());
    }

    let containers = Containers::new(model.descriptor.project_type, &settings)?;
    let mut picture = Err(AppError::not_found(text("MAT_Texture_Preview_Failed", &[name])));
    for path in paths {
        cx.check()?;
        let found = VfsPath::new(&path).and_then(|path| find(model.files.fs(), &path, name, &containers));
        match found.and_then(|dds| dds.map(|dds| picture_of(&dds, size)).transpose()) {
            Ok(Some(found)) => {
                picture = Ok(Arc::new(found));
                break;
            }
            Ok(None) => {}
            Err(error) => {
                tracing::error!("{}: {error}", text("MAT_Texture_Preview_Failed", &[name]));
                break;
            }
        }
    }
    previews.keep(Preview { name: key, size, picture: picture.clone() });
    Ok(picture?.to_vec())
}

/// The texture as a DDS file.
fn find(fs: &dyn FileSystem, path: &VfsPath, name: &str, containers: &Containers) -> Result<Option<Arc<[u8]>>> {
    let Some(data) = fs.try_read(path)? else { return Ok(None) };
    if path.has_extension("tpfbhd") {
        let packed = VfsPath::new(&format!("{}bdt", &path.as_str()[..path.as_str().len() - 3]))?;
        let Some(textures) = fs.try_read(&packed)? else { return Ok(None) };
        let is_it = |file: &&BinderFileHeader| same_name(texture_name(file.name.as_deref().unwrap_or_default()), name);
        // Each texture has a file of its own
        return if containers.are_old() {
            let reader = Bxf3Reader::new(&data, textures.to_vec(), &containers.options)?;
            let Some(file) = reader.files.iter().find(is_it) else { return Ok(None) };
            in_tpf(&reader.read_file(file)?, name, containers)
        } else {
            let reader = Bxf4Reader::new(&data, textures.to_vec(), &containers.options)?;
            let Some(file) = reader.files.iter().find(is_it) else { return Ok(None) };
            in_tpf(&reader.read_file(file)?, name, containers)
        };
    }

    let mut found = Ok(None);
    let _ = containers.each_file(&data, &TPFS, &mut |_, data| {
        let names = texture_names(data).unwrap_or_default();
        if names.iter().any(|other| same_name(texture_name(other), name)) {
            found = in_tpf(data, name, containers);
        }
        match found {
            Ok(None) => ControlFlow::Continue(()),
            _ => ControlFlow::Break(()),
        }
    })?;
    found
}

fn in_tpf(data: &[u8], name: &str, containers: &Containers) -> Result<Option<Arc<[u8]>>> {
    let (data, _) = unwrap_dcx(data, &containers.options)?;
    if data.is_empty() {
        return Ok(None);
    }
    let tpf = Tpf::from_bytes(&data)?;
    let texture = tpf.textures.iter().find(|texture| same_name(texture_name(&texture.name), name));
    Ok(texture.map(|texture| texture.headerize()).transpose()?)
}

fn picture_of(dds: &[u8], size: u32) -> Result<Vec<u8>> {
    let failed = |error: &dyn std::fmt::Display| AppError::invalid(error.to_string());
    let texture = Texture::read_dds(dds).map_err(|error| failed(&error))?;
    let (width, height) = (texture.metadata.width, texture.metadata.height);
    let scale = (f64::from(size) / width.max(height).max(1) as f64).min(1.0);
    let scaled = |length: usize| ((length as f64 * scale).round() as usize).max(1);
    let (small_width, small_height) = (scaled(width), scaled(height));

    // The smallest of its mip levels that is large enough, so that little has to be decoded
    let levels = texture.images.iter().filter(|image| image.width() >= small_width && image.height() >= small_height);
    let level = levels.min_by_key(|image| image.width() * image.height());
    let level = level.ok_or_else(|| AppError::invalid("The texture has no image"))?;
    let mut image = rgba(level).map_err(|error| failed(&error))?;
    while image.width() >= small_width * 2 && image.height() >= small_height * 2 {
        let (width, height) = (image.width() / 2, image.height() / 2);
        image = resize(&image, width, height).map_err(|error| failed(&error))?;
    }
    if (image.width(), image.height()) != (small_width, small_height) {
        image = resize(&image, small_width, small_height).map_err(|error| failed(&error))?;
    }

    let mut picture = Vec::new();
    for length in [width, height] {
        picture.extend(u32::try_from(length).unwrap_or(u32::MAX).to_le_bytes());
    }
    picture.extend(write_image_file(&image, ExportFormat::Png).map_err(|error| failed(&error))?);
    Ok(picture)
}

/// The colours stay in the colour space they are stored in, which is what a screen shows.
fn rgba(image: &Image) -> sb_texture::Result<Image> {
    let format = image.format();
    let target = if is_srgb(format) { RGBA8_SRGB } else { RGBA8 };
    match format {
        format if format == target => Ok(image.clone()),
        format if is_compressed(format) => decompress(image, target),
        _ => convert(image, target),
    }
}
