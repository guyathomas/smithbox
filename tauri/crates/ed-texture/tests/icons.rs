//! The icons of params: with the editor and without it, edited, and read again.

mod common;

use std::collections::BTreeMap;

use common::{dds, layout, layout_binder, tpf, World};
use ed_param::assets::ParamAssets;
use ed_texture::bank::unload;
use sb_contract::services::thumbnails::{PictureOf, Thumbnails};
use sb_contract::{Event, ProjectType};
use sb_io::SoulsFile;
use sb_project::vfs::english;
use sb_settings::{Assets, Settings};
use serde_json::json;

const TPF: &str = "/menu/hi/01_common.tpf.dcx";
const LAYOUTS: &str = "/menu/hi/01_common.sblytbnd.dcx";

fn sheet(color: [u8; 4]) -> Vec<u8> {
    let mut tpf = tpf(&["SB_Icon_00"]);
    tpf.textures[0].bytes = dds(64, 32, color).into();
    tpf.to_bytes().unwrap()
}

fn cells(cells: &[(&str, [i32; 4])]) -> Vec<u8> {
    layout_binder(&[("SB_Icon_00.layout", layout("SB_Icon_00", "", cells))])
}

fn world() -> World {
    let files = [
        (format!("game{TPF}"), sheet([1, 1, 1, 255])),
        (format!("game{LAYOUTS}"), cells(&[("MENU_ItemIcon_00007.png", [32, 0, 32, 16])])),
    ];
    let world = World::new(ProjectType::ER, &files.into_iter().collect::<BTreeMap<_, _>>());
    let settings = Settings::default();
    let (assets, _) =
        ParamAssets::load_from(ProjectType::ER, &Assets::path("PARAM"), None, &settings.param_editor, &english());
    world
        .edit(|project| {
            project.parts.insert(assets);
            Ok(())
        })
        .unwrap();
    world
}

/// The width, the height and the red of the first pixel. `None` when there is no such icon.
fn icon(world: &World, id: i64) -> Option<(u32, u32, u8)> {
    let args = json!({ "group": "Item", "prefixes": ["MENU_ItemIcon_"], "id": id });
    let answer = world.answer("texture/icon/picture", args).unwrap().into_bytes().unwrap();
    let number = |at: usize| u32::from_le_bytes(answer[at..at + 4].try_into().unwrap());
    (!answer.is_empty()).then(|| (number(0), number(4), answer[8]))
}

fn version(world: &World) -> serde_json::Value {
    world.get("texture/icon/version", json!(null))
}

#[test]
fn an_icon_needs_no_editor() {
    let world = world();
    assert_eq!(icon(&world, 7), Some((32, 16, 1)));
    world.edit(unload).unwrap();
    assert_eq!(icon(&world, 7), Some((32, 16, 1)));
    assert_eq!(icon(&world, 8), None);
    assert_eq!(icon(&world, i64::MAX), None);
    let unknown = json!({ "group": "Nothing", "prefixes": [""], "id": 7 });
    assert!(world.answer("texture/icon/picture", unknown).unwrap().into_bytes().unwrap().is_empty());

    // In place of any other picture that is asked for
    let subject = PictureOf::Icon { group: "Item".to_owned(), prefixes: vec!["MENU_ItemIcon_".to_owned()], id: 7 };
    let services = world.host.shared.services::<dyn Thumbnails>();
    let found: Vec<_> =
        services.iter().filter_map(|service| service.picture(&world.cx(), &subject, 8).unwrap()).collect();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].width, found[0].height, found[0].rgba.len()), (8, 4, 8 * 4 * 4));
}

#[test]
fn an_icon_shows_what_is_not_saved_yet() {
    let world = world();
    assert_eq!(icon(&world, 7), Some((32, 16, 1)));
    let before = version(&world);
    world.open(TPF);
    let texture = world.tpf(TPF, 0).1[0];
    world.get("texture/view/select-texture", json!({ "view": 0, "texture": texture }));
    let state = world.get("texture/layout/state", json!({ "view": 0 }));
    let cell = state["layout"]["cells"][0]["id"].clone();
    world.get("texture/layout/select", json!({ "view": 0, "cells": [cell] }));
    world.get(
        "texture/layout/change",
        json!({ "view": 0, "cells": [cell], "change": { "kind": "Name", "name": "MENU_ItemIcon_00008.png" } }),
    );
    assert_ne!(version(&world), before);
    assert_eq!([icon(&world, 7), icon(&world, 8)], [None, Some((32, 16, 1))]);
    world.undo();
    assert_eq!([icon(&world, 7), icon(&world, 8)], [Some((32, 16, 1)), None]);
}

#[test]
fn files_of_other_programs_are_read_on_demand() {
    let world = world();
    assert_eq!(icon(&world, 7), Some((32, 16, 1)));
    world.put(&format!("game{TPF}"), &sheet([5, 5, 5, 255]));
    world.put(&format!("game{LAYOUTS}"), &cells(&[("MENU_ItemIcon_00009.png", [0, 0, 8, 8])]));
    assert_eq!(icon(&world, 7), Some((32, 16, 1)));
    let before = version(&world);
    world.events();
    world.get("texture/icon/reload", json!(null));
    assert_ne!(version(&world), before);
    let is_told = |event: &Event| matches!(event, Event::TexturesSaved(saved) if saved.files.is_empty());
    assert!(world.events().iter().any(is_told));
    assert_eq!([icon(&world, 7), icon(&world, 9)], [None, Some((8, 8, 5))]);
}

#[test]
fn dark_souls_ii_has_a_file_for_each_icon() {
    let icon = |world: &World, group: &str, id: i64| {
        let args = json!({ "group": group, "prefixes": [], "id": id });
        let answer = world.answer("texture/icon/picture", args).unwrap().into_bytes().unwrap();
        let number = |at: usize| u32::from_le_bytes(answer[at..at + 4].try_into().unwrap()) as usize;
        (!answer.is_empty()).then(|| {
            let text = String::from_utf8(answer[8 + number(0) * number(4) * 4..].to_vec()).unwrap();
            (number(0), number(4), answer[8], text.lines().nth(2).unwrap().to_owned())
        })
    };
    let own = r#"<TextureAtlas imagePath="/menu/tex/icon/effect/ei_0020.tpf" type="Effect"><SubTexture name="Mine.png" x="8" y="0" width="16" height="8"/></TextureAtlas>"#;
    let files = [
        ("game/menu/tex/icon/effect/ei_0010.tpf".to_owned(), sheet([1, 1, 1, 255])),
        ("game/menu/tex/icon/effect/ei_0020.tpf".to_owned(), sheet([2, 2, 2, 255])),
        ("project/menu/tex/icon/effect/ei_7777.tpf".to_owned(), sheet([3, 3, 3, 255])),
        ("project/.smithbox/Assets/PARAM/DS2S/Icon Layouts/ei_0020.layout".to_owned(), own.as_bytes().to_vec()),
    ];
    let world = World::new(ProjectType::DS2S, &files.into_iter().collect::<BTreeMap<_, _>>());
    let bundled = Some((64, 32, 1, "Layout: bundled layout ei_0010.layout".to_owned()));
    assert_eq!(icon(&world, "Effect", 10), bundled, "no more than there is of a cell of 64 rows");
    let mine = Some((16, 8, 2, "Layout: project layout ei_0020.layout".to_owned()));
    assert_eq!(icon(&world, "Effect", 20), mine);
    assert_eq!(icon(&world, "Item", 20), None);
    let generated = icon(&world, "Effect", 7777);
    assert_eq!(generated, Some((64, 32, 3, "Layout: generated from the icon folder".to_owned())));
}
