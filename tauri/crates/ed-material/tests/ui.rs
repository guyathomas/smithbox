//! The lists of the page, and the project of the browser test.

mod common;

use std::fs;
use std::path::Path;

use common::{files_of, fixture, project, World};
use serde_json::{json, Value as Json};

const VIEW: &str = "material/view";

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project");
    for (name, data) in files_of(&fixture("project_er.json")) {
        let path = folder.join(name);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &data).unwrap();
        }
        assert!(fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
    }
}

fn rows_of(world: &World, source: &str, args: Json) -> Vec<Json> {
    let opened = world.get("list/open", json!({ "source": source, "args": args }));
    let window = world.get("list/window", json!({ "list": opened["list"], "first": 0, "count": 100 }));
    window["rows"].as_array().unwrap().clone()
}

/// The list of the first view.
fn rows(world: &World, list: &str) -> Vec<Json> {
    rows_of(world, &format!("material/{list}"), json!({ "view": 0 }))
}

fn column(rows: &[Json], at: usize) -> Vec<&str> {
    rows.iter().map(|row| row["cells"][at].as_str().unwrap()).collect()
}

fn names(world: &World, list: &str) -> Vec<String> {
    column(&rows(world, list), 0).into_iter().map(str::to_owned).collect()
}

/// Clicks a row of a list of the first view.
fn click(world: &World, list: &str, name: &str) {
    let source = format!("material/{list}");
    let opened = world.get("list/open", json!({ "source": source, "args": { "view": 0 } }));
    let all = rows(world, list);
    let row = all.iter().find(|row| row["cells"][0] == name).unwrap_or_else(|| panic!("no {name}"));
    let args = json!({ "list": opened["list"], "rows": { "kind": "One", "id": row["id"] }, "mode": "Replace" });
    world.get("list/select", args);
}

fn state(world: &World) -> Json {
    world.get("material/view/state", json!({ "view": 0 }))
}

fn search(world: &World, list: &str, text: &str) {
    let args = json!({ "view": 0, "list": list, "text": text, "exact": false });
    world.get(&format!("{VIEW}/search-list"), args);
}

#[test]
fn a_click_selects_a_binder_and_a_material() {
    let world = project("er");
    assert_eq!(names(&world, "containers"), ["allmaterialbnd"]);
    assert!(names(&world, "files").is_empty(), "no binder is selected");

    world.get(&format!("{VIEW}/select-source"), json!({ "view": 0, "source": "MATBIN" }));
    let containers = rows(&world, "containers");
    assert_eq!(column(&containers, 0), ["allmaterial", "allmaterial_dlc01"]);
    assert_eq!(column(&containers, 1)[0], "/material/allmaterial.matbinbnd.dcx");

    click(&world, "containers", "allmaterial");
    assert_eq!(state(&world)["binderName"], "allmaterial");
    let files = rows(&world, "files");
    let names = column(&files, 0);
    // In the order of the binder, with those that can't be read
    assert_eq!(names[..4], ["c1000_Body", "M[AMSN]_Rock", "readme", "P_Metal[DSB]_e"]);
    assert_eq!(column(&files, 2)[..4], ["", "", "1", ""]);
    let vanilla: Vec<_> = files.iter().map(|row| row["vanilla"].as_str().unwrap()).collect();
    assert_eq!(vanilla[..4], ["Unchanged", "Modified", "None", "Unchanged"]);

    click(&world, "files", "M[AMSN]_Rock");
    assert_eq!(state(&world)["shortName"], "M[AMSN]_Rock");
    click(&world, "files", "readme");
    assert_eq!(state(&world)["shortName"], "M[AMSN]_Rock", "one that can't be read can't be selected");
    click(&world, "containers", "allmaterial");
    assert_eq!(state(&world)["shortName"], "M[AMSN]_Rock", "a click on the same binder leaves the material");
    let active: Vec<_> = rows(&world, "files").into_iter().filter(|row| row["active"] == true).collect();
    assert_eq!(column(&active, 0), ["M[AMSN]_Rock"]);
    click(&world, "containers", "allmaterial_dlc01");
    assert_eq!(state(&world)["file"], Json::Null);
}

#[test]
fn what_is_not_saved_is_marked() {
    let world = project("er");
    click(&world, "containers", "allmaterialbnd");
    click(&world, "files", "added");
    let file = state(&world)["file"].clone();
    world.run("material/file/rename", json!({ "view": 0, "file": file, "name": "another" }));
    assert_eq!(column(&rows(&world, "containers"), 2), ["1"]);
    let files = rows(&world, "files");
    let marked: Vec<_> = files.iter().filter(|row| row["cells"][1] == "1").cloned().collect();
    assert_eq!(column(&marked, 0), ["another"]);
}

#[test]
fn the_lists_show_what_was_searched() {
    let world = project("er");
    click(&world, "containers", "allmaterialbnd");
    search(&world, "Containers", "nothing");
    assert!(names(&world, "containers").is_empty());
    assert_eq!(state(&world)["containerSearch"]["text"], "nothing");
    assert_eq!(state(&world)["binderName"], "allmaterialbnd", "it stays selected");
    search(&world, "Containers", "");

    search(&world, "Files", "c1000");
    assert_eq!(names(&world, "files"), ["c1000_Body", "c1000_eye"]);
    search(&world, "Files", "");

    world.settings(|settings| settings.material_editor.MaterialEditor_FileList_Modified_Only = true);
    let modified = names(&world, "files");
    assert_eq!(modified.first().unwrap(), "M[AMSN]_Rock");
    assert_eq!(modified.last().unwrap(), "added");
    assert!(!modified.iter().any(|name| name == "c1000_Body" || name == "readme"));

    // Only those that are all of the kinds
    let show = |kinds: &[&str]| {
        world.get(&format!("{VIEW}/show-kinds"), json!({ "view": 0, "kinds": kinds }));
        names(&world, "files")
    };
    assert_eq!(show(&["Snow"]), ["Snow_Ground"]);
    assert_eq!(show(&["Scrolling", "Layered", "Cutout"]), ["Glow", "added"]);
    assert_eq!(state(&world)["kinds"], json!(["Scrolling", "Cutout", "Layered"]), "in their order");
    assert_eq!(show(&["Nothing like it"]), modified, "an unknown one is left out");

    world.settings(|settings| settings.material_editor.MaterialEditor_FileList_DisplayFullPath = true);
    assert_eq!(names(&world, "files")[0], r"N:\GR\data\INTERROOT_win64\mtd\M[AMSN]_Rock.mtd");
}

#[test]
fn a_texture_is_picked_from_those_of_the_scan() {
    let world = project("er");
    let find = |text: &str| rows_of(&world, "material/texture-names", json!({ "text": text }));
    assert!(find("").is_empty(), "nothing was scanned");
    world.get("material/textures/scan", json!(null));
    let all = find("");
    assert_eq!(column(&all, 0), ["aeg007_001_A", "c1000_body_a", "mine", "new_a", "systex_dummyburn_em"]);
    assert_eq!(column(&all, 1)[2], "/parts/bd_m_1000.partsbnd.dcx\n/chr/c1000.texbnd.dcx");
    assert_eq!(column(&find("_A"), 0), ["aeg007_001_A", "c1000_body_a", "new_a"]);
}
