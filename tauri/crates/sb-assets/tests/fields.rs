//! Access to the parts of a model by their C# names.

#[path = "common/csharp_fields.rs"]
mod csharp_fields;

use csharp_fields::CSharp;
use sb_assets::flver::flver2::{FaceSet, Flver2, GxList, Material, Mesh, Texture, TilingType};
use sb_assets::flver::{BufferLayout, LayoutMember, LayoutSemantic, LayoutType, Node};
use sb_fields::{get, set, snapshot, Field, FieldError, FieldType, Value};
use sb_io::Vector3;

#[test]
fn the_fields_are_those_of_csharp() {
    let mut csharp = CSharp::new(
        include_str!("fixtures/flver_fields.json"),
        &[
            // `UseBoneWeights` as a number
            "SoulsFormats.FLVER2+Mesh.Dynamic",
            // Follows from the other fields
            "SoulsFormats.FLVER+LayoutMember.Size",
        ],
        &[
            ("SoulsFormats.FLVER+VertexBoneIndices", "int[4]"),
            ("SoulsFormats.FLVER+VertexBoneWeights", "float[4]"),
            ("SoulsFormats.FLVER2+BufferLayout", "List<SoulsFormats.FLVER+LayoutMember>"),
        ],
    );
    csharp.compare(&Flver2::field_type());
    csharp.finish();
}

fn model() -> Flver2 {
    let texture = Texture { path: "a.tif".into(), tiling_type_u: TilingType::Clamp, ..Texture::default() };
    Flver2 {
        nodes: vec![Node { name: "Master".into(), flags: 5, ..Node::default() }],
        materials: vec![Material { textures: vec![texture], ..Material::default() }],
        gx_lists: vec![GxList::default()],
        meshes: vec![Mesh {
            face_sets: vec![FaceSet { flags: FaceSet::MOTION_BLUR, ..FaceSet::default() }],
            vertices: vec![Default::default(); 3],
            ..Mesh::default()
        }],
        buffer_layouts: vec![BufferLayout(vec![LayoutMember::new(LayoutType::Float3, LayoutSemantic::Position, 0)])],
        ..Flver2::default()
    }
}

fn text(model: &Flver2, path: &str) -> String {
    get(model, path).unwrap().to_string()
}

fn change(model: &mut Flver2, path: &str, value: impl Into<Value>) -> sb_fields::Result<()> {
    set(model, path, value.into()).map(drop)
}

#[test]
fn values_are_reached_by_name() {
    let mut model = model();
    assert_eq!(text(&model, "Nodes[0].Name"), "Master");
    assert_eq!(text(&model, "Materials[0].Textures[0].TilingTypeU"), "Clamp");
    assert_eq!(text(&model, "BufferLayouts[0][0].Type"), "Float3");
    assert_eq!(text(&model, "Meshes[0].Vertices[2].BoneWeights[3]"), "0");

    change(&mut model, "Nodes[0].Translation", Vector3::new(1.0, 2.0, 3.0)).unwrap();
    assert_eq!(model.nodes[0].translation, Vector3::new(1.0, 2.0, 3.0));
    change(&mut model, "BufferLayouts[0][0].Semantic", 10).unwrap();
    assert_eq!(model.buffer_layouts[0].0[0].semantic, LayoutSemantic::VertexColor);
}

#[test]
fn flags_are_an_enum_that_can_hold_any_number() {
    let mut model = model();
    // Two flags have no single name
    assert_eq!(text(&model, "Nodes[0].Flags"), "5");
    assert_eq!(text(&model, "Meshes[0].FaceSets[0].Flags"), "MotionBlur");

    change(&mut model, "Nodes[0].Flags", 8).unwrap();
    assert_eq!((model.nodes[0].flags, text(&model, "Nodes[0].Flags").as_str()), (Node::BONE, "Bone"));
    change(&mut model, "Meshes[0].FaceSets[0].Flags", 0x8100_0000u32).unwrap();
    assert_eq!(model.meshes[0].face_sets[0].flags, 0x8100_0000);
    assert!(change(&mut model, "Meshes[0].FaceSets[0].Flags", -1).is_err());
    assert_eq!(model.meshes[0].face_sets[0].flags, 0x8100_0000);
}

#[test]
fn an_enum_of_the_file_only_takes_known_values() {
    let mut model = model();
    let error = change(&mut model, "Materials[0].Textures[0].TilingTypeU", 9).unwrap_err();
    assert!(matches!(error, FieldError::Mismatch { .. }), "{error}");
    assert_eq!(model.materials[0].textures[0].tiling_type_u, TilingType::Clamp);
}

#[test]
fn a_copy_has_every_value() {
    let model = model();
    let mut copy = Flver2::default();
    copy.set(snapshot(&model).into()).unwrap();
    assert_eq!(copy, model);
    assert!(matches!(BufferLayout::field_type(), FieldType::List(_)));
}
