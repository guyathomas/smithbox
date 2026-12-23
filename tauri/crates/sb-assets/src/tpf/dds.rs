use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};

/// A pixel format number, as in DirectX. Not an enum because the platforms have their own numbers too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DxgiFormat(pub u32);

#[rustfmt::skip]
const NAMES: [&str; 116] = [
    "UNKNOWN",
    "R32G32B32A32_TYPELESS", "R32G32B32A32_FLOAT", "R32G32B32A32_UINT", "R32G32B32A32_SINT",
    "R32G32B32_TYPELESS", "R32G32B32_FLOAT", "R32G32B32_UINT", "R32G32B32_SINT",
    "R16G16B16A16_TYPELESS", "R16G16B16A16_FLOAT", "R16G16B16A16_UNORM", "R16G16B16A16_UINT", "R16G16B16A16_SNORM",
    "R16G16B16A16_SINT",
    "R32G32_TYPELESS", "R32G32_FLOAT", "R32G32_UINT", "R32G32_SINT",
    "R32G8X24_TYPELESS", "D32_FLOAT_S8X24_UINT", "R32_FLOAT_X8X24_TYPELESS", "X32_TYPELESS_G8X24_UINT",
    "R10G10B10A2_TYPELESS", "R10G10B10A2_UNORM", "R10G10B10A2_UINT", "R11G11B10_FLOAT",
    "R8G8B8A8_TYPELESS", "R8G8B8A8_UNORM", "R8G8B8A8_UNORM_SRGB", "R8G8B8A8_UINT", "R8G8B8A8_SNORM", "R8G8B8A8_SINT",
    "R16G16_TYPELESS", "R16G16_FLOAT", "R16G16_UNORM", "R16G16_UINT", "R16G16_SNORM", "R16G16_SINT",
    "R32_TYPELESS", "D32_FLOAT", "R32_FLOAT", "R32_UINT", "R32_SINT",
    "R24G8_TYPELESS", "D24_UNORM_S8_UINT", "R24_UNORM_X8_TYPELESS", "X24_TYPELESS_G8_UINT",
    "R8G8_TYPELESS", "R8G8_UNORM", "R8G8_UINT", "R8G8_SNORM", "R8G8_SINT",
    "R16_TYPELESS", "R16_FLOAT", "D16_UNORM", "R16_UNORM", "R16_UINT", "R16_SNORM", "R16_SINT",
    "R8_TYPELESS", "R8_UNORM", "R8_UINT", "R8_SNORM", "R8_SINT", "A8_UNORM", "R1_UNORM",
    "R9G9B9E5_SHAREDEXP", "R8G8_B8G8_UNORM", "G8R8_G8B8_UNORM",
    "BC1_TYPELESS", "BC1_UNORM", "BC1_UNORM_SRGB", "BC2_TYPELESS", "BC2_UNORM", "BC2_UNORM_SRGB",
    "BC3_TYPELESS", "BC3_UNORM", "BC3_UNORM_SRGB", "BC4_TYPELESS", "BC4_UNORM", "BC4_SNORM",
    "BC5_TYPELESS", "BC5_UNORM", "BC5_SNORM",
    "B5G6R5_UNORM", "B5G5R5A1_UNORM", "B8G8R8A8_UNORM", "B8G8R8X8_UNORM", "R10G10B10_XR_BIAS_A2_UNORM",
    "B8G8R8A8_TYPELESS", "B8G8R8A8_UNORM_SRGB", "B8G8R8X8_TYPELESS", "B8G8R8X8_UNORM_SRGB",
    "BC6H_TYPELESS", "BC6H_UF16", "BC6H_SF16", "BC7_TYPELESS", "BC7_UNORM", "BC7_UNORM_SRGB",
    "AYUV", "Y410", "Y416", "NV12", "P010", "P016", "OPAQUE_420", "YUY2", "Y210", "Y216", "NV11",
    "AI44", "IA44", "P8", "A8P8", "B4G4R4A4_UNORM",
];

/// The highest number SoulsFormats accepts in a DDS file: its enum goes on after B4G4R4A4 with P208, V208, V408 and
/// FORCE_UINT, whose numbers are higher in DirectX.
const LAST_KNOWN: u32 = 119;

