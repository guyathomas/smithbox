//! The properties of what is selected, as the page asks for them.

mod world;

use ed_model::model_core::*;
use ed_model::ui_props::OBJECTS;
use sb_assets::flver::flver2::Flver2;
use sb_contract::{assert_bindings, DocId, ErrorCode, Result};
use serde_json::{json, Value as Json};
use world::*;

#[test]
fn bindings() {
    assert_bindings("ed-model/ui_props", ed_model::ui_props::register);
}

/// The grid of some objects in view 0.
struct Grid<'a> {
    world: &'a World,
    objects: Vec<u32>,
}

impl Grid<'_> {
    fn target(&self) -> Json {
        json!({ "source": OBJECTS, "objects": self.objects, "view": 0 })
    }

    fn rows(&self, open: &[&str]) -> Vec<Json> {
        let rows: Json = self.world.call("props/rows", json!({ "target": self.target(), "open": open })).unwrap();
        rows["rows"].as_array().unwrap().clone()
    }

    fn row(&self, path: &str) -> Json {
        self.rows(&[]).into_iter().find(|row| row["path"] == path).unwrap_or_else(|| panic!("no {path}"))
    }

    fn paths(&self, open: &[&str]) -> Vec<String> {
        self.rows(open).iter().map(|row| row["path"].as_str().unwrap().to_owned()).collect()
    }

    fn edit(&self, edit: Json) -> Result<Json> {
        let history = json!({ "editor": "model", "view": 0 });
        self.world.call("props/edit", json!({ "target": self.target(), "history": history, "edit": edit }))
    }

    fn set(&self, path: &str, text: &str) -> Result<Json> {
        self.edit(json!({ "kind": "Set", "path": path, "text": [text] }))
    }

    /// The labels of the list that a field picks from.
    fn choices(&self, path: &str) -> Vec<String> {
        let name = self.row(path)["widget"]["options"]["Named"].clone();
        let choices: Vec<Json> = self.world.call("props/options", json!({ "source": OBJECTS, "name": name })).unwrap();
        choices.iter().map(|choice| choice["label"].as_str().unwrap().to_owned()).collect()
    }
}

fn grid<'a>(world: &'a World, model: DocId, kind: ObjectKind, at: &[usize]) -> Grid<'a> {
    let objects = world.objects(model, kind);
    Grid { world, objects: at.iter().map(|at| objects[*at]).collect() }
}

fn decorations<'a>(row: &'a Json, kind: &str) -> Vec<&'a Json> {
    row["decorations"].as_array().unwrap().iter().filter(|decoration| decoration["kind"] == kind).collect()
}

fn flver<R>(world: &World, model: DocId, read: impl FnOnce(&Flver2) -> R) -> R {
    world.doc(model, |doc| read(doc.flver()))
}

#[test]
fn fields_have_names_types_and_help() {
    let (world, model) = World::with_model();
    let bone = grid(&world, model, ObjectKind::Node, &[3]);
    let row = bone.row("Name");
    assert_eq!(row["cells"][0]["text"], json!(["Hand"]));
    let ty = |row: &Json| decorations(row, "Custom")[0]["data"].clone();
    assert_eq!(ty(&row), json!({ "type": "string", "shown": false }));
    let parent = bone.row("ParentIndex");
    let label = |row: &Json| row["label"].as_str().unwrap().to_owned();
    assert_ne!(label(&parent), "ParentIndex", "the name of the community");
    assert_ne!(parent["help"], "");
    world.set(|settings| {
        settings.ModelEditor_Properties_Enable_Commmunity_Names = false;
        settings.ModelEditor_Properties_Enable_Type_Column = true;
    });
    let parent = bone.row("ParentIndex");
    assert_eq!((label(&parent).as_str(), &ty(&parent)), ("ParentIndex", &json!({ "type": "short", "shown": true })));

    // Entries of a list have their number
    let material = grid(&world, model, ObjectKind::Material, &[0]);
    let texture = material.row("Textures[0]");
    assert_eq!(
        (label(&texture).as_str(), &ty(&texture)["type"]),
        ("Textures: 0", &json!("SoulsFormats.FLVER2+Texture"))
    );
    let mesh = grid(&world, model, ObjectKind::Mesh, &[0]);
    assert_eq!(label(&mesh.row("BoneIndices[1]")), "BoneIndices[1]");
}

