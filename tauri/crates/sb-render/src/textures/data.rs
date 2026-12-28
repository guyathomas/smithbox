use std::sync::Arc;

use sb_assets::tpf::{Dds, HeaderDxt10, Platform, Texture};
use wgpu::{Extent3d, TextureFormat};

use super::formats::{self, is_vertex_animation, Change};
use super::ps4;

/// No card takes larger textures, and with it nothing below overflows
const MAX_SIDE: i32 = 1 << 16;

/// The three tables a texture can be in
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextureKind {
    D2,
    Cube,
    Volume,
}

/// The sizes of block-compressed textures that are taken
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sizes {
    /// Blocks are filled up. For the Texture Viewer, the icons of the Param Editor, previews, and without a project
    Any,
    /// Only whole blocks or powers of two. The C# does so for the maps and models of an open project, and finds out by which
    /// editor is in front when the texture is loaded. Here whoever asks for the texture says it: the resource manager for
    /// what a map or model needs.
    WholeBlocks,
}

/// Textures that are left out on purpose, as in the C#. The default of its table is shown instead, and nobody needs to be
/// told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NotShown {
    #[error("textures of {0:?} aren't")]
    Platform(Platform),
    /// The C# has their first slice in the table of volumes, which can't hold it
    #[error("volumes of the PS4 aren't")]
    Ps4Volume,
    #[error("it has half floats")]
    HalfFloats,
    #[error("it has 24 bits per pixel")]
    Rgb24,
    #[error("its size of {width} x {height} isn't in whole blocks")]
    Size { width: u32, height: u32 },
}

