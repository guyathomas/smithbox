use crate::util::{assert_zeros, count, fill_position, len32, pos32, Budget};
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

/// Rendering settings for the assets of a DS2 map or model. Extension: .acb
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Acb {
    /// True for PS3/X360, false otherwise.
    pub big_endian: bool,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    /// Full network path to the source file.
    pub absolute_path: String,
    /// Relative path to the source file.
    pub relative_path: String,
    pub kind: AssetKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AssetKind {
    Pwv,
    /// Miscellaneous assets including collisions and lighting configs.
    General,
    Model(Box<Model>),
    /// Diffuse, normal, and specular maps.
    Texture,
    /// Lightmaps and envmaps.
    GiTexture {
        /// Unknown; probably 4 bytes.
        unk10: i32,
    },
    /// Animation files used in cutscenes.
    Motion,
}

/// Rendering options for 3D models.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
    /// 0 for objects and characters, 1 for map pieces.
    pub unk0a: i16,
    pub members: Option<MemberList>,
    /// Distance at which the model becomes invisible.
    pub draw_distance: i32,
    /// Indirectly determines when LOD face sets are used; observed values 0-3.
    pub mesh_lod_rate: i16,
    /// Whether the model appears in reflective surfaces like water.
    pub reflectible: bool,
    /// Enables interaction normals for water.
    pub normal_interaction: bool,
    pub unk20: i32,
    /// Unknown; alters the rendering mode somehow.
    pub render_type: u8,
    /// If true, the model does not cast shadows.
    pub disable_shadow_source: bool,
    /// If true, shadows will not be cast on the model.
    pub disable_shadow_target: bool,
    /// Unknown; makes things render in reverse order or reverses culling or something.
    pub unk27: bool,
    pub unk28: f32,
    pub unk2c: bool,
    /// If true, the model is always centered on the camera position. Used for skyboxes.
    pub fix_to_camera: bool,
    pub unk2e: bool,
    /// Distance at which low textures are used.
    pub low_texture_distance: i16,
    /// Distance at which the model uses simplified rendering.
    pub cheap_render_distance: i16,
    pub unk34: u8,
    /// Unknown; disables lighting on water/transparencies.
    pub unk35: bool,
    pub unk36: bool,
    pub unk37: bool,
}

/// Unknown collection of unknown items.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberList {
    /// Unknown; usually -1.
    pub unk00: i16,
    pub items: Vec<Member>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub text: String,
    pub unk04: i32,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            unk0a: 0,
            members: None,
            draw_distance: 0,
            mesh_lod_rate: 0,
            reflectible: true,
            normal_interaction: false,
            unk20: 0,
            render_type: 0,
            disable_shadow_source: false,
            disable_shadow_target: false,
            unk27: false,
            unk28: 0.0,
            unk2c: false,
            fix_to_camera: false,
            unk2e: false,
            low_texture_distance: 0,
            cheap_render_distance: 0,
            unk34: 0,
            unk35: false,
            unk36: false,
            unk37: false,
        }
    }
}

impl AssetKind {
    fn type_id(&self) -> u16 {
        match self {
            Self::Pwv => 0,
            Self::General => 1,
            Self::Model(_) => 2,
            Self::Texture => 3,
            Self::GiTexture { .. } => 4,
            Self::Motion => 5,
        }
    }
}

/// Where the file has offsets, which it lists at its end.
#[derive(Default)]
struct OffsetIndex {
    offsets: Vec<i32>,
    /// The offsets in model members, which are listed after all others.
    members: Vec<i32>,
}

