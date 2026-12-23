//! Projects of six games against the C# program: what it loads, checks and scans, every edit of its editor, and the files
//! it saves. The fixtures are made by `parity-app/Generators/VisualMaterialCore.cs`.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use common::{content, fixture, from_base64, hash, signature, World};
use ed_material::analysis::check_file;
use ed_material::bank::VanillaMaterials;
use ed_material::edit::{history, EditMaterials};
use ed_material::material::{short_name, Change, EntryList, FieldValue, Material, MaterialKinds, Templates};
use sb_contract::list::VanillaStatus;
use sb_contract::{ProjectType, SaveReport};
use sb_edit::Edit;
use sb_settings::localization::Argument;
use sb_settings::Localization;
use serde::Deserialize;
use serde_json::{json, Value as Json};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    files: BTreeMap<String, String>,
    loaded: Vec<Loaded>,
    missing: Vec<Missing>,
    scans: Scans,
    steps: Vec<Step>,
    edited: Vec<Loaded>,
    unsaved: Vec<String>,
    unsaved_after: Vec<String>,
    saved: BTreeMap<String, String>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Loaded {
    name: String,
    path: String,
    source: String,
    files: Vec<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Missing {
    key: String,
    missing: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Scans {
    usage: BTreeMap<String, Json>,
    models: BTreeMap<String, Json>,
    flver_count: usize,
    textures: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Step {
    r#do: String,
    file: String,
    path: String,
    text: String,
    list: String,
    index: u32,
    over: bool,
    name: String,
}

fn open(name: &str) -> (Case, World) {
    let mut case: Case = fixture(&format!("project_{name}.json"));
    let game = ProjectType::GAMES.into_iter().find(|game| game.to_string() == case.game).unwrap();
    let files = case.files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect();
    let world = World::new(game, &files);
    let words = world.host.shared.get::<Localization>();
    for file in case.loaded.iter_mut().chain(&mut case.edited).flat_map(|binder| &mut binder.files) {
        *file = with_texts(file, &words);
    }
    (case, world)
}

/// Puts the texts of the findings into a line of the fixture, which ends with `Warning|Code|Target|args ; ...`.
fn with_texts(line: &str, words: &Localization) -> String {
    let start = [" Warning|", " Error|"].iter().filter_map(|severity| line.find(severity)).min();
    let Some(start) = start else { return line.to_owned() };
    let findings = line[start + 1..].split(" ; ").map(|finding| {
        let [severity, code, target, args @ ..] = &finding.split('|').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let args: Vec<_> = args.iter().map(|arg| arg as &dyn Argument).collect();
        format!("{severity}|{target}|{}", words.format(&format!("MAT_Check_{code}"), &args))
    });
    format!("{} {}", &line[..start], findings.collect::<Vec<_>>().join(" ; "))
}

/// As `Dump` of the generator.
fn dump(world: &World) -> Vec<Loaded> {
    world.read(|project, bank| {
        let vanilla = project.parts.get::<VanillaMaterials>().unwrap();
        let mut binders = Vec::new();
        for binder in bank.binders() {
            let files = binder.files().iter().map(|file| {
                let Some(material) = file.material() else { return format!("{} -", file.key) };
                let findings = check_file(project, binder, file).unwrap().into_iter();
                let findings = findings.map(|found| format!("{:?}|{}|{}", found.severity, found.target, found.text));
                let state = match vanilla.status(binder, file) {
                    VanillaStatus::Unchanged => "Same".to_owned(),
                    other => format!("{other:?}"),
                };
                let saved = if file.is_modified() { "unsaved" } else { "saved" };
                let hash = hash(signature(material).bytes().map(u16::from));
                let kinds = MaterialKinds::of(&file.key, material).0;
                format!("{} {hash} {state} {saved} {kinds} {}", file.key, findings.collect::<Vec<_>>().join(" ; "))
            });
            binders.push(Loaded {
                name: binder.name.clone(),
                path: binder.path.as_str().to_owned(),
                source: binder.source.name().to_owned(),
                files: files.collect(),
            });
        }
        binders
    })
}

fn missing(world: &World) -> Vec<Missing> {
    world.read(|project, bank| {
        let templates = project.parts.get::<Templates>().unwrap();
        let files = bank.binders().iter().flat_map(|binder| binder.files());
        let missing = files.filter_map(|file| {
            let mut missing: Vec<_> = templates
                .missing(file.material()?)
                .iter()
                .map(|entry| {
                    let list = match entry.list {
                        EntryList::Params => "P",
                        EntryList::Samplers => "S",
                        EntryList::Textures => "T",
                    };
                    format!("{list}|{}", entry.entry.as_ref().name())
                })
                .collect();
            missing.sort_by_key(|name| name.encode_utf16().collect::<Vec<_>>());
            (!missing.is_empty()).then(|| Missing { key: file.key.to_string(), missing })
        });
        missing.collect()
    })
}

fn scan(world: &World, case: &Scans) {
    world.get("material/usage/scan", json!(null));
    world.get("material/textures/scan", json!(null));
    let of = |use_: &Json| {
        let text = |name: &str| use_[name].as_str().unwrap().to_owned();
        [text("container"), text("containerName"), text("kind"), text("flver")]
    };
    let sorted = |uses: &Json, of: &dyn Fn(&Json) -> [String; 4]| {
        uses.as_array().unwrap().iter().map(of).collect::<BTreeSet<_>>()
    };
    for (name, uses) in &case.usage {
        let ours = world.get("material/usage/of", json!({ "name": name }));
        let theirs = |use_: &Json| {
            let text = |name: &str| use_[name].as_str().unwrap().to_owned();
            [text("Container"), text("ContainerName"), text("Kind"), text("Flver")]
        };
        assert_eq!(sorted(&ours, &of), sorted(uses, &theirs), "{name}");
        assert_eq!(ours.as_array().unwrap().len(), uses.as_array().unwrap().len(), "{name}");
    }
    for (model, materials) in &case.models {
        let ours = world.get("material/usage/model", json!({ "name": model }));
        assert_eq!(ours["kind"], materials["Kind"], "{model}");
        assert_eq!(ours["materials"], materials["Materials"], "{model}");
    }
    let state = world.get("material/usage", json!(null));
    assert_eq!((state["flvers"].as_u64(), &state["isStale"]), (Some(case.flver_count as u64), &json!(false)));

    for (texture, containers) in &case.textures {
        let ours = world.get("material/textures/find", json!({ "name": texture }));
        let ours: BTreeSet<_> = ours["containers"].as_array().unwrap().iter().filter_map(Json::as_str).collect();
        assert_eq!(ours, containers.iter().map(String::as_str).collect(), "{texture}");
    }
    let all = world.get("material/textures/search", json!({ "text": "", "start": 0, "count": 99 }));
    assert_eq!(all["total"].as_u64(), Some(case.textures.len() as u64), "{all}");
}

fn replay(world: &World, step: &Step) {
    let of = |list: &str| json!({ "view": 0, "file": world.file(&step.file), "list": list });
    let with = |mut args: Json, more: Json| {
        let Json::Object(more) = more else { unreachable!() };
        args.as_object_mut().unwrap().extend(more);
        args
    };
    let in_view = || json!({ "view": 0, "file": world.file(&step.file) });
    match step.r#do.as_str() {
        "undo" => assert!(!world.undo().is_null()),
        "redo" => assert!(!world.redo().is_null()),
        // The editor doesn't let anyone type a key, in C# neither
        "set" if step.path.ends_with(".Key") => {
            let refused =
                world.set(world.file(&step.file), json!({ "kind": "Set", "path": step.path, "text": ["12"] }));
            assert!(refused.is_err());
            let file = world.file(&step.file);
            let change = Change::Set(step.path.parse().unwrap(), FieldValue::Key(step.text.parse().unwrap()));
            let action = EditMaterials::of("key", file, vec![change]).unwrap();
            world.edit(|project| project.execute(history(0), Box::new(action))).unwrap();
        }
        "set" => {
            let is_text = ["Path", "Name", "Description"].iter().any(|name| step.path.ends_with(name));
            let parts: Vec<_> = if is_text { vec![step.text.as_str()] } else { step.text.split(", ").collect() };
            let edit = json!({ "kind": "Set", "path": step.path, "text": parts });
            assert!(!world.set(world.file(&step.file), edit).unwrap().is_null(), "{step:?}");
        }
        "insert" => {
            let edit = json!({ "kind": "Insert", "path": step.list, "index": step.index });
            assert!(!world.set(world.file(&step.file), edit).unwrap().is_null());
        }
        "remove" => {
            let edit = json!({ "kind": "Remove", "path": step.list, "index": step.index });
            assert!(!world.set(world.file(&step.file), edit).unwrap().is_null());
        }
        "paste-entry" => {
            let more = json!({ "index": step.index, "over": step.over, "text": step.text });
            world.run("material/entry/paste", with(of(&step.list), more));
        }
        "revert" => world.run("material/file/revert", in_view()),
        "add-missing" => world.run("material/entries/add-missing", in_view()),
        "duplicate" => world.run("material/file/duplicate", with(in_view(), json!({ "name": step.name }))),
        "rename" => world.run("material/file/rename", with(in_view(), json!({ "name": step.name }))),
        "delete" => world.run("material/file/delete", in_view()),
        "paste-file" => world.run("material/file/paste", with(in_view(), json!({ "text": step.text }))),
        other => panic!("{other}"),
    }
}

fn check(name: &str) {
    let (case, world) = open(name);
    assert_eq!(dump(&world), case.loaded);
    assert_eq!(missing(&world), case.missing);
    assert_eq!(world.save(), SaveReport::default(), "nothing is unsaved");
    scan(&world, &case.scans);

    let mut before = vec![dump(&world)];
    for step in &case.steps {
        replay(&world, step);
        before.push(dump(&world));
    }
    assert_eq!(dump(&world), case.edited);
    assert_eq!(world.unsaved(), case.unsaved);
    let steps = world.read(|project, _| project.steps(history(0)).undo.len());
    let count = |of: &str| case.steps.iter().filter(|step| step.r#do == of).count();
    assert_eq!(steps, case.steps.len() - count("undo") * 2, "each edit is one step");

    // All of it back and forth, before it is saved
    let edited = dump(&world);
    (0..steps).for_each(|_| assert!(!world.undo().is_null()));
    assert_eq!(dump(&world), before[0]);
    assert!(world.unsaved().is_empty());
    (0..steps).for_each(|_| assert!(!world.redo().is_null()));
    assert_eq!(dump(&world), edited);

    let on_disk = world.files();
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(world.unsaved(), case.unsaved_after);
    let written: BTreeMap<_, _> = world
        .files()
        .into_iter()
        .filter(|(path, data)| on_disk.get(path) != Some(data) && !path.ends_with(".prev"))
        .collect();
    assert_eq!(written.keys().collect::<Vec<_>>(), case.saved.keys().collect::<Vec<_>>());
    for (path, data) in &case.saved {
        let (ours, theirs) = (content(&written[path]), content(&from_base64(data)));
        assert_eq!(ours.0, theirs.0, "{path}");
        assert!(ours.1 == theirs.1, "{path}: {} and {} bytes", ours.1.len(), theirs.1.len());
    }

    // And read again
    let saved = as_written(&world);
    world.load().unwrap();
    assert_eq!(as_written(&world), saved);
    let states = |binders: Vec<Loaded>| {
        let files = binders.into_iter().flat_map(|binder| binder.files);
        files.map(|file| file.contains(" Modified ") as u32).collect::<Vec<_>>()
    };
    assert_eq!(states(dump(&world)), states(edited));
}

/// The files as their format can hold them: that of a texture that isn't extended has no path.
fn as_written(world: &World) -> Vec<String> {
    world.read(|_, bank| {
        let files = bank.binders().iter().flat_map(|binder| binder.files());
        let text = |material: &Arc<Material>| signature(&common::read(&material.write().unwrap()));
        files.map(|file| format!("{} {}", file.key, file.material().map(text).unwrap_or_default())).collect()
    })
}

#[test]
fn demons_souls() {
    check("des");
}

#[test]
fn dark_souls() {
    check("ds1");
}

#[test]
fn dark_souls_3() {
    check("ds3");
}

#[test]
fn sekiro() {
    check("sdt");
}

#[test]
fn elden_ring() {
    check("er");
}

#[test]
fn armored_core() {
    check("ac6");
}

/// The fixtures have what they are for.
#[test]
fn every_edit_is_in_a_fixture() {
    let mut steps = BTreeSet::new();
    for name in ["des", "er"] {
        let case: Case = fixture(&format!("project_{name}.json"));
        steps.extend(case.steps.into_iter().map(|step| step.r#do));
    }
    let all = ["add-missing", "delete", "duplicate", "insert", "paste-entry", "paste-file", "redo", "remove", "rename"];
    assert_eq!(steps.iter().map(String::as_str).collect::<Vec<_>>(), [&all[..], &["revert", "set", "undo"]].concat());
    assert_eq!(short_name("a/b.c"), "b");
}
