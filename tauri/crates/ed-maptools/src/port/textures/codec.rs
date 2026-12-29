//! Converting console TPFs and trimming DDS mip chains without recompressing the mip tail.
use sb_assets::tpf::{AstcFormat, Dds, DxgiFormat, Platform, Texture, Tpf};
use sb_contract::{AppError, Result};
use sb_texture::{
    dds::{HeaderStyle, Texture as DdsTexture},
    encode_image, EncodeRequest, Image,
};
use std::{fmt::Display, sync::Arc};

pub(super) fn codec(e: impl Display) -> AppError {
    AppError::invalid(format!("Texture conversion: {e}"))
}

pub fn er_format(byte: u8) -> u8 {
    match byte {
        24 => 103,
        36 => 104,
        37 => 100,
        38 => 102,
        _ => byte,
    }
}

pub fn to_pc(mut tpf: Tpf, mut note: impl FnMut(String)) -> Result<Tpf> {
    if !matches!(tpf.platform, Platform::Ps4 | Platform::NintendoSwitch2) {
        return Ok(tpf);
    }
    let switch = tpf.platform == Platform::NintendoSwitch2;
    for texture in &mut tpf.textures {
        let dxgi = texture.header.as_ref().map_or(0, |h| h.dxgi_format) as u32;
        let mut dds = texture.headerize()?;
        let mut format = texture.format;
        if !switch {
            format = match dxgi {
                72 => 0,
                71 => 108,
                80 => 103,
                83 => 104,
                99 => 102,
                98 => 106,
                _ => format,
            };
        } else if let Some(astc) = AstcFormat::of(DxgiFormat(dxgi)) {
            match bc7(&dds, astc.is_srgb, texture.mipmaps.max(1) as usize) {
                Ok(data) => {
                    dds = data.into();
                    format = if astc.is_srgb { 102 } else { 106 };
                    note(format!("ASTC texture compressed to BC7{}", if astc.is_srgb { " sRGB" } else { "" }));
                }
                Err(e) => {
                    format = 10;
                    note(format!("ASTC texture kept uncompressed (R8G8B8A8): {e}"));
                }
            }
        } else {
            note("block-compressed texture deswizzled, format kept".into());
        }
        let mut pc = Texture::from_dds(&texture.name, format, texture.flags1, dds, Platform::Pc)?;
        pc.r#type = texture.r#type;
        *texture = pc;
    }
    tpf.layout = None;
    tpf.platform = Platform::Pc;
    Ok(tpf)
}

/// A Switch 2 array or cube is encoded one slice at a time. The header continues to
/// describe the complete array and the faces stay in their original order.
fn bc7(rgba: &[u8], srgb: bool, mips: usize) -> Result<Vec<u8>> {
    let source = DdsTexture::read_dds(rgba).map_err(codec)?;
    let mut meta = source.metadata;
    if meta.depth != 1
        || meta.mip_levels != mips
        || meta.array_size == 0
        || meta.array_size.saturating_mul(mips) != source.images.len()
    {
        return Err(AppError::invalid("Unexpected ASTC texture dimensions."));
    }
    let format = if srgb { DxgiFormat::BC7_UNORM_SRGB } else { DxgiFormat::BC7_UNORM };
    let mut images = Vec::with_capacity(source.images.len());
    for image in source.images.into_iter().step_by(mips) {
        let encoded = encode_image(
            image,
            &EncodeRequest { format, header: HeaderStyle::Dx10, mip_levels: mips, ..Default::default() },
        )
        .map_err(codec)?;
        if encoded.mip_levels != mips {
            return Err(AppError::invalid("The BC7 encoder changed the number of mip levels."));
        }
        images.extend(DdsTexture::read_dds(&encoded.dds).map_err(codec)?.images);
    }
    meta.format = format;
    DdsTexture { metadata: meta, images }.write_dds(HeaderStyle::Dx10).map_err(codec)
}

pub(super) fn decode(bytes: &[u8]) -> Result<Image> {
    let texture = DdsTexture::read_dds(bytes).map_err(codec)?;
    let top = texture.images.first().ok_or_else(|| AppError::invalid("Texture has no images."))?;
    sb_texture::to_rgba8(top).map_err(codec)
}

pub fn cap(name: &str) -> usize {
    if name.rsplit('_').next().is_some_and(|s| s.eq_ignore_ascii_case("n")) {
        128
    } else {
        256
    }
}

/// Use the original DDS header so game-specific FourCC and unused fields survive.
/// Multi-slice images have a separate tail per slice and are never cut as one image.
pub fn low_mips(bytes: &Arc<[u8]>, cap: usize) -> Result<Option<Arc<[u8]>>> {
    let header = Dds::from_bytes(bytes)?;
    if header.is_volume() || header.is_cubemap() || header.header10.as_ref().is_some_and(|ext| ext.array_size > 1) {
        return Ok(None);
    }
    let block: i32 = match header.ddspf.dw_four_cc.as_str() {
        "DXT1" | "ATI1" | "BC4U" | "BC4S" => 8,
        "DXT3" | "DXT5" | "ATI2" | "BC5U" | "BC5S" => 16,
        "DX10" => match header.header10.as_ref().map(|h| h.dxgi_format.0) {
            Some(70..=72 | 79..=81) => 8,
            Some(73..=78 | 82..=84 | 94..=99) => 16,
            Some(28 | 29 | 87 | 88 | 91 | 93) => -4,
            _ => return Ok(None),
        },
        _ => return Ok(None),
    };
    let (mut w, mut h, mut levels) = (header.dw_width, header.dw_height, header.dw_mip_map_count.max(1));
    if w < 1 || h < 1 || levels > 32 {
        return Err(AppError::invalid("Bad mip chain dimensions."));
    }
    let size = |w: i32, h: i32| {
        let (w, h) = (w as usize, h as usize);
        if block < 0 {
            w.saturating_mul(h).saturating_mul(4)
        } else {
            w.div_ceil(4).saturating_mul(h.div_ceil(4)).saturating_mul(block as usize)
        }
    };
    let start = header.data_offset();
    let mut at = start;
    while levels > 1 && (w.max(h) as usize) > cap {
        at = at.saturating_add(size(w, h));
        w = (w / 2).max(1);
        h = (h / 2).max(1);
        levels -= 1;
    }
    let (mut x, mut y, mut end) = (w, h, at);
    for _ in 0..levels {
        end = end.saturating_add(size(x, y));
        x = (x / 2).max(1);
        y = (y / 2).max(1);
    }
    if end > bytes.len() {
        return Err(AppError::invalid("DDS mip chain is incomplete."));
    }
    if at == start {
        return Ok(Some(bytes.clone()));
    }
    let mut data = bytes[..start].to_vec();
    data.extend_from_slice(&bytes[at..]);
    let pitch = i32::try_from(if block < 0 { w as usize * 4 } else { size(w, h) })
        .map_err(|_| AppError::invalid("DDS mip pitch exceeds the header limit."))?;
    for (offset, n) in [(12, h), (16, w), (20, pitch), (28, levels)] {
        data[offset..offset + 4].copy_from_slice(&n.to_le_bytes());
    }
    Ok(Some(data.into()))
}
