//! Access by C# name to the files that go with a model, for the properties, searches and comparisons of the Model Editor.
//!
//! An asset of an [`Acb`] is one of several C# types. Its [`AssetKind`] isn't seen: the fields of the kind follow those that
//! all assets have.

use crate::acb::{Acb, Asset, AssetKind, Member, MemberList, Model};
use crate::clm2::{self, Clm2};
use crate::edge::{Edge, EdgeEntry, EdgeType};
use crate::grass::{self, BoundingBox, Face, Grass, Volume};
use crate::hkxpwv::{AnimBoneEntry, BoneMapEntry, GameType, Hkxpwv, RagdollBoneEntry};
use sb_fields::{
    Access, Described, EnumDesc, EnumOption, EnumRef, EnumRepr, EnumValue, Field, FieldDesc, FieldError, FieldType,
    Node, NodeMut, Object, Result, TypeDesc, TypeRef, Value,
};
use std::borrow::Cow;
use std::sync::LazyLock;

/// For enums that only have their known values.
macro_rules! enums {
    ($($type:ident: $repr:ident $desc:ident as $name:literal { $($option:ident $label:literal)* })*) => {$(
        static $desc: EnumDesc = EnumDesc {
            name: Cow::Borrowed($name),
            repr: EnumRepr::$repr,
            options: Cow::Borrowed(&[
                $(EnumOption { name: Cow::Borrowed($label), value: $type::$option as i64 }),*
            ]),
        };

        impl Field for $type {
            fn field_type() -> FieldType {
                FieldType::Enum(EnumRef::Static(&$desc))
            }

            fn get(&self) -> Value {
                EnumValue { ty: EnumRef::Static(&$desc), value: *self as i64 }.into()
            }

            fn set(&mut self, value: Value) -> Result<()> {
                let number = Self::field_type().convert(value)?.as_integer();
                let known = [$($type::$option),*].into_iter().find(|option| Some(*option as i128) == number);
                *self = known.ok_or_else(|| FieldError::Mismatch {
                    expected: $name.to_string(),
                    value: number.map_or_else(String::new, |number| number.to_string()),
                })?;
                Ok(())
            }
        }
    )*};
}

enums! {
    EdgeType: U8 EDGE_TYPE as "SoulsFormats.EDGE+EdgeType" { Grapple "Grapple" Hang "Hang" Hug "Hug" }
    GameType: I32 GAME_TYPE as "SoulsFormats.HKXPWV+GameType" { Ds1 "DS1" Bb "BB" Ds3 "DS3" Des "DES" }
}

sb_fields::fields! {
    Clm2 as "SoulsFormats.CLM2" {
        meshes "Meshes",
    }
    Edge as "SoulsFormats.EDGE" {
        id "ID",
        edges "Edges",
    }
    EdgeEntry as "SoulsFormats.EDGE+Edge" {
        v1 "V1",
        v2 "V2",
        v3 "V3",
        unk2c "Unk2C",
        unk30 "Unk30",
        r#type "Type",
        variation_id "VariationID",
        unk36 "Unk36",
    }
    Grass as "SoulsFormats.GRASS" {
        bounding_volume_hierarchy "BoundingVolumeHierarchy",
        vertices "Vertices",
        faces "Faces",
    }
    Volume as "SoulsFormats.GRASS+Volume" {
        start_child_index "StartChildIndex",
        end_child_index "EndChildIndex",
        start_face_index "StartFaceIndex",
        end_face_index "EndFaceIndex",
        unk10 "Unk10",
        bounding_box "BoundingBox",
    }
    Face as "SoulsFormats.GRASS+Face" {
        vertex_index_a "VertexIndexA",
        vertex_index_b "VertexIndexB",
        vertex_index_c "VertexIndexC",
        normal "Normal",
    }
    BoundingBox as "SoulsFormats.GRASS+BoundingBox" {
        min "Min",
        max "Max",
    }
    Hkxpwv as "SoulsFormats.HKXPWV" {
        version "Version" (hidden),
        game "Game" (hidden),
        big_endian "BigEndian" (hidden),
        des_unk0a "DesUnk0A" (hidden),
        des_group_counts "DesGroupCounts" (hidden),
        unk_c "UnkC" (hidden),
        bone_map_entries "BoneMapEntries",
        anim_bone_entries "AnimBoneEntries",
        ragdoll_bone_entries "RagdollBoneEntries",
    }
    BoneMapEntry as "SoulsFormats.HKXPWV+BoneMapEntry" {
        unknown_value_a "UnknownValueA",
        unknown_value_b "UnknownValueB",
    }
    AnimBoneEntry as "SoulsFormats.HKXPWV+AnimBoneEntry" {
        skeleton_param_id "SkeletonParamID",
        unk2 "Unk2",
    }
    RagdollBoneEntry as "SoulsFormats.HKXPWV+RagdollBoneEntry" {
        ragdoll_param_id "RagdollParamID",
        damage_anim_id "DamageAnimID",
        npc_part_group_index "NPCPartGroupIndex",
        unknown "Unknown",
        unknown_bb "UnknownBB",
        unk0c "Unk0C",
        unk10 "Unk10",
        unk_db "UnkDB",
    }
    Acb as "SoulsFormats.ACB" {
        big_endian "BigEndian",
        assets "Assets",
    }
    // A list in C#
    MemberList as "SoulsFormats.ACB+Asset+Model+MemberList" {
        unk00 "Unk00",
        items "Items",
    }
    Member as "SoulsFormats.ACB+Asset+Model+Member" {
        text "Text",
        unk04 "Unk04",
    }
    // Without the fields of all assets
    Model as "SoulsFormats.ACB+Asset+Model" {
        unk0a "Unk0A",
        members "Members",
        draw_distance "DrawDistance",
        mesh_lod_rate "MeshLodRate",
        reflectible "Reflectible",
        normal_interaction "NormalInteraction",
        unk20 "Unk20",
        render_type "RenderType",
        disable_shadow_source "DisableShadowSource",
        disable_shadow_target "DisableShadowTarget",
        unk27 "Unk27",
        unk28 "Unk28",
        unk2c "Unk2C",
        fix_to_camera "FixToCamera",
        unk2e "Unk2E",
        low_texture_distance "LowTextureDistance",
        cheap_render_distance "CheapRenderDistance",
        unk34 "Unk34",
        unk35 "Unk35",
        unk36 "Unk36",
        unk37 "Unk37",
    }
}