impl SoulsFile for Acb {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 4 && br.get_ascii_len(0, 4)? == "ACB\0")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        // The offset of the offset index, which can't be outside the file. This takes a big-endian one of a multiple of
        // 0x10000 for a little-endian one.
        let big_endian = i64::from(br.get_u32(0xC)?) > br.length();
        br.big_endian = big_endian;

        br.assert_ascii(&["ACB\0"])?;
        for value in [2, 1, 0, 0] {
            br.assert_u8(&[value])?;
        }
        let asset_count = count(br.read_i32()?)?;
        br.read_i32()?; // Offset index offset

        let mut budget = Budget::new(br);
        let assets = br
            .read_i32s(asset_count)?
            .into_iter()
            .map(|offset| {
                br.set_position(offset.into());
                Asset::read(br, &mut budget)
            })
            .collect::<Result<_>>()?;
        Ok(Self { big_endian, assets })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let mut index = OffsetIndex::default();
        bw.big_endian = self.big_endian;
        bw.write_ascii("ACB\0", false);
        bw.write_bytes(&[2, 1, 0, 0]);
        bw.write_i32(len32(&self.assets)?);
        bw.reserve_i32("OffsetIndexOffset")?;

        for i in 0..self.assets.len() {
            index.offsets.push(pos32(bw)?);
            bw.reserve_i32(format!("AssetOffset{i}"))?;
        }
        // Where each model has the offset of its members, if it has any
        let mut member_offsets = Vec::new();
        for (i, asset) in self.assets.iter().enumerate() {
            fill_position(bw, format!("AssetOffset{i}"))?;
            member_offsets.push(asset.write(bw, i, &mut index)?);
        }
        for (i, (asset, members_offset)) in self.assets.iter().zip(member_offsets).enumerate() {
            let AssetKind::Model(model) = &asset.kind else { continue };
            match &model.members {
                None => bw.fill_i32(format!("MembersOffset{i}"), 0)?,
                Some(members) => {
                    fill_position(bw, format!("MembersOffset{i}"))?;
                    index.members.extend(members_offset);
                    members.write(bw, i, &mut index)?;
                }
            }
        }
        for (i, asset) in self.assets.iter().enumerate() {
            fill_position(bw, format!("AbsolutePathOffset{i}"))?;
            bw.write_utf16(&asset.absolute_path, true);
            fill_position(bw, format!("RelativePathOffset{i}"))?;
            bw.write_utf16(&asset.relative_path, true);
        }
        for (i, asset) in self.assets.iter().enumerate() {
            let AssetKind::Model(model) = &asset.kind else { continue };
            for (j, member) in model.members.iter().flat_map(|members| &members.items).enumerate() {
                fill_position(bw, format!("MemberTextOffset{i}:{j}"))?;
                bw.write_utf16(&member.text, true);
            }
        }

        bw.pad(4)?;
        fill_position(bw, "OffsetIndexOffset".to_owned())?;
        bw.write_i32s(&index.offsets);
        bw.write_i32s(&index.members);
        Ok(())
    }
}

impl Asset {
    fn read(br: &mut Reader, budget: &mut Budget) -> Result<Self> {
        let absolute_path_offset = br.read_i32()?;
        let relative_path_offset = br.read_i32()?;
        let r#type = br.read_u16()?;
        if r#type > 5 {
            return Err(Error::invalid_data(format!("Unsupported asset type: 0x{type:X}")));
        }
        let absolute_path = budget.get_utf16(br, absolute_path_offset.into())?;
        let relative_path = budget.get_utf16(br, relative_path_offset.into())?;
        if r#type == 2 {
            let kind = AssetKind::Model(Box::new(Model::read(br, budget)?));
            return Ok(Self { absolute_path, relative_path, kind });
        }

        br.assert_i16(&[0])?;
        br.assert_i32(&[0])?;
        let kind = match r#type {
            0 => AssetKind::Pwv,
            1 => AssetKind::General,
            3 => AssetKind::Texture,
            4 => AssetKind::GiTexture { unk10: br.read_i32()? },
            _ => AssetKind::Motion,
        };
        Ok(Self { absolute_path, relative_path, kind })
    }

    /// Returns where the offset of the members is, for a model that has them.
    fn write(&self, bw: &mut Writer, i: usize, index: &mut OffsetIndex) -> Result<Option<i32>> {
        for name in ["AbsolutePathOffset", "RelativePathOffset"] {
            index.offsets.push(pos32(bw)?);
            bw.reserve_i32(format!("{name}{i}"))?;
        }
        bw.write_u16(self.kind.type_id());
        match &self.kind {
            AssetKind::Model(model) => return model.write(bw, i),
            AssetKind::GiTexture { unk10 } => {
                bw.write_i16(0);
                bw.write_i32s(&[0, *unk10]);
            }
            _ => {
                bw.write_i16(0);
                bw.write_i32(0);
            }
        }
        Ok(None)
    }
}

