//! Access to the smaller files of a map by their C# names.

#[path = "../../sb-assets/tests/common/csharp_fields.rs"]
mod csharp_fields;
#[path = "../../sb-assets/tests/common/every_field.rs"]
mod every_field;

use csharp_fields::CSharp;
use every_field::{csharp_types, set_every_field};
use sb_fields::{get, insert, set, Access, Described, Field, FieldError, Value};
use sb_io::{SoulsFile, Vector3};
use sb_mapfiles::aip::{Aip, AutoInvadePoint, BlockId};
use sb_mapfiles::btpb::{Btpb, BtpbVersion, Group, Probe};
use sb_mapfiles::fvb::{Fvb, Property, PropertyType, Volume};
use sb_mapfiles::mpw::{Mpw, Panel};
use sb_mapfiles::msld::{Area, Edge, Msld};
use std::collections::BTreeSet;

const AIP: &str = include_str!("fixtures/map_fields/aip.json");
const MPW: &str = include_str!("fixtures/map_fields/mpw.json");
const MSLD: &str = include_str!("fixtures/map_fields/msld.json");
const FVB: &str = include_str!("fixtures/map_fields/fvb.json");
const BTPB: &str = include_str!("fixtures/map_fields/btpb.json");

#[test]
fn the_fields_are_those_of_csharp() {
    let block_id: &[&str] = &["SoulsFormats.AIP+BlockIdStruct"];
    for (json, ty, not_created) in [
        (AIP, Aip::field_type(), block_id),
        (MPW, Mpw::field_type(), &[]),
        (MSLD, Msld::field_type(), &[]),
        (FVB, Fvb::field_type(), &[]),
        (BTPB, Btpb::field_type(), &[]),
    ] {
        let mut csharp = CSharp::new(json, &[]);
        csharp.compare(&ty);
        assert_eq!(csharp.not_created(), not_created);
        csharp.finish();
    }
}

#[test]
fn every_field_can_be_set() {
    let tested = BTreeSet::from([
        set_every_field::<Aip>(&[]),
        set_every_field::<BlockId>(&[]),
        set_every_field::<AutoInvadePoint>(&[]),
        set_every_field::<Mpw>(&[]),
        set_every_field::<Panel>(&[]),
        set_every_field::<Msld>(&[]),
        set_every_field::<Area>(&[]),
        set_every_field::<Edge>(&[]),
        set_every_field::<Fvb>(&[]),
        set_every_field::<Volume>(&[]),
        set_every_field::<Btpb>(&[]),
        set_every_field::<Group>(&[]),
        set_every_field::<Probe>(&[]),
        set_every_field::<Property>(&[]),
    ]);
    assert_eq!(tested, csharp_types(&[AIP, MPW, MSLD, FVB, BTPB]));
}

fn text(object: &dyn sb_fields::Object, path: &str) -> String {
    get(object, path).unwrap().to_string()
}

#[test]
fn values_are_reached_by_name() {
    let area = Area { edges: vec![Edge::default()], ..Area::default() };
    let mut msld = Msld { areas: vec![area], ..Msld::default() };
    // C# has no setter for the list, but its items can change
    assert_eq!(Area::describe().field("Edges").unwrap().access, Access::ReadOnly);
    set(&mut msld, "Areas[0].Edges[0].Start.Y", 3.into()).unwrap();
    assert_eq!(msld.areas[0].edges[0].start, Vector3::new(-5.0, 3.0, 0.0));

    let mut btpb = Btpb { groups: vec![Group::default()], ..Btpb::default() };
    assert_eq!(get(&btpb, "Groups[0].Name"), Ok(Value::Null));
    set(&mut btpb, "Groups[0].Name", "probes".into()).unwrap();
    assert_eq!(btpb.groups[0].name.as_deref(), Some("probes"));
    insert(&mut btpb, "Groups[0].Probes", 0, None).unwrap();
    set(&mut btpb, "Groups[0].Probes[0].Coefficients[11]", (-7).into()).unwrap();
    assert_eq!(btpb.groups[0].probes[0].coefficients, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -7]);
    set(&mut btpb, "Version", 2.into()).unwrap();
    assert_eq!((btpb.version, text(&btpb, "Version").as_str()), (BtpbVersion::Bloodborne, "Bloodborne"));
    assert!(set(&mut btpb, "Version", 4.into()).is_err());
    assert_eq!(btpb.version, BtpbVersion::Bloodborne);

    let mut aip = Aip::default();
    set(&mut aip, "BlockId.Area", 60.into()).unwrap();
    assert!(set(&mut aip, "BlockId.Area", 256.into()).is_err());
    assert_eq!(aip.block_id, BlockId { index: 0, region: 0, block: 0, area: 60 });
}

