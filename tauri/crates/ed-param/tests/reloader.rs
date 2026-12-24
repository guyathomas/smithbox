//! `tests/fixtures/reloader.json.gz` is made by `parity-app/Generators/ParamReloader.cs`: every offset file as C# reads it, and
//! the memory and code for giving items. The rest is made-up projects beside a made-up game with the offsets of the real ones.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::bank::{Bank, ParamBanks, ParamEditor};
use ed_param::edit_core::ParamViews;
use ed_param::reloader::calls::{give_code, item_table, sp_effect_code, GiveCall, GivenItem, Step};
use ed_param::reloader::offsets::{self, chosen, Argument, Place, ReloaderOffsets};
use flate2::read::GzDecoder;
use parking_lot::Mutex;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::services::ProjectExtension;
use sb_contract::*;
use sb_io::SoulsFile;
use sb_params::{DefType, FormatFlags1, FormatFlags2, Param, ParamDef, Value};
use sb_process::game_link::testing::{FakeComputer, FakeProcess, FakeProgram, ProcessCall};
use sb_process::game_link::{Pattern, Process, Processes, Region, ThreadOutcome};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Assets, Settings};
use serde_json::{json, Value as Json};

fn fixture() -> Vec<Json> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reloader.json.gz");
    serde_json::from_reader(GzDecoder::new(fs::File::open(path).unwrap())).unwrap()
}