impl Model {
    fn read(br: &mut Reader, budget: &mut Budget) -> Result<Self> {
        let unk0a = br.read_i16()?;
        let members_offset = br.read_i32()?;
        let draw_distance = br.read_i32()?;
        assert_zeros(br, 2)?;
        let mut model = Self {
            unk0a,
            members: None,
            draw_distance,
            mesh_lod_rate: br.read_i16()?,
            reflectible: br.read_bool()?,
            normal_interaction: br.read_bool()?,
            unk20: br.read_i32()?,
            render_type: br.read_u8()?,
            disable_shadow_source: br.read_bool()?,
            disable_shadow_target: br.read_bool()?,
            unk27: br.read_bool()?,
            unk28: br.read_f32()?,
            unk2c: br.read_bool()?,
            fix_to_camera: br.read_bool()?,
            unk2e: br.read_bool()?,
            ..Self::default()
        };
        br.assert_u8(&[0])?;
        model.low_texture_distance = br.read_i16()?;
        model.cheap_render_distance = br.read_i16()?;
        model.unk34 = br.read_u8()?;
        model.unk35 = br.read_bool()?;
        model.unk36 = br.read_bool()?;
        model.unk37 = br.read_bool()?;
        br.assert_pattern(0x18, 0)?;

        if members_offset != 0 {
            br.set_position(members_offset.into());
            model.members = Some(MemberList::read(br, budget)?);
        }
        Ok(model)
    }

    fn write(&self, bw: &mut Writer, i: usize) -> Result<Option<i32>> {
        bw.write_i16(self.unk0a);
        let members_offset = pos32(bw)?;
        bw.reserve_i32(format!("MembersOffset{i}"))?;
        bw.write_i32s(&[self.draw_distance, 0, 0]);
        bw.write_i16(self.mesh_lod_rate);
        bw.write_bools(&[self.reflectible, self.normal_interaction]);
        bw.write_i32(self.unk20);
        bw.write_u8(self.render_type);
        bw.write_bools(&[self.disable_shadow_source, self.disable_shadow_target, self.unk27]);
        bw.write_f32(self.unk28);
        bw.write_bools(&[self.unk2c, self.fix_to_camera, self.unk2e]);
        bw.write_u8(0);
        bw.write_i16s(&[self.low_texture_distance, self.cheap_render_distance]);
        bw.write_u8(self.unk34);
        bw.write_bools(&[self.unk35, self.unk36, self.unk37]);
        bw.write_pattern(0x18, 0);
        Ok(self.members.is_some().then_some(members_offset))
    }
}

impl MemberList {
    fn read(br: &mut Reader, budget: &mut Budget) -> Result<Self> {
        let unk00 = br.read_i16()?;
        let member_count = count(br.read_i16()?.into())?;
        let member_offsets_offset = br.read_i32()?;
        budget.take_list(member_count, 4 + 8)?;
        let items = br
            .get_i32s(member_offsets_offset.into(), member_count)?
            .into_iter()
            .map(|offset| {
                br.set_position(offset.into());
                let text_offset = br.read_i32()?;
                let unk04 = br.read_i32()?;
                Ok(Member { text: budget.get_utf16(br, text_offset.into())?, unk04 })
            })
            .collect::<Result<_>>()?;
        Ok(Self { unk00, items })
    }

    fn write(&self, bw: &mut Writer, i: usize, index: &mut OffsetIndex) -> Result<()> {
        let member_count = i16::try_from(self.items.len())
            .map_err(|_| Error::invalid_operation("A model can have at most 32767 members"))?;
        bw.write_i16s(&[self.unk00, member_count]);
        index.members.push(pos32(bw)?);
        // The list of offsets follows right after its own offset
        bw.write_i32(pos32(bw)?.wrapping_add(4));
        for j in 0..self.items.len() {
            index.members.push(pos32(bw)?);
            bw.reserve_i32(format!("MemberOffset{i}:{j}"))?;
        }
        for (j, member) in self.items.iter().enumerate() {
            fill_position(bw, format!("MemberOffset{i}:{j}"))?;
            index.offsets.push(pos32(bw)?);
            bw.reserve_i32(format!("MemberTextOffset{i}:{j}"))?;
            bw.write_i32(member.unk04);
        }
        Ok(())
    }
}
