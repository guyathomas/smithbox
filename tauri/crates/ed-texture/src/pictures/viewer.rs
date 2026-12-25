//! What the viewer shows. A sheet can have 16384 pixels on each side, so the page asks for the parts it needs, in the mip level
//! that fits its zoom.

use std::sync::Arc;

use parking_lot::Mutex;
use sb_assets::tpf::{self, TexType};
use sb_assets::Tpf;
use sb_contract::{AppError, Bytes, Part, Registry, Result, TaskContext};
use sb_texture::dds::{Dimension, Metadata, Texture};
use sb_texture::{format_label, get_dds_bytes, part_to_rgba8};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::TextureBank;
use crate::edit::{type_name, OfTexture};

/// How many bytes of textures that were read stay in memory for the next part of them.
const KEPT: usize = 256 << 20;
/// How many pixels a part has at most in each direction.
pub(crate) const LARGEST_PART: usize = 4096;

/// The textures that were shown last, with their headers read.
#[derive(Debug, Default)]
pub struct Pictures(Arc<Mutex<Vec<Shown>>>);

impl Part for Pictures {}

#[derive(Debug, Clone)]
struct Shown {
    /// As in the TPF, so an edited image is another one.
    bytes: Arc<[u8]>,
    texture: Arc<Texture>,
}

impl Shown {
    fn size(&self) -> usize {
        self.texture.images.iter().map(|image| image.pixels().len()).sum()
    }
}

pub(super) fn register(r: &mut Registry) {
    r.task("texture/image/info", |cx, args: OfTexture| {
        let (texture, kind) = shown(&cx, args.texture)?;
        Ok(TextureLevels::new(&texture.metadata, kind))
    });
    r.task("texture/image/pixels", pixels);
}

/// What there is to see of a texture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextureLevels {
    pub format: String,
    /// `Texture`, `Cubemap`, `Volume` or `TextureArray`, as the TPF says.
    pub kind: String,
    /// The mip levels, the largest first.
    pub levels: Vec<TextureLevel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub struct TextureLevel {
    pub width: u32,
    pub height: u32,
    /// The textures of an array, the six faces of each cube, or the slices of a volume, which get fewer with each level.
    pub slices: u32,
}

impl TextureLevels {
    fn new(metadata: &Metadata, kind: TexType) -> Self {
        let level = |level: usize| {
            let size = |length: usize| (length >> level).max(1) as u32;
            let slices = match metadata.dimension {
                Dimension::Texture3D => size(metadata.depth),
                _ => metadata.array_size as u32,
            };
            TextureLevel { width: size(metadata.width), height: size(metadata.height), slices }
        };
        Self {
            format: format_label(metadata.format),
            kind: type_name(kind).to_owned(),
            levels: (0..metadata.mip_levels).map(level).collect(),
        }
    }

    /// The smallest level that still has a pixel for each one on the screen. `zoom` is how many pixels of the screen one of the
    /// largest level takes.
    pub fn level_for(&self, zoom: f64) -> usize {
        // A level half as large is enough at half the zoom
        let deepest = if zoom >= 1.0 { 0.0 } else { (1.0 / zoom.max(f64::MIN_POSITIVE)).log2().floor() };
        (deepest as usize).min(self.levels.len().saturating_sub(1))
    }
}

