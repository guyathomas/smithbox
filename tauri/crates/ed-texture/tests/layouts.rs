//! The layouts of icon sheets: finding them, editing, saving, images into cells, low sheets, and who uses a cell.

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use common::{content, dds, layout, layout_binder, tpf, World};
use ed_param::assets::ParamAssets;
use ed_param::bank::{Bank, ParamBanks};
use sb_assets::tpf::Texture;
use sb_assets::Tpf;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::{ErrorCode, Event, ProjectType};
use sb_io::SoulsFile;
use sb_params::{Param, ParamDef};
use sb_project::vfs::{english, ProjectFiles};
use sb_settings::{Assets, Settings};
use sb_texture::{export, ExportFormat};
use serde_json::{json, Value as Json};

const TPF: &str = "/menu/hi/01_common.tpf.dcx";
const LAYOUTS: &str = "/menu/hi/01_common.sblytbnd.dcx";
const LOW_TPF: &str = "/menu/low/01_common.tpf.dcx";
const LOW: &str = "/menu/low/01_common.sblytbnd.dcx";

/// Sheets of one colour.
fn sheets(sheets: &[(&str, u32, u32, [u8; 4])]) -> Vec<u8> {
    let names: Vec<_> = sheets.iter().map(|(name, ..)| *name).collect();
    let mut tpf: Tpf = tpf(&names);
    for (texture, (_, width, height, color)) in tpf.textures.iter_mut().zip(sheets) {
        *texture = Texture { bytes: dds(*width, *height, *color).into(), ..texture.clone() };
    }
    tpf.to_bytes().unwrap()
}

const HIGH_CELLS: [(&str, [i32; 4]); 4] = [
    ("MENU_ItemIcon_00001.png", [0, 0, 32, 32]),
    ("MENU_ItemIcon_00002.png", [0, 32, 32, 32]),
    ("Same.png", [0, 32, 32, 32]),
    ("MENU_ItemIcon_00004.png", [32, 0, 32, 32]),
];

fn files() -> BTreeMap<String, Vec<u8>> {
    let high = [
        ("SB_Icon_00.layout", layout("SB_Icon_00", " width=\"128\" height=\"64\"", &HIGH_CELLS)),
        ("Broken.layout", "<TextureAtlas".to_owned()),
        ("SB_Icon_01.layout", format!("<!DOCTYPE a>{}", layout("SB_Icon_01", "", &HIGH_CELLS[..2]))),
        ("Other.txt", "Hello".to_owned()),
    ];
    let low = [("SB_Icon_00.layout", layout("SB_Icon_00", "", &[(HIGH_CELLS[0].0, [0, 0, 16, 16])]))];
    let files = [
        (TPF, sheets(&[("SB_Icon_00", 128, 64, [9; 4]), ("SB_Icon_01", 64, 64, [8; 4]), ("New", 64, 32, [7; 4])])),
        (LAYOUTS, layout_binder(&high)),
        (LOW_TPF, sheets(&[("SB_Icon_00", 32, 32, [5; 4])])),
        (LOW, layout_binder(&low)),
    ];
    files.into_iter().map(|(path, data)| (format!("game{path}"), data)).collect()
}

/// Shows the first sheet.
fn world() -> World {
    let world = World::new(ProjectType::ER, &files());
    world.open(TPF);
    world
}

fn show(world: &World, index: usize) -> u32 {
    let texture = world.tpf(TPF, 0).1[index];
    world.get("texture/view/select-texture", json!({ "view": 0, "texture": texture }));
    texture
}

fn state(world: &World) -> Json {
    world.get("texture/layout/state", view())
}

fn view() -> Json {
    json!({ "view": 0 })
}

/// The names and places of the cells.
fn cells(world: &World) -> Vec<(String, [i64; 4])> {
    let cell = |cell: &Json| {
        let rect = ["x", "y", "width", "height"].map(|key| cell["rect"][key].as_i64().unwrap());
        (cell["name"].as_str().unwrap().to_owned(), rect)
    };
    state(world)["layout"]["cells"].as_array().unwrap().iter().map(cell).collect()
}

fn ids(world: &World) -> Vec<u64> {
    state(world)["layout"]["cells"].as_array().unwrap().iter().map(|cell| cell["id"].as_u64().unwrap()).collect()
}

fn select(world: &World, cells: &[usize]) {
    let ids = ids(world);
    let cells: Vec<_> = cells.iter().map(|cell| ids[*cell]).collect();
    world.get("texture/layout/select", json!({ "view": 0, "cells": cells }));
}

