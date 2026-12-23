//! Access by C# name to the smaller files beside an MSB, for the properties, searches and comparisons of the Map Editor.
//! ACB files are in `fields.rs`.
//!
//! - Left out is `Compression`, which reading gives beside the file.
//! - `FVB.Volume.Guid` is the text that .NET writes for it.
//! - An `FVB.Property` has a value of one type, where C# has a property for each and only writes that of `Type`. The others
//!   read as 0 and can't be set to anything else. The type can change between `Int` and `Enum`, and while the value is 0:
//!   setting it back, as undo does, wouldn't bring another value back.
//! - C# has no `AIP.BlockId` before it has read one, and can't make a new one without knowing it. Here there is a default.

use crate::aip::{Aip, AutoInvadePoint, BlockId};
use crate::btpb::{Btpb, BtpbVersion, Group, Probe};
use crate::fvb::{Fvb, Property, PropertyValue, Volume};
use crate::mpw::{Mpw, Panel};
use crate::msld::{Area, Edge, Msld};
use crate::util::enums;
use sb_fields::{
    field_desc, Described, EnumDesc, EnumOption, EnumRef, EnumRepr, EnumValue, Field, FieldError, FieldType, Node,
    NodeMut, Object, ObjectValue, Result, TypeDesc, TypeRef, Value,
};
use std::borrow::Cow;
use std::sync::LazyLock;

enums! {
    BtpbVersion: I32 BTPB_VERSION as "SoulsFormats.BTPB+BTPBVersion" {
        DarkSouls2LE "DarkSouls2LE" DarkSouls2BE "DarkSouls2BE" Bloodborne "Bloodborne" DarkSouls3 "DarkSouls3"
    }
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

/// What `fields!` gives a type besides `Object`, with a function that sets it to a copy of another one.
macro_rules! described {
    ($type:ident: $desc:ident, $set:expr) => {
        impl Described for $type {
            fn describe() -> TypeRef {
                TypeRef::Static(&$desc)
            }
        }

        impl Field for $type {
            fn field_type() -> FieldType {
                FieldType::Object(Self::describe())
            }

            fn get(&self) -> Value {
                sb_fields::snapshot(self).into()
            }

            fn set(&mut self, value: Value) -> Result<()> {
                match value {
                    Value::Object(object) => $set(self, &object),
                    value => Err(mismatch(&$desc.name, value)),
                }
            }

            fn node(&self) -> Node<'_> {
                Node::Object(self)
            }

            fn node_mut(&mut self) -> NodeMut<'_> {
                NodeMut::Object(self)
            }
        }
    };
}

