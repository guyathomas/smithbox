//! Scaleform movies: opening, looking, editing, saving, their images, and adding the icon of an item.

mod common;

use std::collections::BTreeMap;

use common::{content, dds, gfx, layout, layout_binder, tpf, World};
use ed_texture::movies::icons::{describe, pages};
use ed_texture::movies::movie::Movie;
use sb_assets::tpf::Texture;
use sb_contract::event::ViewChange;
use sb_contract::{ErrorCode, Event, ProjectType};
use sb_gfx::Gfx;
use sb_io::SoulsFile;
use serde_json::{json, Value as Json};

const MENU: &str = "/menu/01_000_fe.gfx";
const ICONS: &str = "/menu/01_001_fe_soul.gfx";
const BROKEN: &str = "/menu/01_002_fe_saveicon.gfx";
const TPF: &str = "/menu/hi/01_common.tpf.dcx";
const LAYOUTS: &str = "/menu/hi/01_common.sblytbnd.dcx";
const LOW_TPF: &str = "/menu/low/01_common.tpf.dcx";
const LOW: &str = "/menu/low/01_common.sblytbnd.dcx";
const CONFIG: &str = "project/.smithbox/Project/Scaleform Configuration.json";

fn sheet(name: &str, size: u32, color: [u8; 4]) -> Vec<u8> {
    let mut sheet = tpf(&[name]);
    sheet.textures[0] = Texture { bytes: dds(size, size, color).into(), ..sheet.textures[0].clone() };
    sheet.to_bytes().unwrap()
}

fn files() -> BTreeMap<String, Vec<u8>> {
    let high = [("MENU_ItemIcon_00001.png", [0, 0, 32, 32]), ("MENU_Clock.png", [32, 0, 32, 16])];
    let low = [("MENU_ItemIcon_00001.png", [0, 0, 16, 16]), ("MENU_OnlyLow.png", [16, 0, 8, 8])];
    let files = [
        (MENU, gfx::menu()),
        (ICONS, gfx::icons()),
        (BROKEN, b"GFX".to_vec()),
        (TPF, sheet("SB_Icon_00", 64, [9; 4])),
        (LAYOUTS, layout_binder(&[("SB_Icon_00.layout", layout("SB_Icon_00", "", &high))])),
        (LOW_TPF, sheet("SB_Icon_00", 32, [5; 4])),
        (LOW, layout_binder(&[("SB_Icon_00.layout", layout("SB_Icon_00", "", &low))])),
        ("/menu/06_platform.tpf.dcx", sheet("MENU_Title", 16, [7; 4])),
        ("/menu/hi/02_title.tpf.dcx", sheet("menu_title", 8, [6; 4])),
    ];
    files.into_iter().map(|(path, data)| (format!("game{path}"), data)).collect()
}

fn world() -> World {
    World::new(ProjectType::ER, &files())
}

fn view() -> Json {
    json!({ "view": 0 })
}

/// Shows a movie by a click in the list, and opens it.
fn show(world: &World, path: &str) -> Json {
    let args = json!({ "view": 0, "text": path.rsplit('/').next().unwrap(), "exact": false });
    let list = world.get("list/open", json!({ "source": "texture/movies", "args": args }));
    let window = world.get("list/window", json!({ "list": list["list"], "first": 0, "count": 9 }));
    assert_eq!(window["rows"].as_array().unwrap().len(), 1, "{window}");
    let rows = json!({ "kind": "One", "id": window["rows"][0]["id"] });
    world.get("list/select", json!({ "list": list["list"], "rows": rows, "mode": "Replace" }));
    world.get("texture/movie/read", view());
    let state = world.get("texture/movie/state", view());
    assert_eq!((&state["movies"], &state["path"]), (&json!(true), &json!(path)));
    state["doc"].clone()
}

fn frames(root: u32, sprites: Json) -> Json {
    json!({ "root": root, "sprites": sprites })
}

fn scene(world: &World, doc: &Json, frames: &Json) -> Json {
    world.get("texture/movie/scene", json!({ "movie": doc, "frames": frames }))
}

