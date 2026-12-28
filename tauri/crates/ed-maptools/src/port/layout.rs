//! Donor layouts are part of Game Port's data. Their scalar header fields are strings,
//! their buffer members use enum names and GX payloads are base64.
use base64::{engine::general_purpose::STANDARD, Engine as _};
use sb_assets::flver::{flver2::*, BufferLayout, LayoutMember, LayoutSemantic, LayoutType};
use sb_contract::{AppError, Result};
use sb_io::Vector2;
use serde::Deserialize;
use std::collections::BTreeMap;

pub type Scalars = BTreeMap<String, String>;

pub fn apply_header(header: &mut Header, values: &Scalars) -> Result<()> {
    for (key, value) in values {
        let invalid = || AppError::invalid(format!("Unknown value for FLVER header {key}: {value}"));
        macro_rules! parse {
            () => {
                value.parse().map_err(|_| invalid())?
            };
        }
        let flag = || value.to_ascii_lowercase().parse::<bool>().map_err(|_| invalid());
        match key.as_str() {
            "BigEndian" => header.big_endian = flag()?,
            "Version" => header.version = parse!(),
            "Unicode" => header.unicode = flag()?,
            "Unk4A" => header.unk4a = flag()?,
            "Unk4B" => header.unk4b = flag()?,
            "Unk4C" => header.unk4c = parse!(),
            "Unk5C" => header.unk5c = parse!(),
            "Unk5D" => header.unk5d = parse!(),
            "Unk68" => header.unk68 = parse!(),
            "SpecialModifier" => header.special_modifier = parse!(),
            "Unk74" => header.unk74 = parse!(),
            _ => {}
        }
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Model {
    pub header: Scalars,
    base_skeleton: Vec<[i16; 5]>,
    all_skeletons: Vec<[i16; 5]>,
}
impl Model {
    pub fn apply(&self, model: &mut Flver2) -> Result<()> {
        apply_header(&mut model.header, &self.header)?;
        let bones = |source: &[[i16; 5]]| {
            source
                .iter()
                .map(|&[parent_index, first_child_index, next_sibling_index, previous_sibling_index, node]| {
                    SkeletonBone {
                        parent_index,
                        first_child_index,
                        next_sibling_index,
                        previous_sibling_index,
                        node_index: i32::from(node),
                    }
                })
                .collect()
        };
        model.skeletons =
            Some(SkeletonSet { base_skeleton: bones(&self.base_skeleton), all_skeletons: bones(&self.all_skeletons) });
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Donor {
    pub textures: Vec<Slot>,
    pub gx: Gx,
    pub layout: Vec<Member>,
    pub normal_w: i32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Slot {
    pub param_name: String,
    tiling_scale: [f32; 2],
    tiling_type_u: u8,
    tiling_type_v: u8,
    unk14: f32,
    unk18: f32,
    #[serde(rename = "Unk1C")]
    unk1c: f32,
}

impl Slot {
    pub fn texture(&self) -> Result<Texture> {
        let tiling = |n: u8| TilingType::try_from(n).map_err(|e| AppError::invalid(e.to_string()));
        Ok(Texture {
            param_name: self.param_name.clone(),
            path: String::new(),
            tiling_scale: Vector2::new(self.tiling_scale[0], self.tiling_scale[1]),
            tiling_type_u: tiling(self.tiling_type_u)?,
            tiling_type_v: tiling(self.tiling_type_v)?,
            unk14: self.unk14,
            unk18: self.unk18,
            unk1c: self.unk1c,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Gx {
    #[serde(rename = "TerminatorID")]
    terminator_id: i32,
    terminator_length: i32,
    items: Vec<Item>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Item {
    #[serde(rename = "ID")]
    id: String,
    unk04: i32,
    data: String,
}

impl Gx {
    pub fn list(&self) -> Result<GxList> {
        let items = self
            .items
            .iter()
            .map(|item| {
                Ok(GxItem {
                    id: item.id.clone(),
                    unk04: item.unk04,
                    data: STANDARD
                        .decode(&item.data)
                        .map_err(|e| AppError::invalid(format!("Invalid GX item {}: {e}", item.id)))?,
                })
            })
            .collect::<Result<_>>()?;
        Ok(GxList { items, terminator_id: self.terminator_id, terminator_length: self.terminator_length })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Member {
    pub semantic: LayoutSemantic,
    pub index: i32,
    #[serde(rename = "Type")]
    pub ty: LayoutType,
    pub stream: i32,
    #[serde(default)]
    special_modifier: i16,
}

pub fn buffer_layout(members: &[Member]) -> BufferLayout {
    BufferLayout(
        members
            .iter()
            .map(|m| LayoutMember {
                stream: m.stream,
                special_modifier: m.special_modifier,
                r#type: m.ty,
                semantic: m.semantic,
                index: m.index,
            })
            .collect(),
    )
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Layouts {
    pub header: Scalars,
    pub default_gx: Gx,
    pub shaders: BTreeMap<String, ShaderLayout>,
    pub face_set_unk06: Option<i16>,
    pub piece_normal_w: Option<i32>,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ShaderLayout {
    pub buffers: Vec<Vec<Member>>,
    pub gx: Option<Gx>,
}