fn mismatch(expected: &str, value: impl ToString) -> FieldError {
    FieldError::Mismatch { expected: expected.to_string(), value: value.to_string() }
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

described!(Volume: VOLUME, sb_fields::assign);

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

static PROPERTY_TYPE: EnumDesc = EnumDesc {
    name: Cow::Borrowed("SoulsFormats.FVB+PropertyType"),
    repr: EnumRepr::I32,
    options: Cow::Borrowed(&[
        EnumOption { name: Cow::Borrowed("Int"), value: 0 },
        EnumOption { name: Cow::Borrowed("Enum"), value: 1 },
        EnumOption { name: Cow::Borrowed("Float"), value: 2 },
        EnumOption { name: Cow::Borrowed("Bool"), value: 3 },
    ]),
    closed: true,
};

const PROPERTY_ID: usize = 0;
const PROPERTY_KIND: usize = 1;

static PROPERTY: LazyLock<TypeDesc> = LazyLock::new(|| {
    let new = Property::default();
    let Values { kind, int, float, byte } = Values::of(new.value);
    TypeDesc {
        name: Cow::Borrowed("SoulsFormats.FVB+Property"),
        variant_of: None,
        fields: vec![
            field_desc!(new.id, "ID"),
            field_desc!(kind, "Type"),
            field_desc!(int, "IntValue"),
            field_desc!(float, "FloatValue"),
            field_desc!(byte, "ByteValue"),
        ],
    }
});

/// A value as C# has it.
#[derive(Clone, Copy, Default)]
struct Values {
    kind: Kind,
    int: i32,
    float: f32,
    byte: u8,
}

/// The number of a `PropertyType`.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Kind(i64);

impl Field for Kind {
    fn field_type() -> FieldType {
        FieldType::Enum(EnumRef::Static(&PROPERTY_TYPE))
    }

    fn get(&self) -> Value {
        EnumValue { ty: EnumRef::Static(&PROPERTY_TYPE), value: self.0 }.into()
    }

    fn set(&mut self, value: Value) -> Result<()> {
        if let Value::Enum(value) = Self::field_type().convert(value)? {
            self.0 = value.value;
        }
        Ok(())
    }
}

impl Values {
    fn of(value: PropertyValue) -> Self {
        match value {
            PropertyValue::Int(int) => Self { kind: Kind(0), int, ..Self::default() },
            PropertyValue::Enum(int) => Self { kind: Kind(1), int, ..Self::default() },
            PropertyValue::Float(float) => Self { kind: Kind(2), float, ..Self::default() },
            PropertyValue::Bool(byte) => Self { kind: Kind(3), byte, ..Self::default() },
        }
    }

    /// The one of the type.
    fn used(self) -> PropertyValue {
        match self.kind {
            Kind(1) => PropertyValue::Enum(self.int),
            Kind(2) => PropertyValue::Float(self.float),
            Kind(3) => PropertyValue::Bool(self.byte),
            _ => PropertyValue::Int(self.int),
        }
    }

    fn is_same(self, other: Self) -> bool {
        let bits = |values: Self| (values.kind, values.int, values.float.to_bits(), values.byte);
        bits(self) == bits(other)
    }

    /// By the index of the property's field.
    fn field(&self, index: usize) -> Option<&dyn Field> {
        let fields: [&dyn Field; 4] = [&self.kind, &self.int, &self.float, &self.byte];
        fields.get(index.checked_sub(PROPERTY_KIND)?).copied()
    }

    fn set(&mut self, index: usize, value: Value) -> Result<()> {
        let fields: [&mut dyn Field; 4] = [&mut self.kind, &mut self.int, &mut self.float, &mut self.byte];
        let field = index.checked_sub(PROPERTY_KIND).and_then(|index| fields.into_iter().nth(index));
        field.ok_or(FieldError::OutOfRange { index, len: PROPERTY.fields.len() })?.set(value)
    }
}

described!(Property: PROPERTY, Property::copy_from);

impl Property {
    /// Forgets the values that the type doesn't use, as a file does in C#.
    fn copy_from(&mut self, value: &ObjectValue) -> Result<()> {
        if value.ty != Self::describe() || value.fields.len() != PROPERTY.fields.len() {
            return Err(mismatch(&PROPERTY.name, &value.ty.name));
        }
        let mut id = 0;
        let mut values = Values::default();
        for (index, value) in value.fields.iter().cloned().enumerate() {
            match index {
                PROPERTY_ID => id.set(value)?,
                _ => values.set(index, value)?,
            }
        }
        *self = Self { id, value: values.used() };
        Ok(())
    }
}

impl Object for Property {
    fn object_type(&self) -> TypeRef {
        Self::describe()
    }

    fn get_at(&self, index: usize) -> Option<Value> {
        match index {
            PROPERTY_ID => Some(self.id.into()),
            _ => Values::of(self.value).field(index).map(Field::get),
        }
    }

    fn set_at(&mut self, index: usize, value: Value) -> Result<()> {
        if index == PROPERTY_ID {
            return self.id.set(value);
        }
        let mut values = Values::of(self.value);
        values.set(index, value)?;
        let used = values.used();
        if !values.is_same(Values::of(used)) {
            let value = values.field(index).map(Field::get).unwrap_or_default();
            return Err(match index {
                PROPERTY_KIND => mismatch("Type while the property has a value other than 0", value),
                _ => mismatch(&format!("value of a property of type {}", values.kind.get()), value),
            });
        }
        self.value = used;
        Ok(())
    }
}
