//! TPF, a texture container used throughout the series. Extension: .tpf

mod astc;
mod dds;
mod headerizer;
mod layout;
pub mod names;
mod switch2;
mod swizzle;

pub use astc::{decode as decode_astc, AstcFormat};
pub use dds::{Dds, DxgiFormat, HeaderDxt10, PixelFormat};
pub use headerizer::{headerize, texture_format, HeaderizedType};
pub use layout::{DataSizeRule, TpfLayout};

use crate::util::{assert_zeros, count, file_enum, len32, pos32, to_i32, write_text};
use layout::TextureSpan;
use sb_containers::{DcxType, ReadOptions};
use sb_io::{encoding, Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A multi-file texture container used throughout the series.
#[derive(Debug, Clone, Serialize)]
pub struct Tpf {
    pub textures: Vec<Texture>,
    pub platform: Platform,
    /// How texture names are encoded: 0 or 2 is Shift JIS, 1 is UTF-16.
    pub encoding: u8,
    pub flag2: u8,
    /// How the file it was read from is laid out. None writes a default layout.
    #[serde(skip)]
    pub layout: Option<TpfLayout>,
}

file_enum! {
    /// The platform of a TPF, which changes how its textures are described and stored.
    Platform: u8 {
        /// Headered DDS with minimal metadata.
        Pc = 0,
        Xbox360 = 1,
        Ps3 = 2,
        Ps4 = 4,
        Xbone = 5,
        Ps5 = 8,
        NintendoSwitch2 = 0xA,
    }
}

impl Platform {
    fn is_big_endian(self) -> bool {
        matches!(self, Self::Xbox360 | Self::Ps3)
    }

    /// Whether textures have their count and pixel format stored.
    fn has_dxgi_format(self) -> bool {
        matches!(self, Self::Ps4 | Self::Xbone | Self::Ps5 | Self::NintendoSwitch2)
    }
}

file_enum! {
    /// The shape of a texture.
    TexType: u8 {
        Texture = 0,
        Cubemap = 1,
        Volume = 2,
        TextureArray = 3,
    }
}

/// A texture in a TPF container.
#[derive(Debug, Clone, Serialize)]
pub struct Texture {
    /// The name of the texture; should not include a path or extension.
    pub name: String,
    pub platform: Platform,
    /// Pixel format; see [`texture_format`].
    pub format: u8,
    pub r#type: TexType,
    /// Number of mipmap levels.
    pub mipmaps: u8,
    /// 2 and 3 mean that the data is compressed in the file.
    pub flags1: u8,
    /// The raw data of the texture: a DDS file on PC. Left out of serialization for its size.
    #[serde(skip)]
    pub bytes: Arc<[u8]>,
    /// Metadata stored in place of a DDS header, on consoles.
    pub header: Option<TexHeader>,
    /// Unknown optional data.
    pub float_struct: Option<FloatStruct>,
    /// What is remembered of the file it was read from.
    #[serde(skip)]
    pub source: TextureSource,
}

/// What a texture was read from, so that saving it unedited changes nothing.
#[derive(Debug, Clone, Default)]
pub struct TextureSource {
    /// The data as it was read, to notice when it has been replaced.
    bytes: Option<Arc<[u8]>>,
    /// Whether the image count of a cubemap was corrected in the data. Written back as it was.
    is_cubemap_fixed: bool,
    /// Padding before the data in the file that isn't zeroes.
    pad_before: Option<Vec<u8>>,
}

/// Extra metadata for headerless textures on consoles.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TexHeader {
    pub width: i16,
    pub height: i16,
    /// Number of images, such as the 6 of a cubemap.
    pub texture_count: i32,
    /// PS3 only.
    pub unk1: i32,
    /// PS4, PS5 and Xbox One: 0x9 or 0xD. Switch 2: the block height of the first mipmap.
    pub unk2: i32,
    /// Switch 2 only.
    pub unk3: i32,
    /// The order of the color channels. PS3 only.
    pub remap: i32,
    /// A [`DxgiFormat`] number.
    pub dxgi_format: i32,
}

/// Unknown optional data for textures.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FloatStruct {
    pub unk00: i32,
    pub values: Vec<f32>,
}

impl Default for Tpf {
    fn default() -> Self {
        Self { textures: Vec::new(), platform: Platform::Pc, encoding: 1, flag2: 3, layout: None }
    }
}