/// The indices of the selected cells.
fn selected(world: &World) -> Vec<usize> {
    let ids = ids(world);
    let selected = state(world)["layout"]["selected"].as_array().unwrap().clone();
    selected.iter().map(|id| ids.iter().position(|other| Some(*other) == id.as_u64()).unwrap()).collect()
}

fn change(world: &World, cells: &[usize], change: Json) -> Json {
    let ids = ids(world);
    let cells: Vec<_> = cells.iter().map(|cell| ids[*cell]).collect();
    world.get("texture/layout/change", json!({ "view": 0, "cells": cells, "change": change }))
}

/// The files of a binder of the project.
fn on_disk(world: &World, path: &str) -> Vec<(i32, String, String)> {
    let binder = Bnd4::from_bytes(&content(&world.disk(&format!("project{path}"))).1).unwrap();
    let file = |file: BinderFile| (file.id, file.name.unwrap(), String::from_utf8(file.bytes).unwrap());
    binder.files.into_iter().map(file).collect()
}

fn pixel(world: &World, path: &str, index: usize, (x, y): (usize, usize)) -> [u8; 4] {
    let texture = world.tpf(path, 0).1[index];
    let bytes = world.read(|_, bank| bank.texture(texture).unwrap().texture.bytes.clone());
    let image = sb_texture::decode_dds(&bytes).unwrap();
    let at = y * image.row_pitch() + x * 4;
    image.pixels()[at..at + 4].try_into().unwrap()
}

fn image(world: &World, name: &str, width: u32, height: u32, color: [u8; 4]) -> String {
    let file = world.folder.join("images").join(name);
    std::fs::write(&file, export(&dds(width, height, color), ExportFormat::Png).unwrap()).unwrap();
    file.display().to_string()
}

#[test]
fn a_sheet_has_the_layout_of_the_binder_beside_it() {
    let world = world();
    let shown = state(&world);
    assert_eq!(shown["sheet"]["name"], "SB_Icon_00");
    assert_eq!((&shown["sheet"]["width"], &shown["sheet"]["height"]), (&json!(128), &json!(64)));
    let layout = &shown["layout"];
    assert_eq!((&layout["file"], &layout["problem"]), (&json!("SB_Icon_00.layout"), &Json::Null));
    assert_eq!(layout["source"], json!({ "kind": "Binder", "path": LAYOUTS }));
    assert_eq!((layout["issues"].as_array().unwrap().len(), shown["docs"].as_array().unwrap().len()), (0, 2));
    assert_eq!(cells(&world)[1], ("MENU_ItemIcon_00002.png".to_owned(), [0, 32, 32, 32]));

    // One that can't be kept as it is
    show(&world, 1);
    let shown = state(&world);
    assert_eq!(shown["layout"]["cells"].as_array().unwrap().len(), 2);
    assert!(shown["layout"]["problem"].is_string());
    let error = world.call("texture/layout/add-next", view()).unwrap_err();
    assert!(error.message.starts_with("Read-only"), "{error}");

    show(&world, 2);
    let shown = state(&world);
    assert_eq!((&shown["layout"], &shown["canCreate"]), (&Json::Null, &json!(true)));
    // Without a selected texture
    world.get("texture/view/open", Json::Null);
    let shown = world.get("texture/layout/state", json!({ "view": 1 }));
    assert_eq!((&shown["sheet"], &shown["canCreate"]), (&Json::Null, &json!(false)));
    assert!(world.unsaved().is_empty());
}

