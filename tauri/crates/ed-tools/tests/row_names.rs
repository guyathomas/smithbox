//! Names for the rows of a made-up project of Elden Ring, with a character's time act and behavior file. What is expected follows
//! from `RowNameGeneratorCore.cs` and `RowNameGeneratorRules.cs`. The last test compares the names of four games with those of C#:
//! `tests/fixtures/row_names.json.gz` is made by `parity-app/Generators/ParamRowNameGenerator.cs`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use base64::prelude::{Engine, BASE64_STANDARD};
use ed_param::bank::{ParamBanks, ParamEditor};
use ed_text::text_core::TextEditor;
use flate2::read::GzDecoder;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::bindings::assert_bindings;
use sb_contract::*;
use sb_io::SoulsFile;
use sb_params::{FormatFlags1, FormatFlags2, Param, ParamDef};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_scripts::fmg::{Entry, Fmg, FmgVersion};
use sb_scripts::tae::{AnimMiniHeader, Animation, Event, Tae, TaeFormat};
use sb_settings::{Assets, Settings};
use serde::Deserialize;
use serde_json::{json, Value as Json};

const VERSION: u64 = 11_601_000;

/// The ID of a row, its name, and what differs from the values that the paramdef gives.
type RowOf<'a> = (i32, &'a str, &'a [(&'a str, &'a str)]);

