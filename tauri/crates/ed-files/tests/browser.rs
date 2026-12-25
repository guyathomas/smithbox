//! The File Browser through its commands.

mod common;

use std::fs;
use std::path::Path;

use common::*;
use ed_files::editor::FileEditor;
use sb_contract::bindings::assert_bindings;
use sb_contract::Editor;
use sb_settings::settings::TextureExportType;
use sb_settings::Settings;
use serde_json::{json, Value as Json};

#[test]
fn bindings() {
    assert_bindings("ed-files/views", ed_files::views::register);
    assert_bindings("ed-files/actions", ed_files::actions::register);
    assert_bindings("ed-files/preview", ed_files::preview::register);
    assert_bindings("ed-files/export", ed_files::export::register);
    assert_bindings("ed-files/search", ed_files::search::register);
    assert_bindings("ed-files/unpack", ed_files::unpack::register);
}

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project");
    for (path, data) in files() {
        // Folders that begin with a dot aren't for the repository
        if path.contains("/.") {
            continue;
        }
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            put(&folder, &path, &data);
        }
        assert!(fs::read(folder.join(&path)).unwrap() == data, "{path} is old: UPDATE_FIXTURES=1");
    }
}

fn of(text: &str) -> Json {
    json!({ "view": 0, "text": text })
}

#[test]
fn the_tree() {
    let world = World::new();
    let folders = world.names("file/tree", of(""));
    // The folders of the game with those of the project, then the files beside them
    assert_eq!(folders[..3], ["asset", "chr", "cutscene"]);
    assert_eq!(folders.iter().filter(|name| name.starts_with('.')).count(), 0);
    assert!(folders.contains(&"1000051991.wem".to_owned()));

    // Open folders have their files before the folders in them
    let row = world.row("file/tree", of(""), "script").1;
    assert_eq!((&row["open"], &row["cells"][2]), (&json!(false), &json!("1")));
    world.get("file/view/toggle", json!({ "view": 0, "id": row["id"], "open": true }));
    let row = world.row("file/tree", of(""), "/script/notes").1;
    assert_eq!(row["depth"], 1);

    // What a search finds is seen in open folders
    let mine = [" menu", "  hi", "   mine.tpf"].map(|name| name[1..].to_owned());
    assert_eq!(world.names("file/tree", of("mine.tpf")), mine);
    assert_eq!(world.names("file/tree", of("ext:lua")).last().unwrap(), "  mine.lua");
    assert_eq!(world.names("file/tree", of("path:/script/notes,/chr/c0000.chr"))[..2], ["chr", " c0000.chrbnd"]);
    assert_eq!(world.names("file/tree", of("01_000_fe")).len(), 2);
    let own = world.names("file/tree", json!({ "view": 0, "text": "", "own": true }));
    assert_eq!(own, ["menu", " 01_000_fe.gfx", " hi", "  mine.tpf", "script", " notes", "  mine.lua"]);
    // The colours, and a search for them
    assert_eq!(world.row("file/tree", of("01_000_fe"), MENU).1["vanilla"], "Modified");
    assert_eq!(world.row("file/tree", of("mine.lua"), SCRIPT).1["vanilla"], "Added");
    assert_eq!(world.names("file/tree", of("modified")), ["menu", " 01_000_fe.gfx"]);
}