/// The placements that lead to a named node of the first frame.
fn instance(scene: &Json, name: &str) -> Vec<u64> {
    let nodes = scene["nodes"].as_array().unwrap();
    let mut at = nodes.iter().position(|node| node["name"] == name).unwrap_or_else(|| panic!("no {name}"));
    let mut path = vec![nodes[at]["origin"].as_u64().unwrap()];
    while let Some(parent) = nodes[at]["parent"].as_u64() {
        at = parent as usize;
        path.insert(0, nodes[at]["origin"].as_u64().unwrap());
    }
    path
}

fn details(world: &World, doc: &Json, instance: &[u64]) -> Json {
    let args = json!({ "movie": doc, "frames": frames(0, json!({})), "instance": instance });
    world.get("texture/movie/instance", args)
}

fn edit(world: &World, doc: &Json, instance: &[u64], edit: Json) -> sb_contract::Result<Json> {
    let args = json!({ "view": 0, "movie": doc, "frames": frames(0, json!({})), "instance": instance, "edit": edit });
    world.call("texture/movie/edit", args)
}

fn rows(world: &World, text: &str) -> Vec<Json> {
    let args = json!({ "view": 0, "text": text, "exact": false });
    let list = world.get("list/open", json!({ "source": "texture/movies", "args": args }));
    let window = world.get("list/window", json!({ "list": list["list"], "first": 0, "count": 200 }));
    window["rows"].as_array().unwrap().clone()
}

#[test]
fn a_view_shows_movies_or_textures() {
    let world = world();
    assert_eq!(world.get("texture/movies/any", Json::Null), json!(true));
    let state = || world.get("texture/movie/state", view());
    assert_eq!(state(), json!({ "movies": false, "path": null, "doc": null }));
    // The game's known ones too, by path
    let all = rows(&world, "");
    let paths: Vec<_> = all.iter().map(|row| row["cells"][0].as_str().unwrap()).collect();
    assert!(paths.is_sorted() && paths[0] == MENU && paths.len() > 100, "{paths:?}");
    world.events();
    let doc = show(&world, MENU);
    let active = |event: &Event| matches!(event, Event::ViewChanged(event) if event.change == ViewChange::Active);
    assert!(world.events().iter().any(active));
    assert_eq!(rows(&world, "01_000")[0]["selected"], true);

    // Each keeps what it shows
    world.open(TPF);
    assert_eq!(state(), json!({ "movies": false, "path": MENU, "doc": doc }));
    world.get("texture/movie/mode", json!({ "view": 0, "movies": true }));
    assert_eq!(state(), json!({ "movies": true, "path": MENU, "doc": doc }));
    assert_eq!(world.shown(0).0.as_deref(), Some(TPF));

    // One that can't be read says so, and stays selected
    world.get("texture/view/select-container", json!({ "view": 0, "path": TPF }));
    let rows = rows(&world, "01_002");
    let args = json!({ "view": 0, "text": "01_002", "exact": false });
    let list = world.get("list/open", json!({ "source": "texture/movies", "args": args }));
    let row = json!({ "kind": "One", "id": rows[0]["id"] });
    world.get("list/select", json!({ "list": list["list"], "rows": row, "mode": "Replace" }));
    let error = world.call("texture/movie/read", view()).unwrap_err();
    assert!(error.message.contains(BROKEN), "{error:?}");
    assert_eq!(state(), json!({ "movies": true, "path": BROKEN, "doc": null }));
}

#[test]
fn a_game_without_movies_has_no_mode() {
    let world = World::new(ProjectType::DES, &BTreeMap::new());
    assert_eq!(world.get("texture/movies/any", Json::Null), json!(false));
    assert!(world.call("texture/movie/mode", json!({ "view": 0, "movies": true })).is_err());
    assert_eq!(world.get("texture/item-icon/scan", Json::Null), json!(false));
    assert_eq!(world.get("texture/item-icon/state", json!({ "id": 1 })), Json::Null);
}

