//! Access to navigation files by their C# names.

#[path = "../../sb-assets/tests/common/csharp_fields.rs"]
mod csharp_fields;
#[path = "../../sb-assets/tests/common/every_field.rs"]
mod every_field;

use csharp_fields::CSharp;
use every_field::{csharp_types, set_every_field};
use sb_fields::{get, insert, set, snapshot, walk, Access, Described, Field, FieldError, Value};
use sb_io::Vector3;
use sb_nav::nva::{
    Connector, Entry10, Entry11, Entry13, Entry14, Entry3, Entry9, FaceData, GateNode, GraphConnection, LevelConnector,
    NavMeshConnection, Navmesh, NodeBank, NodeBankFace, NvaVersion, PointList, Section,
};
use sb_nav::{mcg, mcp, ngp, nvm, Mcg, Mcp, Ngp, Nva, Nvc, Nvm};
use std::collections::{BTreeMap, BTreeSet};

const NVA: &str = include_str!("fixtures/map_fields/nva.json");
const NVC: &str = include_str!("fixtures/map_fields/nvc.json");
const NGP: &str = include_str!("fixtures/map_fields/ngp.json");
const MCP: &str = include_str!("fixtures/map_fields/mcp.json");
const MCG: &str = include_str!("fixtures/map_fields/mcg.json");
const NVM: &str = include_str!("fixtures/map_fields/nvm.json");

/// The file with the connectors of an NVC under the name of those of an NVA, which they are here.
fn nvc() -> String {
    NVC.replace("SoulsFormats.NVC+Connector", "SoulsFormats.NVA+Connector")
}

#[test]
fn the_fields_are_those_of_csharp() {
    let sections: &[&str] = &["SoulsFormats.NVA+NavmeshSection", "SoulsFormats.NVA+PointListSection"];
    for (json, ty, left_out, not_created) in [
        (NVA, Nva::field_type(), &["SoulsFormats.NVA+PointListSection.Index"][..], sections),
        (&nvc(), Nvc::field_type(), &[], &[]),
        (NGP, Ngp::field_type(), &["SoulsFormats.NGP.MapIndex"], &[]),
        (MCP, Mcp::field_type(), &[], &[]),
        (MCG, Mcg::field_type(), &[], &[]),
    ] {
        let mut csharp = CSharp::new(json, left_out);
        csharp.compare(&ty);
        assert_eq!(csharp.not_created(), not_created);
        csharp.finish();
    }
}

/// C# has fields there and no properties, which nobody finds.
#[test]
fn an_nvm_is_hidden() {
    let mut csharp: BTreeMap<String, Vec<String>> = serde_json::from_str(NVM).unwrap();
    // Set by whoever reads the file
    assert_eq!(csharp.get_mut("SoulsFormats.NVM").unwrap().remove(0), "fileName");
    for desc in [Nvm::describe(), nvm::Triangle::describe(), nvm::SearchBox::describe(), nvm::Entity::describe()] {
        assert!(desc.fields.iter().all(|field| field.access == Access::Hidden));
        let names: Vec<_> = desc.fields.iter().map(|field| field.name.to_string()).collect();
        assert_eq!(csharp.remove(&*desc.name), Some(names), "{}", desc.name);
    }
    assert!(csharp.is_empty());
    assert!(matches!(get(&Nvm::default(), "Vertices"), Err(FieldError::UnknownField { .. })));
}

#[test]
fn every_field_can_be_set() {
    let items = &[("Items", "entries")];
    let tested = BTreeSet::from([
        set_every_field::<Nva>(&[]),
        set_every_field::<Section<Navmesh>>(items),
        set_every_field::<Section<FaceData>>(items),
        set_every_field::<Section<NodeBank>>(items),
        set_every_field::<Section<Entry3>>(items),
        set_every_field::<Section<Connector>>(items),
        set_every_field::<Section<LevelConnector>>(items),
        set_every_field::<Section<Entry9>>(items),
        set_every_field::<Section<Entry10>>(items),
        set_every_field::<Section<Entry11>>(items),
        set_every_field::<Section<Entry13>>(items),
        set_every_field::<Section<Entry14>>(items),
        set_every_field::<Section<PointList>>(items),
        set_every_field::<Navmesh>(&[]),
        set_every_field::<GateNode>(&[]),
        set_every_field::<FaceData>(&[]),
        set_every_field::<NodeBank>(&[]),
        set_every_field::<NodeBankFace>(&[]),
        set_every_field::<Entry3>(&[]),
        set_every_field::<Connector>(&[]),
        set_every_field::<NavMeshConnection>(&[]),
        set_every_field::<GraphConnection>(&[]),
        set_every_field::<LevelConnector>(&[]),
        set_every_field::<Entry9>(&[]),
        set_every_field::<Entry10>(&[]),
        set_every_field::<Entry11>(&[]),
        set_every_field::<Entry13>(&[]),
        set_every_field::<Entry14>(&[]),
        set_every_field::<PointList>(&[]),
        set_every_field::<Nvc>(&[]),
        set_every_field::<Ngp>(&[]),
        set_every_field::<ngp::Gate>(&[]),
        set_every_field::<ngp::GateLink>(&[]),
        set_every_field::<ngp::Mesh>(&[]),
        set_every_field::<ngp::Face>(&[]),
        set_every_field::<ngp::Edge>(&[]),
        set_every_field::<ngp::SplitNode>(&[]),
        set_every_field::<Mcp>(&[]),
        set_every_field::<mcp::Room>(&[]),
        set_every_field::<Mcg>(&[]),
        set_every_field::<mcg::Node>(&[]),
        set_every_field::<mcg::Edge>(&[]),
    ]);
    assert_eq!(tested, csharp_types(&[NVA, &nvc(), NGP, MCP, MCG]));

    // Not in those files
    set_every_field::<Nvm>(&[]);
    set_every_field::<nvm::Triangle>(&[]);
    set_every_field::<nvm::SearchBox>(&[]);
    set_every_field::<nvm::Entity>(&[]);
}

