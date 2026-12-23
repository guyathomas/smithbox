//! Access by C# name to the smaller files beside an MSB, for the properties, searches and comparisons of the Map Editor.
//! ACB files are in `fields.rs`.
//!
//! - Left out is `Compression`, which reading gives beside the file.
//! - `FVB.Volume.Guid` is the text that .NET writes for it.
//! - C# has no `AIP.BlockId` before it has read one, and can't make a new one without knowing it. Here there is a default.

use crate::aip::{Aip, AutoInvadePoint, BlockId};
use crate::btpb::{Btpb, BtpbVersion, Group, Probe};
use crate::fvb::{Fvb, Property, PropertyType, Volume};
use crate::mpw::{Mpw, Panel};
use crate::msld::{Area, Edge, Msld};
use crate::util::enums;
use sb_fields::{
    field_desc, Described, Field, FieldError, FieldType, Node, NodeMut, Object, Result, TypeDesc, TypeRef, Value,
};
use std::borrow::Cow;
use std::sync::LazyLock;

enums! {
    BtpbVersion: I32 BTPB_VERSION as "SoulsFormats.BTPB+BTPBVersion" {
        DarkSouls2LE "DarkSouls2LE" DarkSouls2BE "DarkSouls2BE" Bloodborne "Bloodborne" DarkSouls3 "DarkSouls3"
    }
    PropertyType: I32 PROPERTY_TYPE as "SoulsFormats.FVB+PropertyType" { Int "Int" Enum "Enum" Float "Float" Bool "Bool" }
}

sb_fields::fields! {
    Aip as "SoulsFormats.AIP" {
        version "Version",
        block_id "BlockId",
        points "Points",
    }
    BlockId as "SoulsFormats.AIP+BlockIdStruct" {
        index "Index",
        region "Region",
        block "Block",
        area "Area",
    }
    AutoInvadePoint as "SoulsFormats.AIP+AutoInvadePointInstance" {
        position "Position",
        rotation_y "RotationY",
    }
    Mpw as "SoulsFormats.MPW" {
        version "Version",
        panels "Panels",
    }
    Panel as "SoulsFormats.MPW+Panel" {
        position "Position",
        rotation "Rotation" [RotationRadians],
    }
    Msld as "SoulsFormats.MSLD" {
        version "Version",
        hash "Hash",
        areas "Areas",
    }
    Area as "SoulsFormats.MSLD+Area" {
        entity_id "EntityID",
        collision_number "CollisionNumber",
        unk0c "Unk0C",
        bounds_min "BoundsMin",
        bounds_max "BoundsMax",
        collision_position "CollisionPosition",
        edges "Edges" (read_only),
    }
    Edge as "SoulsFormats.MSLD+Edge" {
        start "Start",
        end "End",
        height "Height",
        unk_vector "UnkVector",
    }
    Fvb as "SoulsFormats.FVB" {
        version "Version",
        volumes "Volumes",
    }
    Property as "SoulsFormats.FVB+Property" {
        id "ID",
        r#type "Type",
        int_value "IntValue",
        float_value "FloatValue",
        byte_value "ByteValue",
    }
    Btpb as "SoulsFormats.BTPB" {
        version "Version",
        unk1c "Unk1C",
        unk28 "Unk28",
        groups "Groups",
    }
    Group as "SoulsFormats.BTPB+Group" {
        name "Name",
        flags08 "Flags08",
        unk10 "Unk10",
        unk14 "Unk14",
        unk18 "Unk18",
        unk1c "Unk1C",
        unk20 "Unk20",
        unk24 "Unk24",
        unk28 "Unk28",
        unk34 "Unk34",
        probes "Probes" [MsbCollapsedList],
        unk48 "Unk48",
        unk4c "Unk4C",
        unk50 "Unk50",
        unk94 "Unk94",
        unk95 "Unk95",
        unk96 "Unk96",
    }
    Probe as "SoulsFormats.BTPB+Probe" {
        coefficients "Coefficients" (private_set),
        light_mask "LightMask",
        unk1a "Unk1A",
        position "Position",
    }
}

