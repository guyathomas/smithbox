//! Edits as steps to undo, what the views show then, links, and the properties of a texture.

mod common;

use std::collections::BTreeMap;

use common::{binder, project, tpf, World};
use ed_texture::edit::{history, navigate, EditTextures, TextureChange, TextureField};
use sb_assets::tpf::{FloatStruct, Texture};
use sb_contract::event::ViewChange;
use sb_contract::*;
use sb_edit::testing::assert_undo;
use serde_json::{json, Value as Json};

const FIRST: &str = "/chr/c9990.texbnd.dcx";
const SECOND: &str = "/chr/c9991.texbnd.dcx";

fn world() -> World {
    let first = binder(&[("c9990", tpf(&["a", "b", "c"])), ("other", tpf(&["d"]))]);
    let second = binder(&[("c9991", tpf(&["a", "e"]))]);
    let files = [("project/chr/c9990.texbnd.dcx", first), ("project/chr/c9991.texbnd.dcx", second)];
    World::new(ProjectType::ER, &files.map(|(path, data)| (path.to_owned(), data)).into())
}

fn follow(world: &World, link: &[&str]) {
    world.edit(|project| navigate(project, link)).unwrap();
    world.get("texture/view/read", json!({ "view": world_active(world) }));
}

fn world_active(world: &World) -> u32 {
    let views = world.get("texture/views", Json::Null);
    let active = views.as_array().unwrap().iter().find(|view| view["active"] == true).unwrap();
    active["view"].as_u64().unwrap() as u32
}

#[test]
fn every_change_can_be_undone() {
    let world = world();
    let doc = world.open(FIRST);
    let (first, textures) = world.tpf(FIRST, 0);
    let (second, _) = world.tpf(FIRST, 1);
    let file = world.container(FIRST).files()[1].clone();
    let snapshot = |project: &Project| {
        let bank = project.parts.get::<ed_texture::bank::TextureBank>().unwrap();
        let container = bank.container(doc).unwrap();
        let ids: Vec<_> = container.tpfs().map(|(file, tpf)| (file.id, tpf.ids().to_vec())).collect();
        (common::dump(container), ids)
    };
    let floats = FloatStruct { unk00: 1, values: vec![1.0, 2.0] };
    let texture = Texture { name: "new".into(), float_struct: Some(floats), ..Texture::default() };
    world
        .edit(|project| {
            let (added, copy) = (project.new_id(), project.new_id());
            let mut file = file;
            file.id = copy;
            let steps = [
                vec![TextureChange::Insert { tpf: first, index: 1, id: added, texture }],
                vec![
                    TextureChange::Set(added, TextureField::FloatUnk00(5)),
                    TextureChange::Set(added, TextureField::Float(1, -3.5)),
                    TextureChange::Set(textures[0], TextureField::Name("renamed".into())),
                    TextureChange::Set(textures[0], TextureField::Format(5)),
                    TextureChange::Set(textures[1], TextureField::Flags1(0x80)),
                    TextureChange::Set(textures[1], TextureField::Mipmaps(9)),
                    TextureChange::Set(textures[1], TextureField::Bytes(vec![1, 2, 3].into())),
                ],
                vec![TextureChange::Remove(textures[0]), TextureChange::Remove(textures[2])],
                vec![TextureChange::RenameTpf(second, "x.tpf".into())],
                vec![TextureChange::RemoveTpf(first)],
            ];
            for (index, changes) in steps.into_iter().enumerate() {
                let action = EditTextures::new(0, format!("Step {index}"), changes);
                assert_undo(project, history(0), Box::new(action), snapshot);
            }
            Ok(())
        })
        .unwrap();
    let after = world.dump(FIRST);
    (0..5).for_each(|_| assert!(!world.undo().is_null()));
    assert!(world.undo().is_null());
    assert!(world.unsaved().is_empty());
    (0..5).for_each(|_| assert!(!world.redo().is_null()));
    assert_eq!(world.dump(FIRST), after);
}

#[test]
fn views_follow_their_own_edits() {
    let world = world();
    world.open(FIRST);
    let (tpf, textures) = world.tpf(FIRST, 0);
    assert_eq!(world.shown(0), (Some(FIRST.to_owned()), Some(tpf), Some(textures[0])));
    assert_eq!(world.get("texture/view/open", Json::Null), json!(1));
    world.get("texture/view/select-texture", json!({ "view": 1, "texture": textures[2] }));
    assert_eq!(world.shown(1), (Some(FIRST.to_owned()), Some(tpf), Some(textures[2])));

    world.events();
    world.get("texture/entry/duplicate", json!({ "view": 0, "texture": textures[0] }));
    let copy = world.tpf(FIRST, 0).1[1];
    assert_eq!(world.names(tpf), ["a", "a_copy", "b", "c"]);
    assert_eq!((world.shown(0).2, world.shown(1).2), (Some(copy), Some(textures[2])));
    let moved = world.events().into_iter().filter_map(|event| match event {
        Event::ViewChanged(changed) => Some((changed.view, changed.change)),
        _ => None,
    });
    assert_eq!(moved.collect::<Vec<_>>(), [(0, ViewChange::Selection)]);

    // The other view loses what is gone, and each has steps of its own
    world.get("texture/entry/delete", json!({ "view": 0, "texture": textures[2] }));
    assert_eq!((world.shown(0).2, world.shown(1).2), (Some(textures[1]), None));
    let undone = world.get("edit/undo", json!({ "editor": "texture", "view": 1 }));
    assert!(undone.is_null());
    world.undo();
    assert_eq!(world.shown(0).2, Some(textures[2]));

    world.get("texture/view/close", json!({ "view": 0 }));
    assert_eq!(world_active(&world), 1);
    assert!(world.call("texture/view/close", json!({ "view": 1 })).is_err());
    assert!(world.call("texture/view/state", json!({ "view": 0 })).is_err());
    assert_eq!(world.get("texture/view/open", Json::Null), json!(0));
}

