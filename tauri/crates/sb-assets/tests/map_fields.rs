//! Access to the light files of a map by their C# names.

#[path = "common/csharp_fields.rs"]
mod csharp_fields;
#[path = "common/every_field.rs"]
mod every_field;

use csharp_fields::CSharp;
use every_field::{csharp_types, set_every_field};
use sb_assets::{Btab, BtabEntry, Btl, Light, LightType};
use sb_fields::{get, set, Field, FieldError, Value};
use sb_io::Vector3;
use std::collections::BTreeSet;

const BTL: &str = include_str!("fixtures/map_fields/btl.json");
const BTAB: &str = include_str!("fixtures/map_fields/btab.json");

#[test]
fn the_fields_are_those_of_csharp() {
    for (json, ty) in [(BTL, Btl::field_type()), (BTAB, Btab::field_type())] {
        let mut csharp = CSharp::new(json, &[]);
        csharp.compare(&ty);
        assert!(csharp.not_created().is_empty());
        csharp.finish();
    }
}

#[test]
fn every_field_can_be_set() {
    let tested = BTreeSet::from([
        set_every_field::<Btl>(&[]),
        set_every_field::<Light>(&[]),
        set_every_field::<Btab>(&[]),
        set_every_field::<BtabEntry>(&[]),
    ]);
    assert_eq!(tested, csharp_types(&[BTL, BTAB]));
}

#[test]
fn values_are_reached_by_name() {
    let mut btl = Btl { lights: vec![Light::default(); 2], ..Btl::default() };
    set(&mut btl, "Lights[1].Position", Vector3::new(1.0, 2.0, 3.0).into()).unwrap();
    set(&mut btl, "Lights[1].Position.Y", 5.into()).unwrap();
    assert_eq!(btl.lights[1].position, Vector3::new(1.0, 5.0, 3.0));
    assert_eq!(btl.lights[0].position, Vector3::default());
    set(&mut btl, "Lights[0].Unk64[3]", 9.into()).unwrap();
    assert_eq!(btl.lights[0].unk64, [0, 0, 0, 9]);

    let old = set(&mut btl, "Lights[0].Type", 2.into()).unwrap();
    assert_eq!((old.to_string().as_str(), btl.lights[0].r#type), ("Point", LightType::Directional));
    assert_eq!(get(&btl, "Lights[0].Type").unwrap().to_string(), "Directional");
    // No file can have another number
    let error = set(&mut btl, "Lights[0].Type", 3.into()).unwrap_err();
    assert!(matches!(error, FieldError::Mismatch { .. }), "{error}");
    assert_eq!(btl.lights[0].r#type, LightType::Directional);

    let mut btab = Btab { entries: vec![BtabEntry::default()], ..Btab::default() };
    set(&mut btab, "Entries[0].UVScale.X", Value::F32(0.5)).unwrap();
    assert_eq!((btab.entries[0].uv_scale.x, btab.entries[0].uv_scale.y), (0.5, 1.0));
}