#[test]
fn settings_open_groups_and_hide_mesh_data() {
    let (world, model) = World::with_model();
    let mesh = grid(&world, model, ObjectKind::Mesh, &[0]);
    let has = |open: &[&str], path: &str| mesh.paths(open).iter().any(|other| other == path);
    assert!(has(&[], "Vertices") && has(&[], "FaceSets[0].Indices[2]") && has(&[], "BoundingBox.Min"));
    assert!(!has(&["FaceSets"], "FaceSets[0]"));
    world.set(|settings| settings.ModelEditor_Properties_Auto_Open_Tree = false);
    assert!(!has(&[], "FaceSets[0]") && has(&["FaceSets"], "FaceSets[0]"));
    world.set(|settings| settings.ModelEditor_Properties_Enable_Mesh_Fields = false);
    assert!(!has(&[], "Vertices") && has(&[], "MaterialIndex"));
}

#[test]
fn flags_are_set_one_by_one() {
    let (world, model) = World::with_model();
    let bone = grid(&world, model, ObjectKind::Node, &[3]);
    let row = bone.row("Flags");
    assert_eq!((&row["widget"]["kind"], &row["cells"][0]["text"]), (&json!("Flags"), &json!(["10"])));
    let choices = row["widget"]["options"]["Inline"].as_array().unwrap().clone();
    assert!(choices.iter().any(|choice| *choice == json!({ "value": "8", "label": "Bone" })), "{choices:?}");
    bone.set("Flags", "14").unwrap();
    assert_eq!(flver(&world, model, |flver| flver.nodes[3].flags), 14);
}

#[test]
fn bones_and_materials_are_picked_by_name() {
    let (world, model) = World::with_model();
    let mesh = grid(&world, model, ObjectKind::Mesh, &[0]);
    let row = mesh.row("MaterialIndex");
    assert_eq!((&row["widget"]["kind"], &row["cells"][0]["text"]), (&json!("Enum"), &json!(["1"])));
    assert_eq!(decorations(&row, "Reference")[0]["command"], "model/select/material/1");
    assert_eq!(mesh.choices("MaterialIndex"), ["0: Cloth", "1: Skin"]);
    let names = mesh.choices("NodeIndex");
    assert_eq!((names.len(), &*names[0], &*names[4]), (8, "-1: None", "3: Hand"));
    mesh.set("MaterialIndex", "0").unwrap();
    assert_eq!(flver(&world, model, |flver| flver.meshes[0].material_index), 0);

    // Not itself, and none of those below it
    let bone = grid(&world, model, ObjectKind::Node, &[2]);
    assert_eq!(bone.choices("ParentIndex"), ["-1: None", "0: Master", "1: Pelvis", "4: Body", "5: Tail", "6: Unused"]);
    let child = bone.row("FirstChildIndex");
    assert_eq!(child["readOnly"], true);
    assert!(child["help"].as_str().unwrap().ends_with(&world.text("MODEL_Properties_Reference_Maintained_TT", &[])));

    // The lists get another name with the names in them, because the page keeps them by it
    let list = |grid: &Grid, path| grid.row(path)["widget"]["options"]["Named"].clone();
    let before = [list(&mesh, "MaterialIndex"), list(&mesh, "NodeIndex"), list(&bone, "ParentIndex")];
    bone.set("Name", "Neck").unwrap();
    let after = [list(&mesh, "MaterialIndex"), list(&mesh, "NodeIndex"), list(&bone, "ParentIndex")];
    assert_eq!(before[0], after[0]);
    assert!(before[1] != after[1] && before[2] != after[2]);
    assert_eq!(mesh.choices("NodeIndex")[3], "2: Neck");
    let wrong =
        |name: &str| world.call::<Json>("props/options", json!({ "source": OBJECTS, "name": name })).unwrap_err().code;
    assert_eq!((wrong("7"), wrong("1/2/Mesh/0/0")), (ErrorCode::NotFound, ErrorCode::NotFound));
}

#[test]
fn a_skeleton_links_to_its_own_bones() {
    let (world, model) = World::with_model();
    let skeletons = grid(&world, model, ObjectKind::Skeletons, &[0]);
    let to = |path: &str| {
        let row = skeletons.row(path);
        let found =
            decorations(&row, "Reference").first().map(|found| (found["text"].clone(), found["command"].clone()));
        found.map(|(text, command)| [text, command])
    };
    // The third bone of the list has the second as its parent, which is Spine
    assert_eq!(to("BaseSkeleton[2].ParentIndex"), Some([json!("Spine"), json!("model/select/node/2")]));
    assert_eq!(to("AllSkeletons[2].ParentIndex"), Some([json!("Pelvis"), json!("model/select/node/1")]));
    assert_eq!(to("BaseSkeleton[0].ParentIndex"), None);
    assert_eq!(skeletons.row("BaseSkeleton[2].NodeIndex")["widget"]["kind"], "Enum");
}