#[test]
fn cells_are_changed_and_added() {
    let world = world();
    select(&world, &[1, 2]);
    world.events();
    change(&world, &[1, 2], json!({ "kind": "Move", "x": 40, "y": -2 }));
    assert_eq!(cells(&world)[1].1, [40, 30, 32, 32]);
    assert_eq!(cells(&world)[2].1, [40, 30, 32, 32]);
    assert_eq!(selected(&world), [1, 2]);
    assert_eq!(state(&world)["layout"]["issues"][0]["kind"], "Overlap");
    assert_eq!(world.unsaved(), [LAYOUTS]);
    world.undo();
    assert!(world.unsaved().is_empty());

    // Nothing is different
    assert_eq!(change(&world, &[0], json!({ "kind": "Name", "name": " " })), Json::Null);
    assert_eq!(change(&world, &[0], json!({ "kind": "Number", "field": "x", "value": 0 })), Json::Null);
    assert_eq!(change(&world, &[0], json!({ "kind": "Number", "field": "originalWidth", "value": 9 })), Json::Null);
    change(&world, &[0], json!({ "kind": "Name", "name": " A " }));
    change(&world, &[0], json!({ "kind": "Number", "field": "width", "value": -4 }));
    assert_eq!(cells(&world)[0], ("A".to_owned(), [0, 0, 1, 32]));
    change(&world, &[0], json!({ "kind": "Half", "half": true }));
    assert_eq!(state(&world)["layout"]["cells"][0]["half"], true);
    (0..3).for_each(|_| drop(world.undo()));

    // The next place is under the last cell of the column, for the selected cell or the last
    world.get("texture/layout/add-next", view());
    assert_eq!(cells(&world)[2], ("MENU_ItemIcon_00005.png".to_owned(), [32, 32, 32, 32]));
    assert_eq!(selected(&world), [2]);
    let rect = json!({ "x": 100, "y": 1, "width": 5, "height": 6 });
    world.get("texture/layout/draw", json!({ "view": 0, "rect": rect }));
    assert_eq!(cells(&world)[3], ("MENU_ItemIcon_00006.png".to_owned(), [100, 1, 5, 6]));
    let nothing = json!({ "x": 100, "y": 1, "width": 0, "height": 6 });
    assert_eq!(world.get("texture/layout/draw", json!({ "view": 0, "rect": nothing })), Json::Null);

    select(&world, &[0, 3, 5]);
    world.get("texture/layout/delete", view());
    let left: Vec<_> = cells(&world).into_iter().map(|(name, _)| name).collect();
    assert_eq!(left, ["MENU_ItemIcon_00002.png", "MENU_ItemIcon_00005.png", "Same.png"]);
    assert_eq!(world.get("texture/layout/delete", view()), Json::Null);
    world.undo();
    assert_eq!((cells(&world).len(), selected(&world)), (6, vec![0, 3, 5]));
    (0..2).for_each(|_| drop(world.undo()));
    assert!(world.unsaved().is_empty());
}

#[test]
fn a_grid_starts_from_the_selected_cell() {
    let world = world();
    let grid = json!({
        "x": 64, "y": 0, "columns": 2, "rows": 3, "width": 9, "height": 9, "spacing": 0, "prefix": "", "digits": 1,
        "suffix": "", "start": 0, "skipOccupied": true,
    });
    select(&world, &[0]);
    let mut filled = world.get("texture/layout/grid", json!({ "view": 0, "grid": grid }));
    assert_eq!(
        filled,
        json!({
            "x": 0, "y": 0, "columns": 2, "rows": 3, "width": 32, "height": 32, "spacing": 0,
            "prefix": "MENU_ItemIcon_", "digits": 5, "suffix": ".png", "start": 5, "skipOccupied": true,
        })
    );
    filled["start"] = json!(3);
    world.get("texture/layout/generate", json!({ "view": 0, "grid": filled }));
    // The places of the other cells and the name that is taken are left out
    let new = cells(&world).split_off(4);
    let expected = [("MENU_ItemIcon_00003.png", 32), ("MENU_ItemIcon_00005.png", 0), ("MENU_ItemIcon_00006.png", 32)];
    let places = [[32, 32, 32, 32], [0, 64, 32, 32], [32, 64, 32, 32]];
    let expected: Vec<_> = expected.iter().zip(places).map(|((name, _), place)| ((*name).to_owned(), place)).collect();
    assert_eq!(new, expected);
    assert_eq!(selected(&world), [4, 5, 6]);
    assert_eq!(state(&world)["layout"]["issues"].as_array().unwrap().len(), 2);
    world.undo();
    assert_eq!(cells(&world).len(), 4);
}

#[test]
fn every_step_can_be_undone() {
    let world = world();
    let steps: [&dyn Fn(); 4] = [
        &|| drop(change(&world, &[0, 3], json!({ "kind": "Move", "x": 1, "y": 1 }))),
        &|| drop(world.get("texture/layout/add-next", view())),
        &|| {
            select(&world, &[1, 3]);
            world.get("texture/layout/delete", view());
        },
        &|| {
            show(&world, 2);
            world.get("texture/layout/create", view());
        },
    ];
    let bytes = || {
        world.read(|project, _| {
            let bank = project.parts.get::<ed_texture::layouts::bank::LayoutBank>().unwrap();
            let layouts = bank.containers().iter().flat_map(|container| &container.layouts);
            layouts.map(|layout| (layout.key.clone(), layout.bytes())).collect::<Vec<_>>()
        })
    };
    let mut states = vec![bytes()];
    for step in steps {
        step();
        states.push(bytes());
        assert_ne!(states[states.len() - 1], states[states.len() - 2]);
    }
    for state in states.iter().rev().skip(1) {
        world.undo();
        assert!(bytes() == *state);
    }
    assert!(world.unsaved().is_empty());
    for state in &states[1..] {
        world.redo();
        assert!(bytes() == *state);
    }
}