#[derive(Debug, thiserror::Error)]
pub enum TextureError {
    #[error("the texture isn't shown: {0}")]
    NotShown(#[from] NotShown),
    #[error("the texture has an unknown format: {0}")]
    UnknownFormat(String),
    #[error("a texture can't have a size of {0} x {1} x {2}")]
    Size(i32, i32, i32),
    #[error("a cube can't have sides of {0} x {1}")]
    NotSquare(u32, u32),
    #[error("the texture has less data ({0} bytes) than it needs")]
    TooShort(usize),
    #[error(transparent)]
    File(#[from] sb_io::Error),
}

/// A texture as a graphics card takes it. Made without one, on any thread.
#[derive(Clone)]
pub struct TextureData {
    pub kind: TextureKind,
    pub format: TextureFormat,
    /// As the file says. That of a compressed texture may not be in whole blocks, see [`TextureData::size`].
    pub width: u32,
    pub height: u32,
    /// 1 unless it is a volume
    pub depth: u32,
    pub levels: u32,
    /// A PC file with the old header of BC1, which can't say whether it holds colours. It counts as sRGB unless the TPF
    /// says otherwise, but the paint masks of Armored Core 6 are such files and hold linear values.
    pub legacy_srgb_bc1: bool,
    pub(super) bytes: Arc<[u8]>,
    /// The first level of the first layer, which is followed by its other levels, then the next layer
    pub(super) start: usize,
    /// From one layer to the next. The file can have levels in between that aren't shown.
    pub(super) layer_size: usize,
}

/// How the bytes of one level are laid out
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Level {
    /// In whole blocks, as copies to a texture must be
    pub(super) size: Extent3d,
    pub(super) bytes_per_row: u32,
    pub(super) rows: u32,
}

impl Level {
    /// Level `index` of a texture whose first is of `size`
    pub(super) fn new(format: TextureFormat, size: Extent3d, index: u32) -> Self {
        let (block_width, block_height) = format.block_dimensions();
        let side = |side: u32| (side >> index).max(1);
        let blocks = side(size.width).div_ceil(block_width);
        let rows = side(size.height).div_ceil(block_height);
        Self {
            size: Extent3d {
                width: blocks * block_width,
                height: rows * block_height,
                depth_or_array_layers: side(size.depth_or_array_layers),
            },
            bytes_per_row: blocks * block_size(format),
            rows,
        }
    }

    pub(super) fn byte_size(&self) -> usize {
        self.bytes_per_row as usize * self.rows as usize * self.size.depth_or_array_layers as usize
    }
}

/// Bytes per block, or per pixel
pub(super) fn block_size(format: TextureFormat) -> u32 {
    format.block_copy_size(None).expect("a color format")
}

/// Levels from the largest side down to one pixel
pub(super) fn full_chain(size: Extent3d) -> u32 {
    size.width.max(size.height).max(size.depth_or_array_layers).max(1).ilog2() + 1
}

impl TextureData {
    /// Reads a texture of a TPF of any platform the C# shows.
    pub fn from_tpf(texture: &Texture, sizes: Sizes) -> Result<Self, TextureError> {
        match texture.platform {
            Platform::Pc => Self::from_dds(texture, texture.bytes.clone(), sizes),
            Platform::Ps3 | Platform::NintendoSwitch2 => Self::from_dds(texture, texture.headerize()?, sizes),
            Platform::Ps4 => ps4::read(texture),
            other => Err(NotShown::Platform(other).into()),
        }
    }

    /// Reads the DDS file of a texture, or the one that was made for it.
    pub(super) fn from_dds(texture: &Texture, bytes: Arc<[u8]>, sizes: Sizes) -> Result<Self, TextureError> {
        let dds = Dds::from_bytes(&bytes)?;
        let is_volume =
            dds.is_volume() || dds.header10.as_ref().is_some_and(|h| h.resource_dimension == HeaderDxt10::TEXTURE3D);
        let kind = match (dds.is_cubemap(), is_volume) {
            (true, _) => TextureKind::Cube,
            (false, true) => TextureKind::Volume,
            (false, false) => TextureKind::D2,
        };
        // Often 0 for volumes with one slice
        let depth = if kind == TextureKind::Volume { dds.dw_depth.max(1) } else { 1 };
        let (format, change) = formats::of_dds(&dds, texture)?;
        let size = check_size(kind, dds.dw_width, dds.dw_height, depth)?;
        // The other levels of such a texture don't fit the image. Animations and volumes are as large as what they hold
        if sizes == Sizes::WholeBlocks
            && format.is_compressed()
            && !(size.width.is_power_of_two() && size.height.is_power_of_two())
            && !(size.width.is_multiple_of(4) && size.height.is_multiple_of(4))
            && kind != TextureKind::Volume
            && !is_vertex_animation(&texture.name)
            && !texture.name.contains("compass")
        {
            return Err(NotShown::Size { width: size.width, height: size.height }.into());
        }
        let mut data = Self::new(kind, format, size);
        data.set_pixels(change, bytes, dds.data_offset(), dds.dw_mip_map_count)?;
        data.legacy_srgb_bc1 = texture.platform != Platform::Ps3
            && dds.ddspf.dw_four_cc == "DXT1"
            && format == TextureFormat::Bc1RgbaUnormSrgb;
        Ok(data)
    }

    /// Without pixels yet
    pub(super) fn new(kind: TextureKind, format: TextureFormat, size: Extent3d) -> Self {
        let Extent3d { width, height, depth_or_array_layers: depth } = size;
        let bytes = Arc::default();
        Self { kind, format, width, height, depth, levels: 0, legacy_srgb_bc1: false, bytes, start: 0, layer_size: 0 }
    }

    /// Takes the pixels from `start` on, and as many levels as there are
    pub(super) fn set_pixels(
        &mut self,
        change: Change,
        bytes: Arc<[u8]>,
        start: usize,
        declared_levels: i32,
    ) -> Result<(), TextureError> {
        (self.bytes, self.start) = change.apply(bytes, start);
        self.find_levels(declared_levels);
        if self.levels == 0 {
            return Err(TextureError::TooShort(self.bytes.len() - self.start));
        }
        Ok(())
    }

    /// Finds the levels that can be shown of those the header declares. It can't be trusted: volumes of the games and files
    /// of image editors say 0, and some files end before their levels do.
    fn find_levels(&mut self, declared: i32) {
        let in_file = Extent3d { width: self.width, height: self.height, depth_or_array_layers: self.depth };
        let count = declared.max(1).unsigned_abs().min(full_chain(in_file));
        let levels: Vec<Level> = (0..count).map(|index| Level::new(self.format, in_file, index)).collect();
        let ends = levels.iter().scan(0, |end, level| {
            *end += level.byte_size();
            Some(*end)
        });
        let ends: Vec<usize> = ends.collect();

        let available = self.bytes.len() - self.start;
        let layers = self.layers() as usize;
        let declared_size = ends[ends.len() - 1];
        let last_layer = declared_size * (layers - 1);
        let room = if ends.iter().any(|end| end * layers == available) || available < last_layer + ends[0] {
            // The header counts levels that aren't there in any layer
            self.layer_size = ends.iter().copied().filter(|&end| end <= available / layers).max().unwrap_or(0);
            available / layers
        } else {
            // All are there, but for the last layer if the file ends early
            self.layer_size = declared_size;
            available - last_layer
        };
        // The levels of a size that isn't in whole blocks can have fewer blocks than those of the filled up image
        let is_shown =
            |&(index, level): &(u32, &Level)| ends[index as usize] <= room && *level == self.level_layout(index);
        self.levels = (0..).zip(&levels).take_while(is_shown).count() as u32;
    }

    /// A volume of colours that weren't read from a file, along x, then y, then z. In half precision, as not every graphics
    /// card can blend between more exact ones.
    ///
    /// # Panics
    /// Each dimension must be a positive texture size and each cell needs exactly one colour.
    pub fn volume([width, height, depth]: [u32; 3], colors: &[[f32; 4]]) -> Self {
        assert!([width, height, depth].iter().all(|side| (1..=MAX_SIDE as u32).contains(side)));
        assert_eq!(colors.len() as u64, u64::from(width) * u64::from(height) * u64::from(depth));
        let bytes: Arc<[u8]> =
            colors.iter().flatten().flat_map(|part| half::f16::from_f32(*part).to_le_bytes()).collect();
        Self {
            kind: TextureKind::Volume,
            format: TextureFormat::Rgba16Float,
            width,
            height,
            depth,
            levels: 1,
            legacy_srgb_bc1: false,
            layer_size: bytes.len(),
            bytes,
            start: 0,
        }
    }

    /// Of the first level, in whole blocks. Volumes have their depth here, others 1.
    pub fn size(&self) -> Extent3d {
        let size = Extent3d { width: self.width, height: self.height, depth_or_array_layers: self.depth };
        size.physical_size(self.format)
    }

    /// 6 for cubes, else 1
    pub fn layers(&self) -> u32 {
        if self.kind == TextureKind::Cube {
            6
        } else {
            1
        }
    }

    pub(super) fn level_layout(&self, level: u32) -> Level {
        Level::new(self.format, self.size(), level)
    }

    /// The bytes of a level of a layer, without gaps between rows of blocks or slices of a volume. Empty if there is none.
    pub fn level(&self, layer: u32, level: u32) -> &[u8] {
        if layer >= self.layers() || level >= self.levels {
            return &[];
        }
        let size = |level| self.level_layout(level).byte_size();
        let start = self.start + layer as usize * self.layer_size + (0..level).map(size).sum::<usize>();
        &self.bytes[start..start + size(level)]
    }
}

pub(super) fn check_size(kind: TextureKind, width: i32, height: i32, depth: i32) -> Result<Extent3d, TextureError> {
    if [width, height, depth].iter().any(|side| !(1..=MAX_SIDE).contains(side)) {
        return Err(TextureError::Size(width, height, depth));
    }
    let [width, height, depth_or_array_layers] = [width, height, depth].map(i32::unsigned_abs);
    if kind == TextureKind::Cube && width != height {
        return Err(TextureError::NotSquare(width, height));
    }
    Ok(Extent3d { width, height, depth_or_array_layers })
}
