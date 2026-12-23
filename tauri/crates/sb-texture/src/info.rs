//! What the textures of the games are: the formats that can be chosen, their labels and the format bytes of TPF files.

use std::sync::Arc;

use sb_assets::tpf::{Dds, DxgiFormat, Platform, TexType, Texture, Tpf};

use crate::format::dxgi;

/// The formats a texture can be imported as, with their labels.
pub const CHOICES: [(DxgiFormat, &str); 14] = [
    (DxgiFormat(dxgi::BC1_UNORM), "BC1 (DXT1)"),
    (DxgiFormat(dxgi::BC1_UNORM_SRGB), "BC1 sRGB"),
    (DxgiFormat(dxgi::BC2_UNORM), "BC2 (DXT3)"),
    (DxgiFormat(dxgi::BC3_UNORM), "BC3 (DXT5)"),
    (DxgiFormat(dxgi::BC3_UNORM_SRGB), "BC3 sRGB"),
    (DxgiFormat(dxgi::BC4_UNORM), "BC4 (ATI1)"),
    (DxgiFormat(dxgi::BC5_UNORM), "BC5 (ATI2)"),
    (DxgiFormat(dxgi::BC6H_UF16), "BC6H UF16"),
    (DxgiFormat(dxgi::BC7_UNORM), "BC7"),
    (DxgiFormat(dxgi::BC7_UNORM_SRGB), "BC7 sRGB"),
    (DxgiFormat(dxgi::R8G8B8A8_UNORM), "R8G8B8A8"),
    (DxgiFormat(dxgi::R8G8B8A8_UNORM_SRGB), "R8G8B8A8 sRGB"),
    (DxgiFormat(dxgi::B8G8R8A8_UNORM), "B8G8R8A8"),
    (DxgiFormat(dxgi::R16G16B16A16_FLOAT), "R16G16B16A16 Float"),
];

/// How a format is called in the interface.
pub fn format_label(format: DxgiFormat) -> String {
    let choice = CHOICES.iter().find(|(choice, _)| *choice == format).map(|(_, label)| *label);
    choice.or(format.name()).map_or_else(|| format!("DXGI {}", format.0), str::to_owned)
}

/// What the DDS header of a texture says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureInfo {
    /// The sizes as they stand in the header, which can be damaged.
    pub width: i32,
    pub height: i32,
    /// At least 1.
    pub mip_levels: i32,
    pub format: DxgiFormat,
    /// Whether the header has the Direct3D 10 extension.
    pub dx10_header: bool,
    pub kind: TexType,
    /// Without this, everything but the kind is 0.
    pub readable: bool,
    pub four_cc: Option<String>,
}

impl TextureInfo {
    /// The name of the format in DXGI, or its number.
    pub fn format_name(&self) -> String {
        self.format.name().map_or_else(|| self.format.0.to_string(), str::to_owned)
    }
}

/// Describes a texture of a TPF file. Textures of consoles get the header they would have as a DDS file.
pub fn get_info(tpf: &Tpf, texture: &Texture) -> TextureInfo {
    let dds = get_dds_bytes(Some(tpf), texture).and_then(|bytes| Dds::from_bytes(&bytes));
    match dds {
        Ok(dds) => TextureInfo {
            width: dds.dw_width,
            height: dds.dw_height,
            mip_levels: dds.dw_mip_map_count.max(1),
            format: dds.dxgi_format(),
            dx10_header: dds.ddspf.dw_four_cc == "DX10",
            kind: texture.r#type,
            readable: true,
            four_cc: Some(dds.ddspf.dw_four_cc),
        },
        Err(_) => TextureInfo {
            width: 0,
            height: 0,
            mip_levels: 0,
            format: DxgiFormat::UNKNOWN,
            dx10_header: false,
            kind: texture.r#type,
            readable: false,
            four_cc: None,
        },
    }
}

/// The texture as a DDS file: on PC it is one, on consoles it is made into one.
pub fn get_dds_bytes(tpf: Option<&Tpf>, texture: &Texture) -> sb_io::Result<Arc<[u8]>> {
    match tpf.map_or(texture.platform, |tpf| tpf.platform) {
        Platform::Pc => Ok(texture.bytes.clone()),
        _ => texture.headerize(),
    }
}

/// The format byte for a new texture or one with a new format: that of a texture with the same format in the same file,
/// since the game chose it, or else the one the game usually has. `game` is its short name, such as "DS1R", and
/// `exclude` the texture to leave out of the search.
pub fn suggest_format_byte(game: &str, tpf: Option<&Tpf>, format: DxgiFormat, exclude: Option<usize>) -> u8 {
    if let Some(tpf) = tpf {
        let mut others = tpf.textures.iter().enumerate().filter(|(i, _)| Some(*i) != exclude);
        let same = others.find(|(_, texture)| {
            let info = get_info(tpf, texture);
            info.readable && info.format == format
        });
        if let Some((_, texture)) = same {
            return texture.format;
        }
    }

    let remaster = game.eq_ignore_ascii_case("DS1R");
    let old = remaster || game.eq_ignore_ascii_case("DES") || game.eq_ignore_ascii_case("DS1");
    match format.0 {
        dxgi::BC1_UNORM | dxgi::BC1_UNORM_SRGB => 0,
        dxgi::BC2_UNORM | dxgi::BC2_UNORM_SRGB => 3,
        dxgi::BC3_UNORM | dxgi::BC3_UNORM_SRGB => 5,
        dxgi::BC4_UNORM if old => 24,
        dxgi::BC4_UNORM => 103,
        dxgi::BC5_UNORM if remaster => 36,
        dxgi::BC5_UNORM => 104,
        dxgi::BC6H_UF16 | dxgi::BC6H_SF16 if remaster => 37,
        dxgi::BC6H_UF16 | dxgi::BC6H_SF16 => 100,
        dxgi::BC7_UNORM | dxgi::BC7_UNORM_SRGB if remaster => 38,
        dxgi::R8G8B8A8_UNORM | dxgi::R8G8B8A8_UNORM_SRGB if old => 10,
        dxgi::R8G8B8A8_UNORM | dxgi::R8G8B8A8_UNORM_SRGB => 105,
        dxgi::B8G8R8A8_UNORM | dxgi::B8G8R8A8_UNORM_SRGB => 9,
        dxgi::R16G16B16A16_FLOAT => 22,
        _ => 102,
    }
}

/// Whether the textures of the file can be replaced. Only those of PC games can.
pub fn is_editable(tpf: Option<&Tpf>) -> bool {
    tpf.is_some_and(|tpf| tpf.platform == Platform::Pc)
}