#[test]
fn a_scene_has_what_the_page_draws() {
    let world = world();
    let doc = show(&world, MENU);
    let first = scene(&world, &doc, &frames(0, json!({})));
    assert_eq!(first["stage"], json!([0.0, 0.0, 640.0, 360.0]));
    assert_eq!((&first["frameRate"], &first["frameCount"]), (&json!(30.0), &json!(2)));
    assert_eq!(first["labels"][0]["name"], "Start");
    let names: Vec<_> = first["nodes"].as_array().unwrap().iter().map(|node| node["name"].clone()).collect();
    let expected = json!(["Window", null, "Icon", "Caption", "Button_1", null, "Glow", "Button_2", null, "Glow"]);
    assert_eq!(json!(names), expected);
    let icon = &first["nodes"][2];
    assert_eq!(icon["worldBounds"], json!([120.0, 80.0, 184.0, 144.0]));
    let icon_image = json!({ "kind": "Image", "file": "MENU_ItemIcon_00001.tga", "width": 64, "height": 64 });
    assert_eq!(first["characters"]["1"], icon_image);
    let fill = json!({ "kind": "Solid", "color": [40.0 / 255.0, 60.0 / 255.0, 90.0 / 255.0, 1.0] });
    let color = &first["characters"]["3"]["fill"]["color"];
    assert_eq!(first["characters"]["3"]["fill"]["kind"], fill["kind"]);
    assert!((color[2].as_f64().unwrap() - 90.0 / 255.0).abs() < 1e-6);
    let text = &first["characters"]["4"];
    assert_eq!((&text["html"], &text["fontHeight"], &text["align"]), (&json!(true), &json!(20.0), &json!(2)));
    let files: Vec<_> = first["images"].as_array().unwrap().iter().map(|image| image["file"].clone()).collect();
    assert_eq!(json!(files), json!(["MENU_Glow.tga", "MENU_ItemIcon_00001.tga"]));

    let second = scene(&world, &doc, &frames(0, json!({ "6": 1 })));
    assert_eq!(second["nodes"][2]["worldBounds"], json!([140.0, 120.0, 204.0, 184.0]));

    let glow = instance(&first, "Glow");
    let glow = details(&world, &doc, &glow);
    assert_eq!((&glow["path"], &glow["sprite"], &glow["spriteUses"]), (&json!("Button_1/Glow"), &json!(7), &json!(2)));
    assert_eq!(glow["character"], json!({ "kind": "Image", "file": "MENU_Glow.tga", "width": 40, "height": 40 }));
    let window = details(&world, &doc, &instance(&first, "Window"));
    let labels: Vec<_> =
        window["character"]["labels"].as_array().unwrap().iter().map(|of| of["name"].clone()).collect();
    assert_eq!(json!(labels), json!(["Idle", "Moved"]));
    let caption = details(&world, &doc, &instance(&first, "Caption"));
    assert_eq!(caption["character"]["color"], "FFF0C8FF");
    assert_eq!(details(&world, &doc, &[9999]), Json::Null);
}

#[test]
fn reload_checks_saved_movies_on_disk_only() {
    let world = world();
    let check = |source: &str| world.call("texture/reload/check", json!({ "view": 0, "source": source }));
    assert!(check("Selected").is_err());
    let doc = show(&world, MENU);
    assert!(check("Selected").is_err());
    assert_eq!(check("Saved").unwrap()["files"], json!([]));
    let first = scene(&world, &doc, &frames(0, json!({})));
    let icon = instance(&first, "Icon");
    let change = || edit(&world, &doc, &icon, json!({ "kind": "Move", "x": 10.0, "y": 5.0, "whole": true })).unwrap();
    change();
    assert!(check("Selected").is_err());
    world.save();
    let saved = check("Saved").unwrap();
    assert_eq!(saved, check("Selected").unwrap());
    assert_eq!(saved["files"].as_array().unwrap().len(), 1);
    let file = &saved["files"][0];
    assert_eq!(file["path"], MENU);
    assert_eq!(file["bytes"], world.files()[&format!("project{MENU}")].len());
    assert_eq!(file["modified"], false);
    change();
    assert!(check("Selected").is_err());
    let latest = check("Saved").unwrap();
    assert_eq!(latest["files"][0]["modified"], true);
    assert_eq!(latest["files"][0]["bytes"], file["bytes"]);
    world.save();
    assert_eq!(check("Saved").unwrap()["files"].as_array().unwrap().len(), 1);
}