/// The name of a param, the file of its paramdef, and its rows.
type ParamOf<'a> = (&'a str, &'a str, &'a [RowOf<'a>]);

const PARAMS: &[ParamOf] = &[
    ("EquipParamGoods", "EquipParamGoods", &[(100, "", &[]), (101, "", &[]), (102, "Own", &[]), (103, "", &[])]),
    ("EquipParamWeapon", "EquipParamWeapon", &[(1000, "", &[("behaviorVariationId", "200")])]),
    ("SpEffectParam", "SpEffect", &[(40, "", &[]), (41, "", &[])]),
    (
        "BehaviorParam",
        "BehaviorParam",
        &[
            (202_010_300, "", &[("refType", "0"), ("refId", "7000")]),
            (202_010_301, "", &[("refType", "0"), ("refId", "7001")]),
            (202_010_302, "Kick", &[("refType", "2"), ("refId", "40")]),
            (5000, "", &[]),
        ],
    ),
    ("BehaviorParam_PC", "BehaviorParam", &[(100_200_300, "Slash", &[("refType", "0"), ("refId", "7000")])]),
    ("AtkParam_Npc", "AtkParam", &[(7000, "", &[]), (7001, "", &[])]),
    ("AtkParam_Pc", "AtkParam", &[(7000, "", &[]), (7001, "", &[])]),
    (
        "Bullet",
        "BulletParam",
        &[(8000, "Arrow", &[("atkId_Bullet", "7001")]), (8001, "", &[]), (8002, "", &[("HitBulletID", "8001")])],
    ),
    (
        "EquipMtrlSetParam",
        "EquipMtrlSetParam",
        &[
            (
                1,
                "",
                &[
                    ("materialId01", "100"),
                    ("materialCate01", "4"),
                    ("itemNum01", "3"),
                    ("materialId02", "1000"),
                    ("materialCate02", "0"),
                    ("itemNum02", "1"),
                ],
            ),
            (2, "", &[("materialId01", "100"), ("materialCate01", "1")]),
        ],
    ),
    (
        "ItemLotParam_map",
        "ItemLotParam",
        &[(10_000_100, "", &[("lotItemId01", "101"), ("lotItemCategory01", "1"), ("lotItemNum01", "2")])],
    ),
    (
        "NpcParam",
        "NpcParam",
        &[
            (20_100_000, "", &[("behaviorVariationId", "2010"), ("resistCorrectId_poison", "6")]),
            (20_300_010, "", &[("nameId", "500")]),
            (99, "", &[]),
        ],
    ),
    ("NpcThinkParam", "NpcThinkParam", &[(20_300_010, "", &[]), (20_100_000, "", &[])]),
    ("ResistCorrectParam", "ResistCorrectParam", &[(6, "", &[]), (7, "", &[])]),
    (
        "RideParam",
        "RideParam",
        &[(1, "", &[("atkChrId", "0"), ("defChrId", "8000")]), (2, "", &[("atkChrId", "7"), ("defChrId", "7")])],
    ),
    (
        "AttackElementCorrectParam",
        "AttackElementCorrectParam",
        &[(1, "", &[("isStrengthCorrect_byPhysics", "1"), ("isMagicCorrect_byMagic", "1")]), (2, "", &[])],
    ),
    ("MapDefaultInfoParam", "MapDefaultInfoParam", &[(10_000_000, "", &[]), (99_990_000, "", &[])]),
];

fn param(file: &str, rows: &[RowOf]) -> Param {
    let xml = fs::read(Assets::path("PARAM").join(format!("ER/Defs/{file}.xml"))).unwrap();
    let def = Arc::new(ParamDef::from_xml(&xml, true).unwrap());
    let mut param = Param::from_paramdef(def, false, VERSION).unwrap();
    param.format_2d =
        FormatFlags1(FormatFlags1::FLAG01.0 | FormatFlags1::LONG_DATA_OFFSET.0 | FormatFlags1::OFFSET_PARAM_TYPE.0);
    param.format_2e = FormatFlags2(FormatFlags2::UNICODE_ROW_NAMES.0 | FormatFlags2::FLAG02.0 | FormatFlags2::FLAG04.0);
    param.paramdef_format_version = 203;
    for (index, (id, name, values)) in rows.iter().enumerate() {
        param.add_row(param.new_row(*id, Some((*name).to_owned()))).unwrap();
        for (field, text) in *values {
            let column = *param.column(field).unwrap_or_else(|| panic!("{file} has no {field}"));
            param.set_value(index, &column, &column.parse_value(text).unwrap()).unwrap();
        }
    }
    param
}

fn fmg(id: i32, texts: &[(i32, &str)]) -> BinderFile {
    let mut fmg = Fmg::new(FmgVersion::DarkSouls3);
    fmg.entries = texts.iter().map(|(id, text)| Entry { id: *id, text: Some((*text).to_owned()) }).collect();
    BinderFile::new(FileFlags::FLAG1, id, Some(format!("{id}.fmg")), fmg.to_bytes().unwrap())
}

fn binder(files: Vec<BinderFile>) -> Vec<u8> {
    binder_of(files, VERSION)
}

fn binder_of(files: Vec<BinderFile>, version: u64) -> Vec<u8> {
    Bnd4 { files, version: version.to_string(), ..Bnd4::default() }.to_bytes().unwrap()
}

/// Two animations that use judge ID 300, and an event for the row 5000 as it is.
fn time_act() -> Vec<u8> {
    time_act_of(TaeFormat::SDT, [(3007, 1, 300), (9, 1, 300), (9, 5, 5000)])
}

/// Attacks: the ID of the animation, the type of the event, and the judge ID.
fn time_act_of(format: TaeFormat, attacks: impl IntoIterator<Item = (i64, i32, i32)>) -> Vec<u8> {
    let mut animations: BTreeMap<i64, Vec<Event>> = BTreeMap::new();
    for (animation, kind, judge) in attacks {
        // The ID is the second value of a common behavior, and the third of an attack
        let values = if kind == 5 { [0, judge, 0, 0] } else { [0, 0, judge, 0] };
        let bytes = values.iter().flat_map(|value| value.to_le_bytes()).collect();
        animations.entry(animation).or_default().push(Event::new(0.0, 1.0, kind, 0, bytes));
    }
    let mut tae = Tae::new(format);
    for (id, events) in animations {
        let mut animation = Animation::new(id, AnimMiniHeader::default(), format!("a000_{id:06}.hkt"));
        animation.events = events;
        tae.animations.push(animation);
    }
    tae.to_bytes().unwrap()
}

/// The binders with the time act and the behavior file of a character.
fn time_act_file(character: &str, time_act: Vec<u8>) -> Vec<u8> {
    let name = format!(r"N:\chr\{character}\tae\a00.tae");
    binder(vec![BinderFile::new(FileFlags::FLAG1, 3_000_000, Some(name), time_act)])
}

fn behavior_file(character: &str, graph: &str) -> Vec<u8> {
    let graph = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../ed-havok/tests/fixtures/behavior/{graph}.hkx"));
    let name = format!(r"N:\GR\data\INTERROOT_win64\chr\{character}\Behaviors\c9997.hkx");
    binder(vec![BinderFile::new(FileFlags::FLAG1, 0, Some(name), fs::read(graph).unwrap())])
}

/// The files of the project.
fn files() -> [(&'static str, Vec<u8>); 4] {
    let file = |(id, (name, file, rows)): (i32, &ParamOf)| {
        BinderFile::new(FileFlags::FLAG1, id, Some(format!("{name}.param")), param(file, rows).to_bytes().unwrap())
    };
    let goods = [(100, "Smithing <b>Stone</b>"), (101, "Golden\nRune [1]"), (102, "Other"), (103, "%null%")];
    let texts =
        vec![fmg(10, &goods), fmg(11, &[(1000, "Dagger")]), fmg(18, &[(500, "Rennala, Queen of the Full Moon")])];
    [
        ("game/regulation.bin", binder((0..).zip(PARAMS).map(file).collect())),
        ("game/msg/engus/item_dlc02.msgbnd.dcx", binder(texts)),
        ("game/chr/c2010.anibnd.dcx", time_act_file("c2010", time_act())),
        ("game/chr/c2010.behbnd.dcx", behavior_file("c2010", "er")),
    ]
}

fn put(folder: &Path, path: &str, data: &[u8]) {
    fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
    fs::write(folder.join(path), data).unwrap();
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl World {
    fn new() -> Self {
        let files = files();
        Self::open(ProjectType::ER, files.iter().map(|(path, data)| (*path, &data[..])))
    }

    fn open<'a>(game: ProjectType, files: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("row-names-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (path, data) in files {
            put(&folder, path, data);
        }
        fs::create_dir_all(folder.join("project")).unwrap();

        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_text::register(&mut registry);
        ed_param::register(&mut registry);
        ed_tools::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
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
        Self { host, id, folder }
    }

    fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    fn generate(&self, scope: &str, apply: bool, change: Json) -> Result<Json> {
        let mut options = json!({
            "paramRules": true, "rowText": true, "animations": true, "incoming": true, "textRefs": true, "paramRefs": true,
            "aliases": true, "onlyUnnamed": true, "chain": true, "preferIncoming": true, "sourceLabel": false,
            "animationId": false, "itemLotMap": false,
        });
        for (key, value) in change.as_object().unwrap() {
            assert!(options[key].is_boolean(), "{key}");
            options[key] = value.clone();
        }
        let args = json!({ "view": 0, "scope": scope, "options": options, "apply": apply });
        let task = serde_json::from_value(self.call("param/names/generate", args)?).unwrap();
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?).unwrap())
    }

    /// The preview: `Param ID: name (source)`, sorted.
    fn preview(&self) -> Vec<String> {
        let cells = self.cells();
        let mut lines: Vec<_> = cells.iter().map(|c| format!("{} {}: {} ({})", c[0], c[1], c[2], c[3])).collect();
        lines.sort();
        lines
    }

    fn cells(&self) -> Vec<Vec<String>> {
        let list = self.call("list/open", json!({ "source": "param/names/generated", "args": {} })).unwrap();
        let window = json!({ "list": list["list"], "first": 0, "count": 1000 });
        let rows = self.call("list/window", window).unwrap()["rows"].take();
        rows.as_array().unwrap().iter().map(|row| serde_json::from_value(row["cells"].clone()).unwrap()).collect()
    }

    fn show(&self, param: &str, rows: &[usize]) {
        let read = |project: &Project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
            Ok((doc.id, rows.iter().map(|row| doc.row_uid(*row)).collect::<Vec<_>>()))
        };
        let (doc, rows) = self.host.read_project(self.id, read).unwrap();
        self.call("param/view/select-param", json!({ "view": 0, "param": doc })).unwrap();
        let args = json!({ "view": 0, "rows": rows, "mode": "Replace", "active": rows.first() });
        self.call("param/view/select-rows", args).unwrap();
    }

    fn name(&self, param: &str, row: usize) -> String {
        let read = |project: &Project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
            Ok(doc.param().rows()[row].name.clone().unwrap_or_default())
        };
        self.host.read_project(self.id, read).unwrap()
    }
}

