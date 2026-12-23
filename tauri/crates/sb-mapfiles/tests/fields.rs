//! Access to the files beside a model by their C# names.

#[path = "../../sb-assets/tests/common/csharp_fields.rs"]
mod csharp_fields;

use csharp_fields::CSharp;
use sb_fields::{get, set, snapshot, Field, FieldError, Value};
use sb_mapfiles::acb::{Acb, Asset, AssetKind, Member, MemberList, Model};
use sb_mapfiles::hkxpwv::Hkxpwv;
use sb_mapfiles::{clm2::Clm2, edge::Edge, grass::Grass};

#[test]
fn the_fields_are_those_of_csharp() {
    // C# neither reads nor writes it
    let left_out = &["SoulsFormats.ACB+Asset+GITexture.Unk14"];
    let mut csharp = CSharp::new(include_str!("fixtures/model_fields.json"), left_out);
    for ty in [Clm2::field_type(), Edge::field_type(), Grass::field_type(), Hkxpwv::field_type(), Acb::field_type()] {
        csharp.compare(&ty);
    }
    assert!(csharp.not_created().is_empty());
    csharp.finish();
}

fn assets() -> Acb {
    let asset = |name: &str| Asset::from_type_name(&format!("SoulsFormats.ACB+Asset+{name}")).unwrap();
    let mut acb = Acb { assets: vec![asset("Model"), asset("GITexture"), asset("Motion")], ..Acb::default() };
    let member = Member { text: "a".into(), unk04: 7 };
    let members = Some(MemberList { unk00: 3, items: vec![member] });
    acb.assets[0].kind = AssetKind::Model(Box::new(Model { draw_distance: 50, members, ..Model::default() }));
    acb.assets[1].relative_path = "gi".into();
    acb
}

fn text(acb: &Acb, path: &str) -> String {
    get(acb, path).unwrap().to_string()
}

fn change(acb: &mut Acb, path: &str, value: impl Into<Value>) -> sb_fields::Result<()> {
    set(acb, path, value.into()).map(drop)
}

#[test]
fn an_asset_has_the_fields_of_its_kind() {
    let mut acb = assets();
    assert_eq!(text(&acb, "Assets[0].Type"), "Model");
    assert_eq!(text(&acb, "Assets[0].DrawDistance"), "50");
    assert_eq!(text(&acb, "Assets[0].Members.Items[0].Unk04"), "7");
    assert_eq!(text(&acb, "Assets[1].RelativePath"), "gi");

    change(&mut acb, "Assets[0].Members.Items[0].Text", "b").unwrap();
    change(&mut acb, "Assets[0].Unk37", true).unwrap();
    change(&mut acb, "Assets[1].Unk10", 4).unwrap();
    let AssetKind::Model(model) = &acb.assets[0].kind else { panic!() };
    assert_eq!((model.members.as_ref().unwrap().items[0].text.as_str(), model.unk37), ("b", true));
    assert_eq!(acb.assets[1].kind, AssetKind::GiTexture { unk10: 4 });

    // The type can't be changed, nor can a field that another kind has
    assert!(matches!(change(&mut acb, "Assets[0].Type", 1), Err(FieldError::Mismatch { .. })));
    assert!(matches!(change(&mut acb, "Assets[2].Unk10", 1), Err(FieldError::UnknownField { .. })));
}

#[test]
fn a_copy_has_every_value() {
    let acb = assets();
    let mut copy = Acb::default();
    copy.set(snapshot(&acb).into()).unwrap();
    assert_eq!(copy, acb);

    // Also those that nobody sees
    let mut file = Hkxpwv { version: 5, unk_c: 9, ..Hkxpwv::default() };
    file.des_group_counts[2] = 4;
    let mut copy = Hkxpwv::default();
    copy.set(snapshot(&file).into()).unwrap();
    assert_eq!(copy, file);
}