#[test]
fn edits_are_undone_and_saved() {
    let world = world();
    let before = world.files();
    let doc = show(&world, MENU);
    let read = || scene(&world, &doc, &frames(0, json!({})));
    let first = read();
    let icon = instance(&first, "Icon");
    let bounds = |scene: &Json| scene["nodes"][2]["worldBounds"].clone();

    // The whole track, or the keyframe
    edit(&world, &doc, &icon, json!({ "kind": "Move", "x": 10.0, "y": 5.0, "whole": true })).unwrap();
    assert_eq!(bounds(&read()), json!([130.0, 85.0, 194.0, 149.0]));
    let other = scene(&world, &doc, &frames(0, json!({ "6": 1 })));
    assert_eq!(bounds(&other), json!([150.0, 125.0, 214.0, 189.0]));
    assert_eq!(world.unsaved(), [MENU]);
    assert_eq!(rows(&world, "01_000")[0]["cells"], json!([MENU, "1", ""]));
    world.undo();
    assert_eq!((read(), world.unsaved().len()), (first.clone(), 0));
    world.redo();

    // The same again is no step
    let same = json!({ "kind": "X", "value": 30.0, "whole": false });
    assert_eq!(edit(&world, &doc, &icon, same).unwrap(), Json::Null);

    let caption = instance(&first, "Caption");
    let window = instance(&first, "Window");
    let label = details(&world, &doc, &window)["character"]["labels"][1]["tag"].clone();
    let edits = [
        (&caption, json!({ "kind": "InitialText", "value": "Short" })),
        (&caption, json!({ "kind": "TextColor", "value": "10203040" })),
        (&caption, json!({ "kind": "FontHeight", "value": 12.5 })),
        (&caption, json!({ "kind": "TextWidth", "value": 50.0 })),
        (&caption, json!({ "kind": "Align", "value": 1 })),
        (&icon, json!({ "kind": "ImageFile", "value": "MENU_Clock.tga" })),
        (&icon, json!({ "kind": "Multiply", "channel": 3, "value": 128 })),
        (&icon, json!({ "kind": "Rotation", "value": 90.0 })),
        (&window, json!({ "kind": "Name", "value": "Frame" })),
        (&window, json!({ "kind": "Label", "tag": label, "value": "Away" })),
    ];
    for (instance, change) in &edits {
        let result = edit(&world, &doc, instance, change.clone()).unwrap_or_else(|error| panic!("{change}: {error}"));
        assert_eq!(result["docs"], json!([doc]), "{change}");
    }
    let text = details(&world, &doc, &caption)["character"].clone();
    let expected = json!({
        "kind": "Text", "left": 0.0, "top": 0.0, "width": 50.0, "height": 30.0, "fontHeight": 12.5, "align": 1,
        "color": "10203040", "text": "Short", "font": "1",
    });
    assert_eq!(text, expected);
    assert_eq!(details(&world, &doc, &icon)["multiply"], json!([256, 256, 256, 128]));
    assert_eq!(details(&world, &doc, &icon)["rotation"], 90.0);
    let changed = read();
    // What isn't a color or not of this character changes nothing
    for change in [json!({ "kind": "TextColor", "value": "red" }), json!({ "kind": "ImageFile", "value": "a" })] {
        assert_eq!(edit(&world, &doc, &caption, change).unwrap(), Json::Null);
    }
    let error = edit(&world, &doc, &[9999], json!({ "kind": "Name", "value": "a" })).unwrap_err();
    assert!(error.message.contains("edit") && error.details.is_some(), "{error:?}");
    assert_eq!(read(), changed);

    let report = world.save();
    assert!(report.failed.is_empty() && world.unsaved().is_empty(), "{report:?}");
    assert_eq!(rows(&world, "01_000")[0]["cells"], json!([MENU, "", "1"]));
    let mut after = world.files();
    let written = after.remove(&format!("project{MENU}")).unwrap();
    assert_eq!(after, before);
    assert!(Gfx::from_bytes(&written).unwrap().typed_fallbacks.is_empty());

    // The file has it all
    world.load().unwrap();
    let doc = show(&world, MENU);
    let again = scene(&world, &doc, &frames(0, json!({})));
    assert_eq!(again["nodes"], changed["nodes"]);
    assert_eq!(again["characters"], changed["characters"]);
}

fn images(world: &World, names: &[&str], exact: bool) -> Vec<Json> {
    let found = world.get("texture/movie/images", json!({ "names": names, "exact": exact }));
    found.as_array().unwrap().clone()
}

