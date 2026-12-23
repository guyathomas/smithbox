//! Access to the parts of a model by their C# names.

#[path = "common/csharp_fields.rs"]
mod csharp_fields;

use csharp_fields::CSharp;
use sb_assets::flver::flver2::{FaceSet, Flver2, GxList, Material, Mesh, Texture, TilingType};
use sb_assets::flver::{BufferLayout, LayoutMember, LayoutSemantic, LayoutType, Node};
use sb_fields::{assign, get, set, snapshot, Field, FieldError, FieldType, Value};
use sb_io::Vector3;

#[test]
fn the_fields_are_those_of_csharp() {
    let mut csharp = CSharp::new(
        include_str!("fixtures/flver_fields.json"),
        &[
            // `UseBoneWeights` as a number
            "SoulsFormats.FLVER2+Mesh.Dynamic",
            // Follow from the other fields
            "SoulsFormats.FLVER+LayoutMember.Size",
            "SoulsFormats.FLVER2+BufferLayout.Size",
        ],
    );
    csharp.compare(&Flver2::field_type());
    assert_eq!(
        csharp.not_created(),
        [
            "SoulsFormats.FLVER+LayoutMember",
            "SoulsFormats.FLVER+Vertex",
            "SoulsFormats.FLVER2+SkeletonSet+Bone",
            "SoulsFormats.FLVER2+VertexBuffer",
        ]
    );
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
    // The editor shows how many vertices there are, not what is in them
    assert!(get(&model, "Meshes[0].Vertices[2]").is_ok());
    assert!(matches!(get(&model, "Meshes[0].Vertices[2].Normal"), Err(FieldError::UnknownField { .. })));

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
fn a_value_that_does_not_fit_changes_nothing() {
    let mut model = model();
    let before = model.clone();
    let error = change(&mut model, "Materials[0].Textures[0].TilingTypeU", 9).unwrap_err();
    assert!(matches!(error, FieldError::Mismatch { .. }), "{error}");

    // The same deep in a copy, from a file or the clipboard
    let mut copy = snapshot(&Flver2 { buffer_layouts: before.buffer_layouts.clone(), ..Flver2::default() });
    let Some(Value::Array(layouts)) = copy.fields.iter_mut().find(|value| value.len() == Some(1)) else { panic!() };
    let Value::Array(members) = &mut layouts[0] else { panic!() };
    let Value::Object(member) = &mut members[0] else { panic!() };
    let semantic = member.ty.position("Semantic").unwrap();
    member.fields[semantic] = 4.into();
    assert!(assign(&mut model, &copy).is_err());
    assert_eq!(model, before);
}

#[test]
fn a_copy_has_every_value() {
    let model = model();
    let mut copy = Flver2::default();
    copy.set(snapshot(&model).into()).unwrap();
    assert_eq!(copy, model);
    assert!(matches!(BufferLayout::field_type(), FieldType::List(_)));
}