#[test]
fn several_objects_are_edited_together() {
    let (world, model) = World::with_model();
    let dummies = grid(&world, model, ObjectKind::Dummy, &[0, 1]);
    assert_eq!(dummies.row("ReferenceID")["cells"][0]["mixed"], true);
    assert_eq!(dummies.row("Unk34")["cells"][0]["mixed"], false);
    dummies.set("ReferenceID", "220").unwrap();
    assert_eq!(
        flver(&world, model, |flver| flver.dummies.iter().map(|d| d.reference_id).collect::<Vec<_>>()),
        [220, 220, 100]
    );

    let dummy = world.objects(model, ObjectKind::Dummy)[0];
    let both = Grid { world: &world, objects: vec![dummy, world.objects(model, ObjectKind::Node)[0]] };
    let error = world.call::<Json>("props/rows", json!({ "target": both.target(), "open": [] })).unwrap_err();
    assert_eq!(error.code, ErrorCode::Invalid);
    let gone = Grid { world: &world, objects: vec![9_999_999] };
    assert_eq!(gone.set("Name", "x").unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn a_search_finds_fields_and_values() {
    let (world, model) = World::with_model();
    let search = |text: &str, exact: bool| {
        let () = world.call("model/properties/search", json!({ "view": 0, "text": text, "exact": exact })).unwrap();
    };
    let material = grid(&world, model, ObjectKind::Material, &[0]);
    search("texture", false);
    let found = material.paths(&[]);
    assert_eq!(found[0], "Textures");
    assert!(found.contains(&"Textures[0].Path".to_owned()) && !found.contains(&"MTD".to_owned()));

    // Only what is found, with the groups it is in
    search("Path", true);
    assert_eq!(material.paths(&[]), ["Textures", "Textures[0]", "Textures[0].Path"]);
    // A closed group can be opened again
    assert_eq!(material.paths(&["Textures[0]"]), ["Textures", "Textures[0]"]);
    search("val:cloth_a", false);
    assert_eq!(material.paths(&[]), ["Textures", "Textures[0]", "Textures[0].Path"]);
    search("val:Cloth", true);
    assert_eq!(material.paths(&[]), ["Name"]);
    search("nothing like it", false);
    assert_eq!(material.paths(&[]), [""; 0]);
    let all = json!({ "target": { "source": OBJECTS, "objects": material.objects }, "open": [] });
    let all: Json = world.call("props/rows", all).unwrap();
    assert!(all["rows"].as_array().unwrap().len() > 5, "without the view there is no search");
    search(" ", false);
    assert!(material.paths(&[]).len() > 5);
}

#[test]
fn entries_are_added_and_removed() {
    let (world, model) = World::with_model();
    let material = grid(&world, model, ObjectKind::Material, &[0]);
    assert_eq!(material.row("Textures")["widget"], json!({ "kind": "List", "resizable": true }));
    material.edit(json!({ "kind": "Insert", "path": "Textures", "index": 1 })).unwrap();
    assert_eq!(flver(&world, model, |flver| flver.materials[0].textures.len()), 2);
    material.edit(json!({ "kind": "Remove", "path": "Textures", "index": 0 })).unwrap();
    assert_eq!(flver(&world, model, |flver| flver.materials[0].textures[0].path.clone()), "");
    world.edit(|project| sb_edit::Edit::undo(project, history(0)));
    assert_eq!(flver(&world, model, |flver| flver.materials[0].textures[0].path.clone()), "Cloth_a.tif");
}

#[test]
fn the_panel_knows_what_is_selected() {
    let (world, model) = World::with_model();
    let info = || world.call::<Json>("model/properties/info", json!({ "view": 0 })).unwrap();
    let select = |objects: &[u32]| {
        let objects = objects.to_vec();
        world.edit(|project| ModelViews::select(project, 0, &objects, sb_contract::list::SelectMode::Replace));
    };
    let nothing = info();
    assert_eq!(
        (&nothing["objects"], &nothing["typeName"], &nothing["docs"]),
        (&json!([]), &Json::Null, &json!([model]))
    );

    let materials = world.objects(model, ObjectKind::Material);
    select(&materials[..1]);
    let one = info();
    assert_eq!((&one["typeName"], &one["material"]), (&json!("Material"), &json!("N:\\Cloth.mtd")));
    select(&materials);
    let two = info();
    assert_eq!((&two["objects"], &two["material"]), (&json!(materials), &Json::Null));

    select(&[materials[0], world.objects(model, ObjectKind::Node)[0]]);
    let mixed = info();
    assert_eq!((&mixed["objects"], &mixed["mixed"]), (&json!([]), &json!(["Material", "Node"])));
    let place = world.call::<Json>("model/edge/place", json!({ "view": 0, "placement": 0 }));
    assert_eq!(place.unwrap_err().code, ErrorCode::NotFound);
}