#[test]
fn a_save_writes_only_the_edited_layouts() {
    let world = world();
    select(&world, &[3]);
    world.get("texture/layout/add-next", view());
    show(&world, 2);
    world.get("texture/layout/create", view());
    assert_eq!(state(&world)["layout"]["file"], "New.layout");
    world.get("texture/layout/add-next", view());
    // Nothing of 64 pixels has a place on it
    assert!(cells(&world).is_empty());
    world.events();
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert!(world.unsaved().is_empty());
    let is_told = |event: &Event| matches!(event, Event::TexturesSaved(saved) if saved.files == [LAYOUTS]);
    assert!(world.events().iter().any(is_told));

    let before = Bnd4::from_bytes(&content(&world.disk(&format!("game{LAYOUTS}"))).1).unwrap().files;
    let after = on_disk(&world, LAYOUTS);
    assert_eq!(after.len(), 5);
    for index in 1..4 {
        assert_eq!(after[index].2.as_bytes(), before[index].bytes);
    }
    let mut all = HIGH_CELLS.to_vec();
    all.push(("MENU_ItemIcon_00005.png", [32, 32, 32, 32]));
    assert_eq!(after[0].2, layout("SB_Icon_00", " width=\"128\" height=\"64\"", &all));
    let new = layout("New", " width=\"64\" height=\"32\"", &[]);
    assert_eq!(after[4], (31, r"N:\GR\New.layout".to_owned(), new));

    // Undoing what was saved is an edit too
    world.undo();
    world.undo();
    assert_eq!(world.unsaved(), [LAYOUTS]);
    world.save();
    let saved = on_disk(&world, LAYOUTS);
    assert_eq!(saved.len(), 4);
    assert_eq!(saved[0].2.as_bytes(), before[0].bytes);
}

fn layout_conflict(world: &World, path: &str) {
    let before = world.disk(&format!("project{path}"));
    let report = world.save();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.disk(&format!("project{path}")), before);
    assert_eq!(world.unsaved(), [path]);
}

fn ambiguous_binder(world: &World) {
    layout_conflict(world, LAYOUTS);
    let folder = world.folder.join("recovered");
    world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().redirect_writes(&folder).unwrap());
    layout_conflict(world, LAYOUTS);
    assert!(!folder.join(LAYOUTS.trim_start_matches('/')).exists());
}

fn recover_layout(world: &World, path: &str) -> Vec<u8> {
    let folder = world.folder.join("recovered");
    world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().redirect_writes(&folder).unwrap());
    let before = world.disk(&format!("project{path}"));
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(world.disk(&format!("project{path}")), before);
    assert!(world.unsaved().is_empty());
    world.disk(&format!("recovered{path}"))
}

#[test]
fn a_missing_layout_binder_keeps_the_last_complete_project_copy_through_two_saves() {
    use sb_containers::binder::FileFlags;
    use sb_containers::{compress, DcxType};

    for save_before_loss in [false, true] {
        let mut source = files();
        let disk = format!("project{LAYOUTS}");
        let mut binder = Bnd4::from_bytes(&content(&source[&format!("game{LAYOUTS}")]).1).unwrap();
        binder.files[0].id = 100;
        binder.files[0].flags |= FileFlags::FLAG2;
        // The game has Other.txt. Only the project has this opaque member.
        binder.files.pop();
        binder.files.push(BinderFile::new(FileFlags::FLAG1, 200, Some("project.bin".into()), vec![0xff, 1]));
        let packed = |binder: &Bnd4| compress(&binder.to_bytes().unwrap(), DcxType::DcxDflt11000_44_9).unwrap();
        source.insert(disk.clone(), packed(&binder));
        let world = World::new(ProjectType::ER, &source);
        world.open(TPF);
        if save_before_loss {
            change(&world, &[0], json!({ "kind": "Name", "name": "Before.png" }));
            binder.files.last_mut().unwrap().bytes = vec![0xff, 9];
            world.put(&disk, &packed(&binder));
            assert!(world.save().failed.is_empty());
        }
        std::fs::rename(world.folder.join(&disk), world.folder.join(format!("{disk}.old"))).unwrap();
        for name in ["First.png", "Second.png"] {
            change(&world, &[0], json!({ "kind": "Name", "name": name }));
            let report = world.save();
            assert!(report.failed.is_empty(), "{report:?}");
            let (compression, bytes) = content(&world.disk(&disk));
            assert_eq!(compression, DcxType::DcxDflt11000_44_9);
            let saved = Bnd4::from_bytes(&bytes).unwrap();
            assert_eq!(saved.files[0].id, 100);
            assert_eq!(saved.files[0].flags, binder.files[0].flags);
            assert!(String::from_utf8_lossy(&saved.files[0].bytes).contains(name));
            assert_eq!(saved.files[1..], binder.files[1..]);
        }
    }
}