#[test]
fn selecting_files_and_folders() {
    let world = World::new();
    let own = json!({ "view": 0, "text": "", "own": true });
    world.select("file/tree", own.clone(), "menu", "Replace");
    assert_eq!((&world.state()["folder"], &world.state()["file"]), (&json!("/menu"), &Json::Null));
    world.select("file/tree", own.clone(), TPF, "Replace");
    world.select("file/tree", own.clone(), SCRIPT, "Toggle");
    let state = world.state();
    assert_eq!((&state["folder"], &state["picked"]), (&json!("/menu"), &json!(2)));
    assert_eq!((&state["file"]["path"], &state["file"]["origin"]), (&json!(SCRIPT), &json!("ProjectOnly")));
    assert_eq!(state["file"]["read"], Json::Null);
    // Taken out again, the other one is shown
    world.select("file/tree", own.clone(), SCRIPT, "Toggle");
    assert_eq!(world.state()["file"]["name"], "mine.tpf");

    // A second view has its own selection, and links go to the active one
    assert_eq!(world.get("file/view/open", Json::Null), 1);
    assert_eq!(world.get("file/views", Json::Null), json!([0, 1]));
    let follow = |link: &str| {
        let parts: Vec<_> = link.split('/').collect();
        world.host.edit_project(world.id, |project| FileEditor.navigate(project, &parts))
    };
    let link = |link: &str| follow(link).unwrap();
    link("select/chr/c0000.chrbnd.dcx");
    let state = world.get("file/view/state", json!({ "view": 1 }));
    assert_eq!((&state["file"]["stem"], &state["file"]["origin"]), (&json!("c0000"), &json!("Game")));
    assert_eq!(state["reveal"]["id"], state["file"]["id"]);
    assert_eq!(world.names("file/tree", json!({ "view": 1 })).iter().filter(|name| name.ends_with('*')).count(), 1);
    link("select//script/notes/");
    assert_eq!(world.get("file/view/state", json!({ "view": 1 }))["folder"], "/script/notes");
    link("select/nowhere.bin");
    assert!(follow("other").is_err());
    world.get("file/view/close", json!({ "view": 1 }));
    assert!(world.call("file/view/close", json!({ "view": 0 })).is_err());
}

#[test]
fn what_is_in_a_binder() {
    let world = World::new();
    let read = world.go(CHARACTER)["file"]["read"].clone();
    let lines: Vec<_> = read["lines"].as_array().unwrap().iter().map(|line| line.as_str().unwrap()).collect();
    assert!(lines[0].contains("Data0.bdt"), "{lines:?}");
    assert!(lines[2].contains("BND4") && lines[2].contains("DCX_DFLT_10000_24_9"), "{lines:?}");
    assert!(lines[3].contains('6'), "{lines:?}");
    assert_eq!([&read["isOnDisk"], &read["hasEntries"], &read["hasTextures"]], [false, true, true]);

    let entries =
        ["c0000.flver", "c0000.tpf", "c0000_a00.anibnd", "bad.anibnd", "readme.txt", "readme.txt"].map(str::to_owned);
    let shown = world.names("file/entries", of(""));
    let ends: Vec<_> = shown.iter().map(|name| name.rsplit('\\').next().unwrap().to_owned()).collect();
    assert_eq!(ends, entries);
    // Those in the inner binder are found, and then it is open
    let found = world.names("file/entries", of("000001"));
    assert_eq!(found.len(), 2, "{found:?}");
    let rows = world.list("file/entries", of("")).1;
    assert_eq!((&rows[2]["open"], &rows[3]["open"]), (&json!(false), &Json::Null));
    world.get("file/view/toggle", json!({ "view": 0, "id": rows[2]["id"], "open": true }));
    assert_eq!(world.list("file/entries", of("")).1.len(), 8);

    // Without a selected entry all textures, else those of the entry
    assert_eq!(world.names("file/textures", of("")), ["c0000_a", "c0000_n"]);
    assert_eq!(world.names("file/textures", of("_n")), ["c0000_n"]);
    let select = |index: usize, mode: &str| {
        let (list, rows) = world.list("file/entries", of(""));
        let rows = json!({ "kind": "One", "id": rows[index]["id"] });
        world.get("list/select", json!({ "list": list, "rows": rows, "mode": mode }));
        world.get("file/preview", json!({ "view": 0 }))
    };
    let hex = select(0, "Replace");
    assert_eq!(hex["kind"], "Hex");
    assert!(hex["text"].as_str().unwrap().contains("46 4C 56 45 52"), "{hex}");
    assert_eq!(world.names("file/textures", of("")).len(), 0);
    assert_eq!(select(6, "Replace"), json!({ "kind": "Text", "text": "Hello\r\nthere", "language": "Plain" }));
    assert_eq!(select(7, "Replace")["text"], "again");
    // Whatever its name says
    assert_eq!(select(4, "Replace")["text"], "second");
    assert!(select(3, "Add")["text"] == "first" && world.state()["file"]["read"]["pickedEntries"] == 2);

    // Another file, whose texture is a picture
    world.go(TPF);
    world.select("file/textures", of(""), "mine.v2", "Replace");
    let preview = world.get("file/preview", json!({ "view": 0 }));
    assert_eq!(preview["kind"], "Picture");
    assert!(preview["about"].as_str().unwrap().contains("mine.v2"), "{preview}");
    let picture = world.get("file/preview/picture", json!({ "view": 0 }));
    let picture: Vec<u8> = serde_json::from_value(picture).unwrap();
    assert_eq!(picture[..12], [8, 0, 0, 0, 4, 0, 0, 0, 130, 120, 200, 255]);
    assert_eq!(picture.len(), 8 + 8 * 4 * 4);

    // A binder in two halves, one that is damaged, and one that isn't there
    world.go(LAYOUT);
    assert_eq!(world.names("file/textures", of("")), ["one", "two", "two_n"]);
    world.go(SCRIPT);
    let preview = world.get("file/preview", json!({ "view": 0 }));
    assert_eq!(preview["language"], "Lua");
    fs::write(world.folder.join(format!("project{TPF}")), b"TPF\0").unwrap();
    assert!(world.go(TPF)["file"]["read"]["error"]["message"].as_str().unwrap().contains(TPF));
    let read = &world.go("/chr/c0000.anibnd.dcx")["file"]["read"];
    assert_ne!(read["error"], Json::Null);
    assert_eq!(read["size"], Json::Null);
}

