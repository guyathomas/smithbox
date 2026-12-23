//! Access to the smaller files of a map by their C# names.

#[path = "../../sb-assets/tests/common/csharp_fields.rs"]
mod csharp_fields;
#[path = "../../sb-assets/tests/common/every_field.rs"]
mod every_field;

use csharp_fields::CSharp;
use every_field::{csharp_types, set_every_field};
use sb_fields::{get, insert, set, snapshot, Access, Described, Field, FieldError, FieldType, ObjectValue, Value};
use sb_io::Vector3;
use sb_mapfiles::aip::{Aip, AutoInvadePoint, BlockId};
use sb_mapfiles::btpb::{Btpb, BtpbVersion, Group, Probe};
use sb_mapfiles::fvb::{Fvb, Property, PropertyValue, Volume};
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
        // Below, as its values depend on one another
        Property::describe().name.to_string(),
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

const PROPERTY_VALUES: [(PropertyValue, [&str; 4]); 4] = [
    (PropertyValue::Int(-8), ["Int", "-8", "0", "0"]),
    (PropertyValue::Enum(8), ["Enum", "8", "0", "0"]),
    (PropertyValue::Float(2.5), ["Float", "0", "2.5", "0"]),
    (PropertyValue::Bool(1), ["Bool", "0", "0", "1"]),
];
const PROPERTY_FIELDS: [&str; 4] = ["Type", "IntValue", "FloatValue", "ByteValue"];

fn fog(value: PropertyValue) -> Fvb {
    let volume = Volume { properties: vec![Property { id: 20, value }], ..Volume::default() };
    Fvb { volumes: vec![volume], ..Fvb::default() }
}

fn property_path(field: &str) -> String {
    format!("Volumes[0].Properties[0].{field}")
}

#[test]
fn a_fog_property_has_the_values_that_csharp_reads() {
    for (value, expected) in PROPERTY_VALUES {
        let mut fvb = fog(value);
        assert_eq!(PROPERTY_FIELDS.map(|field| text(&fvb, &property_path(field))), expected);
        let mut copy = Fvb::default();
        copy.set(snapshot(&fvb).into()).unwrap();
        assert_eq!(copy, fvb);

        set(&mut fvb, &property_path("ID"), 21.into()).unwrap();
        assert_eq!(fvb.volumes[0].properties[0], Property { id: 21, value });
    }
}

#[test]
fn a_change_of_a_fog_property_can_be_undone() {
    let mut changes = 0;
    for (value, _) in PROPERTY_VALUES.into_iter().chain([
        (PropertyValue::Int(0), [""; 4]),
        (PropertyValue::Enum(0), [""; 4]),
        (PropertyValue::Float(0.0), [""; 4]),
        (PropertyValue::Float(-0.0), [""; 4]),
        (PropertyValue::Float(f32::NAN), [""; 4]),
        (PropertyValue::Bool(0), [""; 4]),
    ]) {
        // Shows the sign of 0 and is the same for NaN
        let state = |fvb: &Fvb| format!("{fvb:?}");
        let before = state(&fog(value));
        for field in PROPERTY_FIELDS {
            for new in 0..4 {
                let mut fvb = fog(value);
                match set(&mut fvb, &property_path(field), new.into()) {
                    Ok(old) => {
                        changes += usize::from(state(&fvb) != before);
                        // Nothing is set that doesn't show, and so wouldn't be saved
                        let shown = Property::describe().field(field).unwrap().ty.convert(new.into());
                        assert_eq!(get(&fvb, &property_path(field)), shown);
                        set(&mut fvb, &property_path(field), old).unwrap();
                    }
                    Err(error) => assert!(matches!(error, FieldError::Mismatch { .. }), "{error}"),
                }
                assert_eq!(state(&fvb), before, "{field} = {new}");
            }
        }
    }
    assert!(changes > 40, "{changes}");
}

#[test]
fn the_type_of_a_fog_property_changes_while_it_is_0() {
    let mut fvb = fog(PropertyValue::Int(5));
    let path = |field| property_path(field);
    set(&mut fvb, &path("Type"), 1.into()).unwrap();
    assert_eq!(fvb, fog(PropertyValue::Enum(5)));

    let error = set(&mut fvb, &path("Type"), 2.into()).unwrap_err();
    assert_eq!(error.to_string(), "Float is not a valid Type while the property has a value other than 0");
    set(&mut fvb, &path("IntValue"), 0.into()).unwrap();
    set(&mut fvb, &path("Type"), 2.into()).unwrap();
    set(&mut fvb, &path("FloatValue"), Value::F32(1.5)).unwrap();
    assert_eq!(fvb, fog(PropertyValue::Float(1.5)));

    let error = set(&mut fvb, &path("IntValue"), 3.into()).unwrap_err();
    assert_eq!(error.to_string(), "3 is not a valid value of a property of type Float");
    assert!(set(&mut fvb, &path("Type"), 4.into()).is_err());
    assert_eq!(fvb, fog(PropertyValue::Float(1.5)));
}

#[test]
fn a_whole_fog_property_can_be_replaced() {
    let mut fvb = fog(PropertyValue::Int(5));
    insert(&mut fvb, "Volumes[0].Properties", 0, None).unwrap();
    assert_eq!(fvb.volumes[0].properties[0], Property::default());

    // A new one of another type still has the -1 of an Int, which C# doesn't save
    let mut new = ObjectValue::new(Property::describe());
    let FieldType::Enum(ty) = &Property::describe().field("Type").unwrap().ty.clone() else { panic!() };
    new.fields[1] = sb_fields::EnumValue { ty: ty.clone(), value: 2 }.into();
    new.fields[3] = Value::F32(0.25);
    let old = set(&mut fvb, "Volumes[0].Properties[1]", new.into()).unwrap();
    assert_eq!(fvb.volumes[0].properties[1], Property { id: 0, value: PropertyValue::Float(0.25) });
    set(&mut fvb, "Volumes[0].Properties[1]", old).unwrap();
    assert_eq!(fvb.volumes[0].properties[1], Property { id: 20, value: PropertyValue::Int(5) });

    let edge = snapshot(&Edge::default());
    assert!(set(&mut fvb, "Volumes[0].Properties[1]", edge.into()).is_err());
    assert!(set(&mut fvb, "Volumes[0].Properties[1]", Value::Null).is_err());
}