#[test]
fn bindings() {
    assert_bindings("ed-tools/row_names", ed_tools::row_names::register);
}

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/row_names_project");
    for (path, data) in files() {
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            put(&folder, path, &data);
        }
        assert!(fs::read(folder.join(path)).unwrap() == data, "{path} is old: UPDATE_FIXTURES=1");
    }
}

#[test]
fn every_param() {
    let world = World::new();
    assert_eq!(world.call("param/names/generated", json!(null)).unwrap(), Json::Null);
    let summary = world.generate("AllParams", false, json!({})).unwrap();
    let preview = world.preview();
    assert_eq!(
        preview,
        [
            "AtkParam_Npc 7000: Blaidd - Attack3007 (Referenced By)",
            // Its behavior has no name, but the bullet does
            "AtkParam_Npc 7001: Arrow (Referenced By)",
            "AtkParam_Pc 7000: Slash (Referenced By)",
            "AtkParam_Pc 7001: Arrow (Referenced By)",
            "AttackElementCorrectParam 1: Physical: STR, Magic: INT (Param Rule)",
            "AttackElementCorrectParam 2: No Scaling (Param Rule)",
            // The first animation has no state, and the second does
            "BehaviorParam 202010300: Blaidd - Attack3007 (Time Act)",
            "BehaviorParam 5000: Blaidd - a000_000009 (Time Act)",
            // Of another category the material isn't one of these goods
            "EquipMtrlSetParam 1: Smithing Stone x3, Dagger (Param Rule)",
            "EquipParamGoods 100: Smithing Stone (Row Text)",
            "EquipParamGoods 101: Golden Rune [1] (Row Text)",
            "EquipParamWeapon 1000: Dagger (Row Text)",
            "ItemLotParam_map 10000100: Golden Rune [1] x2 (Param Rule)",
            "MapDefaultInfoParam 10000000: Stormveil Castle (Param Rule)",
            "NpcParam 20100000: Blaidd (Param Rule)",
            "NpcParam 20300010: Rennala, Queen of the Full Moon (Param Rule)",
            "NpcThinkParam 20100000: Blaidd (Param Rule)",
            // Before the names of the round before it are there: by its own ID
            "NpcThinkParam 20300010: Rennala (Param Rule)",
            "ResistCorrectParam 6: Poison (Param Rule)",
            "RideParam 1: Player - Torrent (Param Rule)",
            // A variant without a name has that of its base
            "RideParam 2: Player - Player (Param Rule)",
            "SpEffectParam 40: Kick (Referenced By)",
        ]
    );
    assert_eq!(summary["names"], preview.len());
    assert_eq!(world.call("param/names/generated", json!(null)).unwrap(), summary);
    let detail = |param: &str| world.cells().into_iter().find(|cells| cells[0] == param).unwrap()[4].clone();
    assert_eq!(detail("BehaviorParam"), "Used by c2010 animation a000_003007 (judge ID 300). 2 animations use it.");
    assert_eq!(detail("SpEffectParam"), "Referenced by BehaviorParam row 202010302 (Reference ID).");

    // One step for all of them
    let applied = world.call("param/names/apply-generated", json!(null)).unwrap();
    assert_eq!(applied, summary);
    assert_eq!(world.call("param/names/generated", json!(null)).unwrap(), Json::Null);
    assert_eq!(world.name("NpcParam", 0), "Blaidd");
    assert!(world.call("param/names/apply-generated", json!(null)).is_err());
    world.call("edit/undo", json!({ "editor": "param", "view": 0 })).unwrap();
    assert_eq!(world.name("NpcParam", 0), "");
}