#[test]
fn undo_cannot_drop_an_externally_edited_layout_after_its_first_save() {
    let world = world();
    show(&world, 2);
    world.get("texture/layout/create", view());
    assert!(world.save().failed.is_empty());
    world.undo();
    let path = format!("project{LAYOUTS}");
    let original = world.disk(&path);
    let mut binder = Bnd4::from_bytes(&content(&original).1).unwrap();
    binder.files.last_mut().unwrap().bytes = layout("New", "", &HIGH_CELLS).into_bytes();
    world.put(&path, &binder.to_bytes().unwrap());
    layout_conflict(&world, LAYOUTS);
    world.put(&path, &original);
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world, LAYOUTS).len(), 4);
}

#[test]
fn a_layout_binder_without_ids_can_be_saved_again_after_undo() {
    let mut source = files();
    let path = format!("game{LAYOUTS}");
    let mut binder = Bnd4::from_bytes(&content(&source[&path]).1).unwrap();
    binder.format.remove(sb_containers::binder::Format::IDS);
    source.insert(path, binder.to_bytes().unwrap());
    let world = World::new(ProjectType::ER, &source);
    world.open(TPF);
    change(&world, &[0], json!({ "kind": "Name", "name": "Local.png" }));
    show(&world, 2);
    world.get("texture/layout/create", view());
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world, LAYOUTS).len(), 5);
    world.undo();
    world.undo();
    assert!(world.save().failed.is_empty());
    let saved = on_disk(&world, LAYOUTS);
    assert_eq!(saved.len(), 4);
    assert_eq!(saved[0].2.as_bytes(), binder.files[0].bytes);
}

#[test]
fn a_new_layout_cannot_overflow_the_largest_binder_id() {
    let world = world();
    show(&world, 2);
    world.get("texture/layout/create", view());
    let mut binder = Bnd4::from_bytes(&content(&world.disk(&format!("game{LAYOUTS}"))).1).unwrap();
    binder.files.last_mut().unwrap().id = i32::MAX;
    let path = format!("project{LAYOUTS}");
    let before = binder.to_bytes().unwrap();
    world.put(&path, &before);
    let report = world.save();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Invalid);
    assert_eq!(world.disk(&path), before);
    assert_eq!(world.unsaved(), [LAYOUTS]);
}

#[test]
fn recovery_cannot_reclaim_a_deleted_layout_recreated_with_its_old_id_and_name() {
    let world = world();
    show(&world, 2);
    world.get("texture/layout/create", view());
    assert!(world.save().failed.is_empty());
    let path = format!("project{LAYOUTS}");
    let mut binder = Bnd4::from_bytes(&content(&world.disk(&path)).1).unwrap();
    world.undo();
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world, LAYOUTS).len(), 4);
    let other = binder.files.last_mut().unwrap();
    other.name = other.name.take().map(|name| name.to_lowercase());
    other.bytes = layout("New", "", &HIGH_CELLS).into_bytes();
    world.put(&path, &binder.to_bytes().unwrap());
    world.redo();
    ambiguous_binder(&world);
}

#[test]
fn recovery_refuses_a_renumbered_layout_even_when_the_name_and_bytes_still_match() {
    let world = world();
    change(&world, &[0], json!({ "kind": "Name", "name": "Local.png" }));
    let mut binder = Bnd4::from_bytes(&content(&world.disk(&format!("game{LAYOUTS}"))).1).unwrap();
    binder.files[0].id = 255;
    world.put(&format!("project{LAYOUTS}"), &binder.to_bytes().unwrap());
    ambiguous_binder(&world);
}