/// A part of a texture. Its place is in pixels of the largest level.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "TexturePart")]
pub struct PartOf {
    pub texture: u32,
    /// Null for the one that fits the zoom.
    pub level: Option<u32>,
    /// How many pixels of the screen one of the largest level takes.
    pub zoom: f64,
    pub slice: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The answer is five little-endian numbers of 32 bits: the level, and the place and size of the part in pixels of that level.
/// After them come its pixels, four bytes each: red, green, blue and alpha, which isn't multiplied. The part can be smaller than
/// what was asked for: it ends at the edge of the texture and has at most 4096 pixels in each direction.
fn pixels(cx: TaskContext, args: PartOf) -> Result<Bytes> {
    let (texture, kind) = shown(&cx, args.texture)?;
    let metadata = &texture.metadata;
    let levels = TextureLevels::new(metadata, kind);
    let level = args.level.map_or_else(|| levels.level_for(args.zoom), |level| level as usize);
    let missing = || AppError::not_found("The texture has no such mip level or slice");
    let size = levels.levels.get(level).ok_or_else(missing)?;
    let slice = Some(args.slice).filter(|slice| *slice < size.slices).ok_or_else(missing)? as usize;
    let index = match metadata.dimension {
        Dimension::Texture3D => levels.levels[..level].iter().map(|level| level.slices as usize).sum::<usize>() + slice,
        _ => slice * metadata.mip_levels + level,
    };
    let image = texture.images.get(index).ok_or_else(missing)?;

    let range = |start: u32, length: u32, end: usize| {
        let first = (start as usize >> level).min(end - 1);
        let last = (start as usize + length as usize).div_ceil(1 << level).clamp(first + 1, end);
        first..last.min(first + LARGEST_PART)
    };
    let columns = range(args.x, args.width, image.width());
    let rows = range(args.y, args.height, image.height());
    cx.check()?;
    let part = part_to_rgba8(image, columns.clone(), rows.clone()).map_err(failed)?;
    Ok(with_head(&[level, columns.start, rows.start, part.width(), part.height()], part.pixels()))
}

/// Pixels with numbers of 32 bits before them.
pub(crate) fn with_head(head: &[usize], pixels: &[u8]) -> Bytes {
    let mut answer: Vec<u8> = head.iter().flat_map(|number| (*number as u32).to_le_bytes()).collect();
    answer.extend(pixels);
    Bytes(answer)
}

/// A texture with its header read, and what the TPF says it is.
fn shown(cx: &TaskContext, texture: u32) -> Result<(Arc<Texture>, TexType)> {
    let (pictures, source, tpf) = cx.read(|project| {
        let found = project.parts.get::<TextureBank>()?.texture(texture)?;
        Ok((project.parts.get::<Pictures>()?.share(), found.texture.clone(), found.tpf.tpf.clone()))
    })?;
    Ok((pictures.decoded(cx, &tpf, &source)?, source.r#type))
}

impl Pictures {
    /// Another handle to the same pictures, for a task.
    pub(crate) fn share(&self) -> Self {
        Self(self.0.clone())
    }

    /// A texture with its header read.
    pub(crate) fn decoded(&self, cx: &TaskContext, tpf: &Tpf, source: &tpf::Texture) -> Result<Arc<Texture>> {
        let pictures = &self.0;
        let find = |kept: &mut Vec<Shown>| {
            let shown = kept.remove(kept.iter().position(|shown| Arc::ptr_eq(&shown.bytes, &source.bytes))?);
            kept.push(shown.clone());
            Some(shown.texture)
        };
        if let Some(texture) = find(&mut pictures.lock()) {
            return Ok(texture);
        }
        let dds = get_dds_bytes(Some(tpf), source)?;
        cx.check()?;
        let texture = Arc::new(Texture::read_dds(&dds).map_err(failed)?);
        let mut kept = pictures.lock();
        // Another task can have been faster
        if let Some(texture) = find(&mut kept) {
            return Ok(texture);
        }
        kept.push(Shown { bytes: source.bytes.clone(), texture: texture.clone() });
        let mut size: usize = kept.iter().map(Shown::size).sum();
        while size > KEPT && kept.len() > 1 {
            size -= kept.remove(0).size();
        }
        Ok(texture)
    }
}

pub(crate) fn failed(error: impl std::fmt::Display) -> AppError {
    AppError::invalid(format!("The texture can't be shown ({error})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_fits_the_zoom() {
        let metadata = Metadata::texture_2d(sb_assets::tpf::DxgiFormat(28), 1024, 256, 4);
        let levels = TextureLevels::new(&metadata, TexType::Texture);
        assert_eq!(levels.levels[3], TextureLevel { width: 128, height: 32, slices: 1 });
        let level = [8.0, 1.0, 0.75, 0.5, 0.26, 0.25, 0.01, 0.0].map(|zoom| levels.level_for(zoom));
        assert_eq!(level, [0, 0, 0, 1, 1, 2, 3, 3]);
    }
}
