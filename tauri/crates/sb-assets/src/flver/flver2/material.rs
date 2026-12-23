use super::{GxList, Header};
use crate::flver::{FlverMaterial, FlverTexture};
use crate::util::{file_enum, fill_position, get_text, item, len32, to_i32, write_text};
use sb_io::{Error, Reader, Result, Vector2, Writer};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;

/// A reference to an MTD file, specifying textures to use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Material {
    /// Identifies the mesh that uses this material; may include keywords that determine hideable parts.
    pub name: String,
    /// Virtual path to an MTD file, or a matxml file since Elden Ring.
    pub mtd: String,
    pub textures: Vec<Texture>,
    /// Index in the model's GX lists, or -1 for none.
    pub gx_index: i32,
    /// Index of the material in the material list. Used since Sekiro during cutscenes.
    pub index: i32,
}

impl Default for Material {
    fn default() -> Self {
        Self { name: String::new(), mtd: String::new(), textures: Vec::new(), gx_index: -1, index: 0 }
    }
}

file_enum! {
    TilingType: u8 {
        None = 0,
        Repeat = 1,
        MirrorRepeat = 2,
        Clamp = 3,
        Border = 4,
        MirrorOnce = 5,
    }
}

/// A texture used by the shader specified in an MTD.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Texture {
    /// Matches a parameter of the material file.
    pub param_name: String,
    /// Network path to the texture file.
    pub path: String,
    /// Scale of the texture when a tiling type is used.
    pub tiling_scale: Vector2,
    pub tiling_type_u: TilingType,
    pub tiling_type_v: TilingType,
    pub unk14: f32,
    pub unk18: f32,
    pub unk1c: f32,
}

impl Default for Texture {
    fn default() -> Self {
        Self {
            param_name: String::new(),
            path: String::new(),
            tiling_scale: Vector2::new(1.0, 1.0),
            tiling_type_u: TilingType::None,
            tiling_type_v: TilingType::None,
            unk14: 0.0,
            unk18: 0.0,
            unk1c: 0.0,
        }
    }
}

impl Material {
    /// Reads a material and which of the model's textures it has. Its GX list is read if no material before had it.
    pub(super) fn read(
        br: &mut Reader,
        header: &Header,
        gx_lists: &mut Vec<GxList>,
        gx_list_indices: &mut HashMap<i32, i32>,
    ) -> Result<(Self, Range<i64>)> {
        let name_offset = br.read_i32()?;
        let mtd_offset = br.read_i32()?;
        let texture_count = br.read_i32()?;
        let texture_index = br.read_i32()?;
        br.read_i32()?; // Length of the strings
        let gx_offset = br.read_i32()?;
        let index = br.read_i32()?;
        br.assert_i32(&[0])?;

        let name = get_text(br, header.unicode, name_offset)?;
        let mtd = get_text(br, header.unicode, mtd_offset)?;
        let gx_index = if gx_offset == 0 {
            -1
        } else if let Some(&index) = gx_list_indices.get(&gx_offset) {
            index
        } else {
            let index = len32(gx_lists)?;
            gx_lists.push(br.at(gx_offset.into(), |br| GxList::read(br, header))?);
            gx_list_indices.insert(gx_offset, index);
            index
        };

        crate::util::count(texture_count)?;
        let textures = i64::from(texture_index)..i64::from(texture_index) + i64::from(texture_count);
        Ok((Self { name, mtd, textures: Vec::new(), gx_index, index }, textures))
    }

    pub(super) fn take_textures(&mut self, range: &Range<i64>, textures: &mut [Option<Texture>]) -> Result<()> {
        for i in range.clone() {
            let texture = usize::try_from(i).ok().and_then(|i| textures.get_mut(i)).and_then(Option::take);
            self.textures
                .push(texture.ok_or_else(|| Error::unsupported(format!("Texture not found or already taken: {i}")))?);
        }
        Ok(())
    }

    /// The length in bytes that the material's strings have in UTF-16, which is written for Shift JIS models too.
    fn count_string_bytes(&self) -> usize {
        let strings = self.textures.iter().flat_map(|t| [&t.param_name, &t.path]);
        strings.chain([&self.name, &self.mtd]).map(|s| (s.encode_utf16().count() + 1) * 2).sum()
    }

    pub(super) fn write(&self, bw: &mut Writer, index: usize) -> Result<()> {
        bw.reserve_i32(format!("MaterialName{index}"))?;
        bw.reserve_i32(format!("MaterialMTD{index}"))?;
        bw.write_i32(len32(&self.textures)?);
        bw.reserve_i32(format!("TextureIndex{index}"))?;
        bw.write_i32(to_i32(self.count_string_bytes() as i64)?);
        bw.reserve_i32(format!("GXOffset{index}"))?;
        bw.write_i32(self.index);
        bw.write_i32(0);
        Ok(())
    }

    pub(super) fn fill_gx_offset(&self, bw: &mut Writer, index: usize, gx_offsets: &[i32]) -> Result<()> {
        let offset = if self.gx_index == -1 { 0 } else { *item(gx_offsets, self.gx_index, "GX list")? };
        bw.fill_i32(format!("GXOffset{index}"), offset)
    }

    pub(super) fn write_strings(&self, bw: &mut Writer, unicode: bool, index: usize) -> Result<()> {
        fill_position(bw, format!("MaterialName{index}"))?;
        write_text(bw, unicode, &self.name);
        fill_position(bw, format!("MaterialMTD{index}"))?;
        write_text(bw, unicode, &self.mtd);
        Ok(())
    }
}

impl FlverMaterial for Material {
    fn name(&self) -> &str {
        &self.name
    }

    fn mtd(&self) -> &str {
        &self.mtd
    }

    fn textures(&self) -> Vec<FlverTexture<'_>> {
        self.textures.iter().map(|t| FlverTexture { param_name: Some(&t.param_name), path: &t.path }).collect()
    }
}

impl Texture {
    pub(super) fn read(br: &mut Reader, header: &Header) -> Result<Self> {
        let path_offset = br.read_i32()?;
        let type_offset = br.read_i32()?;
        let tiling_scale = br.read_vector2()?;
        let tiling_type_u = br.read_u8()?.try_into()?;
        let tiling_type_v = br.read_u8()?.try_into()?;
        br.assert_u8(&[0])?;
        br.assert_u8(&[0])?;
        Ok(Self {
            tiling_scale,
            tiling_type_u,
            tiling_type_v,
            unk14: br.read_f32()?,
            unk18: br.read_f32()?,
            unk1c: br.read_f32()?,
            param_name: get_text(br, header.unicode, type_offset)?,
            path: get_text(br, header.unicode, path_offset)?,
        })
    }

    pub(super) fn write(&self, bw: &mut Writer, index: usize) -> Result<()> {
        bw.reserve_i32(format!("TexturePath{index}"))?;
        bw.reserve_i32(format!("TextureType{index}"))?;
        bw.write_vector2(self.tiling_scale);
        bw.write_bytes(&[self.tiling_type_u as u8, self.tiling_type_v as u8, 0, 0]);
        bw.write_f32s(&[self.unk14, self.unk18, self.unk1c]);
        Ok(())
    }

    pub(super) fn write_strings(&self, bw: &mut Writer, unicode: bool, index: usize) -> Result<()> {
        fill_position(bw, format!("TexturePath{index}"))?;
        write_text(bw, unicode, &self.path);
        fill_position(bw, format!("TextureType{index}"))?;
        write_text(bw, unicode, &self.param_name);
        Ok(())
    }
}