impl Default for Texture {
    fn default() -> Self {
        Self {
            name: "Unnamed".into(),
            platform: Platform::Pc,
            format: 0,
            r#type: TexType::Texture,
            mipmaps: 0,
            flags1: 0,
            bytes: Arc::from([]),
            header: None,
            float_struct: None,
            source: TextureSource::default(),
        }
    }
}

impl SoulsFile for Tpf {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 4 && br.get_ascii_len(0, 4)? == "TPF\0")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_ascii(&["TPF\0"])?;
        let platform = Platform::try_from(br.get_u8(0xC)?)?;
        br.big_endian = platform.is_big_endian();

        let data_length = br.read_i32()?;
        let file_count = count(br.read_i32()?)?;
        br.skip(1); // Platform
        let flag2 = br.assert_u8(&[0, 1, 2, 3])?;
        let encoding = br.assert_u8(&[0, 1, 2])?;
        br.assert_u8(&[0])?;

        let mut textures = Vec::new();
        let mut spans = Vec::new();
        for _ in 0..file_count {
            let (texture, span) = Texture::read(br, platform, flag2, encoding)?;
            textures.push(texture);
            spans.push(span);
        }
        let mut layout = None;
        if let Some((learned, pads)) = TpfLayout::learn(br.data(), &spans, data_length, br.position() as usize) {
            layout = Some(learned);
            for (texture, pad) in textures.iter_mut().zip(pads) {
                texture.source.pad_before = pad;
            }
        }
        Ok(Self { textures, platform, encoding, flag2, layout })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.platform.is_big_endian();
        bw.write_ascii("TPF\0", false);
        bw.reserve_i32("DataSize")?;
        bw.write_i32(len32(&self.textures)?);
        bw.write_bytes(&[self.platform as u8, self.flag2, self.encoding, 0]);

        for (i, texture) in self.textures.iter().enumerate() {
            texture.write_header(bw, i, self.platform, self.flag2)?;
        }
        for (i, texture) in self.textures.iter().enumerate() {
            bw.fill_u32(format!("FileName{i}"), pos32(bw)? as u32)?;
            write_text(bw, is_unicode(self.encoding)?, &texture.name);
        }

        if let Some(layout) = &self.layout {
            let data_size = layout.write_data(bw, self)?;
            return bw.fill_i32("DataSize", to_i32(data_size)?);
        }

        let padding = if self.platform == Platform::Ps3 { 0x80 } else { 4 };
        match self.platform {
            Platform::Ps3 => bw.pad(0x100)?,
            Platform::Ps4 => bw.pad(0x10)?,
            _ => (),
        }
        let data_start = bw.position();
        let mut data_size = 0;
        for (i, texture) in self.textures.iter().enumerate() {
            if !texture.bytes.is_empty() {
                bw.pad(padding)?;
            }
            data_size += texture.write_data(bw, i)?;
        }
        if self.platform == Platform::Ps3 {
            bw.pad(padding)?;
        } else {
            data_size = bw.position() - data_start;
        }
        bw.fill_i32("DataSize", to_i32(data_size)?)
    }
}

fn is_unicode(encoding: u8) -> Result<bool> {
    match encoding {
        0 | 2 => Ok(false),
        1 => Ok(true),
        _ => Err(Error::invalid_data(format!("Unknown TPF encoding: {encoding}"))),
    }
}

impl Texture {
    /// Creates a texture from a DDS file, converted if the platform needs it (PS3 and PS4).
    pub fn from_dds(name: &str, format: u8, flags1: u8, bytes: Arc<[u8]>, platform: Platform) -> Result<Self> {
        let dds = Dds::from_bytes(&bytes)?;
        let r#type = match TexType::from_dds(&dds) {
            TexType::Texture if dds.dw_depth > 1 => TexType::TextureArray,
            other => other,
        };
        let mut texture = Self {
            name: name.into(),
            platform,
            format,
            r#type,
            mipmaps: dds.dw_mip_map_count as u8,
            flags1,
            ..Self::default()
        };
        if platform == Platform::Pc {
            texture.bytes = bytes;
            return Ok(texture);
        }