/// The size and the first pixel.
fn pixels(world: &World, name: &str) -> sb_contract::Result<(u32, u32, [u8; 4])> {
    match world.answer("texture/movie/image/pixels", json!({ "name": name }))? {
        sb_contract::Answer::Bytes(bytes) => {
            let number = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            assert_eq!(bytes.len() as u32, 8 + number(0) * number(4) * 4);
            Ok((number(0), number(4), bytes[8..12].try_into().unwrap()))
        }
        _ => panic!("not bytes"),
    }
}

#[test]
fn images_are_cells_or_textures() {
    let world = world();
    let found =
        images(&world, &["W:\\MENU_clock.tif.tga", "MENU_OnlyLow.tga", "MENU_Title.tga", "None.tga", ""], false);
    let clock = "MENU_Clock.png in SB_Icon_00 (SB_Icon_00.layout, /menu/hi/01_common.tpf.dcx)";
    assert_eq!(found[0], json!({ "source": clock, "width": 32, "height": 16, "substitute": false }));
    assert_eq!((&found[1]["width"], &found[3], &found[4]), (&json!(8), &Json::Null, &Json::Null));
    // The menu's folder goes first
    assert_eq!(found[2]["source"], "MENU_Title (/menu/06_platform.tpf.dcx)");
    assert_eq!(pixels(&world, "MENU_Clock.tga").unwrap(), (32, 16, [9; 4]));
    assert_eq!(pixels(&world, "MENU_Title.tga").unwrap(), (16, 16, [7; 4]));
    assert_eq!(pixels(&world, "None.tga").unwrap_err().code, ErrorCode::NotFound);
    let names = world.get("texture/movie/images/names", Json::Null);
    let names: Vec<_> = names.as_array().unwrap().iter().map(|name| name.as_str().unwrap()).collect();
    assert_eq!(names, ["MENU_Clock", "MENU_ItemIcon_00001", "MENU_OnlyLow", "menu_title", "sb_icon_00"]);

    // What the editor has counts, and not what the file has
    let version = || world.get("texture/movie/images/version", Json::Null);
    let old = version();
    world.open(TPF);
    let state = world.get("texture/layout/state", view());
    let cell = &state["layout"]["cells"][1]["id"];
    let change = json!({ "kind": "Name", "name": "MENU_Watch.png" });
    world.get("texture/layout/change", json!({ "view": 0, "cells": [cell], "change": change }));
    assert_ne!(version(), old);
    assert_eq!(images(&world, &["MENU_Clock.tga"], false), [Json::Null]);
    assert_eq!(images(&world, &["MENU_Watch.tga"], false)[0]["height"], 16);
    let old = version();

    // Files are read once, until the user wants them again
    world.put(&format!("game{}", "/menu/06_platform.tpf.dcx"), &sheet("MENU_Title", 4, [1; 4]));
    assert_eq!(pixels(&world, "MENU_Title.tga").unwrap().0, 16);
    world.get("texture/movie/images/reload", Json::Null);
    assert_ne!(version(), old);
    assert_eq!(pixels(&world, "MENU_Title.tga").unwrap(), (4, 4, [1; 4]));
}

fn png(size: u32, color: [u8; 4]) -> Vec<u8> {
    sb_texture::export(&dds(size, size, color), sb_texture::ExportFormat::Png).unwrap()
}

#[test]
fn substitutes_are_kept_in_the_project() {
    let world = world();
    let set = |placeholder: &str, substitute: &str| {
        world.call("texture/movie/substitutes/set", json!({ "placeholder": placeholder, "substitute": substitute }))
    };
    let old = world.get("texture/movie/images/version", Json::Null);
    set(" MENU_Dummy* ", " MENU_Clock ").unwrap();
    set("MENU_Title", "None").unwrap();
    assert!(set("  ", "a").is_err());
    assert_ne!(world.get("texture/movie/images/version", Json::Null), old);
    let found = images(&world, &["MENU_Dummy_1.tga", "MENU_Title.tga"], false);
    assert_eq!((&found[0]["substitute"], &found[0]["width"]), (&json!(true), &json!(32)));
    // One that can't be found doesn't hide the image
    assert_eq!((&found[1]["substitute"], &found[1]["width"]), (&json!(false), &json!(16)));
    assert_eq!(images(&world, &["MENU_Dummy_1.tga"], true), [Json::Null]);
    assert_eq!(pixels(&world, "MENU_Dummy_1.tga").unwrap().0, 32);

    let entries = || world.get("texture/movie/substitutes", Json::Null)["entries"].clone();
    let expected = json!([
        { "placeholder": "MENU_Dummy*", "substitute": "MENU_Clock" }, { "placeholder": "MENU_Title", "substitute": "None" }
    ]);
    assert_eq!(entries(), expected);
    world.load().unwrap();
    assert_eq!(entries(), expected);
    let text = String::from_utf8(world.disk(CONFIG)).unwrap();
    assert!(text.contains("\"Version\": 1") && text.contains("\"Placeholder\": \"MENU_Dummy*\""), "{text}");
    set("menu_title", "").unwrap();
    world.get("texture/movie/substitutes/remove", json!({ "placeholder": "MENU_Dummy*" }));
    assert_eq!(entries(), json!([{ "placeholder": "MENU_Title", "substitute": "" }]));

    world.put(CONFIG, b"{ no");
    world.load().unwrap();
    assert_eq!(entries(), json!([]));
}