#[test]
fn the_options() {
    let world = World::new();
    let names = |change: Json| {
        world.generate("SelectedParam", false, change).unwrap();
        world.preview()
    };
    world.show("BehaviorParam", &[]);
    let first = |change: Json| names(change).into_iter().next().unwrap_or_default();
    assert_eq!(
        first(json!({ "animationId": true })),
        "BehaviorParam 202010300: Blaidd - Attack3007 [a000_003007] (Time Act)"
    );
    assert_eq!(first(json!({ "animations": false })), "");
    // Without the rule the general sources name them, here none
    assert_eq!(first(json!({ "animations": false, "paramRules": false })), "");

    world.show("EquipParamGoods", &[]);
    assert_eq!(names(json!({ "onlyUnnamed": false })).len(), 3);
    let old: Vec<_> =
        world.cells().into_iter().filter(|cells| cells[1] == "102").map(|cells| cells[5].clone()).collect();
    assert_eq!(old, ["Own"]);
    assert_eq!(names(json!({ "rowText": false })), Vec::<String>::new());

    world.show("ItemLotParam_map", &[]);
    assert_eq!(
        names(json!({ "itemLotMap": true })),
        ["ItemLotParam_map 10000100: Stormveil Castle - Golden Rune [1] x2 (Param Rule)"]
    );
    let label = names(json!({ "paramRules": false, "sourceLabel": true }));
    assert_eq!(label, ["ItemLotParam_map 10000100: Golden Rune [1] (1 - Item ID) (Param Reference)"]);

    // The names of a round only count in the next
    world.show("NpcThinkParam", &[]);
    assert_eq!(names(json!({ "chain": false })), names(json!({})));
}