        texture.header = Some(TexHeader {
            dxgi_format: dds.dxgi_format().0 as i32,
            width: dds.dw_width as i16,
            height: dds.dw_height as i16,
            texture_count: match r#type {
                TexType::Texture => 1,
                TexType::Cubemap => 6,
                TexType::Volume | TexType::TextureArray => dds.dw_depth,
            },
            unk2: if platform == Platform::Ps4 { 0xD } else { 0 },
            ..TexHeader::default()
        });
        let images = headerizer::read_dds_images(&dds, &bytes)?;
        texture.bytes = match platform {
            Platform::Ps3 => headerizer::write_ps3_images(&images)?.into(),
            Platform::Ps4 => headerizer::write_ps4_images(images, &dds, r#type)?.into(),
            _ => return Err(Error::unsupported(format!("DDS files can't be converted for {platform:?} yet"))),
        };
        Ok(texture)
    }

    /// A DDS file of the texture. Fails for the rare GNF files; [`headerize`] returns those too.
    pub fn headerize(&self) -> Result<Arc<[u8]>> {
        match headerize(self)? {
            (bytes, HeaderizedType::Dds) => Ok(bytes),
            (_, other) => {
                Err(Error::unsupported(format!("The texture is a {} file, not a DDS file", other.extension())))
            }
        }
    }

    /// Whether the data is still what was read from the file.
    fn is_unchanged(&self) -> bool {
        self.source.bytes.as_ref().is_some_and(|bytes| Arc::ptr_eq(bytes, &self.bytes))
    }

    fn read(br: &mut Reader, platform: Platform, flag2: u8, encoding: u8) -> Result<(Self, TextureSpan)> {
        let data_offset = br.read_u32()?;
        let stored_size = count(br.read_i32()?)?;
        let mut texture = Self {
            platform,
            format: br.read_u8()?,
            r#type: br.read_u8()?.try_into()?,
            mipmaps: br.read_u8()?,
            flags1: br.assert_u8(&[0, 1, 2, 3, 0x80])?,
            ..Self::default()
        };

        let mut header = TexHeader::default();
        if platform != Platform::Pc {
            header.width = br.read_i16()?;
            header.height = br.read_i16()?;
            header.dxgi_format = texture_format(texture.format).unwrap_or_default().0 as i32;
        }
        match platform {
            Platform::Pc => (),
            Platform::Xbox360 => assert_zeros(br, 1)?,
            Platform::Ps3 => {
                header.unk1 = br.read_i32()?;
                if flag2 != 0 {
                    header.remap = br.read_i32()?;
                }
            }
            Platform::Ps4 | Platform::Xbone | Platform::Ps5 => {
                header.texture_count = br.read_i32()?;
                header.unk2 = br.assert_i32(&[0, 0x9, 0xD])?;
            }
            Platform::NintendoSwitch2 => {
                header.texture_count = br.read_i32()?;
                header.unk2 = br.read_i32()?;
                header.unk3 = br.read_i32()?;
            }
        }

        let name_offset = br.read_u32()?;
        let has_float_struct = br.assert_i32(&[0, 1])? == 1;
        if platform.has_dxgi_format() {
            header.dxgi_format = br.read_i32()?;
        }
        if has_float_struct {
            texture.float_struct = Some(FloatStruct::read(br)?);
        }
        texture.header = (platform != Platform::Pc).then_some(header);

        let stored = br.get_bytes(data_offset.into(), stored_size)?;
        let mut bytes =
            if matches!(texture.flags1, 2 | 3) { decompress(stored, br.ignore_asserts)? } else { stored.to_vec() };
        if platform == Platform::Pc && has_wrong_cubemap_count(&bytes) {
            bytes[ARRAY_SIZE] = 1;
            texture.source.is_cubemap_fixed = true;
        }
        texture.bytes = bytes.into();
        texture.source.bytes = Some(texture.bytes.clone());

        let is_unicode = is_unicode(encoding)?;
        texture.name =
            if is_unicode { br.get_utf16(name_offset.into())? } else { br.get_shift_jis(name_offset.into())? };
        let name_length = if is_unicode {
            (texture.name.encode_utf16().count() + 1) * 2
        } else {
            encoding::encode_shift_jis(&texture.name).len() + 1
        };
        let span = TextureSpan {
            data_offset: data_offset as usize,
            stored_size,
            name_offset: name_offset as usize,
            name_end: name_offset as usize + name_length,
        };
        Ok((texture, span))
    }

    fn write_header(&self, bw: &mut Writer, index: usize, platform: Platform, flag2: u8) -> Result<()> {
        let (mut r#type, mut mipmaps) = (self.r#type, self.mipmaps);
        if platform == Platform::Pc && !self.is_unchanged() {
            let dds = Dds::from_bytes(&self.bytes)?;
            r#type = TexType::from_dds(&dds);
            // A DDS without a mip count has one level; the games store 1 for it
            mipmaps = dds.dw_mip_map_count.max(1) as u8;
        }

        bw.reserve_u32(format!("FileData{index}"))?;
        bw.reserve_i32(format!("FileSize{index}"))?;
        bw.write_bytes(&[self.format, r#type as u8, mipmaps, self.flags1]);

        let no_header = || Error::invalid_operation(format!("{platform:?} textures need a header"));
        if platform != Platform::Pc {
            let header = self.header.as_ref().ok_or_else(no_header)?;
            bw.write_i16(header.width);
            bw.write_i16(header.height);
            match platform {
                Platform::Pc => (),
                Platform::Xbox360 => bw.write_i32(0),
                Platform::Ps3 => {
                    bw.write_i32(header.unk1);
                    if flag2 != 0 {
                        bw.write_i32(header.remap);
                    }
                }
                Platform::Ps4 | Platform::Xbone | Platform::Ps5 => bw.write_i32s(&[header.texture_count, header.unk2]),
                Platform::NintendoSwitch2 => bw.write_i32s(&[header.texture_count, header.unk2, header.unk3]),
            }
        }

        bw.reserve_u32(format!("FileName{index}"))?;
        bw.write_i32(self.float_struct.is_some().into());
        if platform.has_dxgi_format() {
            bw.write_i32(self.header.as_ref().ok_or_else(no_header)?.dxgi_format);
        }
        if let Some(float_struct) = &self.float_struct {
            float_struct.write(bw)?;
        }
        Ok(())
    }

    /// Writes the data and returns its size in the file.
    fn write_data(&self, bw: &mut Writer, index: usize) -> Result<i64> {
        if matches!(self.flags1, 2 | 3) {
            // SoulsFormats can't either
            return Err(Error::unsupported(format!("Compressing the texture {} is not implemented.", self.name)));
        }
        bw.fill_u32(format!("FileData{index}"), pos32(bw)? as u32)?;
        bw.fill_i32(format!("FileSize{index}"), len32(&self.bytes)?)?;
        let start = bw.position();
        bw.write_bytes(&self.bytes);
        if self.source.is_cubemap_fixed && self.is_unchanged() {
            bw.step_in(start + ARRAY_SIZE as i64)?;
            bw.write_u8(6);
            bw.step_out()?;
        }
        Ok(self.bytes.len() as i64)
    }
}

fn decompress(data: &[u8], ignore_asserts: bool) -> Result<Vec<u8>> {
    let options = ReadOptions { ignore_asserts, dcx_fallback: None };
    let (bytes, dcx_type) = sb_containers::decompress_with(data, &options)?;
    if dcx_type != DcxType::DcpEdge {
        return Err(Error::unsupported(format!("TPF compression is expected to be DCP_EDGE, but it was {dcx_type:?}")));
    }
    Ok(bytes)
}

/// Offset of the image count in a DX10 DDS header.
const ARRAY_SIZE: usize = 0x8C;

/// FromSoft erroneously sets the image count of DX10 cubemaps to 6, which makes editors think there's an array of
/// cubemaps instead of just 6 images.
fn has_wrong_cubemap_count(bytes: &[u8]) -> bool {
    bytes.len() > ARRAY_SIZE
        && &bytes[0x54..0x58] == b"DX10"
        && u32::from(bytes[0x88]) == HeaderDxt10::TEXTURECUBE
        && bytes[ARRAY_SIZE] == 6
}

impl TexType {
    fn from_dds(dds: &Dds) -> Self {
        if dds.is_cubemap() {
            Self::Cubemap
        } else if dds.is_volume() {
            Self::Volume
        } else {
            Self::Texture
        }
    }
}

impl FloatStruct {
    fn read(br: &mut Reader) -> Result<Self> {
        let unk00 = br.read_i32()?;
        let length = br.read_i32()?;
        if length < 0 || length % 4 != 0 {
            return Err(Error::invalid_data(format!("Unexpected FloatStruct length: {length}")));
        }
        Ok(Self { unk00, values: br.read_f32s(length as usize / 4)? })
    }

    fn write(&self, bw: &mut Writer) -> Result<()> {
        bw.write_i32(self.unk00);
        bw.write_i32(to_i32(self.values.len() as i64 * 4)?);
        bw.write_f32s(&self.values);
        Ok(())
    }
}