fn game_of(folder: &str) -> ProjectType {
    let games = [ProjectType::DS1, ProjectType::DS1R, ProjectType::DS2S, ProjectType::DS3, ProjectType::SDT];
    let games = games.into_iter().chain([ProjectType::ER, ProjectType::NR, ProjectType::AC6]);
    games.into_iter().find(|game| game.folder() == folder).unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// As the fixture has it. `base` is what C# has instead of no offset.
fn place(place: &Place, none: Option<i32>) -> Json {
    // A pattern can't be looked into, but it matches what it is made of
    json!({
        "Relatives": place.relatives.iter().map(|relative| [relative.start, relative.end]).collect::<Vec<_>>(),
        "Offset": place.offset.or(none),
    })
}

fn assert_place(place_here: &Place, expected: &Json, none: Option<i32>, name: &str) {
    let bytes = expected["Pattern"].as_array().map(|bytes| {
        let text = bytes.iter().map(|byte| byte.as_i64().unwrap());
        let text = text.map(|byte| if byte < 0 { "??".to_owned() } else { format!("{byte:02X}") });
        Pattern::parse(&text.collect::<Vec<_>>().join(" ")).unwrap()
    });
    assert_eq!(place_here.pattern, bytes, "{name}");
    let mut expected = expected.clone();
    expected.as_object_mut().unwrap().remove("Pattern");
    assert_eq!(place(place_here, none), expected, "{name}");
}

#[test]
fn bindings() {
    assert_bindings("ed-param/reloader", ed_param::reloader::register);
}

#[test]
fn reads_the_offsets_as_csharp_does() {
    let files = fixture();
    assert_eq!(files.len(), 16);
    for file in files {
        let name = format!("{} {}", file["Game"], file["File"]);
        let all = offsets::offsets(game_of(file["Game"].as_str().unwrap()));
        let group = all.iter().find(|group| file["ExeVersion"] == group.exe_version.as_str()).expect(&name);
        assert_eq!(file["ExeName"], group.exe_name.as_str(), "{name}");
        let bases = file["Bases"].as_array().unwrap();
        assert_eq!(bases.len(), group.bases.len(), "{name}");
        for (base, expected) in group.bases.iter().zip(bases) {
            assert_place(&base.repository, &expected["Repository"], Some(0), &name);
            let slots = expected["Slots"].as_object().unwrap().keys().map(|param| {
                let slot = base
                    .slot(param)
                    .map(|(slot, map)| json!({ "Offset": slot, "Map": map, "MapName": map.map(offsets::map_name) }));
                (param.clone(), json!(slot))
            });
            let numbers = json!({
                "OuterPath": base.outer_path, "InnerPath": base.inner_path, "Count": base.count, "Rows": base.rows,
                "RowPointer": base.row_pointer, "RowSize": base.row_size, "MapId": base.map_id, "Params": base.params,
                "MapParams": base.map_params, "Categories": base.categories,
                "Slots": slots.collect::<BTreeMap<_, _>>(),
            });
            for (key, value) in numbers.as_object().unwrap() {
                assert_eq!(value, &expected[key], "{name} {key}");
            }

            assert_eq!(base.sp_effects.is_some(), !expected["SpEffects"].is_null(), "{name}");
            if let Some(give) = &base.sp_effects {
                let expected = &expected["SpEffects"];
                assert_place(&give.function, &expected["Func"], None, &name);
                assert_place(&give.manager, &expected["Manager"], None, &name);
                let here = json!([give.param, give.player_path, give.flag]);
                let there = ["Param", "PlayerPath", "Flag"].map(|key| expected[key].clone());
                assert_eq!(here, json!(there), "{name}");
                assert_eq!(give.xmm2.map(f64::from), expected["Xmm2"].as_f64(), "{name}");
            }
        }
    }
}

#[test]
fn gives_items_as_csharp_does() {
    let mut layouts = Vec::new();
    for file in fixture() {
        let name = format!("{} {}", file["Game"], file["File"]);
        let all = offsets::offsets(game_of(file["Game"].as_str().unwrap()));
        let group = all.iter().find(|group| file["ExeVersion"] == group.exe_version.as_str()).unwrap();
        for (base, expected) in group.bases.iter().zip(file["Bases"].as_array().unwrap()) {
            let expected = &expected["Items"];
            assert_eq!(base.items.is_some(), !expected.is_null(), "{name}");
            let Some(give) = &base.items else { continue };
            layouts.push(format!("{:?}", give.layout));
            assert_eq!(expected["Layout"], layouts.last().unwrap().as_str(), "{name}");
            assert_eq!(
                (expected["Most"].as_u64(), expected["Source"].as_i64()),
                (Some(give.most as u64), Some(give.source.into()))
            );
            assert_place(&give.function, &expected["Func"], None, &name);
            assert_place(&give.manager, &expected["Manager"], None, &name);
            for (prepare, expected) in give.prepares.iter().zip(expected["Prepares"].as_array().unwrap()) {
                assert_place(&prepare.lookup, &expected["Lookup"], None, &name);
                assert_place(&prepare.prepare, &expected["Prepare"], None, &name);
                let slots = prepare.slots.iter().map(|slot| {
                    json!({ "Field": slot.field, "Offset": slot.offset, "Kind": slot.kind, "Number": slot.number })
                });
                assert_eq!(json!(slots.collect::<Vec<_>>()), expected["Slots"], "{name}");
                let names = json!([
                    prepare.param,
                    prepare.pool_param,
                    prepare.pool_field,
                    prepare.weight_field,
                    prepare.value_param
                ]);
                let keys = ["Param", "SlotPoolParam", "SlotPoolField", "SlotPoolWeightField", "SlotValueParam"];
                assert_eq!(names, json!(keys.map(|key| expected[key].clone())), "{name}");
                assert_eq!(expected["HasSlots"], give.designer(&prepare.param).is_some(), "{name}");
            }

            let item = |i: i32| GivenItem {
                id: 0x4000_0000 + 1000 * i + 7,
                quantity: if i == 1 { 999 } else { 1 + i },
                durability: 50 * i - 1,
                gem: if i == 0 { -1 } else { 100 * i },
            };
            let items: Vec<_> = (0..give.most.min(3) as i32).map(item).collect();
            assert_eq!(expected["Table"], hex(&item_table(give, &items)), "{name}");

            let mut scratch = 0x5_0000_0000;
            let mut value = |argument: &Argument| match argument {
                Argument::Value(value) => *value,
                Argument::Scratch => {
                    scratch += 0x40;
                    scratch - 0x40
                }
            };
            let r9 = value(&give.r9);
            let stack: Vec<_> = give.stack.iter().map(value).collect();
            assert_eq!((&json!(r9), &json!(stack)), (&expected["R9"], &expected["Stack"]), "{name}");
            let steps = [
                Step::Call { function: 0x1_4000_2000, rcx: 0x4_0000_0000, rdx: 1234 },
                Step::Write { address: 0x2_0000_0010, value: -5 },
            ];
            let call = GiveCall {
                function: 0x1_4000_1000,
                manager: 0x1_4300_0008,
                table: 0x2_0000_0000,
                status: 0x3_0000_0000,
                r9,
                stack: &stack,
                steps: &[],
            };
            assert_eq!(expected["Code"], hex(&give_code(&call)), "{name}");
            assert_eq!(expected["CodeWithSteps"], hex(&give_code(&GiveCall { steps: &steps, ..call })), "{name}");
        }
    }
    layouts.sort();
    layouts.dedup();
    assert_eq!(layouts, ["Basic", "Descriptor", "Durability", "Gem", "Source"]);
}

/// The bytes as `PlayerSpEffectGive` has them.
#[test]
fn code_for_a_sp_effect() {
    let code = "4883EC28 48B9 8877665544332211 BA 39300000 41B8 01000000 48B8 0010004001000000 FFD0 4883C428 C3";
    assert_eq!(hex(&sp_effect_code(0x1_4000_1000, 0x1122_3344_5566_7788, 12345, 1, None)), code.replace(' ', ""));
    let code =
        "4883EC28 48B9 0800000000000000 BA FFFFFFFF 41B8 00000000 B8 0000803F 660F6ED0 48B8 0010004001000000 FFD0 \
                4883C428 C3";
    assert_eq!(hex(&sp_effect_code(0x1_4000_1000, 8, -1, 0, Some(1.0))), code.replace(' ', ""));
}

#[test]
fn the_offsets_of_the_running_version_come_first() {
    let all = offsets::offsets(ProjectType::ER);
    let with = |latest: bool, index: i32, version: &str| {
        let mut settings = Settings::default();
        settings.param_editor.ParamReloader_Use_Latest_Offset = latest;
        settings.param_editor.ParamReloader_Current_Offsets = index;
        chosen(&all, &settings, version).unwrap().exe_version.clone()
    };
    assert_eq!(with(true, 0, "2.2.3.0"), "2.2.3.0");
    assert_eq!(with(true, 0, "9.9.9.9"), "2.7.2.0", "the newest");
    assert_eq!(with(false, 1, "2.7.2.0"), "2.2.0.0", "the one that was chosen");
    assert_eq!(with(false, 893, "2.6.2.0"), "2.6.2.0", "chosen in a game with more of them");
    assert!(offsets::offsets(ProjectType::BB).is_empty());
}

// ---------------------------------------------------------------- A project beside its game

type Rows<'a> = &'a [(i32, &'a str, &'a [(&'a str, f64)])];

fn param(game: ProjectType, name: &str, version: u64, rows: Rows) -> Param {
    let defs = Assets::path("PARAM").join(game.folder()).join("Defs");
    // Some are called after their type
    let xml = fs::read(defs.join(format!("{name}.xml")));
    let xml = xml.or_else(|_| fs::read(defs.join(format!("{}.xml", name.trim_end_matches("Param"))))).unwrap();
    let def = Arc::new(ParamDef::from_xml(&xml, true).unwrap());
    let mut param = Param::from_paramdef(def, false, version).unwrap();
    if !matches!(game, ProjectType::DS1 | ProjectType::DS1R) {
        param.format_2d =
            FormatFlags1(FormatFlags1::FLAG01.0 | FormatFlags1::LONG_DATA_OFFSET.0 | FormatFlags1::OFFSET_PARAM_TYPE.0);
        param.format_2e =
            FormatFlags2(FormatFlags2::UNICODE_ROW_NAMES.0 | FormatFlags2::FLAG02.0 | FormatFlags2::FLAG04.0);
        param.paramdef_format_version = 203;
    }
    for (index, (id, name, values)) in rows.iter().enumerate() {
        param.add_row(param.new_row(*id, Some(*name).filter(|name| !name.is_empty()).map(str::to_owned))).unwrap();
        let size = param.row_size().unwrap() as usize;
        param.set_row_data(index, &vec![0; size]).unwrap();
        for (field, value) in *values {
            let column = *param.column(field).unwrap_or_else(|| panic!("{field}"));
            let value = Value::F64(*value).convert(column.display_type(), true).unwrap();
            param.set_value(index, &column, &value).unwrap();
        }
    }
    param
}

/// A game of byte arrays, with its params where the offsets say.
struct Memory {
    process: Arc<FakeProcess>,
    is_32_bit: bool,
    next: Mutex<u64>,
}

impl Memory {
    fn start(computer: &FakeComputer, game: ProjectType, id: u32, version: &str) -> Self {
        let all = offsets::offsets(game);
        let mut program = FakeProgram::new(all.exe_name(), version);
        program.skip_to(0x100);
        let group = group(game);
        // Where each pattern of the file leads to: a pointer for each base, and the functions into the code
        for (index, base) in group.bases.iter().enumerate() {
            if let Some(pattern) = raw(&group, index, "paramBaseAob") {
                let relative = raw(&group, index, "paramBaseAobRelativeOffset");
                let target = FakeProgram::global(Self::repository_at(index));
                match relative {
                    Some(relative) => program.matching(&pattern, &[(&relative, target)]),
                    // DS1 looks for the pointers themselves
                    None => continue,
                };
            }
            if base.items.is_some() {
                let manager = raw(&group, index, "itemGiveManagerAob").unwrap();
                let relative = raw(&group, index, "itemGiveManagerAobRelativeOffset").unwrap();
                program.matching(&manager, &[(&relative, FakeProgram::global(ITEM_MANAGER))]);
                program.matching(&raw(&group, index, "itemGiveFuncAob").unwrap(), &[]);
            }
            if base.sp_effects.is_some() {
                let give = &file(&group)["bases"][index]["spEffectGive"];
                let text = |key: &str| pattern_text(give[key].as_str().unwrap());
                let relative = give["chrManagerAobRelativeOffset"].as_str().unwrap();
                program.matching(&text("chrManagerAob"), &[(relative, FakeProgram::global(CHARACTERS))]);
                program.matching(&text("funcAob"), &[]);
            }
            for prepare in file(&group)["bases"][index]["itemGivePrepare"].as_array().into_iter().flatten() {
                for key in ["lookupFuncAob", "prepareFuncAob"] {
                    program.matching(&pattern_text(prepare[key].as_str().unwrap()), &[]);
                }
            }
        }
        let process = computer.start(program.start(id));
        Self { process, is_32_bit: game == ProjectType::DS1, next: Mutex::new(0x1000_0000) }
    }

    fn repository_at(index: usize) -> u64 {
        0x100 + 8 * index as u64
    }

    fn new_block(&self, bytes: Vec<u8>) -> u64 {
        let mut next = self.next.lock();
        let address = *next;
        *next += (bytes.len() as u64).next_multiple_of(0x1000) + 0x1000;
        self.process.put_region(address, bytes, Region::PRIVATE, Region::READ_WRITE);
        address
    }

    fn point(&self, at: u64, to: u64) {
        let bytes = to.to_le_bytes();
        self.process.poke(at, if self.is_32_bit { &bytes[..4] } else { &bytes });
    }

    /// Follows the pointers from an address, and makes the objects that aren't there yet.
    fn follow(&self, at: u64, steps: &[i32]) -> u64 {
        let mut at = at;
        for step in steps {
            let mut pointer = [0; 8];
            let size = if self.is_32_bit { 4 } else { 8 };
            assert!(self.process.read(at, &mut pointer[..size]));
            let mut object = u64::from_le_bytes(pointer);
            if object == 0 {
                object = self.new_block(vec![0; 0x20000]);
                self.point(at, object);
            }
            at = object + *step as u64;
        }
        at
    }

    /// Puts a param as it is in its file, which is how the games have it.
    fn put(&self, repository: u64, base: &offsets::Base, name: &str, param: &Param) -> u64 {
        let (slot, _) = base.slot(name).unwrap();
        let mut steps = base.outer_path.clone();
        steps.push(slot);
        steps.extend(&base.inner_path);
        let at = self.follow(repository, &steps);
        let address = self.new_block(param.to_bytes().unwrap());
        self.point(at, address);
        address
    }

    /// The param as the game has it now, read as a file.
    fn read(&self, address: u64, like: &Param) -> Vec<Vec<u8>> {
        let region = self.process.region(address).unwrap();
        let mut bytes = vec![0; region.size as usize];
        assert!(self.process.read(address, &mut bytes));
        let mut param = Param::from_bytes(&bytes).unwrap();
        param.apply_paramdef(like.applied_paramdef().unwrap().clone(), VERSION).unwrap();
        (0..param.rows().len()).map(|row| param.row_data(row).unwrap().to_vec()).collect()
    }
}

const VERSION: u64 = 11_601_000;
const ITEM_MANAGER: u64 = 0x200;
const CHARACTERS: u64 = 0x208;

fn group(game: ProjectType) -> ReloaderOffsets {
    chosen(&offsets::offsets(game), &Settings::default(), "").unwrap().clone()
}

/// The offsets as they are in their file, for the patterns.
fn file(group: &ReloaderOffsets) -> Json {
    let games = ["DS1", "DS1R", "DS2S", "DS3", "SDT", "ER", "NR", "AC6"];
    let files = games.iter().flat_map(|game| {
        fs::read_dir(Assets::path("PARAM").join(game).join("Param Reloader")).unwrap().map(|file| file.unwrap().path())
    });
    let mut all = files.map(|file| {
        let bytes = fs::read(file).unwrap();
        serde_json::from_slice::<Json>(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).unwrap()
    });
    all.find(|file| file["exeName"] == group.exe_name.as_str() && file["exeVersion"] == group.exe_version.as_str())
        .unwrap()
}

fn pattern_text(aob: &str) -> String {
    aob.replace("0x", "").replace(',', " ")
}

fn raw(group: &ReloaderOffsets, base: usize, key: &str) -> Option<String> {
    let file = file(group);
    let text = file["bases"][base][key].as_str().filter(|text| !text.is_empty())?;
    Some(if key.ends_with("Offset") { text.to_owned() } else { pattern_text(text) })
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    computer: Arc<FakeComputer>,
}

impl World {
    fn new(game: ProjectType, params: Vec<(&str, Param)>) -> Self {
        Self::on(game, params, true)
    }

    fn on(game: ProjectType, params: Vec<(&str, Param)>, has_games: bool) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-reloader-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("project")).unwrap();
        fs::create_dir_all(folder.join("game")).unwrap();
        // The other games keep them in files of their own kind, and nothing here selects rows in those
        let is_regulation = matches!(game, ProjectType::ER | ProjectType::NR);
        if is_regulation {
            let file = |(name, param): &(&str, Param)| {
                BinderFile::new(FileFlags::FLAG1, 0, Some(format!("{name}.param")), param.to_bytes().unwrap())
            };
            let binder =
                Bnd4 { files: params.iter().map(file).collect(), version: VERSION.to_string(), ..Bnd4::default() };
            fs::write(folder.join("game/regulation.bin"), binder.to_bytes().unwrap()).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        sb_process::register(&mut registry);
        ed_param::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let computer = Arc::new(FakeComputer::default());
        if has_games {
            host.shared.provide::<dyn Processes>(computer.clone());
        }
        let descriptor = Descriptor {
            project_guid: "test".to_owned(),
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_param_editor: true,
            ..Descriptor::default()
        };
        let extensions = host.shared.services::<dyn ProjectExtension>();
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            if !is_regulation {
                let mut banks = ParamBanks::default();
                banks.primary = Bank::of_params(params.into_iter().map(|(name, param)| (name.to_owned(), param)));
                project.parts.insert(banks);
                project.parts.insert(ParamViews::default());
            }
            extensions.iter().try_for_each(|extension| extension.opened(&host, project))
        };
        let id = host.add_project(fill).unwrap();
        if is_regulation {
            ParamEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        }
        Self { host, id, folder, computer }
    }

    fn call(&self, name: &str, args: Json) -> Json {
        let call = Call { name: format!("param/{name}"), project: Some(self.id), args };
        let answer = self.host.call(call).unwrap_or_else(|error| panic!("{name}: {error}"));
        serde_json::from_str(&answer.into_json().unwrap()).unwrap()
    }

    /// Those that fail give their message.
    fn task(&self, name: &str, args: Json) -> std::result::Result<Json, String> {
        let task = TaskId(self.call(name, args).as_u64().unwrap() as u32);
        let answer = self.host.shared.tasks().wait(task).map_err(|error| error.message)?;
        Ok(serde_json::from_str(&answer.into_json().unwrap()).unwrap())
    }

    fn reload(&self, all: bool) -> std::result::Result<Json, String> {
        self.task("reloader/reload", json!({ "view": 0, "all": all }))
    }

    fn select(&self, param: &str, ids: &[i32]) {
        let read = |project: &Project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
            let uid = |id: &i32| doc.row_uid(doc.rows_with_id(*id).next().unwrap());
            Ok((doc.id, ids.iter().map(uid).collect::<Vec<_>>()))
        };
        let (doc, rows) = self.host.read_project(self.id, read).unwrap();
        self.call("view/select-param", json!({ "view": 0, "param": doc }));
        self.call("view/select-rows", json!({ "view": 0, "rows": rows, "mode": "Replace", "active": rows.first() }));
    }

    fn give_panel(&self) -> Json {
        self.call("give/panel", json!({ "view": 0 }))
    }

    /// With what isn't said as it is at first.
    fn give(&self, choices: Json) -> std::result::Result<Json, String> {
        let mut args = json!({ "view": 0, "quantity": 1, "upgrade": 0, "gem": -1, "durability": -1, "slots": [] });
        args.as_object_mut().unwrap().extend(choices.as_object().unwrap().clone());
        self.task("give/items", args)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

const NOTHING: &[(&str, f64)] = &[];

#[test]
fn reloads_the_params_of_elden_ring() {
    let game = ProjectType::ER;
    let here = param(
        game,
        "EquipParamWeapon",
        VERSION,
        &[
            (1000, "Dagger", &[("weight", 1.5), ("sellValue", 100.0), ("disableParam_NT", 1.0), ("gemMountType", 2.0)]),
            (2000, "", &[("correctStrength", 30.0)]),
            // Two with one ID
            (2000, "", &[("correctStrength", 40.0)]),
            (9000, "Only here", &[("weight", 9.0)]),
        ],
    );
    let there = param(
        game,
        "EquipParamWeapon",
        VERSION,
        &[
            (1000, "", &[("weight", 2.5), ("sellValue", 100.0)]),
            (2000, "", &[("correctStrength", 30.0)]),
            (2000, "", &[("correctStrength", 30.0)]),
        ],
    );
    let effects = param(game, "SpEffectParam", VERSION, &[(10, "", &[("effectEndurance", 5.0)])]);
    let world = World::new(game, vec![("EquipParamWeapon", here.clone()), ("SpEffectParam", effects.clone())]);
    let panel = world.call("reloader/panel", json!({ "view": 0 }));
    assert_eq!(
        (&panel["isSupported"], &panel["unavailable"], &panel["param"]),
        (&json!(true), &json!(null), &json!(null))
    );
    assert_eq!(world.reload(false).unwrap_err(), "No param is selected for the Param Reloader.");
    assert!(world.reload(true).unwrap_err().contains("eldenring.exe"), "it isn't running");

    let group = group(game);
    let memory = Memory::start(&world.computer, game, 1, "2.7.2.0");
    let repository = FakeProgram::global(Memory::repository_at(0));
    world.select("EquipParamWeapon", &[1000]);
    let nothing = world.reload(false).unwrap();
    assert_eq!(
        nothing["problems"],
        json!(["ParamType EquipParamWeapon has an invalid offset or no rows for the Param Reloader."])
    );

    let weapons = memory.put(repository, &group.bases[0], "EquipParamWeapon", &there);
    // What a param has as bytes or text stays as the game has it, which this shows
    let list = *here.columns().iter().find(|column| column.array_length() > 1).unwrap();
    assert_eq!(list.display_type(), DefType::Dummy8);
    let row = i32::from_le_bytes(memory.process.peek(weapons + 0x40 + 8)) as u64;
    memory.process.poke(weapons + row + u64::from(list.byte_offset()), &[0xAB]);
    memory.process.take_calls();

    assert_eq!(world.reload(false).unwrap(), json!({ "params": 1, "fields": 4, "problems": [] }));
    let mut expected: Vec<_> = (0..3).map(|row| here.row_data(row).unwrap().to_vec()).collect();
    expected[0][list.byte_offset() as usize] = 0xAB;
    assert_eq!(memory.read(weapons, &here), expected);
    // Only what differed was written, each by itself
    let writes = memory.process.take_calls();
    assert_eq!(writes.len(), 4);
    assert!(
        writes.iter().all(|call| matches!(call, ProcessCall::Write { bytes, .. } if bytes.len() <= 4)),
        "{writes:?}"
    );

    // The second one isn't in the game yet
    let all = world.reload(true).unwrap();
    assert_eq!(all["fields"], 0);
    assert_eq!(all["problems"].as_array().unwrap().len(), 1);
    let address = memory.put(
        repository,
        &group.bases[0],
        "SpEffectParam",
        &param(game, "SpEffectParam", VERSION, &[(10, "", NOTHING)]),
    );
    assert_eq!(world.reload(true).unwrap(), json!({ "params": 2, "fields": 1, "problems": [] }));
    assert_eq!(memory.read(address, &effects), [effects.row_data(0).unwrap()]);

    // A row that was removed here ends the param there, as the rest may be something else
    let rows: Rows = &[(1000, "", NOTHING), (1500, "", NOTHING), (2000, "", NOTHING)];
    memory.put(repository, &group.bases[0], "EquipParamWeapon", &param(game, "EquipParamWeapon", VERSION, rows));
    let result = world.reload(false).unwrap();
    assert_eq!((&result["params"], &result["fields"]), (&json!(1), &json!(4)));
    assert!(result["problems"][0]
        .as_str()
        .unwrap()
        .starts_with("ParamType EquipParamWeapon: row 1500 index 1 is in memory"));

    memory.process.end();
    assert!(world.reload(false).unwrap_err().contains("eldenring.exe"));
}

/// The first version has a pattern, and the running one doesn't.
#[test]
fn a_game_without_the_pattern() {
    let rows: Rows = &[(1, "", NOTHING)];
    let world =
        World::new(ProjectType::ER, vec![("SpEffectParam", param(ProjectType::ER, "SpEffectParam", VERSION, rows))]);
    let mut program = FakeProgram::new("eldenring.exe", "3.0.0.0");
    program.skip_to(0x100);
    world.computer.start(program.start(1));
    let result = world.reload(true).unwrap();
    assert_eq!(result["params"], 0);
    let problem = "The Param Reloader can't reload SpEffectParam because the given AOB wasn't found.";
    assert_eq!(result["problems"], json!([problem]));
}

/// DS1 is a program of 32 bits that the link itself knows nothing about, and has a param in a place of its own.
#[test]
fn reloads_the_params_of_dark_souls() {
    let game = ProjectType::DS1;
    let rows: Rows = &[(100, "", &[("hp", 500.0)])];
    let npcs = param(game, "NpcParam", 0, rows);
    let throws = param(game, "ThrowParam", 0, &[(7, "", &[("Dist", 2.5)])]);
    let world = World::new(game, vec![("NpcParam", npcs.clone()), ("ThrowParam", throws.clone())]);
    let group = group(game);
    let base = &group.bases[0];

    let memory = Memory::start(&world.computer, game, 1, "1.0.2.0");
    // The pattern is made of the pointers to the repositories: their last bytes are known
    let table = FakeProgram::global(0x400);
    for (index, last) in [0x10_u64, 0xF0, 0x00, 0x10, 0x30, 0x10, 0x40, 0xB0].into_iter().enumerate() {
        let address = memory.new_block(vec![0; 0x20000]) + last;
        memory.point(table + 4 * index as u64, address);
    }
    let old = param(game, "NpcParam", 0, &[(100, "", &[("hp", 1.0)])]);
    let npc_address = memory.put(table, base, "NpcParam", &old);
    let old = param(game, "ThrowParam", 0, &[(7, "", NOTHING)]);
    let throw_address = memory.put(table + 0x10, base, "ThrowParam", &old);
    assert_eq!(world.reload(true).unwrap(), json!({ "params": 2, "fields": 2, "problems": [] }));
    for (address, param) in [(npc_address, npcs), (throw_address, throws)] {
        assert_eq!(memory.read(address, &param), [param.row_data(0).unwrap()]);
    }
}

/// DS2S has the params of the loaded map in a second place, and nothing to look for: only distances.
#[test]
fn reloads_the_params_of_the_loaded_map() {
    let game = ProjectType::DS2S;
    let (loaded, other) = ("generatorparam_m10_04_00_00", "generatorparam_m10_02_00_00");
    let def = fs::read_dir(Assets::path("PARAM/DS2S/Defs")).unwrap().map(|file| file.unwrap().file_name());
    let def = def.map(|name| name.to_string_lossy().into_owned());
    let def = def.into_iter().find(|name| name.to_lowercase().starts_with("generator_param.")).unwrap();
    let def = def.trim_end_matches(".xml");
    let empty = param(game, def, 0, &[(5, "", NOTHING)]);
    let field = empty.columns().iter().find(|column| column.array_length() == 1 && !column.is_bit_field()).unwrap();
    let field = field.field(empty.applied_paramdef().unwrap()).unwrap().internal_name.clone();
    let new = param(game, def, 0, &[(5, "", &[(field.as_str(), 3.0)])]);
    let world = World::new(game, vec![(loaded, new.clone()), (other, new.clone())]);

    let memory = Memory::start(&world.computer, game, 1, "1.0.3.0");
    let group = group(game);
    let base = &group.bases[1];
    let repository = FakeProgram::BASE + base.repository.offset.unwrap() as u64;
    memory.process.put_region(repository & !0xFFF, vec![0; 0x1000], Region::PRIVATE, Region::READ_WRITE);
    let address = memory.put(repository, base, loaded, &empty);
    let mut steps = base.outer_path.clone();
    steps.push(base.map_id.unwrap());
    memory.process.poke(memory.follow(repository, &steps), &0x0A04_0000_u32.to_le_bytes());
    let result = world.reload(true).unwrap();
    assert_eq!((&result["params"], &result["fields"]), (&json!(1), &json!(1)));
    let skipped = "Skipped 1 map params for maps that aren't loaded (the game has map m10_04_00_00 loaded).";
    assert_eq!(result["problems"], json!([skipped]));
    assert_eq!(memory.read(address, &new), [new.row_data(0).unwrap()]);
}

/// The number of 8 bytes at a place in the code of a thread.
fn number(process: &FakeProcess, at: u64) -> u64 {
    u64::from_le_bytes(process.peek(at))
}

#[test]
fn gives_a_weapon_and_a_sp_effect() {
    let game = ProjectType::ER;
    let weapons: Rows = &[
        (1_000_000, "Dagger", &[("gemMountType", 2.0), ("reinforceShopCategory", 1.0)]),
        (2_000_000, "Torch", NOTHING),
    ];
    let customs: Rows = &[
        (10, "Made", &[("baseWepId", 1_000_000.0), ("gemId", 40.0), ("reinforceLv", 3.0)]),
        (11, "Broken", &[("baseWepId", 5.0)]),
    ];
    let of = |name, rows| (name, param(game, name, VERSION, rows));
    let goods: Vec<_> = (0..12).map(|id| (id, "", NOTHING)).collect();
    let world = World::new(
        game,
        vec![
            of("EquipParamWeapon", weapons),
            of("EquipParamCustomWeapon", customs),
            of("EquipParamGoods", &goods),
            of("EquipParamGem", &[(40, "Kick", NOTHING), (50, "", NOTHING)]),
            of("SpEffectParam", &[(77, "Haste", NOTHING)]),
        ],
    );
    let panel = world.give_panel();
    assert_eq!((&panel["items"]["hasParam"], &panel["items"]["row"]), (&json!(false), &json!(null)));
    assert_eq!(panel["items"]["params"].as_array().unwrap().len(), 6);
    assert_eq!(world.give(json!({})).unwrap_err(), "No param selected for Item Gib.");

    world.select("EquipParamWeapon", &[1_000_000, 2_000_000]);
    let items = &world.give_panel()["items"];
    assert_eq!(items["row"]["label"], "1000000 Dagger");
    let shown = ["selected", "upgrades", "hasGem", "hasDurability", "designer"].map(|key| items[key].clone());
    assert_eq!(json!(shown), json!([1, 25, true, false, null]));
    assert_eq!(world.call("give/gems", json!(null))[0], json!({ "value": "40", "label": "40 Kick" }));

    let memory = Memory::start(&world.computer, game, 1, "2.7.2.0");
    let given = Arc::new(Mutex::new(Vec::new()));
    let seen = given.clone();
    memory.process.on_thread(move |process, start| {
        // Where give_code puts the addresses of the table and the status
        let (table, status) = (number(process, start + 19), number(process, start + 29));
        assert_eq!(process.peek_i32(status), -1);
        let count = process.peek_i32(table);
        let item = |index: i32| [0, 4, 8, 12].map(|at| process.peek_i32(table + 4 + index as u64 * 16 + at));
        seen.lock().push((0..count).map(item).collect::<Vec<_>>());
        ThreadOutcome::Finished(0)
    });
    let not_ready = "The game's item manager isn't ready yet. Load a character, then try again.";
    assert_eq!(world.give(json!({})).unwrap_err(), not_ready);
    memory.point(FakeProgram::global(ITEM_MANAGER), 0x1234);

    // Too many upgrades and items
    assert_eq!(world.give(json!({ "quantity": 5000, "upgrade": 30, "gem": 40 })).unwrap(), 1);
    assert_eq!(std::mem::take(&mut *given.lock()), [[[1_000_025, 999, -1, 40]]]);
    // This one has neither upgrades nor an Ash of War
    world.select("EquipParamWeapon", &[2_000_000]);
    world.give(json!({ "upgrade": 5, "gem": 40 })).unwrap();
    assert_eq!(std::mem::take(&mut *given.lock()), [[[2_000_000, 1, -1, -1]]]);
    // A custom one is given as the weapon it is made of
    world.select("EquipParamCustomWeapon", &[10]);
    world.give(json!({ "upgrade": 5 })).unwrap();
    assert_eq!(std::mem::take(&mut *given.lock()), [[[1_000_003, 1, -1, 40]]]);
    world.select("EquipParamCustomWeapon", &[11]);
    assert_eq!(world.give(json!({})).unwrap_err(), "EquipParamWeapon with ID 5 wasn't found.");
    // Ten at a time
    world.select("EquipParamGoods", &(0..12).collect::<Vec<_>>());
    assert_eq!(world.give_panel()["items"]["selected"], 12);
    assert_eq!(world.give(json!({ "quantity": 2 })).unwrap(), 12);
    let calls = std::mem::take(&mut *given.lock());
    assert_eq!(calls.iter().map(Vec::len).collect::<Vec<_>>(), [10, 2]);
    assert_eq!(calls[1][1], [0x4000_0000 + 11, 2, -1, -1]);
    let left: Vec<_> = memory.process.take_calls();
    let count = |is: fn(&ProcessCall) -> bool| left.iter().filter(|call| is(call)).count();
    assert_eq!(
        count(|call| matches!(call, ProcessCall::Allocate { .. })),
        count(|call| matches!(call, ProcessCall::Free { .. }))
    );

    // The SpEffect
    assert_eq!(world.give_panel()["spEffects"], json!({ "param": "SpEffectParam", "hasParam": false, "row": null }));
    let give = || world.task("give/sp-effect", json!({ "view": 0 }));
    assert_eq!(give().unwrap_err(), "Select a row in SpEffectParam.");
    world.select("SpEffectParam", &[77]);
    assert_eq!(world.give_panel()["spEffects"]["row"]["label"], "77 Haste");
    assert_eq!(give().unwrap_err(), "The player character isn't loaded yet. Load a character, then try again.");
    let path = group(game).sp_effects().unwrap().player_path.clone();
    let player = memory.follow(FakeProgram::global(CHARACTERS), &path);
    memory.point(player, 0x5566_7788);
    memory.process.on_thread(|process, start| {
        assert_eq!((number(process, start + 6), process.peek_i32(start + 15)), (0x5566_7788, 77));
        ThreadOutcome::TimedOut
    });
    let late =
        "The game hasn't finished what it was asked for within 30 seconds. Wait until it goes on, or restart it.";
    assert_eq!(give().unwrap_err(), late);
    memory.process.take_calls();
    assert_eq!(give().unwrap_err(), late);
    assert_eq!(memory.process.take_calls(), [], "nothing else runs meanwhile");
    memory.process.finish_threads();
    memory.process.on_thread(|_, _| ThreadOutcome::NotStarted(5));
    assert_eq!(give().unwrap_err(), "The game didn't start what it was asked for (error 5).");
    memory.process.on_thread(|_, _| ThreadOutcome::Finished(0));
    assert_eq!(give().unwrap(), "Applied SpEffect 77 to the player.");
}

/// Calls by a distance that is from another version would crash the game.
#[test]
fn gives_nothing_in_an_unknown_version() {
    let game = ProjectType::ER;
    let world =
        World::new(game, vec![("EquipParamGoods", param(game, "EquipParamGoods", VERSION, &[(1, "", NOTHING)]))]);
    world.select("EquipParamGoods", &[1]);
    let start = |id, version| {
        let mut program = FakeProgram::new("eldenring.exe", version);
        program.skip_to(0x100);
        world.computer.start(program.start(id))
    };
    let process = start(1, "3.0.0.0");
    let error = world.give(json!({})).unwrap_err();
    assert!(error.starts_with("The running game is version 3.0.0.0, but the selected"), "{error}");
    assert_eq!(process.take_calls(), []);
    process.end();
    // In that version the distances hold
    let process = start(2, "2.7.2.0");
    let manager = FakeProgram::BASE + group(game).bases[0].items.as_ref().unwrap().manager.offset.unwrap() as u64;
    process.put_region(manager & !0xFFF, vec![1; 0x1000], Region::PRIVATE, Region::READ_WRITE);
    assert_eq!(world.give(json!({})).unwrap(), 1);
}

#[test]
fn designs_a_relic() {
    let game = ProjectType::NR;
    let relics: Rows = &[
        (100, "Relic", &[("attachEffectTableId_1", 900.0), ("attachEffectTableId_curse1", 901.0)]),
        (200, "Plain", &[("attachEffectTableId_1", -1.0)]),
    ];
    let pools: Rows = &[
        (900, "", &[("attachEffectId", 7000.0), ("chanceWeight", 30.0)]),
        (900, "", &[("attachEffectId", 7001.0), ("chanceWeight", 1.0)]),
        (900, "", &[("attachEffectId", 7000.0), ("chanceWeight", 5.0)]),
        (901, "", &[("attachEffectId", 8000.0), ("chanceWeight", 2.0)]),
        (902, "", &[("attachEffectId", 8001.0)]),
    ];
    let values: Rows =
        &[(7000, "Strong", NOTHING), (7001, "", NOTHING), (8000, "Weak", NOTHING), (8001, "Rare", NOTHING)];
    let of = |name, rows| (name, param(game, name, VERSION, rows));
    let world = World::new(
        game,
        vec![of("EquipParamAntique", relics), of("AttachEffectTableParam", pools), of("AttachEffectParam", values)],
    );
    world.select("EquipParamAntique", &[100, 200]);
    let items = world.give_panel()["items"].clone();
    assert_eq!(items["selected"], 2);
    let slots = json!([
        { "field": "attachEffectTableId_1", "name": "Effect 1", "pool": 900 },
        { "field": "attachEffectTableId_curse1", "name": "Curse 1", "pool": 901 },
    ]);
    assert_eq!(items["designer"], json!({ "missing": null, "slots": slots }));
    let values =
        |any: bool| world.call("give/values", json!({ "view": 0, "field": "attachEffectTableId_1", "any": any }));
    let choice = |value: &str, label: &str| json!({ "value": value, "label": label });
    assert_eq!(values(false), json!([choice("7000", "7000 Strong (weight 30)"), choice("7001", "7001 (weight 1)")]));
    assert_eq!(values(true).as_array().unwrap().len(), 4);

    let memory = Memory::start(&world.computer, game, 1, "1.3.3.0");
    memory.point(FakeProgram::global(ITEM_MANAGER), 0x1234);
    let codes = Arc::new(Mutex::new(Vec::new()));
    let seen = codes.clone();
    memory.process.on_thread(move |process, start| {
        let mut code = vec![0; 0x100];
        assert!(process.read(start, &mut code));
        // Behind the frame come the lookup and the preparation: 32 bytes each
        assert_eq!(number(process, start + 16), 100, "the row");
        let descriptor = number(process, start + 48);
        seen.lock().push((process.peek_i32(descriptor), code, descriptor));
        ThreadOutcome::Finished(0)
    });
    let slot = |field: &str, value: i32| json!({ "field": field, "value": value });
    let slots =
        [slot("attachEffectTableId_1", 7001), slot("attachEffectTableId_curse1", -1), slot("attachEffectTableId_2", 5)];
    // Only the one that is shown, since the choices are for its slots
    assert_eq!(world.give(json!({ "slots": slots })).unwrap(), 1);
    let (id, code, descriptor) = codes.lock().pop().unwrap();
    assert_eq!(id, i32::MIN + 100);
    let write = |at: u64, value: i32| {
        let mut code = vec![0x48, 0xB8];
        code.extend((descriptor + at).to_le_bytes());
        code.extend([0xC7, 0x00]);
        code.extend(value.to_le_bytes());
        code
    };
    assert_eq!(code[4 + 64..][..32], [write(0x08, 7001), write(0x30, -1)].concat());
    assert_eq!(code[4 + 96..][..2], [0x48, 0xB8], "the arguments, and no third value");

    // One at a time
    memory.process.on_thread(|_, _| ThreadOutcome::Finished(0));
    assert_eq!(world.give(json!({})).unwrap(), 2);
    let calls = memory.process.take_calls();
    assert_eq!(calls.iter().filter(|call| matches!(call, ProcessCall::RunThread { .. })).count(), 3);
}

#[test]
fn a_system_without_games() {
    let game = ProjectType::ER;
    let world =
        World::on(game, vec![("SpEffectParam", param(game, "SpEffectParam", VERSION, &[(1, "", NOTHING)]))], false);
    let panel = world.call("reloader/panel", json!({ "view": 0 }));
    // On Windows there is always one
    if cfg!(not(windows)) {
        let why = panel["unavailable"].as_str().unwrap().to_owned();
        assert_eq!(world.give_panel()["unavailable"], why);
        assert_eq!(world.reload(true).unwrap_err(), why);
    }
}