#[test]
fn bookmarks_and_the_project() {
    let world = World::new();
    let file = "project/.smithbox/FileBrowserBookmarks.txt";
    for path in [CHARACTER, "/chr/", "/gone.bin"] {
        world.get("file/bookmark/toggle", json!(path));
    }
    assert_eq!(world.get("file/bookmarks", Json::Null), json!([CHARACTER, "/chr/", "/gone.bin"]));
    let text = fs::read_to_string(world.folder.join(file)).unwrap();
    assert_eq!(text, "/chr/c0000.chrbnd.dcx\r\n/chr/\r\n/gone.bin\r\n");
    assert_eq!(world.row("file/tree", of(""), "chr").1["cells"][3], "1");
    world.get("file/bookmark/go", json!({ "view": 0, "path": "/chr/" }));
    assert_eq!(world.state()["folder"], "/chr");
    world.get("file/bookmark/go", json!({ "view": 0, "path": "/gone.bin" }));
    world.get("file/bookmark/toggle", json!("/CHR/"));
    assert_eq!(world.get("file/bookmarks", Json::Null), json!([CHARACTER, "/gone.bin"]));

    // The game's file goes into the project, and is then shown from there
    assert_eq!(world.go(CHARACTER)["file"]["bookmarked"], true);
    assert!(world.call("file/show-on-disk", json!(CHARACTER)).is_err());
    world.get("file/copy-to-project", json!(CHARACTER));
    assert_eq!(fs::read(world.folder.join(format!("project{CHARACTER}"))).unwrap(), character());
    let state = world.state();
    assert_eq!((&state["file"]["origin"], &state["file"]["read"]), (&json!("Override"), &Json::Null));
    assert!(world.refused("file/copy-to-project", json!(CHARACTER)).contains("already"));
    assert!(world.call("file/copy-to-project", json!("/nowhere.bin")).is_err());
    world.get("file/show-on-disk", json!(CHARACTER));
    world.get("file/show-on-disk", json!("/chr/"));
    let done = world.platform.take_calls();
    assert!(done[0].starts_with("reveal_file") && done[1].starts_with("open_folder"), "{done:?}");

    // Files that come and go
    put(&world.folder, "project/script/notes/other.lua", b"--");
    fs::remove_file(world.folder.join(format!("project{SCRIPT}"))).unwrap();
    world.get("file/update", json!(true));
    let own = world.names("file/tree", json!({ "view": 0, "text": "lua", "own": true }));
    assert_eq!(own, ["script", " notes", "  other.lua"]);
}

