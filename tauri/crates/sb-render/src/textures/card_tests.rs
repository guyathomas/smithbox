//! What happens on cards that lack something, or have no memory left. No card can be made so, so `Gpu` pretends.

use std::sync::atomic::Ordering::SeqCst;

use wgpu::{Extent3d, Features, TextureFormat};

use super::*;
use crate::gpu_core::memory_tests::gpu;

const SIZES: TableSizes = TableSizes { textures: 8, cubes: 2, volumes: 2, fill_up: false };

/// Black, and 4 x 4 pixels
fn black(kind: TextureKind, format: TextureFormat, levels: u32) -> TextureData {
    let size = Extent3d { width: 4, height: 4, depth_or_array_layers: if kind == TextureKind::Volume { 4 } else { 1 } };
    let mut data = TextureData::new(kind, format, size);
    data.levels = levels;
    data.layer_size = 0x1000;
    data.bytes = [0; 0x6000].into();
    data
}

#[test]
fn a_card_that_lacks_a_format_says_so() {
    let Some((_alone, gpu)) = gpu() else { return };
    let (pixels, blocks) = (TextureFormat::Rgba8Unorm, TextureFormat::Bc7RgbaUnorm);
    let lacks = |kind, format| match upload(&gpu, "test", &black(kind, format, 1)) {
        Ok(_) => Features::empty(),
        Err(UploadError::Unsupported(unsupported, lacking)) if unsupported == format => lacking,
        Err(error) => panic!("{error}"),
    };
    let (bc, sliced) = (Features::TEXTURE_COMPRESSION_BC, Features::TEXTURE_COMPRESSION_BC_SLICED_3D);
    *gpu.hidden.lock() = sliced;
    assert_eq!(lacks(TextureKind::Volume, blocks), sliced);
    assert_eq!([lacks(TextureKind::Volume, pixels), lacks(TextureKind::Cube, blocks)], [Features::empty(); 2]);
    *gpu.hidden.lock() = bc;
    assert_eq!([lacks(TextureKind::D2, blocks), lacks(TextureKind::D2, pixels)], [bc, Features::empty()]);
}

#[test]
fn tables_are_filled_up_where_they_must_be() {
    let Some((_alone, gpu)) = gpu() else { return };
    *gpu.hidden.lock() = Features::PARTIALLY_BOUND_BINDING_ARRAY;
    let tables = TextureTables::new(&gpu, SIZES).unwrap();
    let kinds = [TextureKind::D2, TextureKind::Cube, TextureKind::Volume];
    assert_eq!(kinds.map(|kind| tables.stats(kind).bound), [8, 2, 2]);
}

#[test]
fn a_texture_that_can_not_be_made_is_an_error() {
    let Some((_alone, gpu)) = gpu() else { return };
    // 4 x 4 pixels have 3 levels
    let too_many = upload(&gpu, "test", &black(TextureKind::D2, TextureFormat::Rgba8Unorm, 4));
    assert!(matches!(too_many, Err(UploadError::Refused(_))));
    let data = black(TextureKind::D2, TextureFormat::Rgba8Unorm, 3);
    gpu.no_textures.store(true, SeqCst);
    assert_eq!(upload(&gpu, "test", &data).err(), Some(UploadError::NoMemory(4, 4)));
    gpu.no_textures.store(false, SeqCst);
    upload(&gpu, "test", &data).unwrap();
    assert_eq!(gpu.errors(), Vec::<String>::new());
}

#[test]
fn an_update_without_memory_is_done_later() {
    let Some((_alone, gpu)) = gpu() else { return };
    let tables = TextureTables::new(&gpu, SIZES).unwrap();
    let texture = upload(&gpu, "test", &black(TextureKind::D2, TextureFormat::Rgba8Unorm, 1)).unwrap();
    let slot = tables.reserve(TextureKind::D2).unwrap();
    slot.fill(texture).unwrap();
    let group = tables.texture_group();

    gpu.largest_buffer.store(0, SeqCst);
    assert!(tables.has_changes(tables.update()) && tables.texture_group() == group);
    assert!(TextureTables::new(&gpu, SIZES).is_err());
    gpu.largest_buffer.store(u64::MAX, SeqCst);
    assert!(!tables.has_changes(tables.update()) && tables.texture_group() != group);
    assert_eq!(gpu.errors(), ["no memory for the tables of textures"]);
}

/// Nothing could be drawn with it
#[test]
fn a_group_that_is_refused_is_not_used() {
    let Some((_alone, gpu)) = gpu() else { return };
    let tables = TextureTables::new(&gpu, SIZES).unwrap();
    let slot = tables.reserve(TextureKind::D2).unwrap();
    let texture = upload(&gpu, "test", &black(TextureKind::D2, TextureFormat::Rgba8Unorm, 1)).unwrap();
    let view = texture.create_view(&Default::default());
    texture.destroy();
    let group = tables.texture_group();
    // `TextureSlot::fill` would find out
    tables.table(TextureKind::D2).fill(slot.index(), texture, view);
    assert!(!tables.has_changes(tables.update()) && tables.texture_group() == group);
    assert_eq!(gpu.errors().len(), 1);

    slot.fill(upload(&gpu, "test", &black(TextureKind::D2, TextureFormat::Rgba8Unorm, 1)).unwrap()).unwrap();
    assert!(!tables.has_changes(tables.update()) && tables.texture_group() != group);
    assert_eq!(gpu.errors().len(), 1);
}
