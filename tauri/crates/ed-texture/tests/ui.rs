//! The lists of the page, and the project of the browser test.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use common::{binder, dds, fixture, from_base64, gfx, layout, layout_binder, project, tpf, World};
use sb_assets::tpf::Texture;
use sb_containers::DcxType;
use sb_contract::event::ViewChange;
use sb_contract::{Event, ProjectType};
use sb_io::SoulsFile;
use serde_json::{json, Value as Json};

/// A picture of icons to look at: squares of many colours with holes between them.
fn icons(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = dds(width, height, [0; 4]);
    let pixels = bytes.len() - (width * height * 4) as usize;
    for (index, pixel) in bytes[pixels..].as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (index as u32 % width, index as u32 / width);
        if x % 64 > 5 && y % 64 > 5 {
            *pixel = [(x / 64 * 36) as u8, (y / 64 * 80) as u8, (x % 64 * 4) as u8, 255];
        }
    }
    bytes
}

fn sheet(names: &[&str], (width, height): (u32, u32)) -> Vec<u8> {
    let mut sheet = tpf(names);
    sheet.textures[0] = Texture { bytes: icons(width, height).into(), ..sheet.textures[0].clone() };
    sb_containers::compress(&sheet.to_bytes().unwrap(), DcxType::DcxDflt11000_44_9).unwrap()
}

/// Layouts with this many icons in the upper row.
fn icon_layout(count: i32, size: i32) -> Vec<u8> {
    let names: Vec<_> = (1..=count).map(|number| format!("MENU_ItemIcon_{number:05}.png")).collect();
    let cells = names.iter().zip(0..).map(|(name, at)| (name.as_str(), [at * size, 0, size, size]));
    let cells: Vec<_> = cells.collect();
    layout_binder(&[("SB_Icons_00.layout", layout("SB_Icons_00", "", &cells))])
}

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project");
    let case: Json = fixture("project_er.json");
    let files = case["Files"].as_object().unwrap().iter();
    let files = files.map(|(name, data)| (name.clone(), from_base64(data.as_str().unwrap())));
    let own = [
        ("game/menu/01_000_fe.gfx", gfx::menu()),
        ("game/menu/01_001_fe_soul.gfx", gfx::icons()),
        ("game/menu/hi/02_title.tpf.dcx", sheet(&["SB_Icons_00", "SB_Icons_01"], (512, 256))),
        ("project/menu/hi/01_common.tpf.dcx", sheet(&["SB_Icons_00"], (512, 256))),
        ("project/menu/hi/01_common.sblytbnd.dcx", icon_layout(7, 64)),
        ("project/menu/low/01_common.tpf.dcx", sheet(&["SB_Icons_00"], (256, 128))),
        ("project/menu/low/01_common.sblytbnd.dcx", icon_layout(6, 32)),
    ];
    let files = files.filter(|(name, _)| own.iter().all(|(own, _)| own != name));
    for (name, data) in files.chain(own.iter().map(|(name, data)| ((*name).to_owned(), data.clone()))) {
        let path = folder.join(name);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &data).unwrap();
        }
        assert!(fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
    }
}

fn open(world: &World, list: &str, args: &Json) -> (Json, Vec<Json>) {
    let opened = world.get("list/open", json!({ "source": format!("texture/{list}"), "args": args }));
    let window = world.get("list/window", json!({ "list": opened["list"], "first": 0, "count": 100 }));
    (opened["list"].clone(), window["rows"].as_array().unwrap().clone())
}

fn rows(world: &World, list: &str, args: Json) -> Vec<Json> {
    open(world, list, &args).1
}

fn column(rows: &[Json], at: usize) -> Vec<&str> {
    rows.iter().map(|row| row["cells"][at].as_str().unwrap()).collect()
}

fn names(world: &World, list: &str, args: Json) -> Vec<String> {
    column(&rows(world, list, args), 0).into_iter().map(str::to_owned).collect()
}

/// Clicks a row whose first cell has this text in it.
fn click(world: &World, list: &str, args: Json, name: &str) {
    let (id, rows) = open(world, list, &args);
    let row = rows.iter().find(|row| row["cells"][0].as_str().unwrap().contains(name));
    let row = row.unwrap_or_else(|| panic!("no {name}"));
    world.get("list/select", json!({ "list": id, "rows": { "kind": "One", "id": row["id"] }, "mode": "Replace" }));
}