#[test]
fn recovery_refuses_a_newly_occupied_or_duplicated_layout_name() {
    for creating in [true, false] {
        let world = world();
        if creating {
            show(&world, 2);
            world.get("texture/layout/create", view());
        } else {
            change(&world, &[0], json!({ "kind": "Name", "name": "Local.png" }));
        }
        let mut binder = Bnd4::from_bytes(&content(&world.disk(&format!("game{LAYOUTS}"))).1).unwrap();
        let mut other = binder.files[0].clone();
        other.id = 31;
        if creating {
            other.name = Some(r"N:\GR\New.layout".to_owned());
        }
        other.bytes = layout("New", "", &HIGH_CELLS).into_bytes();
        binder.files.push(other);
        world.put(&format!("project{LAYOUTS}"), &binder.to_bytes().unwrap());
        ambiguous_binder(&world);
    }
}

#[test]
fn recovery_of_a_changed_layout_keeps_other_current_binder_entries() {
    let world = world();
    change(&world, &[0], json!({ "kind": "Name", "name": "Local.png" }));
    let mut binder = Bnd4::from_bytes(&content(&world.disk(&format!("game{LAYOUTS}"))).1).unwrap();
    binder.files[0].bytes = layout("SB_Icon_00", "", &HIGH_CELLS).into_bytes();
    binder.files[3].bytes = b"Keep me".to_vec();
    world.put(&format!("project{LAYOUTS}"), &binder.to_bytes().unwrap());
    layout_conflict(&world, LAYOUTS);
    let copy = Bnd4::from_bytes(&content(&recover_layout(&world, LAYOUTS)).1).unwrap();
    assert!(std::str::from_utf8(&copy.files[0].bytes).unwrap().contains("Local.png"));
    assert_eq!(copy.files[3].bytes, b"Keep me");
}

#[test]
fn recovery_of_a_loose_layout_preserves_a_new_project_override() {
    let icons = sheets(&[("MENU_Icon_00001", 1024, 1024, [1; 4])]);
    let files = [("game/menu/common.tpf.dcx".to_owned(), icons)];
    let world = World::new(ProjectType::BB, &files.into_iter().collect());
    world.open("/menu/common.tpf.dcx");
    let path = "/.smithbox/Assets/PARAM/BB/Icon Layouts/MENU_Icon_00001.layout";
    change(&world, &[0], json!({ "kind": "Name", "name": "Local.png" }));
    world.put(&format!("project{path}"), layout("MENU_Icon_00001", "", &HIGH_CELLS).as_bytes());
    layout_conflict(&world, path);
    assert!(String::from_utf8(recover_layout(&world, path)).unwrap().contains("Local.png"));
}

#[test]
fn games_without_layouts_use_those_of_smithbox() {
    let icons = sheets(&[("MENU_Icon_00001", 1024, 1024, [1; 4]), ("Own", 64, 64, [1; 4])]);
    let own = layout("Own", " type=\"Item\"", &[("ICON_90000.png", [0, 0, 64, 64])]);
    let folder = ".smithbox/Assets/PARAM/BB/Icon Layouts";
    let files =
        [("game/menu/common.tpf.dcx".to_owned(), icons), (format!("project/{folder}/Own.layout"), own.into_bytes())];
    let world = World::new(ProjectType::BB, &files.into_iter().collect());
    world.open("/menu/common.tpf.dcx");
    let shown = state(&world);
    assert_eq!(shown["layout"]["source"], json!({ "kind": "Bundled" }));
    assert!(shown["layout"]["cells"].as_array().unwrap().len() > 20);

    let path = format!("{folder}/MENU_Icon_00001.layout");
    let bundled = std::fs::read(Assets::path("PARAM/BB/Icon Layouts/MENU_Icon_00001.layout")).unwrap();
    change(&world, &[0], json!({ "kind": "Name", "name": "X.png" }));
    assert_eq!(world.unsaved(), [format!("/{path}")]);
    assert!(world.save().failed.is_empty());
    let saved = String::from_utf8(world.disk(&format!("project/{path}"))).unwrap();
    assert!(saved.contains("name=\"X.png\"") && saved.len() + 20 > bundled.len());
    assert_eq!(state(&world)["layout"]["source"], json!({ "kind": "Project" }));

    // It is there instead of the other one the next time
    world.load().unwrap();
    world.open("/menu/common.tpf.dcx");
    assert_eq!(cells(&world)[0].0, "X.png");
    let own = world.tpf("/menu/common.tpf.dcx", 0).1[1];
    world.get("texture/view/select-texture", json!({ "view": 0, "texture": own }));
    assert_eq!(state(&world)["layout"]["source"], json!({ "kind": "Project" }));
}