fn text(object: &dyn sb_fields::Object, path: &str) -> String {
    get(object, path).unwrap().to_string()
}

#[test]
fn an_nva_is_reached_through_its_sections() {
    let mut nva = Nva::default();
    let navmesh = Navmesh { name_id: 7, gate_nodes: vec![GateNode::default()], ..Navmesh::default() };
    nva.navmeshes.as_mut().unwrap().entries = vec![navmesh.clone(), navmesh];
    assert_eq!((text(&nva, "Version"), text(&nva, "Navmeshes.Version")), ("EldenRing".into(), "4".into()));
    assert_eq!(text(&nva, "Navmeshes.Items[1].NameID"), "7");

    set(&mut nva, "Navmeshes.Items[1].Position.X", 2.into()).unwrap();
    set(&mut nva, "Navmeshes.Items[1].GateNodes[0].NodeSubID", 5.into()).unwrap();
    insert(&mut nva, "NodeBanks.Items", 0, None).unwrap();
    let navmeshes = &nva.navmeshes.as_ref().unwrap().entries;
    assert_eq!((navmeshes[1].position, navmeshes[1].gate_nodes[0].node_sub_id), (Vector3::new(2.0, 0.0, 0.0), 5));
    assert_eq!((navmeshes[0].position, navmeshes[0].gate_nodes[0].node_sub_id), (Vector3::default(), 0));
    assert_eq!(nva.node_banks.as_ref().unwrap().entries, [NodeBank::default()]);

    set(&mut nva, "Version", 5.into()).unwrap();
    assert_eq!(nva.version, NvaVersion::Sekiro);
    // No file can have another number
    assert!(matches!(set(&mut nva, "Version", 6.into()), Err(FieldError::Mismatch { .. })));
    assert_eq!(nva.version, NvaVersion::Sekiro);
}

#[test]
fn a_section_can_be_absent() {
    let mut nva = Nva::default();
    assert_eq!(get(&nva, "Entries14"), Ok(Value::Null));
    assert!(matches!(get(&nva, "Entries14.Items"), Err(FieldError::Absent(_))));

    let old = set(&mut nva, "FaceDatas", Value::Null).unwrap();
    assert_eq!(nva.face_datas, None);
    set(&mut nva, "FaceDatas", old).unwrap();
    assert_eq!(nva, Nva::default());
}

#[test]
fn the_index_that_an_empty_navmesh_had_is_kept_by_copies() {
    let navmesh = Navmesh { empty_gate_node_index: Some(9), ..Navmesh::default() };
    let mut copy = Navmesh::default();
    copy.set(snapshot(&navmesh).into()).unwrap();
    assert_eq!(copy, navmesh);
    assert!(matches!(get(&navmesh, "EmptyGateNodeIndex"), Err(FieldError::UnknownField { .. })));
}

#[test]
fn trees_are_followed_to_their_leaves() {
    let leaf = |face| ngp::SplitNode { split: 1.0, face_indices: Some(vec![face]), ..Default::default() };
    let root = ngp::SplitNode { left: Some(Box::new(leaf(3))), right: Some(Box::new(leaf(4))), ..Default::default() };
    let mut ngp = Ngp { meshes: vec![ngp::Mesh { split_tree_root: root, ..Default::default() }], ..Ngp::default() };
    set(&mut ngp, "Meshes[0].SplitTreeRoot.Right.FaceIndices[0]", 6.into()).unwrap();

    let mut faces = Vec::new();
    walk(&ngp, &mut |path, field, value| {
        if field.name == "FaceIndices" && value != Value::Null {
            faces.push(format!("{path} = {value}"));
        }
    });
    let expected = ["Left.FaceIndices[0] = 3", "Right.FaceIndices[0] = 6"];
    assert_eq!(faces, expected.map(|text| format!("Meshes[0].SplitTreeRoot.{text}")));

    let boxes = nvm::SearchBox { child_box4: Some(Box::default()), ..Default::default() };
    let nvm = Nvm { root_box: boxes, ..Nvm::default() };
    let mut copy = Nvm::default();
    copy.set(snapshot(&nvm).into()).unwrap();
    assert_eq!(copy, nvm);
}
