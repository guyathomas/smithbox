//! Textures of the PS4 (Bloodborne, Dark Souls 3, Sekiro).

use sb_assets::tpf::{Dds, TexType, Texture};
use wgpu::{Extent3d, TextureFormat};

use super::data::{block_size, check_size, full_chain, Level};
use super::{formats, NotShown, Sizes, TextureData, TextureError, TextureKind};

/// Every level of blocks is stored in whole tiles of 8 x 8, one row of tiles after another
const TILE: u32 = 32;
const TILE_BLOCKS: u32 = 8;

pub(super) fn read(texture: &Texture) -> Result<TextureData, TextureError> {
    let kind = match texture.r#type {
        TexType::Cubemap => TextureKind::Cube,
        TexType::Volume => return Err(NotShown::Ps4Volume.into()),
        TexType::Texture | TexType::TextureArray => TextureKind::D2,
    };
    let Some(header) = &texture.header else {
        // It is a DDS file after all, or this says what is wrong
        return TextureData::from_dds(texture, texture.headerize()?, Sizes::Any);
    };
    let (format, change) = formats::of_dxgi(header.dxgi_format as u32)?;
    let size = check_size(kind, header.width.into(), header.height.into(), 1)?;
    let mut data = TextureData::new(kind, format, size);
    if format.is_compressed() {
        read_blocks(texture, &mut data)?;
    } else {
        // The C# can only read those that are 16 pixels wide, as tables for colour grading are
        let bytes = texture.headerize()?;
        let dds = Dds::from_bytes(&bytes)?;
        data.set_pixels(change, bytes, dds.data_offset(), dds.dw_mip_map_count)?;
    }
    Ok(data)
}

fn read_blocks(texture: &Texture, data: &mut TextureData) -> Result<(), TextureError> {
    let full = full_chain(data.size());
    data.levels = if texture.mipmaps == 0 { full } else { full.min(texture.mipmaps.into()) };
    let levels: Vec<Level> = (0..data.levels).map(|level| data.level_layout(level)).collect();

    // Sizes that aren't powers of two are stored as if they were the next one, for example 680 x 677 as 1024 x 1024. Only
    // the length of the data shows it.
    let [rounded, powered] = [false, true].map(|powers| {
        let stored: Vec<Level> = levels.iter().map(|level| stored(data.format, level, powers)).collect();
        let length = stored.iter().map(Level::byte_size).sum::<usize>() * data.layers() as usize;
        (stored, length)
    });
    let length = texture.bytes.len();
    let has_powers = rounded.1 != length && powered.1 != rounded.1 && powered.1 <= length;
    let (stored, needed) = if has_powers { powered } else { rounded };
    if needed > length {
        return Err(TextureError::TooShort(length));
    }

    let block_size = block_size(data.format) as usize;
    let chain: usize = levels.iter().map(Level::byte_size).sum();
    let mut bytes = Vec::with_capacity(chain * data.layers() as usize);
    let mut tiles = &texture.bytes[..];
    for _ in 0..data.layers() {
        for (level, stored) in levels.iter().zip(&stored) {
            untile(tiles, stored, level, block_size, &mut bytes);
            tiles = &tiles[stored.byte_size()..];
        }
    }
    data.bytes = bytes.into();
    Ok(())
}

/// How a level is stored
fn stored(format: TextureFormat, level: &Level, powers: bool) -> Level {
    let side = |side: u32| if powers { side.next_power_of_two().max(TILE) } else { side.next_multiple_of(TILE) };
    let size = Extent3d { width: side(level.size.width), height: side(level.size.height), depth_or_array_layers: 1 };
    Level::new(format, size, 0)
}

/// Adds the blocks of a level in rows. Those of a tile are in Z-order: right, down and back left, then the same with groups
/// of four and of sixteen.
fn untile(tiles: &[u8], stored: &Level, level: &Level, block_size: usize, bytes: &mut Vec<u8>) {
    let spread = |place: u32| place & 1 | (place & 2) << 1 | (place & 4) << 2;
    let tiles_across = stored.size.width / TILE;
    for row in 0..level.rows {
        for column in 0..level.bytes_per_row / block_size as u32 {
            let tile = row / TILE_BLOCKS * tiles_across + column / TILE_BLOCKS;
            let block = tile * TILE_BLOCKS * TILE_BLOCKS + (spread(row) << 1 | spread(column));
            let start = block as usize * block_size;
            bytes.extend_from_slice(&tiles[start..start + block_size]);
        }
    }
}