#[test]
fn a_guid_is_the_text_of_dotnet() {
    let guid = std::array::from_fn(|index| index as u8 + 0xA0);
    let mut volume = Volume { guid, ..Volume::default() };
    // Written by .NET
    let expected: String = serde_json::from_str(include_str!("fixtures/map_fields/guid.json")).unwrap();
    assert_eq!(text(&volume, "Guid"), expected);
    let old = set(&mut volume, "Guid", "00112233-4455-6677-8899-AABBCCDDEEFF".into()).unwrap();
    let bytes = [0x33, 0x22, 0x11, 0, 0x55, 0x44, 0x77, 0x66, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
    assert_eq!(volume.guid, bytes);

    for wrong in [
        "",
        "00112233-4455-6677-8899-aabbccddeef",
        "00112233-4455-6677-8899-aabbccddeeff0",
        "00112233445566778899aabbccddeeff",
        "0011223-34455-6677-8899-aabbccddeeff",
        "+0112233-4455-6677-8899-aabbccddeeff",
        "é0112233-4455-6677-8899-aabbccddeef",
    ] {
        let error = set(&mut volume, "Guid", wrong.into()).unwrap_err();
        assert!(matches!(error, FieldError::Mismatch { .. }), "{wrong}: {error}");
    }
    assert!(set(&mut volume, "Guid", 5.into()).is_err());
    assert_eq!(volume.guid, bytes);

    set(&mut volume, "Guid", old).unwrap();
    assert_eq!(volume.guid, guid);
}

fn fog(property: Property) -> Fvb {
    Fvb { volumes: vec![Volume { properties: vec![property], ..Volume::default() }], ..Fvb::default() }
}

#[test]
fn a_fog_property_can_change_its_type() {
    let before = Property { id: 20, r#type: PropertyType::Int, int_value: 5, float_value: 0.0, byte_value: 0 };
    let mut fvb = fog(before);
    let old = set(&mut fvb, "Volumes[0].Properties[0].Type", 2.into()).unwrap();
    set(&mut fvb, "Volumes[0].Properties[0].FloatValue", Value::F32(1.5)).unwrap();
    let after = fvb.volumes[0].properties[0];
    assert_eq!(after, Property { r#type: PropertyType::Float, float_value: 1.5, ..before });

    // Nothing is lost before it is saved
    set(&mut fvb, "Volumes[0].Properties[0].Type", old).unwrap();
    assert_eq!(fvb.volumes[0].properties[0], Property { float_value: 1.5, ..before });
    assert!(set(&mut fvb, "Volumes[0].Properties[0].Type", 4.into()).is_err());

    insert(&mut fvb, "Volumes[0].Properties", 0, None).unwrap();
    assert_eq!(fvb.volumes[0].properties[0], Property::default());
}

#[test]
fn a_fog_property_is_saved_with_the_value_of_its_type() {
    let all = Property { id: 20, r#type: PropertyType::Int, int_value: 5, float_value: 1.5, byte_value: 1 };
    let none = Property { int_value: 0, float_value: 0.0, byte_value: 0, ..all };
    for saved in [
        Property { r#type: PropertyType::Int, int_value: 5, ..none },
        Property { r#type: PropertyType::Enum, int_value: 5, ..none },
        Property { r#type: PropertyType::Float, float_value: 1.5, ..none },
        Property { r#type: PropertyType::Bool, byte_value: 1, ..none },
    ] {
        let written = fog(Property { r#type: saved.r#type, ..all }).to_bytes().unwrap();
        let read = Fvb::from_bytes(&written).unwrap();
        assert_eq!(read, fog(saved));
        // A file that was read stays the same
        assert_eq!(read.to_bytes().unwrap(), written);
    }
}

#[test]
fn a_bool_can_be_the_last_byte_of_a_file() {
    let mut file = fog(Property { r#type: PropertyType::Bool, byte_value: 1, ..Property::default() });
    let mut data = file.to_bytes().unwrap();
    // The value offset comes after the header, the name, and the property's ID and type, and counts from the header's end
    let offset = 0x3C + 0x10 + 8;
    let last = data.len() as i32 - 1 - 0x3C;
    assert_eq!(data[offset..offset + 4], 0x20i32.to_le_bytes());
    data[offset..offset + 4].copy_from_slice(&last.to_le_bytes());
    file.volumes[0].properties[0] = Property { int_value: 0, byte_value: 0, ..file.volumes[0].properties[0] };
    assert_eq!(Fvb::from_bytes(&data).unwrap(), file);
}
