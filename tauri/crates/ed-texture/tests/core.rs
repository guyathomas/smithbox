//! Projects of five games against the C# program: what it loads of containers of each kind and how it compares them with the
//! game's, random edits with its commands, and the files it saves. The fixtures are made by
//! `parity-app/Generators/VisualTextureCore.cs`.

mod common;

use std::collections::BTreeMap;

use common::{content, fixture, from_base64, World};
use sb_containers::{Bxf3, Bxf4};
use serde::Deserialize;
use serde_json::{json, Value as Json};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    loaded: BTreeMap<String, Loaded>,
    steps: Vec<Step>,
    edited: BTreeMap<String, Vec<String>>,
    unsaved: Vec<String>,
    copies: Vec<Copy>,
    saved: BTreeMap<String, String>,
    statuses: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Loaded {
    name: String,
    is_own: bool,
    tpfs: Vec<String>,
    statuses: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Step {
    container: String,
    r#do: String,
    /// The selection before the step, by index.
    tpf: i32,
    texture: i32,
    name: String,
    problem: Option<String>,
    path: String,
    text: String,
    files: Vec<String>,
    /// The format, how the levels are made, and whether the size of the replaced one stays.
    options: [i32; 3],
    after: After,
}

#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct After {
    tpfs: Vec<String>,
    tpf: i32,
    texture: i32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Copy {
    container: String,
    name: String,
    problem: Option<String>,
    copy: Option<String>,
}

/// As `Statuses` of the generator.
fn statuses(world: &World, path: &str) -> Vec<String> {
    world.get("texture/container/compare", json!({ "path": path }));
    let statuses = world.get("texture/container/statuses", json!({ "path": path }));
    assert_eq!(statuses["missing"], false);
    let text = |status: &Json| status.as_str().unwrap().to_owned();
    let tpfs = statuses["tpfs"].as_array().unwrap().iter().map(|tpf| {
        let textures = tpf["textures"].as_array().unwrap().iter().map(text);
        [text(&tpf["status"])].into_iter().chain(textures).collect::<Vec<_>>().join(" ")
    });
    [text(&statuses["container"])].into_iter().chain(tpfs).collect()
}

fn state(world: &World, path: &str) -> After {
    let container = world.container(path);
    let (_, tpf, texture) = world.shown(0);
    let place = |index: Option<usize>| index.map_or(-1, |index| index as i32);
    let shown = container.tpfs().find(|(file, _)| Some(file.id) == tpf);
    let texture = shown.and_then(|(_, content)| content.index_of(texture?));
    let tpf = container.tpfs().position(|(file, _)| Some(file.id) == tpf);
    After { tpfs: common::dump(&container), tpf: place(tpf), texture: place(texture) }
}

fn run(world: &World, step: &Step) {
    let container = world.container(&step.container);
    let tpf = usize::try_from(step.tpf).ok().map(|index| world.tpf(&step.container, index));
    let texture = tpf.as_ref().and_then(|(_, textures)| textures.get(usize::try_from(step.texture).ok()?).copied());
    if let Some(texture) = texture {
        world.get("texture/view/select-texture", json!({ "view": 0, "texture": texture }));
    } else if let Some((tpf, _)) = tpf {
        world.get("texture/view/select-tpf", json!({ "view": 0, "tpf": tpf }));
    }
    let tpf = tpf.map(|(tpf, _)| tpf);
    world.settings(|settings| {
        let settings = &mut settings.texture_viewer;
        settings.TextureViewerImport_Format = step.options[0];
        settings.TextureViewerImport_MipMode = step.options[1];
        settings.TextureViewerImport_MatchSize = step.options[2] == 1;
    });
    let image = |name: &str| world.folder.join("images").join(name).display().to_string();
    let of_tpf = json!({ "view": 0, "tpf": tpf });
    let of_texture = json!({ "view": 0, "texture": texture });
    match &*step.r#do {
        "undo" => drop(world.undo()),
        "redo" => drop(world.redo()),
        "add-empty" => {
            // Not in the menu of C# for a loose one, whose command does nothing
            let _ = world.call("texture/tpf/add-empty", json!({ "view": 0, "doc": container.doc, "like": tpf }));
        }
        "duplicate-tpf" => drop(world.call("texture/tpf/duplicate", of_tpf)),
        "delete-tpf" => drop(world.call("texture/tpf/delete", of_tpf)),
        "rename-tpf" => {
            let problem = world.get("texture/tpf/name-problem", json!({ "tpf": tpf, "name": step.name }));
            assert_eq!(problem.as_str(), step.problem.as_deref());
            let renamed = world.call("texture/tpf/rename", json!({ "view": 0, "tpf": tpf, "name": step.name }));
            assert_eq!(renamed.is_err(), step.problem.is_some());
        }
        // Those of consoles can't be edited, which is an error here
        "duplicate" => drop(world.call("texture/entry/duplicate", of_texture)),
        "delete" => drop(world.call("texture/entry/delete", of_texture)),
        "copy" => drop(world.call("texture/entry/copy", json!({ "texture": texture }))),
        "paste" => {
            let _ = world.call("texture/entry/paste", json!({ "view": 0, "tpf": tpf, "after": texture }));
        }
        "set" => drop(world.set(texture.unwrap(), &step.path, &step.text).unwrap()),
        "import-replace" => {
            let args = json!({ "view": 0, "texture": texture, "file": image(&step.files[0]) });
            world.get("texture/import/replace", args);
        }
        "import-folder" => {
            let args = json!({ "view": 0, "tpf": tpf, "folder": image("") });
            world.get("texture/import/replace-folder", args);
        }
        "import-add" => {
            let files: Vec<_> = step.files.iter().map(|file| image(file)).collect();
            world.get("texture/import/add", json!({ "view": 0, "tpf": tpf, "after": texture, "files": files }));
        }
        other => panic!("{other}"),
    }
}