#[test]
fn images_come_into_selected_cells() {
    let world = world();
    let red = image(&world, "MENU_ItemIcon_00001.png", 8, 8, [255, 0, 0, 255]);
    let replace = |path: &str| world.call("texture/layout/replace", json!({ "view": 0, "path": path }));
    assert!(replace(&red).is_err());
    select(&world, &[1, 2, 3]);
    assert_eq!(replace(&red).unwrap()["failed"], json!([]));
    assert_eq!(pixel(&world, TPF, 0, (1, 33)), [255, 0, 0, 255]);
    assert_eq!(pixel(&world, TPF, 0, (33, 1)), [255, 0, 0, 255]);
    assert_eq!(pixel(&world, TPF, 0, (1, 1)), [9; 4]);
    world.undo();

    // By their names, one of those at the same place
    image(&world, "same.png", 4, 4, [0, 255, 0, 255]);
    let folder = json!({ "view": 0, "path": world.folder.join("images") });
    world.get("texture/layout/replace-folder", folder);
    assert_eq!(pixel(&world, TPF, 0, (1, 1)), [255, 0, 0, 255]);
    assert_eq!(pixel(&world, TPF, 0, (1, 33)), [0, 255, 0, 255]);
    assert_eq!(pixel(&world, TPF, 0, (33, 1)), [9; 4]);
    let nothing = world.get("texture/layout/replace-folder", json!({ "view": 0, "path": world.folder }));
    assert_eq!(nothing["applied"], 0);

    // And out again
    world.settings(|settings| {
        settings.texture_viewer.TextureViewerToolbar_ExportTextureLocation =
            world.folder.join("images").display().to_string();
    });
    select(&world, &[2]);
    let done = world.get("texture/layout/export", view());
    assert!(done.as_str().unwrap().starts_with("Exported 1 cells"), "{done}");
    let written = std::fs::read(world.folder.join("images/Same.png")).unwrap();
    let written = sb_texture::decode_image_file(&written).unwrap();
    assert_eq!((written.width(), written.height(), &written.pixels()[..4]), (32, 32, &[0, 255, 0, 255][..]));
}

#[test]
fn images_become_new_cells() {
    let world = world();
    let files = [
        image(&world, "MENU_ItemIcon_00010.png", 60, 60, [255, 0, 0, 255]),
        image(&world, "MENU_ItemIcon_00001.png", 8, 8, [255, 0, 0, 255]),
        image(&world, "Large.png", 100, 40, [0, 255, 0, 255]),
        world.folder.join("images/missing.png").display().to_string(),
    ];
    let insert_all = |files: &[String]| world.get("texture/layout/insert", json!({ "view": 0, "files": files }));
    let insert = || insert_all(&files);
    world.settings(|settings| settings.texture_viewer.TextureViewerImport_GrowSheet = false);
    let report = insert();
    assert_eq!((&report["applied"], report["failed"].as_array().unwrap().len()), (&json!(1), 3), "{report}");
    assert_eq!(cells(&world).split_off(4), [("MENU_ItemIcon_00010.png".to_owned(), [64, 0, 60, 60])]);
    assert_eq!(pixel(&world, TPF, 0, (70, 5)), [255, 0, 0, 255]);
    world.undo();
    assert_eq!((cells(&world).len(), pixel(&world, TPF, 0, (70, 5))), (4, [9; 4]));

    world.settings(|settings| settings.texture_viewer.TextureViewerImport_GrowSheet = true);
    let report = insert();
    assert_eq!(report["failed"].as_array().unwrap().len(), 2, "{report}");
    let shown = state(&world);
    assert_eq!((&shown["sheet"]["width"], &shown["sheet"]["height"]), (&json!(128), &json!(128)));
    // The size in the layout too
    assert_eq!(shown["layout"]["issues"], json!([]));
    assert_eq!(cells(&world)[5], ("Large.png".to_owned(), [0, 64, 100, 40]));
    assert_eq!(selected(&world), [4, 5]);
    assert_eq!(pixel(&world, TPF, 0, (99, 103)), [0, 255, 0, 255]);
    assert_eq!(world.unsaved(), [LAYOUTS, TPF]);
    world.undo();
    assert!(world.unsaved().is_empty());

    // As large as the selected one
    world.settings(|settings| settings.texture_viewer.TextureViewerImport_CellSizeMode = 1);
    // One that can't be read fails with all of them then
    assert_eq!(insert()["applied"], 0);
    insert_all(&files[..3]);
    assert_eq!(cells(&world)[5], ("Large.png".to_owned(), [64, 0, 32, 32]));
}