#[test]
fn exporting() {
    let world = World::new();
    let export = |what: &str| world.get("file/export", json!({ "view": 0, "what": what }));
    assert!(world.call("file/export", json!({ "view": 0, "what": "File" })).is_err());
    world.go(CHARACTER);
    let report = export("File");
    assert_eq!((&report["exported"], &report["failed"]), (&json!(1), &json!([])));
    let size = character().len();
    assert_eq!(world.tree("out"), [("chr/c0000.chrbnd.dcx".to_owned(), size)]);
    let other = json!({ "view": 0, "what": "File", "path": SOUND });
    assert_eq!(world.get("file/export", other)["exported"], 1);
    fs::remove_file(world.folder.join(format!("out{SOUND}"))).unwrap();
    // What is there stays, unless the settings say otherwise
    fs::write(world.folder.join("out/chr/c0000.chrbnd.dcx"), b"old").unwrap();
    assert_eq!(export("File")["skipped"], 1);
    let settings =
        |change: &dyn Fn(&mut Settings)| world.host.shared.update::<Settings, _>(|settings| change(settings));
    settings(&|settings| settings.file_browser.FileBrowser_Export_Overwrite = true);
    export("File");
    assert_eq!(world.tree("out")[0].1, size);

    // Decompressed it has another name
    settings(&|settings| settings.file_browser.FileBrowser_Export_Decompress = true);
    export("File");
    assert!(world.tree("out")[0].0 == "chr/c0000.chrbnd" && world.tree("out")[0].1 > size);

    // All that is in it. Of two with one name the second has a number
    fs::remove_dir_all(world.folder.join("out")).unwrap();
    let report = export("Unpacked");
    assert_eq!(report["exported"], 6, "{report}");
    let names: Vec<_> = world.tree("out").into_iter().map(|(name, _)| name).collect();
    let folder = "chr/c0000-chrbnd-dcx/";
    let all = ["C0000.flver", "bad.anibnd", "c0000.tpf", "c0000_a00.anibnd", "readme.txt", "readme_1.txt"];
    assert_eq!(names, all.map(|name| format!("{folder}{name}")));

    // One entry of a binder in it, beside the binder's others
    fs::remove_dir_all(world.folder.join("out")).unwrap();
    settings(&|settings| settings.file_browser.FileBrowser_Export_Keep_Container_Path = true);
    let (list, rows) = world.list("file/entries", of("000001"));
    let rows = json!({ "kind": "One", "id": rows[1]["id"] });
    world.get("list/select", json!({ "list": list, "rows": rows, "mode": "Replace" }));
    export("Entry");
    let inner = format!("{folder}c0000_a00-anibnd/a000_000001.hkx");
    assert_eq!(world.tree("out"), [(inner.clone(), 6)]);
    settings(&|settings| settings.file_browser.FileBrowser_Export_Keep_Container_Path = false);
    export("Entries");
    assert_eq!(world.tree("out"), [("a000_000001.hkx".to_owned(), 6), (inner, 6)]);

    // Textures, whose names can have dots
    fs::remove_dir_all(world.folder.join("out")).unwrap();
    settings(&|settings| settings.file_browser.FileBrowser_Export_Texture_Type = TextureExportType::PNG);
    world.go(TPF);
    assert!(world.call("file/export", json!({ "view": 0, "what": "Texture" })).is_err());
    world.select("file/textures", of(""), "mine.v2", "Replace");
    export("Texture");
    export("Unpacked");
    let names: Vec<_> = world.tree("out").into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["menu/hi/mine-tpf/mine.png", "menu/hi/mine-tpf/mine.v2.png", "mine.v2.png"]);

    // A folder, of which this game has only some. A split binder takes its data along
    fs::remove_dir_all(world.folder.join("out")).unwrap();
    world.go("/script/notes/");
    assert_eq!(export("Folder")["exported"], 1);
    world.go(LAYOUT);
    assert_eq!(export("Files")["exported"], 2);
    assert_eq!(world.tree("out").len(), 3);
    world.go("/shader_d3d12/");
    let report = export("Folder");
    assert_eq!((&report["exported"], report["failed"].as_array().unwrap().len()), (&json!(0), 13));
}