/// A saved file without its compression. That of the files in a packed one comes off too, since it decides where they are.
fn parts(path: &str, data: &[u8], header: Option<&[u8]>) -> Vec<(String, Vec<u8>)> {
    let Some(header) = header else {
        let (compression, plain) = content(data);
        return vec![(format!("{path} {compression:?}"), plain)];
    };
    let files = match header.starts_with(b"BHF3") {
        true => Bxf3::read(header, data).unwrap().files,
        false => Bxf4::read(header, data).unwrap().files,
    };
    let part = |file: &sb_containers::BinderFile| {
        let (compression, plain) = content(&file.bytes);
        let name = file.name.as_deref().unwrap_or_default();
        (format!("{name} {} {:?} {:?} {compression:?}", file.id, file.flags, file.compression_type), plain)
    };
    files.iter().map(part).collect()
}

fn check(name: &str) {
    let case: Case = fixture(&format!("project_{name}.json"));
    let world = common::project(name);
    for (path, loaded) in &case.loaded {
        world.open(path);
        let state = world.get("texture/container/state", json!({ "path": path }));
        assert_eq!((state["name"].as_str(), state["isOwn"].as_bool()), (Some(&*loaded.name), Some(loaded.is_own)));
        assert_eq!(world.dump(path), loaded.tpfs, "{path}");
        assert_eq!(statuses(&world, path), loaded.statuses, "{path}");
    }

    let mut shown = "";
    for (index, step) in case.steps.iter().enumerate() {
        if shown != step.container {
            shown = &step.container;
            world.open(shown);
        }
        run(&world, step);
        let after = state(&world, shown);
        assert_eq!(after, step.after, "step {index} of {name}: {step:?}");
    }
    for (path, tpfs) in &case.edited {
        assert_eq!(world.dump(path), *tpfs, "{path}");
    }

    let before = world.files();
    for copy in &case.copies {
        let args = json!({ "path": copy.container, "name": copy.name });
        let problem = world.get("texture/container/copy-as-problem", args.clone());
        assert_eq!(problem.as_str(), copy.problem.as_deref(), "{copy:?}");
        match &copy.copy {
            Some(path) => assert_eq!(world.get("texture/container/copy-as", args), json!(path)),
            None => assert!(world.call("texture/container/copy-as", args).is_err()),
        }
    }

    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let mut saved = report.saved;
    saved.sort();
    let headers = |paths: &[String]| -> Vec<String> {
        paths.iter().filter(|path| !path.ends_with("bdt")).map(|path| path.trim_start_matches('/').to_owned()).collect()
    };
    assert_eq!(headers(&saved), headers(&case.unsaved));
    let written: BTreeMap<_, _> = world
        .files()
        .into_iter()
        .filter(|(path, data)| !path.ends_with(".prev") && before.get(path) != Some(data))
        .collect();
    let expected: BTreeMap<_, _> = case.saved.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect();
    assert_eq!(written.keys().collect::<Vec<_>>(), expected.keys().collect::<Vec<_>>());
    for (path, data) in &expected {
        if path.ends_with(".tpfbhd") {
            continue;
        }
        let header = path.ends_with(".tpfbdt").then(|| path.replace(".tpfbdt", ".tpfbhd"));
        let of = |files: &BTreeMap<String, Vec<u8>>, data| parts(path, data, header.as_ref().map(|path| &*files[path]));
        let (ours, theirs) = (of(&written, &written[path]), of(&expected, data));
        assert_eq!(ours.len(), theirs.len(), "{path}");
        for (ours, theirs) in ours.iter().zip(&theirs) {
            assert_eq!(ours.0, theirs.0);
            assert!(ours.1 == theirs.1, "{path}: {} is different", ours.0);
        }
    }
    for (path, expected) in &case.statuses {
        assert_eq!(statuses(&world, path), *expected, "{path} after saving");
    }
    assert!(world.unsaved().is_empty());
}

#[test]
fn demons_souls_is_as_in_csharp() {
    check("des");
}

#[test]
fn dark_souls_is_as_in_csharp() {
    check("ds1");
}

#[test]
fn dark_souls_remastered_is_as_in_csharp() {
    check("ds1r");
}

#[test]
fn bloodborne_is_as_in_csharp() {
    check("bb");
}

#[test]
fn elden_ring_is_as_in_csharp() {
    check("er");
}