#[test]
fn links_find_textures_whatever_their_case() {
    let world = world();
    let shown = |view| {
        let (container, tpf, texture) = world.shown(view);
        let name = texture.map(|texture| world.read(|_, bank| bank.texture(texture).unwrap().texture.name.clone()));
        (container.unwrap_or_default(), tpf.is_some(), name)
    };
    follow(&world, &["view", "C9991", "E"]);
    assert_eq!(shown(0), (SECOND.to_owned(), true, Some("e".to_owned())));
    // One in a TPF with another name than the container
    follow(&world, &["view", "c9990", "d"]);
    assert_eq!(shown(0), (FIRST.to_owned(), true, Some("d".to_owned())));
    // Without the texture the TPF is still shown
    follow(&world, &["view", "c9990", "missing"]);
    assert_eq!(shown(0), (FIRST.to_owned(), true, None));
    follow(&world, &["view", "c1", "missing"]);
    assert_eq!(shown(0).0, FIRST);
    assert!(world.edit(|project| navigate(project, &["other"])).is_err());

    world.get("texture/view/open", Json::Null);
    follow(&world, &["view", "c9991", "a"]);
    assert_eq!((shown(0).0, shown(1).0), (FIRST.to_owned(), SECOND.to_owned()));
}

fn rows(world: &World, texture: u32) -> BTreeMap<String, Json> {
    let target = json!({ "source": ed_texture::props::TEXTURE, "objects": [texture], "view": 0 });
    let rows = world.get("props/rows", json!({ "target": target, "open": [] }));
    let rows = rows["rows"].as_array().unwrap_or_else(|| panic!("{rows}")).clone();
    rows.into_iter().map(|row| (row["path"].as_str().unwrap().to_owned(), row)).collect()
}

#[test]
fn properties_take_what_the_file_can_have() {
    let world = world();
    world.open(FIRST);
    let texture = world.tpf(FIRST, 0).1[0];
    let shown = rows(&world, texture);
    assert_eq!(shown["Name"]["cells"][0]["text"][0], "a");
    assert_eq!(shown["Size"]["cells"][0]["text"][0], "8 x 4, 1 mips");
    assert_eq!(shown["DataSize"]["cells"][0]["text"][0], "256 bytes");
    assert_eq!((&shown["Name"]["readOnly"], &shown["Size"]["readOnly"]), (&json!(false), &json!(true)));

    assert!(!world.set(texture, "Name", "  other ").unwrap().is_null());
    assert_eq!(rows(&world, texture)["Name"]["cells"][0]["text"][0], "other");
    assert!(world.set(texture, "Name", " ").unwrap().is_null());
    assert!(!world.set(texture, "Format", "300").unwrap().is_null());
    assert_eq!(rows(&world, texture)["Format"]["cells"][0]["text"][0], "255");
    assert!(world.set(texture, "Format", "255").unwrap().is_null());
    assert!(world.set(texture, "Flags1", "7").is_err());
    assert!(world.set(texture, "Mipmaps", "7").is_err());
    assert!(world.set(texture, "FloatStruct.Unk00", "7").is_err());
    (0..2).for_each(|_| drop(world.undo()));
    assert!(world.unsaved().is_empty());
}

#[test]
fn textures_of_consoles_are_only_shown() {
    let world = project("bb");
    let path = "/chr/c2000.texbnd.dcx";
    let doc = world.open(path);
    let (tpf, textures) = world.tpf(path, 0);
    assert!(rows(&world, textures[0]).values().all(|row| row["readOnly"] == true));
    assert!(world.set(textures[0], "Name", "other").is_err());
    let of_texture = json!({ "view": 0, "texture": textures[0] });
    let of_tpf = json!({ "view": 0, "tpf": tpf, "after": null, "name": "x", "files": ["a.png"], "folder": "." });
    for command in ["texture/entry/duplicate", "texture/entry/delete", "texture/entry/copy"] {
        assert!(world.call(command, of_texture.clone()).is_err(), "{command}");
    }
    for command in ["entry/paste", "tpf/duplicate", "tpf/delete", "tpf/rename", "import/add", "import/replace-folder"] {
        assert!(world.call(&format!("texture/{command}"), of_tpf.clone()).is_err(), "{command}");
    }
    assert!(world.call("texture/tpf/add-empty", json!({ "view": 0, "doc": doc, "like": null })).is_err());
    assert!(world.unsaved().is_empty());
}