fn of(category: &str) -> Json {
    json!({ "view": 0, "category": category })
}

/// The program knows the files of Elden Ring, so there are more than those of the project.
fn giants() -> Json {
    json!({ "view": 0, "category": "Characters", "text": "c2010" })
}

fn shown() -> Json {
    json!({ "view": 0 })
}

/// A project with the textures of a character, a chair and two icons.
fn world() -> World {
    let chr = binder(&[("c2010", tpf(&["c2010_a", "c2010_n"])), ("c2010_eye", tpf(&["eye_a"]))]);
    let loose = tpf(&["one"]).to_bytes().unwrap();
    let files = [
        ("game/chr/c2010_h.texbnd.dcx", chr.clone()),
        ("game/chr/c2010_l.texbnd.dcx", chr.clone()),
        ("game/asset/aet/aet001/aet001_001.tpf.dcx", loose.clone()),
        ("project/menu/hi/01_common.tpf.dcx", loose.clone()),
        (
            "project/.smithbox/Assets/Aliases/Characters.json",
            br#"[{"ID":"c2010","Name":"Asylum Demon","Tags":[]}]"#.to_vec(),
        ),
    ];
    World::new(ProjectType::ER, &files.map(|(path, data)| (path.to_owned(), data)).into_iter().collect())
}

#[test]
fn each_game_has_its_categories() {
    let world = project("er");
    let expected = ["Characters", "Assets", "Parts", "Map", "Menu", "Other", "Particles", "HD_Icons", "Map_Tiles"];
    assert_eq!(world.get("texture/files/categories", Json::Null), json!(expected));
    assert_eq!(names(&world, "files", giants()), ["/chr/c2010_h.texbnd.dcx", "/chr/c2010_l.texbnd.dcx"]);
    let menu = names(&world, "files", json!({ "view": 0, "category": "Menu", "text": "01_common" }));
    assert_eq!(menu, ["/menu/hi/01_common.tpf.dcx", "/menu/low/01_common.tpf.dcx"]);
    let icons = names(&world, "files", of("HD_Icons"));
    assert!(icons.iter().all(|path| path.contains("solo") && path.ends_with(".tpfbhd")), "{icons:?}");

    let world = project("ds1r");
    assert_eq!(
        names(&world, "files", json!({ "view": 0, "category": "Fonts", "text": "extra" })),
        ["/font/extra.tpf.dcx"]
    );
    let maps = rows(&world, "files", json!({ "view": 0, "category": "Map_Textures", "text": "m10_0000" }));
    assert_eq!(column(&maps, 0), ["/map/m10/m10_0000.tpfbhd"]);
    assert_eq!((column(&maps, 4), column(&maps, 5)), (vec!["1"], vec!["1"]), "of the project, and packed");
    assert!(!names(&world, "files", of("Map")).iter().any(|path| path.ends_with(".tpfbhd")));
}

#[test]
fn containers_are_found_by_their_names() {
    let world = world();
    let search = |text: &str, exact: bool| {
        names(&world, "files", json!({ "view": 0, "category": "Characters", "text": text, "exact": exact }))
    };
    assert!(search("", false).len() > 2);
    assert_eq!(search("asylum", false).len(), 2);
    assert_eq!(search("c2010_h", true), ["/chr/c2010_h.texbnd.dcx"]);
    assert!(search("nobody", false).is_empty());
    assert_eq!(column(&rows(&world, "files", giants()), 1), ["Asylum Demon", "Asylum Demon"]);

    world.settings(|settings| {
        settings.texture_viewer.TextureViewer_File_List_Display_Low_Detail_Entries = false;
        settings.texture_viewer.TextureViewer_File_List_Display_Character_Aliases = false;
    });
    let rows = rows(&world, "files", giants());
    assert_eq!((column(&rows, 0), column(&rows, 1)), (vec!["/chr/c2010_h.texbnd.dcx"], vec![""]));
    assert_eq!(search("asylum", false).len(), 1, "it is found by an alias that isn't shown");
}