#[test]
fn finding_in_binders() {
    let world = World::new();
    let search = |text: &str, textures: bool| {
        world.call("file/search", json!({ "view": 0, "text": text, "exact": false, "textures": textures }))
    };
    let state = || world.get("file/search/state", json!({ "view": 0 }));
    assert_eq!(state(), Json::Null);
    assert!(search("a000", false).is_err());
    world.go("/chr/");
    assert!(search(" ", false).is_err());
    search("a000", false).unwrap();
    let found = state();
    assert_eq!((&found["folder"], &found["isFull"]), (&json!("/chr"), &json!(false)));
    assert_eq!(found["results"].as_array().unwrap().len(), 2, "{found}");
    let hit = &found["results"][1];
    assert!(hit["path"] == CHARACTER && hit["key"].as_str().unwrap().contains("|"), "{hit}");

    // Shows it in its file
    world.get("file/view/go", json!({ "view": 0, "path": CHARACTER, "key": hit["key"] }));
    world.get("file/view/read", json!({ "view": 0 }));
    let read = &world.state()["file"]["read"];
    assert_eq!(read["entry"], hit["key"]);
    assert_eq!(world.names("file/entries", of("")).iter().filter(|name| name.ends_with('*')).count(), 1);

    world.go("/menu/");
    search("two", false).unwrap();
    assert_eq!(state()["results"].as_array().unwrap().len(), 1);
    search("two", true).unwrap();
    assert_eq!(state()["results"].as_array().unwrap().len(), 3);
    search("mine", true).unwrap();
    assert_eq!(state()["results"][0], json!({ "path": TPF, "key": null, "texture": "mine" }));
}

#[test]
fn unpacking_and_removing_again() {
    let world = World::new();
    let folders = world.get("file/unpack/folders", Json::Null);
    let folder = |name: &str| folders.as_array().unwrap().iter().find(|folder| folder["name"] == name).cloned();
    assert!(folder("/").is_some() && folder("/menu").is_some() && folder("/chr").is_some());
    let unpack = |folders: &[&str]| world.call("file/unpack", json!({ "folders": folders }));
    // One that was there isn't the unpacker's
    put(&world.folder, &format!("unpacked{MENU}"), b"mine");
    unpack(&["/menu", "/chr", "/"]).unwrap();
    let state = world.get("file/unpack/state", Json::Null);
    assert_eq!(state["running"], Json::Null);
    // This game has few of its files
    assert!(state["failed"].as_array().unwrap().iter().all(|failed| failed["path"] != CHARACTER));
    let tree = world.tree("unpacked");
    let names: Vec<_> = tree.iter().map(|(name, _)| &**name).collect();
    let manifest = ".smithbox_unpack_manifest.txt";
    let split = LAYOUT.replace("bhd", "bdt");
    assert_eq!(names, [manifest, &SOUND[1..], &CHARACTER[1..], &MENU[1..], &split[1..], &LAYOUT[1..]]);
    // Without what fills up the archive
    assert_eq!(tree[1].1, 40);
    assert_eq!(fs::read(world.folder.join(format!("unpacked{MENU}"))).unwrap(), b"mine");

    // Again: all are there
    unpack(&["/chr"]).unwrap();
    assert!(world.get("file/unpack/question", Json::Null).as_str().unwrap().contains('4'));
    // A path that leads out of the folder removes nothing
    let list = world.folder.join("unpacked").join(manifest);
    let text = fs::read_to_string(&list).unwrap() + "../project/menu/01_000_fe.gfx\n";
    fs::write(&list, text).unwrap();
    world.get("file/unpack/delete", Json::Null);
    let names: Vec<_> = world.tree("unpacked").into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, [manifest, &MENU[1..]]);
    assert!(!world.folder.join("unpacked/chr").exists());
    assert!(world.folder.join(format!("project{MENU}")).exists());
    fs::remove_file(&list).unwrap();
    assert!(world.call("file/unpack/delete", Json::Null).is_err());
    assert_eq!(world.get("file/unpack/state", Json::Null)["running"], Json::Null);
}