#[test]
fn cells_are_copied_to_the_low_sheet() {
    let world = world();
    let low = world.get("texture/layout/low", view());
    let ids = ids(&world);
    assert_eq!((&low["path"], &low["half"], &low["cells"]), (&json!(LOW), &json!(true), &json!(1)));
    assert_eq!((&low["width"], &low["problem"]), (&json!(32), &Json::Null));
    assert_eq!(low["missing"], json!(ids[1..]));

    let report = world.get("texture/layout/copy-to-low", json!({ "view": 0, "cells": [ids[0], ids[1]] }));
    assert_eq!(report["failed"], json!([]), "{report}");
    assert_eq!(pixel(&world, LOW_TPF, 0, (3, 3)), [9; 4]);
    assert_eq!(pixel(&world, LOW_TPF, 0, (3, 20)), [9; 4]);
    assert_eq!(pixel(&world, LOW_TPF, 0, (20, 3)), [5; 4]);
    assert_eq!(world.get("texture/layout/low", view())["missing"], json!(ids[2..]));
    assert_eq!(world.unsaved(), [LOW, LOW_TPF]);
    world.save();
    let new = "\t<SubTexture name=\"MENU_ItemIcon_00002.png\" x=\"0\" y=\"16\" width=\"16\" height=\"16\" half=\"1\" \
        originalWidth=\"32\" originalHeight=\"32\"/>\r\n</TextureAtlas>";
    let written = on_disk(&world, LOW).remove(0).2;
    assert!(written.contains(new), "{written}");
    world.undo();
    assert_eq!(world.get("texture/layout/low", view())["missing"], json!(ids[1..]));

    // The low sheet itself has none, and another sheet no low one
    show(&world, 1);
    let missing = world.get("texture/layout/low", view());
    assert!(missing["problem"].as_str().unwrap().contains("SB_Icon_01"), "{missing}");
    world.open(LOW_TPF);
    assert_eq!(world.get("texture/layout/low", view()), Json::Null);
    assert!(world.call("texture/layout/copy-to-low", json!({ "view": 0, "cells": ids })).is_err());
}

fn goods(rows: &[(i32, &str, i32)]) -> Param {
    let def = std::fs::read(Assets::path("PARAM/ER/Defs/EquipParamGoods.xml")).unwrap();
    let mut param = Param::from_paramdef(Arc::new(ParamDef::from_xml(&def, true).unwrap()), false, u64::MAX).unwrap();
    for (index, (id, name, icon)) in rows.iter().enumerate() {
        param.add_row(param.new_row(*id, Some((*name).to_owned()))).unwrap();
        let column = *param.column("iconId").unwrap();
        let icon = column.parse_value(&icon.to_string()).unwrap();
        param.set_value(index, &column, &icon).unwrap();
    }
    param
}

#[test]
fn rows_with_the_icon_are_found() {
    let world = world();
    let uses = || world.get("texture/layout/uses", view());
    assert_eq!(uses()["kind"], "None");
    select(&world, &[1]);
    assert_eq!(uses()["kind"], "NoParams");
    let assets = Assets::path("PARAM");
    let settings = Settings::default();
    let (assets, _) = ParamAssets::load_from(ProjectType::ER, &assets, None, &settings.param_editor, &english());
    world
        .edit(|project| {
            let mut banks = ParamBanks::default();
            let goods = goods(&[(20, "Rune", 2), (10, "Flask", 2), (30, "Other", 1)]);
            banks.primary = Bank::of_params([("EquipParamGoods".to_owned(), goods)]);
            project.parts.insert(banks);
            project.parts.insert(assets);
            Ok(())
        })
        .unwrap();
    let found = uses();
    let rows = found["rows"].as_array().unwrap();
    let ids: Vec<_> = rows.iter().map(|row| row["row"].as_i64().unwrap()).collect();
    assert_eq!(ids, [10, 20], "{found}");
    let first = json!({
        "param": "EquipParamGoods", "row": 10, "rowName": "Flask", "field": "iconId", "group": "Item", "icon": 2,
        "instead": null, "link": "param/select/-1/EquipParamGoods/10",
    });
    assert_eq!(rows[0], first);

    // A later cell with the number is hidden by the first
    change(&world, &[3], json!({ "kind": "Name", "name": "MENU_ItemIcon_2.png" }));
    select(&world, &[3]);
    let hidden = uses();
    let instead = json!({ "name": "MENU_ItemIcon_00002.png", "sheet": "SB_Icon_00", "binder": LAYOUTS });
    assert_eq!(hidden["rows"][1]["instead"], instead);
    // One without a number
    select(&world, &[2]);
    assert_eq!(uses()["rows"], json!([]));

    world.open(LOW_TPF);
    select(&world, &[0]);
    assert_eq!(uses()["kind"], "Low");
}
