//! What the values of params lead to, with made-up projects, and the curves against `ParamUtils`
//! (`parity-app/Generators/ParamReferences.cs`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::assets::ParamMeta;
use ed_param::bank::{ParamBanks, ParamEditor};
use ed_param::references::{calc_correct, soul_cost, Curve};
use ed_param::search_engine::{RowRef, RowSearch};
use ed_text::text_core::{TextBanks, TextEditor};
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::services::used_by::{Subject, UsedBy};
use sb_contract::services::Platform;
use sb_contract::*;
use sb_core::app_host::testing::{PlatformAnswer, ScriptedPlatform};
use sb_core::reference_helpers::{self, Link, ParamLink, ProjectEnums};
use sb_io::SoulsFile;
use sb_params::{FormatFlags1, FormatFlags2, Param, ParamDef};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_scripts::fmg::{Entry, Fmg, FmgVersion};
use sb_settings::{Assets, ParamEditorSettings, Settings};
use serde::Deserialize;
use serde_json::{json, Value as Json};

const VERSION: u64 = 11_601_000;

/// What differs from the values that the paramdef gives.
type RowOf<'a> = (i32, &'a str, &'a [(&'a str, &'a str)]);

/// The name of the param, that of its paramdef, and its rows.
type ParamOf<'a> = (&'a str, &'a str, &'a [RowOf<'a>]);

/// The ID of an FMG and its entries.
type TextsOf<'a> = (i32, &'a [(i32, Option<&'a str>)]);

fn definition(game: &str, file: &str) -> Arc<ParamDef> {
    let xml = fs::read(Assets::path("PARAM").join(format!("{game}/Defs/{file}.xml"))).unwrap();
    Arc::new(ParamDef::from_xml(&xml, true).unwrap())
}

fn param(game: &str, file: &str, version: u64, rows: &[RowOf]) -> Param {
    let mut param = Param::from_paramdef(definition(game, file), false, version).unwrap();
    param.format_2d =
        FormatFlags1(FormatFlags1::FLAG01.0 | FormatFlags1::LONG_DATA_OFFSET.0 | FormatFlags1::OFFSET_PARAM_TYPE.0);
    param.format_2e = FormatFlags2(FormatFlags2::UNICODE_ROW_NAMES.0 | FormatFlags2::FLAG02.0 | FormatFlags2::FLAG04.0);
    param.paramdef_format_version = 203;
    for (index, (id, name, values)) in rows.iter().enumerate() {
        param.add_row(param.new_row(*id, Some((*name).to_owned()))).unwrap();
        for (field, text) in *values {
            let column = *param.column(field).unwrap_or_else(|| panic!("{field}"));
            param.set_value(index, &column, &column.parse_value(text).unwrap()).unwrap();
        }
    }
    param
}

fn fmg(version: FmgVersion, entries: &[(i32, Option<&str>)]) -> Vec<u8> {
    let mut fmg = Fmg::new(version);
    let entry = |(id, text): &(i32, Option<&str>)| Entry { id: *id, text: text.map(str::to_owned) };
    fmg.entries = entries.iter().map(entry).collect();
    fmg.to_bytes().unwrap()
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    platform: Arc<ScriptedPlatform>,
    /// By the name of the param.
    rows: BTreeMap<String, Vec<u32>>,
}

impl World {
    fn new(game: ProjectType, params: &[ParamOf], files: &[(&str, &[u8])]) -> Self {
        Self::with_texts(game, params, files, &[])
    }

    /// With FMGs of the item file, by their IDs.
    fn with_texts(game: ProjectType, params: &[ParamOf], files: &[(&str, &[u8])], texts: &[TextsOf]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-references-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        let path = match game {
            ProjectType::DS2S => "game/enc_regulation.bnd.dcx",
            ProjectType::SDT => "game/param/gameparam/gameparam.parambnd.dcx",
            _ => "game/regulation.bin",
        };
        let binder = params.iter().enumerate().map(|(index, (name, file, rows))| {
            let data = param(game.folder(), file, VERSION, rows).to_bytes().unwrap();
            BinderFile::new(FileFlags::FLAG1, index as i32, Some(format!("{name}.param")), data)
        });
        let binder = Bnd4 { files: binder.collect(), version: VERSION.to_string(), ..Bnd4::default() };
        let write = |path: &str, data: &[u8]| {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        };
        write(path, &binder.to_bytes().unwrap());
        for (path, data) in files {
            write(path, data);
        }
        let fmgs = texts.iter().map(|(id, entries)| {
            BinderFile::new(FileFlags::FLAG1, *id, Some(format!("{id}.fmg")), fmg(FmgVersion::DarkSouls3, entries))
        });
        let item = Bnd4 { files: fmgs.collect(), ..Bnd4::default() };
        write("game/msg/engus/item_dlc02.msgbnd.dcx", &item.to_bytes().unwrap());
        fs::create_dir_all(folder.join("project")).unwrap();

        let platform = Arc::new(ScriptedPlatform::default());
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_text::register(&mut registry);
        ed_param::register(&mut registry);
        registry.service::<dyn Platform>(platform.clone());
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let has_meta = files.iter().any(|(path, _)| path.contains("/Param Meta/"));
        host.shared.update::<Settings, _>(|all| all.param_editor.Param_Editor_Enable_Param_Meta_Override = has_meta);
        let descriptor = Descriptor {
            project_guid: "test".to_owned(),
            project_type: game,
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
        TextEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        ParamEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        let read = |project: &Project| {
            let docs = project.parts.get::<ParamBanks>()?.primary.docs();
            Ok(docs.map(|doc| (doc.name.clone(), doc.rows().to_vec())).collect())
        };
        let rows = host.read_project(id, read).unwrap();
        Self { host, id, folder, platform, rows }
    }

    fn settings(&self, change: impl FnOnce(&mut ParamEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.param_editor));
    }

    fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    /// Waits for the end of a task. Those that fail give their message.
    fn task(&self, name: &str, args: Json) -> std::result::Result<Json, String> {
        let task = self.call(name, args).unwrap();
        loop {
            let mut result = self.call("task/result", json!({ "task": task })).unwrap();
            match result["kind"].as_str().unwrap() {
                "Pending" => std::thread::yield_now(),
                "Done" => return Ok(result["result"].take()),
                _ => return Err(result.to_string()),
            }
        }
    }

    fn show(&self, param: &str, rows: &[usize]) {
        let read = |project: &Project| Ok(project.parts.get::<ParamBanks>()?.primary.get(param).unwrap().id);
        let doc = self.host.read_project(self.id, read).unwrap();
        self.call("param/view/select-param", json!({ "view": 0, "param": doc })).unwrap();
        let rows: Vec<_> = rows.iter().map(|index| self.rows[param][*index]).collect();
        let args = json!({ "view": 0, "rows": rows, "mode": "Replace", "active": rows.first() });
        self.call("param/view/select-rows", args).unwrap();
    }

    fn panel(&self) -> Json {
        self.call("param/fields/panel", json!({ "view": 0 })).unwrap()
    }

    /// All that comes with a field.
    fn all_decorations(&self, path: &str) -> Vec<Json> {
        let grid = self.call("props/rows", json!({ "target": self.panel()["target"], "open": [] })).unwrap();
        let row = grid["rows"].as_array().unwrap().iter().find(|row| row["path"] == path);
        row.unwrap_or_else(|| panic!("no row {path}"))["decorations"].as_array().unwrap().clone()
    }

    /// What is under a field and in its menu.
    fn decorations(&self, path: &str) -> Vec<Json> {
        self.all_decorations(path).into_iter().filter(|one| one["kind"] != "IsReference").collect()
    }

    fn is_reference(&self, path: &str) -> bool {
        self.all_decorations(path).iter().any(|one| one["kind"] == "IsReference")
    }

    /// Changes a field of the row that is shown, without a step in the history yet.
    fn live(&self, field: &str, value: &str) {
        let args = json!({
            "target": self.panel()["target"], "history": { "editor": "param", "view": 0 },
            "edit": { "kind": "Set", "path": field, "text": [value] },
        });
        self.call("props/live", args).unwrap();
    }

    /// What is under a field and in its menu, each as one line.
    fn lines(&self, path: &str) -> Vec<String> {
        let text = |json: &Json| match json {
            Json::String(text) => text.clone(),
            Json::Null => "-".to_owned(),
            other => other.to_string(),
        };
        let line = |one: &Json| match one["kind"].as_str().unwrap() {
            "Label" if one["active"] == true => text(&one["text"]),
            "Label" => format!("({})", text(&one["text"])),
            "Hint" => format!("{:?}", text(&one["text"])),
            "Reference" => format!("{} > {}", text(&one["text"]), text(&one["command"])),
            "Menu" => format!("[{}] {}", text(&one["label"]), text(&one["command"])),
            "Action" => format!("[{}] {} {}", text(&one["label"]), text(&one["command"]), one["args"]),
            "Custom" => format!("{} {}", text(&one["name"]), one["data"]),
            kind => format!("[{}] {kind}", text(&one["label"])),
        };
        self.decorations(path).iter().map(line).collect()
    }

    /// Runs the command of the menu entry whose label has the text.
    fn act(&self, path: &str, label: &str) -> Result<Json> {
        let entries = self.decorations(path);
        let has = |one: &&Json| one["kind"] == "Action" && one["label"].as_str().unwrap().contains(label);
        let entry = entries.iter().find(has).unwrap_or_else(|| panic!("no {label} in {:?}", self.lines(path)));
        let (name, args) = (entry["command"].as_str().unwrap(), entry["args"].clone());
        if name == "param/references/reveal" {
            return self.task(name, args).map_err(AppError::not_found);
        }
        self.call(name, args)
    }

    /// The cells of the rows in the list.
    fn list(&self, param: &str) -> Vec<Vec<String>> {
        let read = |project: &Project| Ok(project.parts.get::<ParamBanks>()?.primary.get(param).unwrap().id);
        let doc = self.host.read_project(self.id, read).unwrap();
        let args = json!({ "view": 0, "param": doc });
        let list = self.call("list/open", json!({ "source": "param/rows", "args": args })).unwrap();
        let window = json!({ "list": list["list"], "first": 0, "count": 100 });
        let window = self.call("list/window", window).unwrap();
        let cells = |row: &Json| serde_json::from_value(row["cells"].clone()).unwrap();
        window["rows"].as_array().unwrap().iter().map(cells).collect()
    }

    fn undo(&self) {
        self.call("edit/undo", json!({ "editor": "param", "view": 0 })).unwrap();
    }

    fn row<R>(&self, param: &str, index: usize, read: impl FnOnce(&RowRef) -> R) -> R {
        let get = |project: &Project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
            Ok(read(&RowRef::new(doc, index).unwrap()))
        };
        self.host.read_project(self.id, get).unwrap()
    }

    fn value(&self, param: &str, index: usize, field: &str) -> String {
        let doc = |row: &RowRef| {
            let param = row.doc.param();
            param.value(index, param.column(field).unwrap()).unwrap().to_string()
        };
        self.row(param, index, doc)
    }

    fn name(&self, param: &str, index: usize) -> String {
        self.row(param, index, |row| row.name.unwrap_or_default().to_owned())
    }

    fn names(&self, param: &str) -> Vec<String> {
        (0..self.rows[param].len()).map(|index| self.name(param, index)).collect()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn elden_ring() -> World {
    let params: &[ParamOf] = &[
        (
            "EquipParamWeapon",
            "EquipParamWeapon",
            &[
                (1_000_000, "Dagger", &[("residentSpEffectId", "100"), ("behaviorVariationId", "7")]),
                (1_010_000, "", &[("residentSpEffectId", "0")]),
                (1_020_000, "Parrying Dagger", &[("residentSpEffectId", "101")]),
                (1_030_000, "Main-gauche", &[("residentSpEffectId2", "100"), ("originEquipWep25", "1020000")]),
            ],
        ),
        ("SpEffectParam", "SpEffect", &[(0, "Nothing", &[]), (100, "Poison", &[]), (101, " ", &[])]),
        (
            "ShopLineupParam",
            "ShopLineupParam",
            &[
                (1, "By weapon", &[("equipId", "1000005"), ("equipType", "0")]),
                (2, "By goods", &[("equipId", "1000005"), ("equipType", "3")]),
            ],
        ),
        (
            "BehaviorParam_PC",
            "BehaviorParam",
            &[(5, "", &[("refType", "2"), ("refId", "100")]), (6, "Swing", &[("refType", "1"), ("refId", "100")])],
        ),
        (
            "PhantomParam",
            "PhantomParam",
            &[(1, "", &[("edgeColorR", "255"), ("edgeColorG", "51"), ("edgeColorB", "0"), ("frontColorR", "10")])],
        ),
        ("Magic", "MagicParam", &[(4000, "Pebble", &[("subCategory1", "12")]), (4001, "", &[])]),
        ("AtkParam_Npc", "AtkParam", &[(1, "", &[("subCategory2", "12")])]),
        ("ThrowParam", "ThrowParam", &[(1, "", &[("AtkChrId", "2000")]), (2, "", &[("AtkChrId", "0")])]),
        (
            "AssetEnvironmentGeometryParam",
            "AssetGeometryParam",
            &[(99065, "", &[("soundBankId", "99065"), ("breakSfxId", "1234"), ("soundBreakSEId", "806100")])],
        ),
        (
            "CalcCorrectGraph",
            "CalcCorrectGraph",
            &[
                (
                    0,
                    "Strength",
                    &[
                        ("stageMaxVal0", "1"),
                        ("stageMaxVal1", "18"),
                        ("stageMaxVal2", "60"),
                        ("stageMaxVal3", "80"),
                        ("stageMaxVal4", "150"),
                        ("stageMaxGrowVal1", "25"),
                        ("stageMaxGrowVal2", "75"),
                        ("stageMaxGrowVal3", "90"),
                        ("stageMaxGrowVal4", "110"),
                        ("adjPt_maxGrowVal0", "1.2"),
                        ("adjPt_maxGrowVal1", "-1.2"),
                    ],
                ),
                (100, "", &[]),
                (
                    200,
                    "Souls",
                    &[
                        ("init_inclination_soul", "0.1"),
                        ("adjustment_value", "0.02"),
                        ("boundry_inclination_soul", "0.1"),
                        ("boundry_value", "12"),
                    ],
                ),
                (
                    300,
                    "Down",
                    &[
                        ("stageMaxVal0", "0"),
                        ("stageMaxVal1", "10"),
                        ("stageMaxVal2", "20"),
                        ("stageMaxVal3", "30"),
                        ("stageMaxVal4", "40"),
                        ("stageMaxGrowVal0", "10"),
                        ("stageMaxGrowVal1", "5"),
                        ("stageMaxGrowVal3", "-5"),
                        ("stageMaxGrowVal4", "-10"),
                        ("adjPt_maxGrowVal0", "1"),
                        ("adjPt_maxGrowVal1", "1"),
                        ("adjPt_maxGrowVal2", "1"),
                        ("adjPt_maxGrowVal3", "1"),
                    ],
                ),
            ],
        ),
    ];
    let characters = r#"[{ "ID": "c0000", "Name": "Player" }, { "ID": "c2000", "Name": "Demon" }]"#;
    let effects = r#"[{ "ID": "1234", "Name": "Broken Pot" }]"#;
    let sounds = r#"[{ "ID": "806100", "Name": "Crash" }]"#;
    let files: &[(&str, &[u8])] = &[
        ("project/.smithbox/Assets/Aliases/Characters.json", characters.as_bytes()),
        ("project/.smithbox/Assets/Aliases/Particles.json", effects.as_bytes()),
        ("project/.smithbox/Assets/Aliases/Sounds.json", sounds.as_bytes()),
        ("game/sound/aeg099_065.bnk", b""),
        ("game/sfx/sfxbnd_commoneffects.ffxbnd.dcx", b""),
        ("project/sfx/sfxbnd_commoneffects.ffxbnd.dcx", b""),
        ("game/sfx/sfxbnd_commoneffects-ffxbnd-dcx/GR/data/INTERROOT_win64/sfx/effect/f000001234.fxr", b""),
    ];
    World::new(ProjectType::ER, params, files)
}

#[test]
fn bindings() {
    assert_bindings("ed-param/references", ed_param::references::register);
}

#[test]
fn rows_that_values_lead_to() {
    let world = elden_ring();
    world.show("EquipParamWeapon", &[0]);
    let args = json!({ "from": world.rows["SpEffectParam"][1], "to": world.rows["EquipParamWeapon"][0] });
    let take = format!("[Inherit referenced row's name (Poison)] param/references/copy-name {args}");
    let args = json!({ "from": args["to"], "to": args["from"] });
    let give = format!("[Copy name to referenced row (SpEffectParam)] param/references/copy-name {args}");
    assert_eq!(
        world.lines("residentSpEffectId"),
        [
            "<SpEffectParam>",
            "Poison > param/select/-1/SpEffectParam/100",
            "[Go to Poison] param/select/-1/SpEffectParam/100",
            "[Go to Poison in new view] param/select/new/SpEffectParam/100",
            "[Search to find row...] Pick",
            &take,
            &give,
        ]
    );
    assert!(world.is_reference("residentSpEffectId") && !world.is_reference("weight"));
    // Row 0 of effects stands for none
    world.show("EquipParamWeapon", &[1]);
    assert_eq!(world.lines("residentSpEffectId")[..2], ["<SpEffectParam>", "--- > -"]);
    assert!(world.is_reference("residentSpEffectId"));

    // The last two digits of a weapon are its level. The param that a reference isn't for now is there but not looked in
    world.show("ShopLineupParam", &[0]);
    let lines = world.lines("equipId");
    assert!(lines.contains(&"Dagger+5 > param/select/-1/EquipParamWeapon/1000000".to_owned()), "{lines:?}");
    assert_eq!(lines[..2], ["<EquipParamWeapon", "(!EquipParamAccessory)"]);
    world.show("ShopLineupParam", &[1]);
    let lines = world.lines("equipId");
    assert_eq!(lines[0], "<EquipParamGoods");
    assert!(lines.contains(&"(!EquipParamWeapon)".to_owned()), "{lines:?}");
    assert!(lines.contains(&"--- > -".to_owned()), "{lines:?}");

    // Without a setting only the menu is left
    world.settings(|settings| settings.ParamEditor_Field_List_Display_References = false);
    world.show("EquipParamWeapon", &[0]);
    assert_eq!(
        world.lines("residentSpEffectId"),
        [
            "[Go to Poison] param/select/-1/SpEffectParam/100",
            "[Go to Poison in new view] param/select/new/SpEffectParam/100",
            "[Search to find row...] Pick",
            &take,
            &give,
        ]
    );
    assert!(world.is_reference("residentSpEffectId"));
}

#[test]
fn rows_to_pick_and_the_enums_for_other_editors() {
    let world = elden_ring();
    let link = json!({ "kind": "Param", "params": [{ "param": "SpEffectParam", "offset": 0, "active": true }] });
    let pick = |search: &str| {
        let args = json!({ "link": link, "search": search, "exact": false, "first": 0, "count": 100 });
        let found = world.call("references/choices", args).unwrap()["choices"].clone();
        let label =
            |choice: &Json| format!("{} {}", choice["value"].as_str().unwrap(), choice["label"].as_str().unwrap());
        found.as_array().unwrap().iter().map(label).collect::<Vec<_>>()
    };
    assert_eq!(pick("pois"), ["100 100: Poison"]);
    assert_eq!(pick("^10").len(), 2);

    let look = |project: &Project| {
        let link = |name: &str| Link::Param { params: vec![ParamLink { param: name.into(), offset: 0, active: true }] };
        let known = reference_helpers::decorations(project, &link("SpEffectParam"), &sb_fields::Value::I32(100));
        let unknown = reference_helpers::decorations(project, &link("NoSuchParam"), &sb_fields::Value::I32(100));
        let enums = project.shared.services::<dyn ProjectEnums>();
        let options =
            enums.iter().find_map(|enums| enums.find(project, "ATK_SUB_CATEGORY")).map(|found| found.options.len());
        Ok((known.len(), unknown, options, enums.iter().any(|enums| enums.find(project, "NO_ENUM").is_some())))
    };
    let (known, unknown, options, has_other) = world.host.read_project(world.id, look).unwrap();
    assert_eq!((known, unknown, has_other), (5, vec![], false));
    assert!(options.unwrap() > 5);
}

#[test]
fn names_that_go_along_a_reference() {
    let world = elden_ring();
    // The weapon and its effect both have a name: the weapon can take that of the effect
    world.show("EquipParamWeapon", &[0]);
    world.act("residentSpEffectId", "Poison").unwrap();
    assert_eq!(world.name("EquipParamWeapon", 0), "Poison");
    world.undo();
    assert_eq!(world.name("EquipParamWeapon", 0), "Dagger");
    world.act("residentSpEffectId", "(SpEffectParam)").unwrap();
    assert_eq!((world.name("SpEffectParam", 1), world.name("EquipParamWeapon", 0)), ("Dagger".into(), "Dagger".into()));
    assert_eq!(world.lines("residentSpEffectId").iter().filter(|line| line.contains("copy-name")).count(), 0);
    world.undo();
    // This effect has none
    world.show("EquipParamWeapon", &[2]);
    world.act("residentSpEffectId", "SpEffectParam").unwrap();
    assert_eq!(world.name("SpEffectParam", 2), "Parrying Dagger");
    world.undo();
    assert_eq!(world.name("SpEffectParam", 2), " ");

    // The shortcut
    world.show("BehaviorParam_PC", &[0]);
    world.call("param/references/inherit-name", json!({ "view": 0 })).unwrap();
    assert_eq!(world.names("BehaviorParam_PC"), ["Poison", "Swing"]);
    world.show("BehaviorParam_PC", &[1]);
    world.call("param/references/inherit-name", json!({ "view": 0 })).unwrap();
    assert_eq!(world.names("BehaviorParam_PC"), ["Poison", "Swing"]);
    // Both this effect and the weapon have a name. The paramdef has the effect first, but it is shown last
    world.show("EquipParamWeapon", &[3]);
    world.call("param/references/inherit-name", json!({ "view": 0 })).unwrap();
    assert_eq!(world.name("EquipParamWeapon", 3), "Poison");
}

/// An edit ends the drag of a field that is still held: its value isn't what a later undo goes back to.
#[test]
fn a_value_that_is_being_dragged() {
    let world = elden_ring();
    world.show("PhantomParam", &[0]);
    let row = world.rows["PhantomParam"][0];
    let edits = [
        ("param/references/set-color", json!({ "row": row, "field": "edgeColorB", "color": [0.0, 0.0, 0.0] })),
        ("param/references/copy-name", json!({ "from": world.rows["SpEffectParam"][1], "to": row })),
        ("param/references/take-names", json!({ "view": 0, "field": "edgeColorR", "from": "Aliases", "append": null })),
        ("param/references/inherit-name", json!({ "view": 0 })),
    ];
    for (name, args) in edits {
        world.live("edgeColorR", "7");
        assert_eq!(world.value("PhantomParam", 0, "edgeColorR"), "7");
        world.call(name, args).unwrap();
        let is_color = name.ends_with("color");
        assert_eq!(world.value("PhantomParam", 0, "edgeColorR"), if is_color { "0" } else { "255" }, "{name}");
        if is_color {
            world.undo();
            assert_eq!(world.value("PhantomParam", 0, "edgeColorR"), "255");
        }
    }
}

#[test]
fn the_row_name_tool() {
    let world = elden_ring();
    let take = |field: &str, from: Json, append: Json| {
        world.call("param/references/take-names", json!({ "view": 0, "field": field, "from": from, "append": append }))
    };
    world.show("EquipParamWeapon", &[0, 1, 2]);
    let panel = world.call("param/names/panel", json!({ "view": 0 })).unwrap();
    assert!(panel["rowFields"].as_array().unwrap().iter().any(|f| f["path"] == "residentSpEffectId"));
    let first = world.rows["EquipParamWeapon"][0];
    // The dialog owns its selection. Its action still targets the old row after switching the view.
    world.show("SpEffectParam", &[1]);
    let pinned = |rows: Json| world.call("param/names/panel", json!({ "view": 0, "rows": rows }));
    let original = pinned(json!([first])).unwrap();
    assert_eq!(original["param"], panel["param"]);
    assert_eq!(original["rowFields"], panel["rowFields"]);
    assert_eq!(original["selected"], 1);
    assert_ne!(pinned(Json::Null).unwrap()["param"], original["param"]);
    assert!(pinned(json!([first, world.rows["SpEffectParam"][1]])).is_err());
    let transfer = |rows: Json, from: Json| {
        let args = json!({ "view": 0, "rows": rows, "field": "residentSpEffectId", "from": from, "append": null });
        world.call("param/names/from-reference", args)
    };
    assert_eq!(transfer(json!([first]), json!("Rows")).unwrap()["changed"], 1);
    assert_eq!(world.name("EquipParamWeapon", 0), "Poison");
    assert_eq!(transfer(json!([first]), json!("Rows")).unwrap()["changed"], 0);
    world.undo();
    assert_eq!(world.name("EquipParamWeapon", 0), "Dagger");
    assert_eq!(transfer(json!([first]), Json::Null).unwrap()["changed"], 1);
    assert_eq!(world.name("SpEffectParam", 1), "Dagger");
    world.undo();
    assert!(transfer(json!([first, world.rows["SpEffectParam"][1]]), Json::Null).is_err());
    world.show("EquipParamWeapon", &[0, 1, 2]);
    take("residentSpEffectId", json!("Rows"), Json::Null).unwrap();
    assert_eq!(world.names("EquipParamWeapon")[..3], ["Poison", "", "Parrying Dagger"]);
    world.undo();
    take("residentSpEffectId", json!("Rows"), json!(" - ")).unwrap();
    assert_eq!(world.names("EquipParamWeapon")[..3], ["Dagger - Poison", "", "Parrying Dagger"]);
    world.undo();
    take("residentSpEffectId", Json::Null, Json::Null).unwrap();
    assert_eq!(world.names("SpEffectParam"), ["Nothing", "Dagger", "Parrying Dagger"]);
    world.undo();
    assert_eq!(world.names("SpEffectParam"), ["Nothing", "Poison", " "]);
    let error = take("noSuchField", json!("Rows"), Json::Null).unwrap_err();
    assert!(error.message.contains("noSuchField"), "{}", error.message);

    world.show("ThrowParam", &[0, 1]);
    take("AtkChrId", json!("Aliases"), Json::Null).unwrap();
    assert_eq!(world.names("ThrowParam"), ["Demon", "Player"]);
}

#[test]
fn the_same_value_in_other_params() {
    let world = elden_ring();
    world.show("Magic", &[0]);
    let lines = world.lines("subCategory1");
    let searches: Vec<_> = lines.iter().filter(|line| line.contains("param/references/search")).collect();
    // Two of Magic, ten of AtkParam and three of SpEffectParam
    assert_eq!(searches.len(), 15, "{lines:?}");
    let entries = world.decorations("subCategory1");
    let entry =
        entries.iter().find(|one| one["args"]["param"] == "AtkParam_Npc" && one["args"]["field"] == "subCategory2");
    world.call("param/references/search", entry.unwrap()["args"].clone()).unwrap();
    let search = |project: &Project| {
        let view = project.parts.get::<ed_param::edit_core::ParamViews>()?.get(0)?;
        Ok((view.param(), view.row_search().to_owned()))
    };
    let (param, text) = world.host.read_project(world.id, search).unwrap();
    assert!(param.is_some());
    assert_eq!(text, "prop subCategory2 ^12$");
}

#[test]
fn files_that_values_name() {
    let world = elden_ring();
    let folder = |path: &str| path.split('/').fold(world.folder.clone(), |folder, part| folder.join(part));
    world.show("AssetEnvironmentGeometryParam", &[0]);
    let labels = |field| {
        let entries = world.decorations(field).into_iter().filter(|one| one["command"] == "param/references/reveal");
        entries.map(|one| one["label"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    let banks = labels("soundBankId");
    assert_eq!(banks.len(), 1, "{banks:?}");
    assert!(banks[0].contains("vanilla bnk"), "{banks:?}");
    world.act("soundBankId", "vanilla").unwrap();
    assert_eq!(world.platform.take_calls(), [format!("reveal_file {}", folder("game/sound/aeg099_065.bnk").display())]);

    // The game's was unpacked too
    assert_eq!(labels("breakSfxId").len(), 2);
    world.act("breakSfxId", "vanilla").unwrap();
    let effect = "game/sfx/sfxbnd_commoneffects-ffxbnd-dcx/GR/data/INTERROOT_win64/sfx/effect/f000001234.fxr";
    assert_eq!(world.platform.take_calls(), [format!("reveal_file {}", folder(effect).display())]);
    world.act("breakSfxId", "modded").unwrap();
    let packed = folder("project/sfx/sfxbnd_commoneffects.ffxbnd.dcx");
    assert_eq!(world.platform.take_calls(), [format!("reveal_file {}", packed.display())]);

    // What the page asks for is looked up again
    let args = |file: u32| json!({ "row": world.rows["AssetEnvironmentGeometryParam"][0], "field": "soundBankId", "file": file, "isModded": true });
    let error = world.task("param/references/reveal", args(0)).unwrap_err();
    assert!(error.contains("aeg099_065.bnk") || error.contains("project"), "{error}");
    assert!(world.task("param/references/reveal", args(1)).is_err());
    assert!(world.platform.take_calls().is_empty());
    world.settings(|settings| settings.ParamEditor_Field_Context_Display_Reference_Search = false);
    assert!(labels("breakSfxId").is_empty());
}

#[test]
fn a_colour_of_three_fields() {
    let world = elden_ring();
    world.show("PhantomParam", &[0]);
    let color = |field: &str| world.decorations(field).into_iter().find(|one| one["kind"] == "Custom");
    let edge = color("edgeColorB").unwrap();
    assert_eq!((&edge["name"], &edge["data"]["label"]), (&json!("param/color"), &json!("Edge Color")));
    assert_eq!(edge["data"]["color"], json!([1.0, 0.2, 0.0]));
    assert_eq!(color("edgeColorR"), None);

    let row = world.rows["PhantomParam"][0];
    let set = |color: Json| {
        world.call("param/references/set-color", json!({ "row": row, "field": "edgeColorB", "color": color }))
    };
    set(json!([1.0, 0.5, 2.0])).unwrap();
    let values = || ["edgeColorR", "edgeColorG", "edgeColorB"].map(|field| world.value("PhantomParam", 0, field));
    assert_eq!(values(), ["255", "128", "255"]);
    // One step
    world.undo();
    assert_eq!(values(), ["255", "51", "0"]);

    world.settings(|settings| settings.ParamEditor_Field_List_Display_Color_Picker = false);
    assert_eq!(color("edgeColorB"), None);
}

/// Those that are numbers up to 1 stay so.
#[test]
fn a_colour_of_floats() {
    let colors: &[(&str, &str)] = &[("Param0", "0.5"), ("Param1", "0.25"), ("Param2", "1")];
    let bright: &[(&str, &str)] = &[("Param0", "255"), ("Param1", "51"), ("Param2", "0")];
    let params: &[ParamOf] = &[("NpcMaterialParam", "NpcMaterialParam", &[(1, "", colors), (2, "", bright)])];
    let world = World::new(ProjectType::AC6, params, &[]);
    let color = |index: usize| {
        world.show("NpcMaterialParam", &[index]);
        let found = world.decorations("materialId").into_iter().find(|one| one["kind"] == "Custom");
        found.unwrap()["data"]["color"].clone()
    };
    let set = |index: usize| {
        let row = world.rows["NpcMaterialParam"][index];
        let args = json!({ "row": row, "field": "materialId", "color": [0.5, 0.5, 0.0] });
        world.call("param/references/set-color", args).unwrap();
        ["Param0", "Param1", "Param2"].map(|field| world.value("NpcMaterialParam", index, field))
    };
    assert_eq!((color(0), color(1)), (json!([0.5, 0.25, 1.0]), json!([1.0, 0.2, 0.0])));
    assert_eq!(set(0), ["0.5", "0.5", "0"]);
    assert_eq!(set(1), ["127.5", "127.5", "0"]);
}

#[test]
fn names_of_other_lists() {
    let alias = |id: &str, name: &str| format!(r#"[{{ "ID": "{id}", "Name": "{name}" }}]"#);
    let (flag, movie, cutscene) = (alias("77", "Gate open"), alias("5", "Intro"), alias("9", "Landing"));
    let files: &[(&str, &[u8])] = &[
        ("project/.smithbox/Assets/Aliases/EventFlags.json", flag.as_bytes()),
        ("project/.smithbox/Assets/Aliases/Movies.json", movie.as_bytes()),
        ("project/.smithbox/Assets/Aliases/Cutscenes.json", cutscene.as_bytes()),
    ];
    let params: &[ParamOf] = &[
        (
            "UnlockParam_DLC",
            "GameDataUnlockParam",
            &[(1, "", &[("unlockType", "2"), ("refID", "77")]), (2, "", &[("unlockType", "1"), ("refID", "77")])],
        ),
        ("MissionParam", "MissionParam", &[(1, "", &[("briefingID", "5")])]),
        ("CutsceneMapIdParam", "CutsceneMapIdParam", &[(1, "", &[("CutsceneId", "9")])]),
    ];
    let world = World::new(ProjectType::AC6, params, files);
    let lines = |world: &World, param: &str, index: usize, field: &str| {
        world.show(param, &[index]);
        world.lines(field)
    };
    let flags = lines(&world, "UnlockParam_DLC", 0, "refID");
    let pick = "[Pick from the list...] Pick";
    assert_eq!(flags[6..], ["Event Flags", "\"Gate open\"", pick]);
    // The number of something else, but a flag can still be picked
    let others = lines(&world, "UnlockParam_DLC", 1, "refID");
    assert_eq!(others[others.len() - 2..], ["[Search to find row...] Pick", pick]);
    assert_eq!(lines(&world, "MissionParam", 0, "briefingID"), ["Movies", "\"Intro\"", pick]);
    assert_eq!(lines(&world, "CutsceneMapIdParam", 0, "CutsceneId"), ["Cutscenes", "\"Landing\"", pick]);
    assert!(!world.is_reference("CutsceneId"));

    let world = elden_ring();
    assert_eq!(lines(&world, "ThrowParam", 0, "AtkChrId"), ["Characters", "\"Demon\"", pick]);
    assert_eq!(lines(&world, "AssetEnvironmentGeometryParam", 0, "soundBreakSEId"), ["Sounds", "\"Crash\"", pick]);
    assert_eq!(lines(&world, "AssetEnvironmentGeometryParam", 0, "breakSfxId")[..2], ["Particles", "\"Broken Pot\""]);
    world.settings(|settings| settings.ParamEditor_Field_List_Display_Enums = false);
    assert_eq!(lines(&world, "ThrowParam", 0, "AtkChrId"), [pick]);
}

/// Nightreign names a map by its first four digits.
#[test]
fn the_map_of_a_tile() {
    let maps = br#"[{ "ID": "m60_42_36_00", "Name": "Limgrave" }, { "ID": "m46_50_00_00", "Name": "Camp" }]"#;
    let params: &[ParamOf] = &[(
        "SmallBaseAndSpotAttachPoint",
        "SmallBaseAndSpotAttachPoint",
        &[(1, "", &[("defaultSmallBase", "4650")]), (2, "", &[("defaultSmallBase", "9999")])],
    )];
    let files: &[(&str, &[u8])] = &[("project/.smithbox/Assets/Aliases/MapNames.json", maps)];
    let world = World::new(ProjectType::NR, params, files);
    let lines = |index: usize| {
        world.show("SmallBaseAndSpotAttachPoint", &[index]);
        world.lines("defaultSmallBase")
    };
    assert_eq!(lines(0), ["<Tile>", "\"Camp\""]);
    assert_eq!(lines(1), ["<Tile>"]);
    world.settings(|settings| settings.ParamEditor_Field_List_Display_Enums = false);
    assert!(lines(0).is_empty());
}

#[test]
fn the_icon_of_an_item() {
    let world = elden_ring();
    world.show("EquipParamWeapon", &[0]);
    world.live("iconId", "7");
    let icon = |scale: &str| {
        let of = r#"{"group":"Item","prefixes":["MENU_ItemIcon_"],"id":7}"#;
        format!(r#"texture/icon {{"of":{of},"scale":{scale}}}"#)
    };
    let reload = "[Reload Icon Sheets] texture/icon/reload null";
    assert_eq!(world.lines("iconId"), ["[Icon]", &icon("1.0"), reload]);
    world.settings(|settings| settings.ParamEditor_Field_List_Icon_Preview_Scale = 0.5);
    assert_eq!(world.lines("iconId")[1], icon("0.5"));
    world.settings(|settings| settings.ParamEditor_Field_List_Display_Icon_Preview = false);
    assert!(world.lines("iconId").is_empty());
}

#[test]
fn how_often_each_value_is_there() {
    let world = elden_ring();
    let count = |world: &World, field: &str| {
        let found = world.call("param/references/distribution", json!({ "view": 0, "field": field })).unwrap();
        let count = |one: &Json| (one["value"].as_str().unwrap().to_owned(), one["count"].as_u64().unwrap());
        found["values"].as_array().unwrap().iter().map(count).collect::<Vec<_>>()
    };
    world.show("EquipParamWeapon", &[0, 1, 2]);
    assert_eq!(count(&world, "behaviorVariationId"), [("0".to_owned(), 2), ("7".to_owned(), 1)]);
    assert_eq!(count(&world, "residentSpEffectId").len(), 3);
    assert_eq!(count(&world, "Name").len(), 3);
    assert!(world.call("param/references/distribution", json!({ "view": 0, "field": "x" })).is_err());

    // Names that are numbers are among the others, and IDs are in the order of numbers
    let mut names = ["3", "3a", "10", "10a", "2 b", "x", "", "-1", "1e3"].map(str::to_owned).to_vec();
    names.extend((0..40).map(|index| if index % 2 == 0 { format!("{}", index * 7) } else { format!("{index}b") }));
    let rows: Vec<RowOf> = names.iter().zip(1..).map(|(name, id)| (id, name.as_str(), &[] as &[_])).collect();
    let world = World::new(ProjectType::ER, &[("SpEffectParam", "SpEffect", &rows)], &[]);
    world.show("SpEffectParam", &(0..names.len()).collect::<Vec<_>>());
    let values = |field| count(&world, field).into_iter().map(|(value, _)| value).collect::<Vec<_>>();
    names.sort();
    names.dedup();
    assert_eq!(values("Name"), names);
    assert_eq!(values("ID"), (1..50).map(|id| id.to_string()).collect::<Vec<_>>());
}

#[test]
fn what_refers_to_a_row() {
    let world = elden_ring();
    let cx = TaskContext::detached(&world.host, Some(world.id));
    let uses = |param: &str, id| {
        let subject = Subject::ParamRow { param: param.to_owned(), id };
        let services = world.host.shared.services::<dyn UsedBy>();
        let found = services.iter().flat_map(|one| one.uses(&cx, &subject).unwrap());
        found.map(|one| (one.text, one.command.unwrap())).collect::<Vec<_>>()
    };
    let found = uses("SpEffectParam", 100);
    let expected = [
        ("EquipParamWeapon / residentSpEffectId / 1000000 Dagger", "param/select/-1/EquipParamWeapon/1000000"),
        ("EquipParamWeapon / residentSpEffectId2 / 1030000 Main-gauche", "param/select/-1/EquipParamWeapon/1030000"),
        ("BehaviorParam_PC / refId / 5 Unnamed Row", "param/select/-1/BehaviorParam_PC/5"),
    ];
    let mut expected: Vec<_> = expected.iter().map(|(text, link)| ((*text).to_owned(), (*link).to_owned())).collect();
    let mut sorted = found.clone();
    expected.sort();
    sorted.sort();
    assert_eq!(sorted, expected);
    // With the level of the weapon
    let shops = uses("EquipParamWeapon", 1_000_000);
    assert_eq!(shops.len(), 1, "{shops:?}");
    assert!(shops[0].0.contains("ShopLineupParam / equipId / 1 By weapon"), "{shops:?}");
    assert!(uses("NoSuchParam", 1).is_empty());
    // Row 0 of effects stands for none, so nothing refers to it
    assert!(uses("SpEffectParam", 0).is_empty());
}

#[test]
fn the_curve_of_a_row() {
    let world = elden_ring();
    let graph = || world.call("param/references/graph", json!({ "view": 0 })).unwrap();
    world.show("EquipParamWeapon", &[0]);
    assert_eq!(graph(), Json::Null);
    world.show("CalcCorrectGraph", &[0]);
    let curve = graph();
    assert_eq!((&curve["x"], &curve["y"]), (&json!("Stat Level"), &json!("Effectivity Multiplier")));
    assert_eq!((&curve["start"], &curve["problem"]), (&json!(1.0), &Json::Null));
    assert_eq!(curve["values"].as_array().unwrap().len(), 150);
    assert_eq!(curve["values"][149], json!(110.0));

    world.platform.answer(PlatformAnswer::Paths { paths: vec![world.folder.display().to_string()] });
    let path = export(&world);
    let text = fs::read_to_string(path.as_str().unwrap()).unwrap();
    assert!(text.starts_with("X,Y\n1,0\n2,"), "{text}");
    assert_eq!(text.lines().count(), 151);

    // All stages are at 0
    world.show("CalcCorrectGraph", &[1]);
    assert_ne!(graph()["problem"], Json::Null);
    // What levels cost
    world.show("CalcCorrectGraph", &[2]);
    let costs = graph();
    assert_eq!(costs["values"].as_array().unwrap().len(), 714);
    assert_eq!(costs["problem"], Json::Null);
    // The limits are around all values
    world.show("CalcCorrectGraph", &[3]);
    let curve = graph();
    assert_eq!((&curve["min"], &curve["max"]), (&json!(-10.0), &json!(11.200000047683716)));
    assert_eq!((&curve["values"][0], &curve["values"][40]), (&json!(10.0), &json!(-10.0)));
    world.settings(|settings| settings.ParamEditor_Field_List_Display_Graph = false);
    assert_eq!(graph(), Json::Null);
}

/// Five distances and the rates there, in an FCS of Armored Core VI.
#[test]
fn the_curve_of_an_fcs() {
    let fields: &[(&str, &str)] = &[
        ("stageMaxVal0", "0"),
        ("stageMaxVal1", "130"),
        ("stageMaxVal2", "260"),
        ("stageMaxVal3", "400"),
        ("stageMaxVal4", "1000"),
        ("stageMaxGrowVal0", "60"),
        ("stageMaxGrowVal1", "50"),
        ("stageMaxGrowVal2", "40"),
        ("stageMaxGrowVal3", "20"),
        ("stageMaxGrowVal4", "10"),
    ];
    let params: &[ParamOf] = &[("EquipParamFcs", "EquipParamFcs", &[(1, "", fields)])];
    let world = World::new(ProjectType::AC6, params, &[]);
    world.show("EquipParamFcs", &[0]);
    let curve = world.call("param/references/graph", json!({ "view": 0 })).unwrap();
    assert_eq!(curve["problem"], Json::Null);
    let at = |distance: usize| curve["values"][distance].as_f64().unwrap();
    assert_eq!([0, 65, 130, 260, 400, 700, 1000].map(at), [60.0, 55.0, 50.0, 40.0, 20.0, 15.0, 10.0]);
    assert!(curve["min"].as_f64().unwrap() <= 10.0 && curve["max"].as_f64().unwrap() >= 60.0, "{curve}");
}

fn export(world: &World) -> Json {
    let cx = TaskContext::detached(&world.host, Some(world.id));
    let of = serde_json::from_value(json!({ "view": 0 })).unwrap();
    json!(ed_param::references::export_graph(&cx, of).unwrap())
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CurveCase {
    game: String,
    fields: BTreeMap<String, f32>,
    calc_correct: Correct,
    soul_cost: Cost,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Correct {
    start: f64,
    min: f64,
    max: f64,
    values: Vec<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Cost {
    max: f64,
    length: usize,
    values: Vec<f64>,
}

#[test]
fn curves_are_those_of_csharp() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/references/curves.json");
    let cases: Vec<CurveCase> = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(cases.len(), 30);
    for (index, case) in cases.iter().enumerate() {
        let def = definition(&case.game, "CalcCorrectGraph");
        let fields: Vec<_> = case.fields.iter().map(|(name, value)| (name.as_str(), value.to_string())).collect();
        let fields: Vec<_> = fields.iter().map(|(name, text)| (*name, text.as_str())).collect();
        let param = param(&case.game, "CalcCorrectGraph", 0, &[(index as i32, "row", &fields)]);
        let xml = Assets::path("PARAM").join(format!("{}/Param Meta/CalcCorrectGraph.xml", case.game));
        let meta = ParamMeta::from_xml(&fs::read(xml).unwrap(), &def).unwrap().0;
        let get = |name: &str| {
            let text = param.value(0, param.column(name).unwrap()).unwrap().to_string();
            Ok(text.parse().unwrap())
        };
        // Powers come from the C runtime, so the last digit can differ
        let near = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9);
        let curve = calc_correct(meta.calc_correct.as_ref().unwrap(), get).unwrap();
        let expected = &case.calc_correct;
        assert!(near(&curve.values, &expected.values), "{} {index}: {curve:?}", case.game);
        if expected.values.is_empty() {
            assert_eq!(curve, Curve::default());
        } else {
            assert_eq!((curve.start, curve.min, curve.max), (expected.start, expected.min, expected.max));
        }
        let curve = soul_cost(meta.soul_cost.as_ref().unwrap(), get).unwrap();
        assert_eq!((curve.max, curve.values.len()), (case.soul_cost.max, case.soul_cost.length));
        let some: Vec<_> = curve.values.iter().copied().step_by(50).collect();
        assert_eq!(some, case.soul_cost.values, "{} {index}", case.game);
    }
}

/// 11: names of weapons, 310: those of the first DLC, 13: their descriptions, 10: names of goods.
#[test]
fn texts_of_values_and_rows() {
    let params: &[ParamOf] = &[
        (
            "EquipParamWeapon",
            "EquipParamWeapon",
            &[(1000, "Knife", &[]), (2000, "", &[]), (3000, "", &[]), (4000, "", &[]), (5000, "Club", &[])],
        ),
        (
            "ShopLineupParam",
            "ShopLineupParam",
            &[
                (1, "First", &[("nameMsgId", "10"), ("equipType", "3")]),
                (2, "", &[("nameMsgId", "11"), ("equipType", "3")]),
                (3, "x", &[("nameMsgId", "-1"), ("equipType", "3")]),
            ],
        ),
        ("EquipParamGem", "EquipParamGem", &[(10, "", &[])]),
    ];
    let texts: &[TextsOf] = &[
        (10, &[(10, Some("\n Rune")), (11, None)]),
        (11, &[(1000, Some("Dagger")), (2000, None), (3000, Some("Long Sword"))]),
        (310, &[(1000, Some("Dagger II")), (4000, Some("Great Katana"))]),
        (35, &[(10, Some("Lion's Claw"))]),
    ];
    let world = World::with_texts(ProjectType::ER, params, &[], texts);

    // The field of a row
    let field = "nameMsgId";
    world.show("ShopLineupParam", &[0]);
    let link = "text/select/English/item_dlc02/10.fmg/10";
    let lines = world.lines(field);
    let name = |fmg: &str| lines.iter().any(|line| line.contains(fmg));
    assert!(name("Title_Goods"), "{lines:?}");
    assert!(lines.contains(&format!("Rune > {link}")), "{lines:?}");
    assert!(lines.contains(&format!("[Go to Text Entry] {link}")), "{lines:?}");
    world.act(field, "Replace Row Name").unwrap();
    assert_eq!(world.name("ShopLineupParam", 0), "\n Rune");
    world.undo();
    world.act(field, "Replace Text Entry").unwrap();
    let text = || {
        let read = |project: &Project| {
            let banks = project.parts.get::<TextBanks>()?;
            let fmg = banks.primary.docs().find(|fmg| fmg.fmg_id == 10).unwrap();
            Ok(fmg.entries()[0].text.clone().unwrap())
        };
        world.host.read_project(world.id, read).unwrap()
    };
    assert_eq!(text(), "First");
    // The step is in the history of the params
    world.undo();
    assert_eq!(text(), "\n Rune");
    world.show("ShopLineupParam", &[1]);
    assert!(world.lines(field).iter().any(|line| line.starts_with("%null% > ")), "{:?}", world.lines(field));
    world.show("ShopLineupParam", &[2]);
    assert!(world.decorations(field).iter().all(|one| one["kind"] == "Label"), "{:?}", world.lines(field));
    assert!(world.is_reference(field));

    // The list of rows
    let texts = |param: &str| {
        let list = world.list(param);
        list.iter().map(|cells| cells.get(3).cloned().unwrap_or("none".to_owned())).collect::<Vec<_>>()
    };
    assert_eq!(texts("EquipParamWeapon"), ["Dagger", "", "Long Sword", "Great Katana", "none"]);
    assert_eq!(texts("EquipParamGem"), ["Lion's Claw"]);
    world.settings(|settings| settings.ParamEditor_Row_List_Row_FMG_Prefer_Base = false);
    assert_eq!(texts("EquipParamWeapon")[0], "Dagger II");
    let link = |index: usize| {
        world.call("param/references/text-of-row", json!(world.rows["EquipParamWeapon"][index])).unwrap()
    };
    assert_eq!((link(3), link(4)), (json!("text/select/English/item_dlc02/310.fmg/4000"), Json::Null));

    // The names of rows
    world.show("EquipParamWeapon", &[0, 1, 2, 3, 4]);
    let panel = world.call("param/names/panel", json!({ "view": 0 })).unwrap();
    assert_eq!(panel["rowTexts"], true);
    let args = json!({ "view": 0, "rows": null, "field": "", "from": "RowTexts", "append": ", " });
    assert_eq!(world.call("param/names/from-reference", args).unwrap()["changed"], 3);
    assert_eq!(world.names("EquipParamWeapon"), ["Knife, Dagger II", "", ", Long Sword", ", Great Katana", "Club"]);
    world.undo();
    let take = |field: &str, from: &str, append: Json| {
        let args = json!({ "view": 0, "field": field, "from": from, "append": append });
        world.call("param/references/take-names", args).unwrap();
    };
    take("", "RowTexts", json!(", "));
    assert_eq!(world.names("EquipParamWeapon"), ["Knife, Dagger II", "", ", Long Sword", ", Great Katana", "Club"]);
    world.undo();
    world.show("ShopLineupParam", &[0, 1, 2]);
    let panel = world.call("param/names/panel", json!({ "view": 0 })).unwrap();
    assert!(panel["textFields"].as_array().unwrap().iter().any(|f| f["path"] == field));
    let args = json!({ "view": 0, "rows": null, "field": field, "from": "Texts", "append": null });
    assert_eq!(world.call("param/names/from-reference", args).unwrap()["changed"], 1);
    assert_eq!(world.names("ShopLineupParam"), ["\n Rune", "", "x"]);
    world.undo();
    take(field, "Texts", Json::Null);
    assert_eq!(world.names("ShopLineupParam"), ["\n Rune", "", "x"]);

    // Searches
    let find = |param: &str, text: &str, lenient: bool| {
        let read = |project: &Project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
            let found = RowSearch::parse(text, lenient).run(project, 0, doc.id)?;
            Ok(found.iter().map(|row| doc.param().rows()[doc.index(*row).unwrap()].id).collect::<Vec<_>>())
        };
        world.host.read_project(world.id, read).unwrap()
    };
    assert_eq!(find("EquipParamWeapon", "sword", true), [3000]);
    assert_eq!(find("EquipParamWeapon", "fmg dagger", true), [1000]);
    assert_eq!(find("EquipParamWeapon", "fmg Great Katana", false), [4000]);
    let script = "EquipParamWeapon: fmg Great Katana: Name: = Matched";
    let result =
        world.host.edit_project(world.id, |project| ed_param::mass_edit_engine::preview(project, 0, script)).unwrap();
    assert_eq!(result.changed, 1, "{result:?}");
    assert_eq!(find("EquipParamWeapon", "name Matched", false), Vec::<i32>::new());
    assert_eq!(find("EquipParamGem", "lion", true), [10]);

    // Which documents the list and the panel follow
    let docs = |search: &str| {
        let read = |project: &Project| {
            let param = project.parts.get::<ParamBanks>()?.primary.get("EquipParamWeapon").unwrap().id;
            Ok((param, project.parts.get::<TextBanks>()?.primary.docs().map(|fmg| (fmg.id, fmg.fmg_id)).collect()))
        };
        let (param, fmgs): (_, BTreeMap<DocId, i32>) = world.host.read_project(world.id, read).unwrap();
        world.show("EquipParamWeapon", &[0]);
        world.call("param/view/search", json!({ "view": 0, "rows": search, "fields": null })).unwrap();
        let args = json!({ "view": 0, "param": param, "search": search });
        let list = world.call("list/open", json!({ "source": "param/rows", "args": args })).unwrap();
        let panel = world.call("param/rows/panel", json!({ "view": 0 })).unwrap();
        [list, panel].map(|answer| {
            let docs: Vec<DocId> = serde_json::from_value(answer["docs"].clone()).unwrap();
            assert!(docs.contains(&param));
            let mut found: Vec<_> = docs.iter().filter_map(|doc| fmgs.get(doc).copied()).collect();
            found.sort();
            found.dedup();
            found
        })
    };
    assert_eq!(docs(""), [vec![11, 310], vec![]]);
    assert_eq!(docs("sword"), [vec![11, 310], vec![11, 310]]);
    world.settings(|settings| settings.ParamEditor_Row_List_Display_Decorators = false);
    assert_eq!(texts("EquipParamWeapon")[0], "none");
    assert_eq!(docs(""), [vec![0; 0], vec![]]);
    assert_eq!(docs("sword"), [vec![11, 310], vec![11, 310]]);
}

/// Dark Souls II has a file with texts for each map. No metadata of the app names them, but that of a project can.
#[test]
fn texts_of_maps() {
    let meta = br#"<?xml version="1.0" encoding="UTF-8"?>
<PARAMMETA XmlVersion="0"><Field><damageId01 MapFmgRef="" /></Field></PARAMMETA>"#;
    let text = fmg(FmgVersion::DarkSouls1, &[(20, Some("A message"))]);
    let files: &[(&str, &[u8])] = &[
        ("project/.smithbox/Assets/PARAM/DS2S/Param Meta/WEAPON_ATTACK_MOTION_PARAM.xml", meta),
        ("game/menu/text/english/talk/m10_04_00_00.fmg", &text),
    ];
    let params: &[ParamOf] =
        &[("WeaponAttackMotionParam", "WEAPON_ATTACK_MOTION_PARAM", &[(1, "", &[("damageId01", "20")])])];
    let world = World::new(ProjectType::DS2S, params, files);
    world.show("WeaponAttackMotionParam", &[0]);
    let link = "text/select/English/m10_04_00_00/m10_04_00_00/20";
    let lines = world.lines("damageId01");
    assert_eq!(lines[..3], ["[MAP FMGS]", &format!("A message > {link}"), &format!("[Go to Text Entry] {link}")]);
    assert!(world.is_reference("damageId01"));
}

/// Armored Core VI names bytes of other params.
#[test]
fn the_field_at_an_offset() {
    let params: &[ParamOf] = &[
        (
            "MenuPropertySpecParam",
            "MenuPropertySpecParam",
            &[
                (1, "", &[("extract0_Target", "5"), ("extract0_MemberType", "7"), ("extract0_MemberTailOffset", "16")]),
                (2, "", &[("extract0_Target", "0"), ("extract0_MemberType", "7"), ("extract0_MemberTailOffset", "16")]),
            ],
        ),
        ("EquipParamGenerator", "EquipParamGenerator", &[(1, "", &[])]),
    ];
    let world = World::new(ProjectType::AC6, params, &[]);
    world.show("MenuPropertySpecParam", &[0]);
    let lines = world.lines("extract0_MemberTailOffset");
    assert_eq!(lines.len(), 6, "{lines:?}");
    assert_eq!(lines[3..5], ["\"EquipParamGenerator:\"", "\"weight\""]);
    assert_ne!(lines[5], "\"\"");
    world.show("MenuPropertySpecParam", &[1]);
    assert_eq!(world.lines("extract0_MemberTailOffset").len(), 3);
}

/// Dark Souls II has several params of one kind, and a value can be in each of them.
#[test]
fn groups_of_params() {
    let params: &[ParamOf] = &[
        (
            "WeaponAttackMotionParam",
            "WEAPON_ATTACK_MOTION_PARAM",
            &[(1, "", &[("damageId01", "20")]), (2, "", &[("damageId01", "21")])],
        ),
        ("PlayerDamageParam", "DAMAGE_PARAM", &[(20, "Slash", &[])]),
        ("EnemyDamageParam", "DAMAGE_PARAM", &[(20, "Bite", &[]), (30, "", &[])]),
        ("SystemDamageParam", "DAMAGE_PARAM", &[(1, "", &[])]),
    ];
    let world = World::new(ProjectType::DS2S, params, &[]);
    world.show("WeaponAttackMotionParam", &[0]);
    let lines = world.lines("damageId01");
    let shown: Vec<_> = lines.iter().filter(|line| !line.starts_with('[')).collect();
    assert_eq!(
        shown,
        [
            "<Player Damage>",
            "Slash > param/select/-1/PlayerDamageParam/20",
            "<Enemy Damage>",
            "Bite > param/select/-1/EnemyDamageParam/20",
        ]
    );
    world.settings(|settings| settings.ParamEditor_Field_List_GroupReference_DisplayCommunityName = false);
    assert_eq!(world.lines("damageId01")[0], "<PlayerDamageParam>");

    // None of them has it
    world.show("WeaponAttackMotionParam", &[1]);
    assert!(world.decorations("damageId01").is_empty() && world.is_reference("damageId01"));

    let uses = world.task("param/references/uses", json!({ "param": "EnemyDamageParam", "id": 20 })).unwrap();
    let uses: Vec<_> = uses.as_array().unwrap().iter().map(|one| one["text"].as_str().unwrap()).collect();
    assert_eq!(uses, ["WeaponAttackMotionParam / damageId01 / 1 Unnamed Row"]);
}
