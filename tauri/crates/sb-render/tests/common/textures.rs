//! Textures of a TPF to test with

#![allow(dead_code)] // Each test file uses its own part of this

use sb_assets::tpf::{Dds, DxgiFormat, HeaderDxt10, PixelFormat, Texture};
use sb_render::textures::{Sizes, TextureData};

/// SplitMix64, as in the generator
pub fn noise(seed: u64, length: usize) -> Vec<u8> {
    let mut state = seed;
    let next = || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let mut bytes: Vec<u8> = std::iter::repeat_with(next).take(length.div_ceil(8)).flat_map(u64::to_le_bytes).collect();
    bytes.truncate(length);
    bytes
}

/// A PC texture with the header of DirectX 10
pub fn dx10(dxgi_format: u32, [width, height, depth]: [i32; 3], levels: i32, pixels: &[u8]) -> Texture {
    let resource_dimension = if depth > 1 { HeaderDxt10::TEXTURE3D } else { HeaderDxt10::TEXTURE2D };
    let dds = Dds {
        dw_width: width,
        dw_height: height,
        dw_depth: depth,
        dw_mip_map_count: levels,
        ddspf: PixelFormat { dw_flags: PixelFormat::DDPF_FOURCC, dw_four_cc: "DX10".to_owned(), ..Default::default() },
        header10: Some(HeaderDxt10 { dxgi_format: DxgiFormat(dxgi_format), resource_dimension, ..Default::default() }),
        ..Default::default()
    };
    pc(&dds, pixels)
}

pub fn pc(dds: &Dds, pixels: &[u8]) -> Texture {
    Texture { name: "texture".to_owned(), bytes: dds.write(pixels).unwrap().into(), ..Default::default() }
}

pub fn cube(mut texture: Texture) -> Texture {
    let mut dds = Dds::from_bytes(&texture.bytes).unwrap();
    dds.dw_caps2 = Dds::DDSCAPS2_CUBEMAP_ALLFACES;
    texture.bytes = dds.write(&texture.bytes[dds.data_offset()..]).unwrap().into();
    texture
}

pub fn read(texture: &Texture) -> TextureData {
    TextureData::from_tpf(texture, Sizes::Any).unwrap()
}