impl DxgiFormat {
    pub const UNKNOWN: Self = Self(0);
    pub const R32G32B32A32_FLOAT: Self = Self(2);
    pub const R16G16B16A16_FLOAT: Self = Self(10);
    pub const R16G16B16A16_UNORM: Self = Self(11);
    pub const R16G16B16A16_SNORM: Self = Self(13);
    pub const R32G32_FLOAT: Self = Self(16);
    pub const R8G8B8A8_UNORM: Self = Self(28);
    pub const R8G8B8A8_UNORM_SRGB: Self = Self(29);
    pub const R16G16_FLOAT: Self = Self(34);
    pub const R32_FLOAT: Self = Self(41);
    pub const R16_FLOAT: Self = Self(54);
    pub const A8_UNORM: Self = Self(65);
    pub const R8G8_B8G8_UNORM: Self = Self(68);
    pub const G8R8_G8B8_UNORM: Self = Self(69);
    pub const BC1_UNORM: Self = Self(71);
    pub const BC2_UNORM: Self = Self(74);
    pub const BC3_UNORM: Self = Self(77);
    pub const BC4_UNORM: Self = Self(80);
    pub const BC4_SNORM: Self = Self(81);
    pub const BC5_UNORM: Self = Self(83);
    pub const BC5_SNORM: Self = Self(84);
    pub const B5G5R5A1_UNORM: Self = Self(86);
    pub const B8G8R8A8_UNORM: Self = Self(87);
    pub const BC6H_UF16: Self = Self(95);
    pub const BC7_UNORM: Self = Self(98);
    pub const BC7_UNORM_SRGB: Self = Self(99);

    /// The DirectX name without its prefix.
    pub fn name(self) -> Option<&'static str> {
        NAMES.get(self.0 as usize).copied()
    }

    /// Whether pixels are stored in blocks of 4 x 4 (BC1 to BC7).
    pub fn is_block_compressed(self) -> bool {
        matches!(self.0, 70..=84 | 94..=99)
    }

    /// 0 for unknown formats.
    pub fn bits_per_pixel(self) -> u32 {
        match self.0 {
            1..=4 => 128,
            5..=8 => 96,
            9..=22 | 102 | 108 | 109 => 64,
            23..=47 | 67..=69 | 87..=93 | 100 | 101 | 107 => 32,
            104 | 105 => 24,
            48..=59 | 85 | 86 | 114 | 115 | 191 => 16,
            103 | 106 | 110 => 12,
            60..=65 | 73..=78 | 82..=84 | 94..=99 | 111..=113 => 8,
            70..=72 | 79..=81 => 4,
            66 => 1,
            _ => 0,
        }
    }
}