/// `Mesh` and `Vertex` are names in several formats.
mod named {
    use super::{clm2, grass};
    use clm2::{Entry, Mesh};
    use grass::Vertex;

    sb_fields::fields! {
        Mesh as "SoulsFormats.CLM2+Mesh" {
            entries "Entries",
        }
        Entry as "SoulsFormats.CLM2+Mesh+Entry" {
            unk00 "Unk00",
            unk02 "Unk02",
        }
        Vertex as "SoulsFormats.GRASS+Vertex" {
            position "Position",
            grass_densities "GrassDensities" (private_set),
        }
    }
}

const ASSET: &str = "SoulsFormats.ACB+Asset";

static ASSET_TYPE: EnumDesc = EnumDesc {
    name: Cow::Borrowed("SoulsFormats.ACB+AssetType"),
    repr: EnumRepr::U16,
    options: Cow::Borrowed(&[
        option("PWV", 0),
        option("General", 1),
        option("Model", 2),
        option("Texture", 3),
        option("GITexture", 4),
        option("Motion", 5),
    ]),
};

const fn option(name: &'static str, value: i64) -> EnumOption {
    EnumOption { name: Cow::Borrowed(name), value }
}

/// How many fields every asset has: its paths and its type.
const COMMON: usize = 3;

/// A type for each [`AssetKind`], by its number.
static ASSETS: [LazyLock<TypeDesc>; 6] = [
    LazyLock::new(|| asset("PWV", 0, Vec::new())),
    LazyLock::new(|| asset("General", 1, Vec::new())),
    LazyLock::new(|| asset("Model", 2, Model::describe().fields.clone())),
    LazyLock::new(|| asset("Texture", 3, Vec::new())),
    LazyLock::new(|| asset("GITexture", 4, vec![field("Unk10", FieldType::I32, 0.into(), Access::ReadWrite)])),
    LazyLock::new(|| asset("Motion", 5, Vec::new())),
];

fn field(name: &'static str, ty: FieldType, default: Value, access: Access) -> FieldDesc {
    FieldDesc { name: Cow::Borrowed(name), ty, default, attributes: Vec::new(), access }
}

fn asset(name: &str, number: i64, fields: Vec<FieldDesc>) -> TypeDesc {
    let ty = FieldType::Enum(EnumRef::Static(&ASSET_TYPE));
    let common = [
        field("AbsolutePath", FieldType::String, "".into(), Access::ReadWrite),
        field("RelativePath", FieldType::String, "".into(), Access::ReadWrite),
        field("Type", ty, asset_type(number), Access::ReadOnly),
    ];
    TypeDesc {
        name: format!("{ASSET}+{name}").into(),
        variant_of: Some(Cow::Borrowed(ASSET)),
        fields: common.into_iter().chain(fields).collect(),
    }
}

