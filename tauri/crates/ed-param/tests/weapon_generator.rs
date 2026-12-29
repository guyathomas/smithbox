//! `tests/fixtures/weapon_generator.json.gz` is made by `parity-app/Generators/ParamWeaponGenerator.cs`: what C# learns from
//! made-up weapons in five games, the rows it makes, and its settings files. The rest is a small project of Elden Ring.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::bank::{ParamBanks, ParamEditor};
use ed_param::weapon_generator::learn::{learn, match_fields};
use ed_param::weapon_generator::rules::{apply_rules, format_name};
use ed_param::weapon_generator::store::Settings as Generator;
use ed_param::weapon_generator::Plan;
use ed_text::text_core::{TextBanks, TextEditor};
use flate2::read::GzDecoder;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::*;
use sb_io::SoulsFile;
use sb_params::{FormatFlags1, FormatFlags2, Param, ParamDef, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_scripts::fmg::{Entry, Fmg, FmgVersion};
use sb_settings::json::NEWLINE;
use sb_settings::{Assets, Localization, Settings};
use serde::Deserialize;
use serde_json::{json, Value as Json};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    games: Vec<Game>,
    files: Vec<File>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Game {
    game: String,
    rows: Vec<Item>,
    titles: BTreeMap<i32, String>,
    learned: Vec<Learned>,
    made: Vec<Made>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Item {
    id: i32,
    name: String,
    fields: BTreeMap<String, f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Learned {
    name: String,
    has_titles: bool,
    before: String,
    after: String,
    bases: usize,
    ignored: Vec<i32>,
    stats: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Made {
    store: String,
    selected: Vec<usize>,
    bases: usize,
    ignored: usize,
    rows: Vec<MadeRow>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MadeRow {
    source: usize,
    infusion: usize,
    id: i32,
    exists: bool,
    name: String,
    /// As texts, since a number may be infinite.
    changed: BTreeMap<String, String>,
    errors: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct File {
    name: String,
    text: String,
    written: String,
}

fn fixture() -> Fixture {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/weapon_generator.json.gz");
    serde_json::from_reader(GzDecoder::new(fs::File::open(path).unwrap())).unwrap()
}

fn words() -> Arc<Localization> {
    let shared = Shared::default();
    sb_settings::load_from(&shared, &std::env::temp_dir().join("param-weapon-generator-none"));
    shared.get::<Localization>()
}

/// Weapons with these rows: ID, name, and what isn't 0.
fn weapons<'a>(game: &str, version: u64, rows: impl Iterator<Item = (i32, &'a str, Vec<(&'a str, f64)>)>) -> Param {
    let xml = fs::read(Assets::path("PARAM").join(format!("{game}/Defs/EquipParamWeapon.xml"))).unwrap();
    let def = Arc::new(ParamDef::from_xml(&xml, true).unwrap());
    let mut param = Param::from_paramdef(def, false, version).unwrap();
    for (index, (id, name, values)) in rows.enumerate() {
        param.add_row(param.new_row(id, Some(name).filter(|name| !name.is_empty()).map(str::to_owned))).unwrap();
        // C# begins with zeroes
        let size = param.row_size().unwrap() as usize;
        param.set_row_data(index, &vec![0; size]).unwrap();
        for (field, value) in values {
            let column = *param.column(field).unwrap_or_else(|| panic!("{field}"));
            let value = Value::F64(value).convert(column.display_type(), true).unwrap();
            param.set_value(index, &column, &value).unwrap();
        }
    }
    param
}

impl Game {
    fn param<'a>(&'a self) -> Param {
        let row = |item: &'a Item| {
            let fields = item.fields.iter().map(|(name, value)| (name.as_str(), *value));
            (item.id, item.name.as_str(), fields.collect())
        };
        weapons(&self.game, 0, self.rows.iter().map(row))
    }
}

#[test]
fn bindings() {
    assert_bindings("ed-param/weapon_generator", ed_param::weapon_generator::register);
}

#[test]
fn learns_as_csharp_does() {
    for game in fixture().games {
        let param = game.param();
        for case in &game.learned {
            let name = format!("{} {}", game.game, case.name);
            let mut settings = Generator::from_json(&case.before).unwrap();
            let title = |id: i32| game.titles.get(&id).cloned();
            let learned = learn(&param, &settings, case.has_titles.then_some(&title));
            assert_eq!((learned.bases, &learned.ignored), (case.bases, &case.ignored), "{name}");
            settings.id_block = learned.id_block;
            settings.infusions = learned.infusions;
            let written = settings.to_json().unwrap();
            for (at, (own, other)) in written.lines().zip(case.after.lines()).enumerate() {
                assert_eq!(own, other, "{name}, line {at}");
            }
            assert_eq!(written, case.after.replace('\n', NEWLINE), "{name}");
            let stats = match_fields(&param, &settings.stat_fields);
            let stat = |(column, family): &(&sb_params::Column, usize)| {
                format!("{} {family}", param.field(column).unwrap().internal_name)
            };
            assert_eq!(stats.iter().map(stat).collect::<Vec<_>>(), case.stats, "{name}");
        }
    }
}

#[test]
fn makes_the_rows_of_csharp() {
    let words = words();
    for game in fixture().games {
        let param = game.param();
        for case in &game.made {
            let settings = Generator::from_json(&case.store).unwrap();
            let plan = Plan::new(&param, &settings, case.selected.clone());
            assert_eq!((plan.bases, plan.ignored), (case.bases, case.ignored), "{}", game.game);
            assert_eq!(plan.rows.len(), case.rows.len(), "{}", game.game);
            for (row, expected) in plan.rows.iter().zip(&case.rows) {
                let source = param.copy_row(row.source).unwrap();
                let mut data = source.data.clone();
                let failures = apply_rules(&param, &mut data, &source.data, row.infusion);
                let value = |data: &[u8], column: &sb_params::Column| column.read(data, false).unwrap();
                let changed =
                    param.columns().iter().filter(|column| value(&data, column) != value(&source.data, column));
                let made = MadeRow {
                    source: row.source,
                    infusion: settings.infusions.iter().position(|one| std::ptr::eq(one, row.infusion)).unwrap(),
                    id: row.id,
                    exists: row.is_taken,
                    name: format_name(
                        &row.infusion.row_name,
                        source.name.as_deref().unwrap_or_default(),
                        &row.infusion.name,
                    ),
                    changed: changed
                        .map(|column| {
                            (param.field(column).unwrap().internal_name.clone(), value(&data, column).to_string())
                        })
                        .collect(),
                    errors: failures
                        .iter()
                        .map(|failure| format!("{}: {}", failure.field, failure.reason.text(&words)))
                        .collect(),
                };
                assert_eq!(&made, expected, "{}", game.game);
            }
        }
    }
}

#[test]
fn settings_as_csharp_writes_them() {
    for file in fixture().files {
        let expected = file.written.replace('\n', NEWLINE);
        assert_eq!(Generator::from_json(&file.text).unwrap().to_json().unwrap(), expected, "{}", file.name);
    }
    // What a newer version knows stays
    let text = r#"{ "New": [1], "Infusions": [ { "Other": { "a": null }, "Rules": [ { "More": 2, "Groups": [ { "Last": "x" } ] } ] } ] }"#;
    let written: Json = serde_json::from_str(&Generator::from_json(text).unwrap().to_json().unwrap()).unwrap();
    assert_eq!(written["New"], json!([1]));
    let infusion = &written["Infusions"][0];
    assert_eq!(infusion["Other"], json!({ "a": null }));
    assert_eq!((&infusion["Rules"][0]["More"], &infusion["Rules"][0]["Groups"][0]["Last"]), (&json!(2), &json!("x")));
}

const FILE: &str = "project/.smithbox/Workflow/Weapon Generator/Weapon Generator.json";

const NAMES: i32 = 11;
const DLC_NAMES: i32 = 310;
const SUMMARIES: i32 = 21;
const DESCRIPTIONS: i32 = 25;

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    /// Three weapons, two of them with a heavy one.
    fn new() -> Self {
        Self::with_texts(true)
    }

    fn with_texts(has_texts: bool) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-weapon-generator-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        let row = |id, name, reinforce: f64, strength: f64| {
            (id, name, vec![("reinforceTypeId", reinforce), ("correctStrength", strength), ("materialSetId", 1.0)])
        };
        let rows = [
            row(1_000_000, "Dagger", 0.0, 10.0),
            row(1_000_100, "Heavy Dagger", 100.0, 20.0),
            row(2_000_000, "Sword", 0.0, 30.0),
            row(2_000_100, "Heavy Sword", 100.0, 60.0),
            row(3_000_000, "Axe", 0.0, 50.0),
            row(4_000_000, "", 0.0, 50.0),
        ];
        let mut param = weapons("ER", 11_601_000, rows.into_iter());
        param.format_2d =
            FormatFlags1(FormatFlags1::FLAG01.0 | FormatFlags1::LONG_DATA_OFFSET.0 | FormatFlags1::OFFSET_PARAM_TYPE.0);
        param.format_2e =
            FormatFlags2(FormatFlags2::UNICODE_ROW_NAMES.0 | FormatFlags2::FLAG02.0 | FormatFlags2::FLAG04.0);
        param.paramdef_format_version = 203;
        let file =
            BinderFile::new(FileFlags::FLAG1, 0, Some("EquipParamWeapon.param".into()), param.to_bytes().unwrap());
        let binder = Bnd4 { files: vec![file], version: "11601000".to_owned(), ..Bnd4::default() };
        let texts: [(i32, &[(i32, &str)]); 4] = [
            (NAMES, &[(1_000_000, "Knife"), (1_000_100, "Heavy Knife"), (3_000_000, " "), (3_000_100, "Old")]),
            (DLC_NAMES, &[(3_000_000, "Hatchet")]),
            (SUMMARIES, &[(1_000_000, "Short"), (1_000_300, "Mine")]),
            (DESCRIPTIONS, &[(1_000_000, "Long"), (2_000_000, "No title")]),
        ];
        let fmgs = texts.iter().map(|(id, entries)| {
            let mut fmg = Fmg::new(FmgVersion::DarkSouls3);
            fmg.entries = entries.iter().map(|(id, text)| Entry { id: *id, text: Some((*text).into()) }).collect();
            BinderFile::new(FileFlags::FLAG1, *id, Some(format!("{id}.fmg")), fmg.to_bytes().unwrap())
        });
        let item = Bnd4 { files: fmgs.collect(), ..Bnd4::default() };
        let write = |path: &str, data: &[u8]| {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        };
        write("game/regulation.bin", &binder.to_bytes().unwrap());
        write("game/msg/engus/item_dlc02.msgbnd.dcx", &item.to_bytes().unwrap());
        fs::create_dir_all(folder.join("project")).unwrap();

        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_text::register(&mut registry);
        ed_param::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let id = Self::open(&host, &folder, has_texts);
        Self { host, id, folder }
    }

    fn open(host: &Arc<Host>, folder: &Path, has_texts: bool) -> ProjectId {
        let descriptor = Descriptor {
            project_guid: "test".to_owned(),
            project_type: ProjectType::ER,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_param_editor: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        if has_texts {
            TextEditor.load(&TaskContext::detached(host, Some(id))).unwrap();
        }
        ParamEditor.load(&TaskContext::detached(host, Some(id))).unwrap();
        id
    }

    fn call(&self, name: &str, args: Json) -> std::result::Result<Json, String> {
        let name = format!("param/{name}");
        let answer = self.host.call(Call { name, project: Some(self.id), args }).map_err(|error| error.message)?;
        Ok(serde_json::from_str(&answer.into_json().unwrap()).unwrap())
    }

    /// Waits for the end of a task of the tool. Those that fail give their message.
    fn task(&self, name: &str, args: Json) -> std::result::Result<Json, String> {
        let task = self.call(&format!("weapon-generator/{name}"), args).unwrap();
        loop {
            let call = Call { name: "task/result".into(), project: Some(self.id), args: json!({ "task": task }) };
            let answer = self.host.call(call).unwrap().into_json().unwrap();
            let mut result: Json = serde_json::from_str(&answer).unwrap();
            match result["kind"].as_str().unwrap() {
                "Pending" => std::thread::yield_now(),
                "Done" => return Ok(result["result"].take()),
                _ => return Err(result.to_string()),
            }
        }
    }

    fn change(&self, change: Json) {
        self.task("change", json!({ "change": change })).unwrap();
    }

    fn panel(&self) -> Json {
        self.call("weapon-generator/panel", json!({ "view": 0 })).unwrap()
    }

    fn select(&self, ids: &[i32]) {
        let read = |project: &Project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get("EquipParamWeapon").unwrap();
            let uid = |id: &i32| doc.row_uid(doc.rows_with_id(*id).next().unwrap());
            Ok((doc.id, ids.iter().map(uid).collect::<Vec<_>>()))
        };
        let (doc, rows) = self.host.read_project(self.id, read).unwrap();
        self.call("view/select-param", json!({ "view": 0, "param": doc })).unwrap();
        let args = json!({ "view": 0, "rows": rows, "mode": "Replace", "active": rows.first() });
        self.call("view/select-rows", args).unwrap();
    }

    fn generate(&self) -> std::result::Result<Json, String> {
        self.call("weapon-generator/generate", json!({ "view": 0 }))
    }

    /// ID, name and `correctStrength` of all rows.
    fn rows(&self) -> Vec<(i32, String, String)> {
        let read = |project: &Project| {
            let param = project.parts.get::<ParamBanks>()?.primary.get("EquipParamWeapon").unwrap().param();
            let strength = param.column("correctStrength").unwrap();
            let row = |(index, row): (usize, &sb_params::Row)| {
                (row.id, row.name.clone().unwrap_or_default(), param.value(index, strength).unwrap().to_string())
            };
            Ok(param.rows().iter().enumerate().map(row).collect())
        };
        self.host.read_project(self.id, read).unwrap()
    }

    fn texts(&self, fmg: i32) -> Vec<(i32, String)> {
        let read = |project: &Project| {
            let banks = project.parts.get::<TextBanks>()?;
            let fmg = banks.primary.docs().find(|doc| doc.fmg_id == fmg).unwrap();
            Ok(fmg.entries().iter().map(|entry| (entry.id, entry.text.clone().unwrap_or_default())).collect())
        };
        self.host.read_project(self.id, read).unwrap()
    }

    fn undo(&self) {
        let args = json!({ "editor": "param", "view": 0 });
        let call = Call { name: "edit/undo".into(), project: Some(self.id), args };
        self.host.call(call).unwrap();
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn texts(of: &[(i32, &str)]) -> Vec<(i32, String)> {
    of.iter().map(|(id, text)| (*id, (*text).to_owned())).collect()
}

#[test]
fn rows_and_texts_in_one_step() {
    let world = World::new();
    assert_eq!(world.panel()["isLoaded"], false);
    world.task("load", Json::Null).unwrap();
    let learned = world.task("learn", Json::Null).unwrap();
    assert_eq!((&learned["infusions"], &learned["bases"]), (&json!(1), &json!(2)));
    let panel = world.panel();
    assert_eq!((&panel["hasParam"], &panel["hasTexts"], &panel["plan"]), (&json!(true), &json!(true), &Json::Null));
    assert_eq!(panel["infusions"][0]["name"], "Heavy");
    assert!(world.folder.join(FILE).exists());

    let infusion = panel["infusions"][0]["id"].clone();
    world.change(json!({ "kind": "Infusion", "infusion": infusion, "offset": " 300 ", "name": "Light" }));
    world.change(json!({ "kind": "AddRule", "infusion": infusion }));
    let rules = world.panel()["infusions"][0]["rules"].as_array().unwrap().clone();
    let rule = &rules.last().unwrap()["id"];
    world.change(json!({ "kind": "Rule", "rule": rule, "field": "nothing" }));
    assert_eq!(
        world.panel()["infusions"][0]["rules"].as_array().unwrap().last().unwrap()["unknown"],
        json!(["nothing"])
    );

    let before = world.rows();
    world.select(&[1_000_000, 2_000_000, 3_000_000, 2_000_100]);
    assert_eq!(world.panel()["plan"], json!({ "create": 3, "existing": 0, "bases": 3, "ignored": 1 }));
    let made = world.generate().unwrap();
    let failure = json!({ "infusion": "Light", "field": "nothing", "reason": "unknown field", "rows": 3 });
    assert_eq!(
        made,
        json!({ "added": 3, "overwritten": 0, "bases": 3, "failures": [failure],
            // Two titles and a description. There was a summary
            "texts": { "hasTitles": true, "added": 3, "changed": 0 } })
    );
    let rows = world.rows();
    assert_eq!(
        rows.iter().map(|row| row.0).collect::<Vec<_>>(),
        [1_000_000, 1_000_100, 1_000_300, 2_000_000, 2_000_100, 2_000_300, 3_000_000, 3_000_300, 4_000_000]
    );
    assert_eq!(rows[2].1, "Light Dagger");
    let names = [(1_000_000, "Knife"), (1_000_100, "Heavy Knife"), (1_000_300, "Light Knife")];
    assert_eq!(world.texts(NAMES), texts(&[&names[..], &[(3_000_000, " "), (3_000_100, "Old")]].concat()));
    assert_eq!(world.texts(DLC_NAMES), texts(&[(3_000_000, "Hatchet"), (3_000_300, "Light Hatchet")]));
    assert_eq!(world.texts(SUMMARIES), texts(&[(1_000_000, "Short"), (1_000_300, "Mine")]));
    let long = [(1_000_000, "Long"), (1_000_300, "Long"), (2_000_000, "No title")];
    assert_eq!(world.texts(DESCRIPTIONS), texts(&long));
    // The new rows are selected, and they aren't weapons
    assert_eq!(world.panel()["plan"], json!({ "create": 0, "existing": 0, "bases": 0, "ignored": 3 }));

    world.undo();
    assert_eq!(world.rows(), before);
    assert_eq!(world.texts(DESCRIPTIONS), texts(&[long[0], long[2]]));
    assert_eq!(world.panel()["plan"]["bases"], 3);
}

#[test]
fn rows_and_texts_that_are_there() {
    let world = World::new();
    world.task("load", Json::Null).unwrap();
    world.select(&[1_000_000, 4_000_000]);
    assert_eq!(world.generate().unwrap_err(), "Nothing to generate.");
    world.change(json!({ "kind": "AddInfusion" }));
    let panel = world.panel();
    let infusion = &panel["infusions"][0];
    assert_eq!((&infusion["offset"], &infusion["name"]), (&json!(100), &json!("New Infusion")));
    assert_eq!(panel["plan"], json!({ "create": 1, "existing": 1, "bases": 2, "ignored": 0 }));
    let before = world.rows();
    let only_new = world.generate().unwrap();
    assert_eq!((&only_new["added"], &only_new["overwritten"]), (&json!(1), &json!(0)));
    // A row without a name gives one without
    assert_eq!(world.rows().last().unwrap(), &(4_000_100, String::new(), "50".to_owned()));
    world.undo();
    assert_eq!(world.rows(), before);

    world.change(json!({ "kind": "Options", "existing": "Overwrite", "overwriteTexts": true, "otherTexts": false }));
    let made = world.generate().unwrap();
    assert_eq!((&made["added"], &made["overwritten"]), (&json!(1), &json!(1)));
    assert_eq!(made["texts"], json!({ "hasTitles": true, "added": 0, "changed": 1 }));
    assert_eq!(world.rows()[1], (1_000_100, "New Infusion Dagger".to_owned(), "10".to_owned()));
    assert_eq!(world.texts(NAMES)[1].1, "New Infusion Knife");
    world.undo();
    assert_eq!(world.rows(), before);
    assert_eq!(world.texts(NAMES)[1].1, "Heavy Knife");

    world.change(json!({ "kind": "Options", "texts": false, "param": "Nothing" }));
    let panel = world.panel();
    assert_eq!((&panel["hasParam"], &panel["hasTexts"], &panel["plan"]), (&json!(false), &json!(false), &Json::Null));
    assert_eq!(world.generate().unwrap_err(), "The project has no Nothing param.");
    assert!(world.task("learn", Json::Null).unwrap_err().contains("The project has no Nothing param."));
}

#[test]
fn rows_without_the_text_editor() {
    let world = World::with_texts(false);
    world.task("load", Json::Null).unwrap();
    world.change(json!({ "kind": "AddInfusion" }));
    world.select(&[2_000_000, 3_000_000]);
    assert_eq!(world.panel()["hasTexts"], false);
    world.change(json!({ "kind": "Options", "existing": "Overwrite" }));
    let made = world.generate().unwrap();
    assert_eq!((&made["added"], &made["overwritten"]), (&json!(1), &json!(1)));
    assert_eq!(made["texts"], json!({ "hasTitles": false, "added": 0, "changed": 0 }));
}

#[test]
fn changes_of_the_settings() {
    let world = World::new();
    world.task("load", Json::Null).unwrap();
    for _ in 0..3 {
        world.change(json!({ "kind": "AddInfusion" }));
    }
    let list = |panel: &Json, key: &str| -> Vec<Json> {
        panel["infusions"].as_array().unwrap().iter().map(|infusion| infusion[key].clone()).collect()
    };
    let ids = list(&world.panel(), "id");
    assert_eq!(list(&world.panel(), "offset"), [100, 200, 300]);
    world.change(json!({ "kind": "MoveInfusion", "infusion": ids[2], "up": true }));
    world.change(json!({ "kind": "MoveInfusion", "infusion": ids[0], "up": true }));
    world.change(json!({ "kind": "RemoveInfusion", "infusion": ids[1] }));
    assert_eq!(list(&world.panel(), "id"), [ids[0].clone(), ids[2].clone()]);

    world.change(json!({ "kind": "AddRule", "infusion": ids[0] }));
    let rule = |panel: Json| panel["infusions"][0]["rules"][0].clone();
    let id = rule(world.panel())["id"].clone();
    let new = json!({ "kind": "Rule", "rule": id, "field": "weight", "op": "ScaleFrom", "value": "2", "sources": "weight + x",
        "groupField": "wepType", "round": true });
    world.change(new);
    world.change(json!({ "kind": "AddGroup", "rule": id }));
    let group = rule(world.panel())["groups"][0]["id"].clone();
    world.change(json!({ "kind": "Group", "group": group, "key": "1" }));
    assert_eq!(
        rule(world.panel()),
        json!({ "id": id, "enabled": true, "field": "weight", "op": "ScaleFrom", "value": "2", "sources": "weight + x",
            "groupField": "wepType", "groups": [{ "id": group, "key": "1", "value": "2" }], "round": true, "fit": null,
            "unknown": ["x"] })
    );
    world.change(json!({ "kind": "RemoveGroup", "group": group }));
    world.change(json!({ "kind": "RemoveRule", "rule": id }));
    let gone = world.task("change", json!({ "change": { "kind": "RemoveRule", "rule": id } })).unwrap_err();
    assert!(gone.contains("That isn't there any more."), "{gone}");
    let refused = json!({ "change": { "kind": "Infusion", "infusion": ids[0], "offset": "1.5", "name": "No" } });
    assert!(world.task("change", refused).is_err());
    assert_eq!(world.panel()["infusions"][0]["name"], "New Infusion");
    world.change(json!({ "kind": "Options", "idBlock": "0" }));
    assert_eq!(world.panel()["idBlock"], 1);

    // Another program writes something that can't be read
    fs::write(world.folder.join(FILE), r#"{ "IdBlock": "many", "ParamName": "Magic" }"#).unwrap();
    let error = world.task("change", json!({ "change": { "kind": "ClearInfusions" } })).unwrap_err();
    assert!(error.contains("Another program changed the settings."), "{error}");
    let panel = world.panel();
    assert_eq!((&panel["param"], &panel["idBlock"]), (&json!("Magic"), &json!(10000)));
    assert!(panel["problem"].as_str().unwrap().contains(".bak"));
    world.change(json!({ "kind": "AddInfusion" }));
    assert_eq!(world.panel()["problem"], Json::Null);
    let kept = fs::read_to_string(world.folder.join(FILE).with_file_name("Weapon Generator.json.bak")).unwrap();
    assert!(kept.contains("many"));

    let fields = world.call("weapon-generator/fields", json!({ "param": "EquipParamWeapon" })).unwrap();
    let field = |name: &str| fields.as_array().unwrap().iter().find(|field| field["value"] == name).cloned();
    assert!(field("weight").unwrap()["label"].as_str().unwrap().starts_with("weight"));
    assert_eq!(world.call("weapon-generator/params", Json::Null).unwrap(), json!(["EquipParamWeapon"]));
}