/// The header of a DDS file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dds {
    /// A combination of the `DDSD` constants.
    pub dw_flags: u32,
    pub dw_height: i32,
    pub dw_width: i32,
    pub dw_pitch_or_linear_size: i32,
    pub dw_depth: i32,
    pub dw_mip_map_count: i32,
    pub dw_reserved1: [i32; 11],
    pub ddspf: PixelFormat,
    /// A combination of the `DDSCAPS` constants.
    pub dw_caps: u32,
    /// A combination of the `DDSCAPS2` constants.
    pub dw_caps2: u32,
    pub dw_caps3: i32,
    pub dw_caps4: i32,
    pub dw_reserved2: i32,
    /// Present if the pixel format's FourCC is "DX10".
    pub header10: Option<HeaderDxt10>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PixelFormat {
    /// A combination of the `DDPF` constants.
    pub dw_flags: u32,
    /// Four characters.
    pub dw_four_cc: String,
    pub dw_rgb_bit_count: i32,
    pub dw_r_bit_mask: u32,
    pub dw_g_bit_mask: u32,
    pub dw_b_bit_mask: u32,
    pub dw_a_bit_mask: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderDxt10 {
    pub dxgi_format: DxgiFormat,
    /// 2, 3 and 4 for textures of one, two and three dimensions.
    pub resource_dimension: u32,
    pub misc_flag: u32,
    pub array_size: u32,
    /// The alpha mode: 0 unknown, 1 straight, 2 premultiplied, 3 opaque, 4 custom.
    pub misc_flags2: u32,
}

impl Default for PixelFormat {
    fn default() -> Self {
        Self {
            dw_flags: 0,
            dw_four_cc: "\0\0\0\0".into(),
            dw_rgb_bit_count: 0,
            dw_r_bit_mask: 0,
            dw_g_bit_mask: 0,
            dw_b_bit_mask: 0,
            dw_a_bit_mask: 0,
        }
    }
}

impl Default for HeaderDxt10 {
    fn default() -> Self {
        Self {
            dxgi_format: DxgiFormat::UNKNOWN,
            resource_dimension: Self::TEXTURE2D,
            misc_flag: 0,
            array_size: 1,
            misc_flags2: 0,
        }
    }
}

impl Default for Dds {
    fn default() -> Self {
        Self {
            dw_flags: Self::DDSD_CAPS | Self::DDSD_HEIGHT | Self::DDSD_WIDTH | Self::DDSD_PIXELFORMAT,
            dw_height: 0,
            dw_width: 0,
            dw_pitch_or_linear_size: 0,
            dw_depth: 0,
            dw_mip_map_count: 0,
            dw_reserved1: [0; 11],
            ddspf: PixelFormat::default(),
            dw_caps: Self::DDSCAPS_TEXTURE,
            dw_caps2: 0,
            dw_caps3: 0,
            dw_caps4: 0,
            dw_reserved2: 0,
            header10: None,
        }
    }
}

impl PixelFormat {
    pub const DDPF_ALPHAPIXELS: u32 = 0x1;
    pub const DDPF_ALPHA: u32 = 0x2;
    pub const DDPF_FOURCC: u32 = 0x4;
    pub const DDPF_RGB: u32 = 0x40;
    pub const DDPF_YUV: u32 = 0x200;
    pub const DDPF_LUMINANCE: u32 = 0x20000;

    fn read(br: &mut Reader) -> Result<Self> {
        br.assert_i32(&[32])?; // dwSize
        Ok(Self {
            dw_flags: br.read_u32()?,
            dw_four_cc: br.read_ascii_len(4)?,
            dw_rgb_bit_count: br.read_i32()?,
            dw_r_bit_mask: br.read_u32()?,
            dw_g_bit_mask: br.read_u32()?,
            dw_b_bit_mask: br.read_u32()?,
            dw_a_bit_mask: br.read_u32()?,
        })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_i32(32);
        bw.write_u32(self.dw_flags);
        // Make sure it's 4 characters
        let four_cc: String = self.dw_four_cc.chars().chain(std::iter::repeat('\0')).take(4).collect();
        bw.write_ascii(&four_cc, false);
        bw.write_i32(self.dw_rgb_bit_count);
        bw.write_u32s(&[self.dw_r_bit_mask, self.dw_g_bit_mask, self.dw_b_bit_mask, self.dw_a_bit_mask]);
    }
}

impl HeaderDxt10 {
    pub const TEXTURE1D: u32 = 2;
    pub const TEXTURE2D: u32 = 3;
    pub const TEXTURE3D: u32 = 4;
    pub const TEXTURECUBE: u32 = 0x4;

    fn read(br: &mut Reader) -> Result<Self> {
        let header = Self {
            dxgi_format: DxgiFormat(br.read_u32()?),
            resource_dimension: br.read_u32()?,
            misc_flag: br.read_u32()?,
            array_size: br.read_u32()?,
            misc_flags2: br.read_u32()?,
        };
        if header.dxgi_format.0 > LAST_KNOWN || !matches!(header.resource_dimension, 2..=4) || header.misc_flags2 > 4 {
            return Err(Error::invalid_data(format!("Unknown values in a DDS file's DX10 header: {header:?}")));
        }
        Ok(header)
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_u32s(&[
            self.dxgi_format.0,
            self.resource_dimension,
            self.misc_flag,
            self.array_size,
            self.misc_flags2,
        ]);
    }
}

impl Dds {
    pub const DDSD_CAPS: u32 = 0x1;
    pub const DDSD_HEIGHT: u32 = 0x2;
    pub const DDSD_WIDTH: u32 = 0x4;
    pub const DDSD_PITCH: u32 = 0x8;
    pub const DDSD_PIXELFORMAT: u32 = 0x1000;
    pub const DDSD_MIPMAPCOUNT: u32 = 0x20000;
    pub const DDSD_LINEARSIZE: u32 = 0x80000;
    pub const DDSD_DEPTH: u32 = 0x800000;

    pub const DDSCAPS_COMPLEX: u32 = 0x8;
    pub const DDSCAPS_TEXTURE: u32 = 0x1000;
    pub const DDSCAPS_MIPMAP: u32 = 0x400000;

    pub const DDSCAPS2_CUBEMAP: u32 = 0x200;
    /// The six faces of a cubemap, from +X to -Z.
    pub const DDSCAPS2_CUBEMAP_FACES: [u32; 6] = [0x400, 0x800, 0x1000, 0x2000, 0x4000, 0x8000];
    pub const DDSCAPS2_CUBEMAP_ALLFACES: u32 = 0xFE00;
    pub const DDSCAPS2_VOLUME: u32 = 0x200000;

    /// Reads the header of a DDS file.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let br = &mut Reader::new(false, bytes);
        br.assert_ascii(&["DDS "])?;
        br.assert_i32(&[0x7C])?; // dwSize
        let mut dds = Self {
            dw_flags: br.read_u32()?,
            dw_height: br.read_i32()?,
            dw_width: br.read_i32()?,
            dw_pitch_or_linear_size: br.read_i32()?,
            dw_depth: br.read_i32()?,
            dw_mip_map_count: br.read_i32()?,
            ..Self::default()
        };
        for value in &mut dds.dw_reserved1 {
            *value = br.read_i32()?;
        }
        dds.ddspf = PixelFormat::read(br)?;
        dds.dw_caps = br.read_u32()?;
        dds.dw_caps2 = br.read_u32()?;
        dds.dw_caps3 = br.read_i32()?;
        dds.dw_caps4 = br.read_i32()?;
        dds.dw_reserved2 = br.read_i32()?;
        if dds.ddspf.dw_four_cc == "DX10" {
            dds.header10 = Some(HeaderDxt10::read(br)?);
        }
        Ok(dds)
    }

    /// Writes a DDS file with the given pixel data.
    pub fn write(&self, pixel_data: &[u8]) -> Result<Vec<u8>> {
        let bw = &mut Writer::new(false);
        bw.write_ascii("DDS ", false);
        bw.write_i32(0x7C);
        bw.write_u32(self.dw_flags);
        bw.write_i32s(&[
            self.dw_height,
            self.dw_width,
            self.dw_pitch_or_linear_size,
            self.dw_depth,
            self.dw_mip_map_count,
        ]);
        bw.write_i32s(&self.dw_reserved1);
        self.ddspf.write(bw);
        bw.write_u32s(&[self.dw_caps, self.dw_caps2]);
        bw.write_i32s(&[self.dw_caps3, self.dw_caps4, self.dw_reserved2]);
        if self.ddspf.dw_four_cc == "DX10" {
            let header10 = self.header10.as_ref();
            header10.ok_or_else(|| Error::invalid_operation("A DX10 DDS file needs its DX10 header"))?.write(bw);
        }
        bw.write_bytes(pixel_data);
        std::mem::take(bw).finish()
    }

    /// Where the pixel data starts in the file.
    pub fn data_offset(&self) -> usize {
        if self.ddspf.dw_four_cc == "DX10" {
            0x94
        } else {
            0x80
        }
    }

    pub fn is_cubemap(&self) -> bool {
        self.dw_caps2 & Self::DDSCAPS2_CUBEMAP != 0
    }

    pub fn is_volume(&self) -> bool {
        self.dw_caps2 & Self::DDSCAPS2_VOLUME != 0
    }

    /// The format from the DX10 header, or else from the FourCC. Headers with bit masks count as R8G8B8A8.
    pub fn dxgi_format(&self) -> DxgiFormat {
        if let Some(header10) = &self.header10 {
            return header10.dxgi_format;
        }
        match self.ddspf.dw_four_cc.as_str() {
            "DXT1" | "DXT2" => DxgiFormat::BC1_UNORM, // DXT2 is really BC2
            "DXT3" => DxgiFormat::BC2_UNORM,
            "DXT4" | "DXT5" => DxgiFormat::BC3_UNORM,
            "ATI1" => DxgiFormat::BC4_UNORM,
            "BC4S" => DxgiFormat::BC4_SNORM,
            "ATI2" | "BC5U" => DxgiFormat::BC5_UNORM,
            "BC5S" => DxgiFormat::BC5_SNORM,
            "RGBG" => DxgiFormat::R8G8_B8G8_UNORM,
            "GRGB" => DxgiFormat::G8R8_G8B8_UNORM,
            // Direct3D 9 format numbers
            "$\0\0\0" => DxgiFormat::R16G16B16A16_UNORM,
            "n\0\0\0" => DxgiFormat::R16G16B16A16_SNORM,
            "o\0\0\0" => DxgiFormat::R16_FLOAT,
            "p\0\0\0" => DxgiFormat::R16G16_FLOAT,
            "q\0\0\0" => DxgiFormat::R16G16B16A16_FLOAT,
            "r\0\0\0" => DxgiFormat::R32_FLOAT,
            "s\0\0\0" => DxgiFormat::R32G32_FLOAT,
            "t\0\0\0" => DxgiFormat::R32G32B32A32_FLOAT,
            _ => DxgiFormat::R8G8B8A8_UNORM,
        }
    }
}