#[test]
fn a_click_shows_a_container_a_tpf_and_a_texture() {
    let world = world();
    let chr = "/chr/c2010_h.texbnd.dcx";
    click(&world, "files", giants(), "c2010_h");
    assert_eq!(world.shown(0), (Some(chr.to_owned()), None, None));
    assert!(names(&world, "tpfs", shown()).is_empty(), "it isn't open yet");
    world.get("texture/view/read", json!({ "view": 0 }));
    assert_eq!(names(&world, "tpfs", shown()), [r"N:\GR\c2010.tpf", r"N:\GR\c2010_eye.tpf"]);
    assert_eq!(names(&world, "textures", shown()), ["c2010_a", "c2010_n"]);

    click(&world, "textures", shown(), "c2010_n");
    let selected = world.shown(0);
    assert_eq!(selected.2, Some(world.tpf(chr, 0).1[1]));
    // The lists say so again when they get the focus
    click(&world, "files", giants(), "c2010_h");
    click(&world, "tpfs", shown(), r"c2010.tpf");
    assert_eq!(world.shown(0), selected);

    click(&world, "tpfs", shown(), "eye");
    assert_eq!(names(&world, "textures", shown()), ["eye_a"]);
    assert_eq!(names(&world, "tpfs", json!({ "view": 0, "text": "eye" })), [r"N:\GR\c2010_eye.tpf"]);
    let marks = rows(&world, "tpfs", shown()).iter().map(|row| row["active"].clone()).collect::<Vec<_>>();
    assert_eq!(marks, [json!(false), json!(true)]);
}

#[test]
fn the_lists_mark_what_is_not_saved() {
    let world = world();
    let chr = "/chr/c2010_h.texbnd.dcx";
    world.open(chr);
    let (tpf, textures) = world.tpf(chr, 0);
    let marks = || {
        let (files, tpfs) = (rows(&world, "files", giants()), rows(&world, "tpfs", shown()));
        [column(&files, 3).join("|"), column(&files, 4).join("|"), column(&tpfs, 1).join("|")]
    };
    assert_eq!(marks(), ["|", "|", "|"]);
    world.get("texture/entry/duplicate", json!({ "view": 0, "texture": textures[0] }));
    assert_eq!(marks(), ["1|", "|", "1|"]);
    assert_eq!(names(&world, "textures", shown()), ["c2010_a", "c2010_a_copy", "c2010_n"]);
    world.save();
    assert_eq!(marks(), ["|", "1|", "|"]);

    // How they compare with the game's, which the search knows too
    world.events();
    world.get("texture/container/compare", json!({ "path": chr }));
    let is_told = |event: &Event| matches!(event, Event::ViewChanged(event) if event.change == ViewChange::Filter);
    assert!(world.events().iter().any(is_told));
    let search = |list: &str, text: &str| names(&world, list, json!({ "view": 0, "text": text }));
    assert_eq!(search("textures", "added"), ["c2010_a_copy"]);
    assert_eq!(search("tpfs", "modified"), [r"N:\GR\c2010.tpf"]);
    let vanilla: Vec<_> = rows(&world, "textures", shown()).iter().map(|row| row["vanilla"].clone()).collect();
    assert_eq!(vanilla, ["Unchanged", "Added", "Unchanged"]);
    world.get("texture/tpf/delete", json!({ "view": 0, "tpf": tpf }));
    assert_eq!(names(&world, "tpfs", shown()), [r"N:\GR\c2010_eye.tpf"]);
}

#[test]
fn ids_of_containers_stay_when_others_are_added() {
    let world = world();
    let ids = |world: &World| -> BTreeMap<String, Json> {
        let rows = rows(world, "files", json!({ "view": 0, "category": "Characters", "text": "c2010 | c0990" }));
        rows.iter().map(|row| (row["cells"][0].as_str().unwrap().to_owned(), row["id"].clone())).collect()
    };
    let before = ids(&world);
    world.get("texture/container/copy-as", json!({ "path": "/chr/c2010_h.texbnd.dcx", "name": "c0990_h" }));
    let after = ids(&world);
    assert_eq!(after.len(), 3);
    assert!(before.iter().all(|(path, id)| after[path] == *id));
}

#[test]
fn the_formats_to_choose_from() {
    let world = world();
    let formats = world.get("texture/import/formats", Json::Null);
    assert_eq!(formats[8], json!({ "format": 98, "label": "BC7" }));
}