fn asset_type(number: i64) -> Value {
    EnumValue { ty: EnumRef::Static(&ASSET_TYPE), value: number }.into()
}

impl AssetKind {
    fn number(&self) -> usize {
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

impl Asset {
    /// A new one, by its full C# type name.
    pub fn from_type_name(name: &str) -> Option<Self> {
        let kind = match name.strip_prefix(ASSET)?.strip_prefix('+')? {
            "PWV" => AssetKind::Pwv,
            "General" => AssetKind::General,
            "Model" => AssetKind::Model(Box::default()),
            "Texture" => AssetKind::Texture,
            "GITexture" => AssetKind::GiTexture { unk10: 0 },
            "Motion" => AssetKind::Motion,
            _ => return None,
        };
        Some(Self { absolute_path: String::new(), relative_path: String::new(), kind })
    }

    fn field(&self, index: usize) -> Option<&dyn Field> {
        match (index, &self.kind) {
            (0, _) => Some(&self.absolute_path),
            (1, _) => Some(&self.relative_path),
            (COMMON, AssetKind::GiTexture { unk10 }) => Some(unk10),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Field> {
        match (index, &mut self.kind) {
            (0, _) => Some(&mut self.absolute_path),
            (1, _) => Some(&mut self.relative_path),
            (COMMON, AssetKind::GiTexture { unk10 }) => Some(unk10),
            _ => None,
        }
    }
}

/// Lists need one. The property view asks which type a new asset has, so nobody sees it.
impl Default for Asset {
    fn default() -> Self {
        Self { absolute_path: String::new(), relative_path: String::new(), kind: AssetKind::General }
    }
}

impl Object for Asset {
    fn object_type(&self) -> TypeRef {
        TypeRef::Static(&ASSETS[self.kind.number()])
    }

    fn get_at(&self, index: usize) -> Option<Value> {
        match &self.kind {
            _ if index == COMMON - 1 => Some(asset_type(self.kind.number() as i64)),
            AssetKind::Model(model) if index >= COMMON => model.get_at(index - COMMON),
            _ => self.field(index).map(Field::get),
        }
    }

    fn set_at(&mut self, index: usize, value: Value) -> Result<()> {
        let len = self.object_type().fields.len();
        if index == COMMON - 1 {
            // Copies set every field, this one to what it is
            let current = asset_type(self.kind.number() as i64);
            return match FieldType::Enum(EnumRef::Static(&ASSET_TYPE)).convert(value)? {
                value if value == current => Ok(()),
                value => Err(FieldError::Mismatch {
                    expected: self.object_type().name.to_string(),
                    value: value.to_string(),
                }),
            };
        }
        match &mut self.kind {
            AssetKind::Model(model) if index >= COMMON => model.set_at(index - COMMON, value),
            _ => self.field_mut(index).ok_or(FieldError::OutOfRange { index, len })?.set(value),
        }
    }

    fn node_at(&self, index: usize) -> Node<'_> {
        match &self.kind {
            AssetKind::Model(model) if index >= COMMON => model.node_at(index - COMMON),
            _ => Node::Leaf,
        }
    }

    fn node_at_mut(&mut self, index: usize) -> NodeMut<'_> {
        match &mut self.kind {
            AssetKind::Model(model) if index >= COMMON => model.node_at_mut(index - COMMON),
            _ => NodeMut::Leaf,
        }
    }
}

impl Field for Asset {
    fn field_type() -> FieldType {
        FieldType::AnyOf(Cow::Borrowed(ASSET), ASSETS.iter().map(TypeRef::Static).collect())
    }

    fn get(&self) -> Value {
        sb_fields::snapshot(self).into()
    }

    fn set(&mut self, value: Value) -> Result<()> {
        let mismatch = |value: String| FieldError::Mismatch { expected: ASSET.to_string(), value };
        match value {
            Value::Object(object) => {
                let mut new =
                    Self::from_type_name(&object.ty.name).ok_or_else(|| mismatch(object.ty.name.to_string()))?;
                sb_fields::assign(&mut new, &object)?;
                *self = new;
                Ok(())
            }
            value => Err(mismatch(value.to_string())),
        }
    }

    fn node(&self) -> Node<'_> {
        Node::Object(self)
    }

    fn node_mut(&mut self) -> NodeMut<'_> {
        NodeMut::Object(self)
    }
}