// ----------------------------------------------------------------------------------------------------------- Fog volumes

static VOLUME: LazyLock<TypeDesc> = LazyLock::new(|| {
    let new = Volume::default();
    TypeDesc {
        name: Cow::Borrowed("SoulsFormats.FVB+Volume"),
        variant_of: None,
        fields: vec![
            field_desc!(guid_text(&new.guid), "Guid"),
            field_desc!(new.name, "Name"),
            field_desc!(new.unk1c, "Unk1C"),
            field_desc!(new.fog_id, "FogID"),
            field_desc!(new.height_map_name, "HeightMapName"),
            field_desc!(new.color_map_name, "ColorMapName"),
            field_desc!(new.texture_name3, "TextureName3"),
            field_desc!(new.position, "Position"),
            field_desc!(new.rotation, "Rotation"[RotationRadians]),
            field_desc!(new.scale, "Scale"),
            field_desc!(new.properties, "Properties"),
        ],
    }
});

sb_fields::field_access! {
    Volume {
        guid name unk1c fog_id height_map_name color_map_name texture_name3 position rotation scale properties
    }
}

/// The field that is text.
const GUID: usize = Index::guid as usize;

fn mismatch(expected: &str, value: Value) -> FieldError {
    FieldError::Mismatch { expected: expected.to_string(), value: value.to_string() }
}

impl Described for Volume {
    fn describe() -> TypeRef {
        TypeRef::Static(&VOLUME)
    }
}

impl Field for Volume {
    fn field_type() -> FieldType {
        FieldType::Object(Self::describe())
    }

    fn get(&self) -> Value {
        sb_fields::snapshot(self).into()
    }

    fn set(&mut self, value: Value) -> Result<()> {
        match value {
            Value::Object(object) => sb_fields::assign(self, &object),
            value => Err(mismatch(&VOLUME.name, value)),
        }
    }

    fn node(&self) -> Node<'_> {
        Node::Object(self)
    }

    fn node_mut(&mut self) -> NodeMut<'_> {
        NodeMut::Object(self)
    }
}

impl Object for Volume {
    fn object_type(&self) -> TypeRef {
        Self::describe()
    }

    fn get_at(&self, index: usize) -> Option<Value> {
        if index == GUID {
            return Some(guid_text(&self.guid).into());
        }
        self.field(index).map(Field::get)
    }

    fn set_at(&mut self, index: usize, value: Value) -> Result<()> {
        if index == GUID {
            self.guid = value.as_str().and_then(parse_guid).ok_or_else(|| mismatch("GUID", value))?;
            return Ok(());
        }
        let len = VOLUME.fields.len();
        self.field_mut(index).ok_or(FieldError::OutOfRange { index, len })?.set(value)
    }

    fn node_at(&self, index: usize) -> Node<'_> {
        self.field(index).filter(|_| index != GUID).map_or(Node::Leaf, Field::node)
    }

    fn node_at_mut(&mut self, index: usize) -> NodeMut<'_> {
        self.field_mut(index).filter(|_| index != GUID).map_or(NodeMut::Leaf, Field::node_mut)
    }
}

/// The order that a GUID's bytes are written in: its first three parts are numbers, stored with the lowest byte first.
const GUID_ORDER: [usize; 16] = [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15];

fn guid_text(guid: &[u8; 16]) -> String {
    let part = |places: &[usize]| places.iter().map(|&place| format!("{:02x}", guid[place])).collect::<String>();
    [0..4, 4..6, 6..8, 8..10, 10..16].map(|places| part(&GUID_ORDER[places])).join("-")
}

fn parse_guid(text: &str) -> Option<[u8; 16]> {
    let digits = text.replace('-', "");
    let mut guid = [0; 16];
    for (index, place) in GUID_ORDER.into_iter().enumerate() {
        guid[place] = u8::from_str_radix(digits.as_str().get(2 * index..2 * index + 2)?, 16).ok()?;
    }
    // Whether there was nothing else in the text, and the dashes at their places
    guid_text(&guid).eq_ignore_ascii_case(text).then_some(guid)
}
