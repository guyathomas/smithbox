//! Textures of the PS4 (Bloodborne, Dark Souls 3, Sekiro).

use sb_assets::tpf::{TexType, Texture};

use super::data::{block_size, check_size, full_chain, Level};
use super::{formats, NotShown, Sizes, TextureData, TextureError, TextureKind};

/// Every level is stored in whole tiles of 8 x 8 blocks (or pixels, if it isn't compressed), one row of tiles after another
const TILE: u32 = 8;
/// What a level takes at least in a texture of several images
const LEAST_SIZE: usize = 0x400;

pub(super) fn read(texture: &Texture) -> Result<TextureData, TextureError> {
    let header = match (&texture.header, texture.bytes.get(..4)) {
        (Some(header), start) if start != Some(b"DDS ") && start != Some(b"GNF ") => header,
        // It is a DDS file already, or this says what is wrong
        _ => return TextureData::from_dds(texture, texture.headerize()?, Sizes::Any),
    };
    let (kind, images) = match texture.r#type {
        TexType::Texture => (TextureKind::D2, 1),
        // The first one is shown
        TexType::TextureArray => (TextureKind::D2, usize::try_from(header.texture_count).unwrap_or(1).max(1)),
        // With room for 8 faces
        TexType::Cubemap => (TextureKind::Cube, 8),
        TexType::Volume => return Err(NotShown::Ps4Volume.into()),
    };
    let (format, change) = formats::of_dxgi(header.dxgi_format as u32)?;
    let size = check_size(kind, header.width.into(), header.height.into(), 1)?;
    let mut data = TextureData::new(kind, format, size);
    let full = full_chain(data.size());
    data.levels = if texture.mipmaps == 0 { full } else { full.min(texture.mipmaps.into()) };
    data.layer_size = (0..data.levels).map(|level| data.level_layout(level).byte_size()).sum();

    let format = change.format_before(format);
    let block_size = block_size(format);
    let levels: Vec<Level> = (0..data.levels).map(|level| Level::new(format, data.size(), level)).collect();
    // Sizes that aren't powers of two can be stored as if they were the next one, for example 680 x 677 as 1024 x 1024.
    // Only the length of the data shows it.
    let layers = data.layers() as usize;
    let [rounded, powered] = [false, true].map(|powers| Layout::new(&levels, block_size, layers, images, powers));
    let length = texture.bytes.len();
    let is_rounded = length == rounded.length || length < powered.needed;
    let layout = if is_rounded { rounded } else { powered };
    if layout.needed > length {
        return Err(TextureError::TooShort(length));
    }

    let mut bytes = Vec::with_capacity(data.layer_size * layers);
    for layer in 0..layers {
        for (level, stored) in levels.iter().zip(&layout.levels) {
            let tiles = &texture.bytes[stored.start + layer * stored.size..];
            untile(tiles, stored.tiles_across, level, block_size, &mut bytes);
        }
    }
    (data.bytes, data.start) = change.apply(bytes.into(), 0);
    Ok(data)
}

/// Where the tiles are. A level of all images comes before the next level.
///
/// The C# renderer takes all levels of an image to come first, so its cubes with levels show pixels of other faces. The C#
/// library that also writes such files knows better (Headerizer.cs).
struct Layout {
    levels: Vec<StoredLevel>,
    length: usize,
    /// The length without what follows the last image that is shown
    needed: usize,
}

struct StoredLevel {
    /// Of the first image
    start: usize,
    /// Of each image
    size: usize,
    tiles_across: u32,
}

impl Layout {
    fn new(levels: &[Level], block_size: u32, shown: usize, images: usize, powers: bool) -> Self {
        let least = if images > 1 && levels.len() > 1 { LEAST_SIZE } else { 0 };
        let tiles = |blocks: u32| if powers { blocks.next_power_of_two() } else { blocks }.div_ceil(TILE);
        let mut layout = Self { levels: Vec::new(), length: 0, needed: 0 };
        for level in levels {
            let tiles_across = tiles(level.bytes_per_row / block_size);
            let size = (tiles_across * tiles(level.rows)) as usize * (TILE * TILE * block_size) as usize;
            let size = size.max(least);
            let start = layout.length;
            layout.levels.push(StoredLevel { start, size, tiles_across });
            // A damaged header can count any number of images
            layout.needed = start.saturating_add(size.saturating_mul(shown));
            layout.length = start.saturating_add(size.saturating_mul(images));
        }
        layout
    }
}

/// Adds the blocks of a level in rows. Those of a tile are in Z-order: right, down and back left, then the same with groups
/// of four and of sixteen.
fn untile(tiles: &[u8], tiles_across: u32, level: &Level, block_size: u32, bytes: &mut Vec<u8>) {
    let spread = |place: u32| place & 1 | (place & 2) << 1 | (place & 4) << 2;
    for row in 0..level.rows {
        for column in 0..level.bytes_per_row / block_size {
            let tile = row / TILE * tiles_across + column / TILE;
            let block = tile * TILE * TILE + (spread(row) << 1 | spread(column));
            let start = block as usize * block_size as usize;
            bytes.extend_from_slice(&tiles[start..start + block_size as usize]);
        }
    }
}