fn icon_state(world: &World, id: i32) -> Json {
    world.get("texture/item-icon/state", json!({ "id": id }))
}

#[test]
fn an_icon_gets_into_sheets_and_movies_in_one_step() {
    let world = world();
    assert_eq!(icon_state(&world, 1), Json::Null);
    assert_eq!(world.get("texture/item-icon/scan", Json::Null), json!(true));
    let before = icon_state(&world, 5);
    let movie = json!({ "name": "01_001_fe_soul", "hasPage": true, "shows": false });
    assert_eq!((&before["name"], &before["movies"]), (&json!("MENU_ItemIcon_00005"), &json!([movie])));
    assert_eq!(before["pages"], json!([0]));
    assert_eq!((&before["sheets"][0]["icons"], &before["sheets"][0]["hasIcon"]), (&json!(1), &json!(false)));
    assert_eq!(icon_state(&world, 1)["movies"][0]["shows"], true);
    assert_eq!(icon_state(&world, 1000)["movies"][0]["hasPage"], false);

    world.put("images/icon.png", &png(32, [200, 100, 50, 255]));
    let image = world.folder.join("images/icon.png").display().to_string();
    let add = json!({ "view": 0, "id": 5, "image": image, "atlas": null });
    let report = world.get("texture/item-icon/add", add);
    assert_eq!(report["failed"], json!([]), "{report}");
    let after = icon_state(&world, 5);
    assert_eq!((&after["movies"][0]["shows"], &after["sheets"][0]["hasIcon"]), (&json!(true), &json!(true)));
    assert_eq!(pixels(&world, "MENU_ItemIcon_00005.tga").unwrap().0, 32);
    let mut unsaved = world.unsaved();
    unsaved.sort();
    assert_eq!(unsaved, [ICONS, LAYOUTS, TPF, LOW, LOW_TPF]);

    world.undo();
    assert_eq!(icon_state(&world, 5), before);
    assert_eq!(world.unsaved(), [""; 0]);
    world.redo();
    assert_eq!(icon_state(&world, 5), after);
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let movie = Movie::new(Gfx::from_bytes(&world.disk(&format!("project{ICONS}"))).unwrap());
    assert_eq!(describe(&movie, &pages(&movie), 5), (true, true));
    assert_eq!(describe(&movie, &pages(&movie), 3), (true, true));
    let layouts = content(&world.disk(&format!("project{LOW}"))).1;
    let layouts = String::from_utf8_lossy(&layouts);
    assert!(layouts.contains("MENU_ItemIcon_00005.png") && layouts.contains("originalWidth=\"32\""), "{layouts}");
}

#[test]
fn an_icon_without_an_image_only_gets_into_the_movies() {
    let world = world();
    let add =
        |id: i32| world.call("texture/item-icon/add", json!({ "view": 0, "id": id, "image": null, "atlas": null }));
    let report = add(7).unwrap();
    assert_eq!(report["applied"], 1, "{report}");
    assert_eq!(world.unsaved(), [ICONS]);
    let report = add(7).unwrap();
    assert_eq!(report["applied"], 0, "{report}");
    assert_eq!(add(1007).unwrap()["applied"], 0);
    assert!(add(-1).is_err() && add(100_000).is_err());
}