#[test]
fn selected_rows_at_once() {
    let world = World::new();
    world.show("NpcParam", &[1]);
    let summary = world.generate("SelectedRows", true, json!({})).unwrap();
    assert_eq!(summary, json!({ "names": 1, "params": 1 }));
    assert_eq!([world.name("NpcParam", 0), world.name("NpcParam", 1)], ["", "Rennala, Queen of the Full Moon"]);
    assert_eq!(world.call("param/names/generated", json!(null)).unwrap(), Json::Null);
    // Nothing is left to name
    assert_eq!(world.generate("SelectedRows", true, json!({})).unwrap()["names"], 0);

    world.show("EquipParamGoods", &[0]);
    world.generate("SelectedRows", false, json!({})).unwrap();
    assert_eq!(world.preview().len(), 1);
    world.call("param/names/clear-generated", json!(null)).unwrap();
    assert!(world.preview().is_empty());
    world.call("param/names/reread-animations", json!(null)).unwrap();
}

/// The IDs of the FMGs of a file, and their entries.
type Fmgs = BTreeMap<i32, Vec<(i32, Option<String>)>>;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OfGame {
    game: ProjectType,
    params: Vec<OfParam>,
    /// By file.
    texts: BTreeMap<String, Fmgs>,
    time_acts: BTreeMap<String, Vec<(i64, i32, i32)>>,
    graph: Option<String>,
    with_graph: Vec<String>,
    runs: Vec<Run>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OfParam {
    name: String,
    data: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Run {
    name: String,
    options: Json,
    /// The param, the index and ID of the row, its name, the source and what is said of it.
    names: Vec<(String, usize, i32, String, String, String)>,
}

impl OfGame {
    fn files(&self) -> Vec<(String, Vec<u8>)> {
        let params = (0..).zip(&self.params).map(|(id, param)| {
            let data = BASE64_STANDARD.decode(&param.data).unwrap();
            BinderFile::new(FileFlags::FLAG1, id, Some(format!("{}.param", param.name)), data)
        });
        let regulation = match self.game {
            ProjectType::ER | ProjectType::NR => "game/regulation.bin",
            _ => "game/param/gameparam/gameparam.parambnd.dcx",
        };
        // The newest version, for all fields that the paramdefs have now
        let mut files = vec![(regulation.to_owned(), binder_of(params.collect(), 99_999_999))];
        files.extend(self.texts.iter().map(|(path, fmgs)| {
            let fmg = |(id, texts): (&i32, &Vec<(i32, Option<String>)>)| {
                let mut fmg = Fmg::new(FmgVersion::DarkSouls3);
                fmg.entries = texts.iter().map(|(id, text)| Entry { id: *id, text: text.clone() }).collect();
                BinderFile::new(FileFlags::FLAG1, *id, Some(format!("{id}.fmg")), fmg.to_bytes().unwrap())
            };
            (format!("game/{path}"), binder(fmgs.iter().map(fmg).collect()))
        }));
        let format = if self.game == ProjectType::BB { TaeFormat::DS3 } else { TaeFormat::SDT };
        // Files of the game count only when it has them, and not every game has all of these characters
        for (character, attacks) in &self.time_acts {
            let time_act = time_act_of(format, attacks.iter().copied());
            files.push((format!("project/chr/{character}.anibnd.dcx"), time_act_file(character, time_act)));
        }
        for character in &self.with_graph {
            let graph = behavior_file(character, self.graph.as_deref().unwrap());
            files.push((format!("project/chr/{character}.behbnd.dcx"), graph));
        }
        files
    }
}

#[test]
fn names_as_in_the_other_program() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/row_names.json.gz");
    let games: Vec<OfGame> = serde_json::from_reader(GzDecoder::new(fs::File::open(path).unwrap())).unwrap();
    let words = |source: &str| match source {
        "RowText" => "Row Text",
        "Animation" => "Time Act",
        "ParamRule" => "Param Rule",
        "IncomingReference" => "Referenced By",
        "TextReference" => "Text Reference",
        "ParamReference" => "Param Reference",
        "Alias" => "Alias",
        _ => panic!("{source}"),
    };
    let mut wrong = Vec::new();
    for game in &games {
        let files = game.files();
        let world = World::open(game.game, files.iter().map(|(path, data)| (&**path, &data[..])));
        for run in &game.runs {
            world.generate("AllParams", false, run.options.clone()).unwrap();
            let found: Vec<_> = world.cells().iter().map(|cells| cells[..5].join(" | ")).collect();
            let expected = run.names.iter().map(|(param, _, id, name, source, detail)| {
                format!("{param} | {id} | {name} | {} | {detail}", words(source))
            });
            let expected: Vec<_> = expected.collect();
            let missing: Vec<_> = expected.iter().filter(|line| !found.contains(line)).collect();
            let more: Vec<_> = found.iter().filter(|line| !expected.contains(line)).collect();
            if (found.len(), missing.len(), more.len()) != (expected.len(), 0, 0) {
                let head = format!("{}, {}: {} for {}", game.game, run.name, found.len(), expected.len());
                let lines =
                    |all: &[&String]| all.iter().take(6).map(|line| format!("\n    {line}")).collect::<String>();
                wrong.push(format!(
                    "{head}\n  only C#: {}{}\n  only here: {}{}",
                    missing.len(),
                    lines(&missing),
                    more.len(),
                    lines(&more)
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
