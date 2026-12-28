//! `tests/fixtures/param_bank` is made by `parity-app/Generators/ParamBank.cs`: small projects of every game, what C# loads
//! from them, and the files it saves after an edit.

#[path = "../../sb-project/tests/common/game_data.rs"]
mod game_data;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;

use ed_param::bank::{load_other, Against, MapParam, ParamBanks, ParamDoc, ParamEditor};
use sb_containers::{oodle, Bnd3, Bnd4, DcxType, Game};
use sb_contract::*;
use sb_edit::testing::assert_undo;
use sb_edit::*;
use sb_io::SoulsFile;
use sb_params::{DetachedRow, Param, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{english, ProjectFiles};
use sb_settings::{ParamEditorSettings, ParamSaveCompressionType, Settings};
use serde::Deserialize;

#[path = "param_bank/ds3_merge.rs"]
mod ds3_merge;
#[path = "param_bank/duplicates.rs"]
mod duplicates;

#[path = "param_bank/editor_rows.rs"]
mod editor_rows;

const HISTORY: HistoryId = HistoryId { editor: "param", view: 0 };

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    settings: BTreeMap<String, serde_json::Value>,
    is_wrong: bool,
    files: BTreeMap<String, String>,
    loaded: Loaded,
    edits: Vec<EditOf>,
    saved: BTreeMap<String, String>,
    loaded_again: Loaded,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Loaded {
    params: Vec<LoadedParam>,
    stays: BTreeMap<String, String>,
    vanilla_count: usize,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LoadedParam {
    name: String,
    r#type: String,
    rows: Vec<String>,
    data: String,
    changed: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EditOf {
    param: String,
    #[serde(default)]
    data: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    field: String,
}

fn fixture(name: &str) -> Case {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/param_bank").join(format!("{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn from_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|l| *l == letter).unwrap() as u32;
    let mut data = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn from_hex(text: &str) -> Vec<u8> {
    text.as_bytes().chunks(2).map(|two| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16).unwrap()).collect()
}

fn settings_of(values: &BTreeMap<String, serde_json::Value>) -> ParamEditorSettings {
    let mut settings = ParamEditorSettings::default();
    for (name, value) in values {
        let is_on = value.as_bool().unwrap_or_default();
        match name.as_str() {
            "ParamEditor_Row_Name_Strip_DS2" => settings.ParamEditor_Row_Name_Strip_DS2 = is_on,
            "ParamEditor_Row_Name_Strip_ER" => settings.ParamEditor_Row_Name_Strip_ER = is_on,
            "ParamEditor_Stripped_Row_Name_Load_ER" => settings.ParamEditor_Stripped_Row_Name_Load_ER = is_on,
            "ParamEditor_Loose_Param_Mode_DS2" => settings.ParamEditor_Loose_Param_Mode_DS2 = is_on,
            "ParamEditor_Loose_Param_Mode_DS3" => settings.ParamEditor_Loose_Param_Mode_DS3 = is_on,
            "ParamEditor_Repack_Loose_Params_DS2" => settings.ParamEditor_Repack_Loose_Params_DS2 = is_on,
            "ParamEditor_Allow_Unmodified_Save" => settings.ParamEditor_Allow_Unmodified_Save = is_on,
            "ParamEditor_CompressionOverride" => {
                settings.ParamEditor_CompressionOverride = ParamSaveCompressionType(value.as_i64().unwrap() as i32);
            }
            _ => panic!("{name}"),
        }
    }
    settings
}

/// A project in a folder of its own.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    fn new(game: ProjectType, settings: ParamEditorSettings, files: &BTreeMap<String, Vec<u8>>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-bank-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let game_folder = folder.join("game");
        Self::open(game, settings, folder, &game_folder)
    }

    fn open(game: ProjectType, settings: ParamEditorSettings, folder: PathBuf, game_folder: &Path) -> Self {
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("ed-param/bank", ed_param::bank::register);
        registry.module("ed-param/merge", ed_param::merge::register);
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        host.shared.update::<Settings, _>(|all| all.param_editor = settings);
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: game_folder.display().to_string(),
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
        Self { host, id, folder }
    }

    fn of(case: &Case) -> Self {
        let game: ProjectType =
            serde_json::from_value(serde_json::Value::String(case.game.clone())).unwrap_or_else(|_| {
                (0..100).filter_map(ProjectType::from_number).find(|game| game.folder() == case.game).unwrap()
            });
        let files = case.files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect();
        Self::new(game, settings_of(&case.settings), &files)
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn load(&self) -> Result<()> {
        ParamEditor.load(&self.cx())
    }

    fn save(&self) -> SaveReport {
        ParamEditor.save(&self.cx(), SaveScope::All).unwrap()
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &ParamBanks) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<ParamBanks>()?))).unwrap()
    }

    fn set_settings(&self, change: impl FnOnce(&mut ParamEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.param_editor));
    }

    fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| ParamEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }

    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        fn add(folder: &Path, root: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    add(&path, root, files);
                } else {
                    let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
                    files.insert(name, fs::read(&path).unwrap());
                }
            }
        }
        let mut files = BTreeMap::new();
        add(&self.folder, &self.folder, &mut files);
        files
    }

    /// Changes the third row of a param and names its first one, as the generator does.
    fn change(&self, param: &str) {
        self.edit(|project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
            let mut data = doc.param().row_data(2)?.to_vec();
            data[0] ^= 1;
            let action = Change { doc: doc.id, data, name: Some("renamed 名".to_owned()) };
            project.execute(HISTORY, Box::new(action)).map(drop)
        });
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Swaps the data of the third row and the name of the first.
struct Change {
    doc: DocId,
    data: Vec<u8>,
    name: Option<String>,
}

impl Action for Change {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        let mut doc = project.parts.get_mut::<ParamBanks>()?.edit(self.doc)?;
        let (first, third) = (doc.doc().row_uid(0), doc.doc().row_uid(2));
        self.data = doc.set_data(third, &self.data)?;
        self.name = doc.set_name(first, self.name.take())?;
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::These(vec![first, third]), reveal: None })
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.apply(project, true)
    }
    fn describe(&self) -> Description {
        Description::new("change")
    }
}

/// Sets the first field of a stay param with that name.
struct ChangeStay(DocId, String, Value);

impl Action for ChangeStay {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<ParamBanks>()?;
        let stay = banks.stay_param(self.0 .0).unwrap();
        let of_name = |column: &&sb_params::Column| column.field(stay.def()).unwrap().internal_name == self.1;
        let (column, uid) = (stay.columns().iter().find(of_name).copied().unwrap(), stay.uid);
        self.2 = banks.edit_stay(self.0, &column, &self.2)?;
        Ok(Changes { docs: vec![self.0], ids: ChangedIds::These(vec![uid]), reveal: None })
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.apply(project, true)
    }
    fn describe(&self) -> Description {
        Description::new("change")
    }
}

fn loaded(banks: &ParamBanks) -> Loaded {
    let of_doc = |doc: &ParamDoc| {
        let param = doc.param();
        let changed = banks.changed_rows(doc.id, Against::Vanilla);
        let bytes = (0..param.rows().len()).flat_map(|row| param.row_data(row).unwrap().to_vec());
        let hash =
            bytes.fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
        LoadedParam {
            name: doc.name.clone(),
            r#type: param.param_type.clone().unwrap(),
            rows: param.rows().iter().map(|r| format!("{}:{}", r.id, r.name.as_deref().unwrap_or_default())).collect(),
            data: format!("{hash:016x}"),
            changed: (0..doc.rows().len()).filter(|index| changed.contains(&doc.row_uid(*index))).collect(),
        }
    };
    let mut params: Vec<_> = banks.primary.docs().map(of_doc).collect();
    params.sort_by(|a, b| a.name.cmp(&b.name));
    let stays = banks.primary.stay_params().iter().map(|stay| (stay.name.clone(), hex(stay.data()))).collect();
    Loaded { params, stays, vanilla_count: banks.vanilla.docs().len() }
}

/// What a file has in it, and how it is packed: C# and this program compress to different bytes.
fn content(game: &str, path: &str, data: &[u8]) -> (DcxType, bool, Vec<u8>) {
    let game = match game {
        "ER" => Some(Game::Er),
        "NR" => Some(Game::Nr),
        "AC6" => Some(Game::Ac6),
        "DS3" => Some(Game::Ds3),
        _ => None,
    };
    let is_plain = sb_containers::is_dcx(data) || Bnd4::is(data) || Bnd3::is(data);
    if (path.ends_with("regulation.bin") || path.ends_with("Data0.bdt")) && !is_plain {
        let (binder, compression) =
            sb_containers::decrypt_regulation(data, game.unwrap(), &Default::default()).unwrap();
        return (compression, true, binder.to_bytes().unwrap());
    }
    let (mut plain, compression) = if sb_containers::is_dcx(data) {
        sb_containers::decompress(data).unwrap()
    } else {
        (data.to_vec(), DcxType::None)
    };
    if path.ends_with(".json") {
        // C# writes the line endings of the system it runs on
        plain.retain(|&byte| byte != b'\r');
    }
    if path.ends_with("gameparam_dlc2.parambnd.dcx") {
        // Has the time it was made
        plain[0x18..0x20].fill(0);
    }
    (compression, false, plain)
}

/// Everything C# does, for every game, but for its bugs: loading, editing, saving, loading again.
fn check(name: &str, own_files: &[&str]) {
    let case = fixture(name);
    let world = World::of(&case);
    world.load().unwrap_or_else(|error| panic!("{name}: {error}"));
    assert_eq!(world.read(|_, banks| loaded(banks)), case.loaded, "{name}");
    assert!(world.unsaved().is_empty(), "{name}");
    let is_always = case.settings.contains_key("ParamEditor_Allow_Unmodified_Save");
    if !is_always {
        assert_eq!(world.save(), SaveReport::default(), "{name}");
    }

    for edit in &case.edits {
        world.edit(|project| {
            let banks = project.parts.get::<ParamBanks>()?;
            let action: Box<dyn Action> = match banks.primary.get(&edit.param) {
                Some(doc) => {
                    Box::new(Change { doc: doc.id, data: from_hex(&edit.data), name: Some(edit.name.clone()) })
                }
                None => {
                    let stay = banks.primary.stay_params().iter().find(|stay| stay.name == edit.param).unwrap();
                    let column =
                        stay.columns().iter().find(|c| c.field(stay.def()).unwrap().internal_name == edit.field);
                    Box::new(ChangeStay(stay.id, edit.field.clone(), column.unwrap().parse_value("7")?))
                }
            };
            assert_undo(project, HISTORY, action, |project| {
                let banks = project.parts.get::<ParamBanks>().unwrap();
                (loaded(banks), banks.primary.docs().map(|doc| doc.rows().to_vec()).collect::<Vec<_>>())
            });
            Ok(())
        });
    }
    assert_eq!(world.unsaved().len(), case.edits.len(), "{name}");
    let edited = world.read(|_, banks| loaded(banks));
    let before = world.files();
    let report = world.save();
    assert!(report.failed.is_empty() && report.warnings.is_empty(), "{name}: {report:?}");
    assert!(world.unsaved().is_empty(), "{name}");
    assert_eq!(world.read(|_, banks| loaded(banks)), edited, "{name}: a save changes nothing in memory");

    let after = world.files();
    let written: BTreeSet<_> =
        after.iter().filter(|(path, data)| before.get(*path) != Some(data)).map(|(path, _)| path.as_str()).collect();
    let written: BTreeSet<_> = written.into_iter().filter(|path| !path.ends_with(".prev")).collect();
    if case.is_wrong {
        assert_eq!(written, own_files.iter().copied().collect(), "{name}");
    } else {
        let expected = case.saved.keys().map(String::as_str).chain(own_files.iter().copied()).collect();
        assert_eq!(written, expected, "{name}");
        for (path, data) in &case.saved {
            let (ours, theirs) =
                (content(&case.game, path, &after[path]), content(&case.game, path, &from_base64(data)));
            assert!(ours == theirs, "{name}: {path} {:?} {:?}", (ours.0, ours.2.len()), (theirs.0, theirs.2.len()));
        }
    }

    world.load().unwrap();
    let again = world.read(|_, banks| loaded(banks));
    if case.is_wrong || !own_files.is_empty() {
        assert_eq!(again, edited, "{name}");
    } else {
        assert_eq!(again, case.loaded_again, "{name}");
    }
}

#[test]
fn duskbloods_recovers_the_legacy_project_binder_without_overwriting_it() {
    const LEGACY: &str = "project/param/gameparam/gameparam_nt.parambnd.dcx";
    const CURRENT: &str = "project/param/gameparam/gameparam.parambnd.dcx";
    let mut case = fixture("db");
    let original = from_base64(&case.saved[LEGACY]);
    // The network test file in a game installation is never a fallback for the full game.
    case.files.insert(LEGACY.replacen("project", "game", 1), case.saved[LEGACY].clone());
    let game = World::of(&case);
    game.load().unwrap();
    assert_eq!(game.read(|_, banks| loaded(banks)), case.loaded);

    case.files.insert(LEGACY.to_owned(), case.saved[LEGACY].clone());
    let world = World::of(&case);
    world.load().unwrap();
    let loaded_row = |world: &World| {
        world.read(|_, banks| loaded(banks).params.into_iter().find(|doc| doc.name == "KeyRepeat").unwrap())
    };
    let from_csharp = loaded_row(&world);
    assert!(from_csharp.rows.iter().any(|name| name.ends_with(":renamed 名")));
    assert!(world.unsaved().is_empty());
    assert!(!world.folder.join(CURRENT).exists());
    world.change("KeyRepeat");
    let edited = loaded_row(&world);
    assert_ne!(edited.data, from_csharp.data);
    assert!(world.save().failed.is_empty());
    assert_eq!(bytes_of(&world, LEGACY), original);
    assert!(world.folder.join(CURRENT).exists());
    world.load().unwrap();
    assert_eq!(loaded_row(&world), edited);
    assert_eq!(bytes_of(&world, LEGACY), original);
}

#[test]
fn saves_as_csharp_for_every_game() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/param_bank");
    let files = fs::read_dir(folder).unwrap().map(|file| file.unwrap().path());
    let names: Vec<_> = files.map(|file| file.file_stem().unwrap().to_str().unwrap().to_owned()).collect();
    assert_eq!(names.len(), 29);
    let next = AtomicU32::new(0);
    let run = || {
        while let Some(name) = names.get(next.fetch_add(1, Relaxed) as usize) {
            let own_files: &[&str] = match name.as_str() {
                // C# writes gameparam_nt.parambnd.dcx, which nothing reads
                "db" => &[
                    "project/param/gameparam/gameparam.parambnd.dcx",
                    "project/param/graphicsconfig/graphicsconfig.parambnd.dcx",
                    "project/param/systemparam/systemparam.parambnd.dcx",
                ],
                // C# takes the params that aren't edited out of the regulation and doesn't write them anywhere
                "ds2s_first_loose" => &[
                    "project/.smithbox/Project/Stripped Row Names/EnemyParam.json",
                    "project/.smithbox/Project/Stripped Row Names/MapStateActParam.json",
                    "project/Param/EnemyParam.param",
                    "project/Param/MapStateActParam.param",
                    "project/enc_regulation.bnd.dcx",
                    "project/enc_regulation.bnd.dcx.bak",
                ],
                // C# finds the folder only where the case of its name doesn't count
                "ds1r" => &["project/param/drawparam/a10_drawparam.parambnd.dcx"],
                _ => &[],
            };
            check(name, own_files);
        }
    };
    std::thread::scope(|scope| (0..4).for_each(|_| drop(scope.spawn(run))));
}

/// The files of a case, with other settings.
fn world_of(name: &str, change: impl FnOnce(&mut ParamEditorSettings)) -> World {
    let world = World::of(&fixture(name));
    world.set_settings(change);
    world
}

fn bytes_of(world: &World, path: &str) -> Vec<u8> {
    fs::read(world.folder.join(path)).unwrap()
}

/// The params in a regulation that isn't one of Dark Souls II, by name.
fn params_in(data: &[u8], game: Game) -> BTreeMap<String, Vec<u8>> {
    let (binder, _) = sb_containers::decrypt_regulation(data, game, &Default::default()).unwrap();
    let name = |name: &str| name.rsplit(['/', '\\']).next().unwrap().to_owned();
    binder.files.into_iter().map(|file| (name(&file.name.unwrap()), file.bytes)).collect()
}

fn hook(world: &World, run: impl Fn(&str) -> Result<()> + Send + Sync + 'static) {
    world.read(|project, _| {
        let files = project.parts.get::<ProjectFiles>().unwrap();
        files.before_write(move |written| written.iter().try_for_each(|(path, _)| run(path.as_str())));
    });
}

#[test]
fn recovery_leaves_unchanged_param_binders_out_even_for_forced_saves() {
    let world = world_of("er_project", |settings| settings.ParamEditor_Allow_Unmodified_Save = true);
    world.load().unwrap();
    world.change("SeActivationRangeParam");
    let path = "project/regulation.bin";
    // The project has since been restored from a different regulation.
    let before = bytes_of(&world, "game/regulation.bin");
    fs::write(world.folder.join(path), &before).unwrap();
    let recovered = world.folder.join("recovery");
    world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().redirect_writes(&recovered).unwrap());
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let written = params_in(&fs::read(recovered.join("regulation.bin")).unwrap(), Game::Er);
    let current = params_in(&before, Game::Er);
    assert_eq!(written["ReverbAuxSendBusParam.param"], current["ReverbAuxSendBusParam.param"]);
    assert_ne!(written["SeActivationRangeParam.param"], current["SeActivationRangeParam.param"]);
    assert!(!recovered.join("param/systemparam/systemparam.parambnd.dcx").exists());
    assert_eq!(bytes_of(&world, path), before);
    assert!(world.unsaved().is_empty());
}

#[test]
fn an_ordinary_param_save_can_be_approved_but_a_write_during_the_check_wins() {
    const FILE: &str = "project/regulation.bin";
    let world = world_of("er_project", |_| ());
    world.load().unwrap();
    world.change("SeActivationRangeParam");
    let path = world.folder.join(FILE);
    let external = bytes_of(&world, "game/regulation.bin");
    world.read(|project, _| {
        project.parts.get::<ProjectFiles>().unwrap().before_checked_write(move |_, check| {
            assert!(matches!(check, sb_project::vfs::WriteCheck::Save(_)));
            fs::write(&path, &external)?;
            Ok(())
        });
    });
    assert_eq!(world.save().failed.len(), 1);
    assert_eq!(bytes_of(&world, FILE), bytes_of(&world, "game/regulation.bin"));
    assert_eq!(world.unsaved(), ["SeActivationRangeParam"]);
    hook(&world, |_| Ok(()));
    assert!(world.save().failed.is_empty());
    assert!(world.unsaved().is_empty());
    assert_eq!(
        params_in(&bytes_of(&world, FILE), Game::Er)["ChrModelParam.param"],
        params_in(&bytes_of(&world, "game/regulation.bin"), Game::Er)["ChrModelParam.param"]
    );
}

#[test]
fn later_param_destinations_are_guarded_before_the_first_binder_write() {
    for (fixture, param, first, later) in [
        ("ds3_loose", "GameProgressParam", "Data0.bdt", "param/gameparam/gameparam_dlc2.parambnd.dcx"),
        ("ds2s_first_loose", "EnemyParam", "enc_regulation.bnd.dcx.bak", "enc_regulation.bnd.dcx"),
        ("ds2s_first_loose", "EnemyParam", "EnemyParam.param", "Param/MapStateActParam.param"),
        ("des", "GameAreaParam", "gameparamna.parambnd.dcx", "param/gameparam/gameparam.parambnd"),
    ] {
        // Force both DS3 binders to be published, as for simultaneous regular and stay edits.
        let world = world_of(fixture, |settings| settings.ParamEditor_Allow_Unmodified_Save = fixture == "ds3_loose");
        world.load().unwrap();
        world.change(param);
        let target = world.folder.join("project").join(later);
        let other = target.clone();
        hook(&world, move |written| {
            if written.ends_with(first) {
                fs::create_dir_all(other.parent().unwrap())?;
                fs::write(&other, b"another writer")?;
            }
            Ok(())
        });
        let report = world.save();
        assert_eq!(report.failed.len(), 1, "{fixture}: {report:?}");
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict, "{fixture}: {report:?}");
        assert_eq!(fs::read(target).unwrap(), b"another writer", "{fixture}");
        assert_eq!(world.unsaved(), [param], "{fixture}");
    }
}

#[test]
fn an_approved_param_save_replays_the_held_contents_and_keeps_new_edits_dirty() {
    const FILE: &str = "project/regulation.bin";
    let world = world_of("er_project", |_| ());
    world.load().unwrap();
    let before = bytes_of(&world, FILE);
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let (send, receive) = std::sync::mpsc::channel();
    files.before_checked_write(move |given, check| {
        let sb_project::vfs::WriteCheck::Save(review) = check else { panic!("expected an independent save") };
        let (path, data) = given[0];
        send.send((review.clone(), path.clone(), data.to_vec())).unwrap();
        Err(AppError::new(ErrorCode::Held, "waiting for approval"))
    });
    world.change("SeActivationRangeParam");
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Held);
    assert_eq!(bytes_of(&world, FILE), before);
    let (review, path, data) = receive.try_recv().unwrap();
    world.change("SeActivationRangeParam");
    hook(&world, |_| Ok(()));
    files.write_reviewed(review, &[(&path, &data)], &Default::default()).unwrap();
    assert_eq!(bytes_of(&world, FILE), data);
    assert_eq!(bytes_of(&world, "project/regulation.bin.prev"), before);
    assert_eq!(world.unsaved(), ["SeActivationRangeParam"]);
    assert!(world.save().failed.is_empty());
    assert_ne!(bytes_of(&world, FILE), data);
    assert!(world.unsaved().is_empty());
}

#[test]
fn a_clean_sibling_keeps_the_external_revision_across_saves_and_undo() {
    const FILE: &str = "project/regulation.bin";
    const SIBLING: &str = "ReverbAuxSendBusParam.param";
    let world = world_of("er_project", |_| ());
    world.load().unwrap();
    let initial = bytes_of(&world, FILE);
    let external = bytes_of(&world, "game/regulation.bin");
    let current = || params_in(&bytes_of(&world, FILE), Game::Er);
    let sibling = &params_in(&external, Game::Er)[SIBLING];
    assert_ne!(&current()[SIBLING], sibling);
    world.change("SeActivationRangeParam");
    world.change("ReverbAuxSendBusParam");
    world.edit(|project| project.undo(HISTORY).map(drop));
    assert_eq!(world.unsaved(), ["SeActivationRangeParam"]);
    fs::write(world.folder.join(FILE), &external).unwrap();
    assert!(world.save().failed.is_empty());
    assert!(world.unsaved().is_empty());
    assert_eq!(&current()[SIBLING], sibling);
    assert_eq!(bytes_of(&world, "project/regulation.bin.prev"), external);

    // Repacking a clean binder must not adopt another writer's sibling as ours.
    world.set_settings(|settings| settings.ParamEditor_Allow_Unmodified_Save = true);
    let report = world.save();
    assert!(report.failed.is_empty() && !report.saved.is_empty(), "{report:?}");
    assert_eq!(&current()[SIBLING], sibling);

    // An explicit edit still wins. Then another writer restores the exact bytes from load.
    world.change("ReverbAuxSendBusParam");
    assert!(world.save().failed.is_empty());
    let saved = world.read(|_, banks| banks.primary.get("ReverbAuxSendBusParam").unwrap().param().to_bytes().unwrap());
    assert_eq!(current()[SIBLING], saved);
    assert_ne!(params_in(&initial, Game::Er)[SIBLING], saved);
    fs::write(world.folder.join(FILE), &initial).unwrap();
    world.change("SeActivationRangeParam");
    assert!(world.save().failed.is_empty());
    assert_eq!(current()[SIBLING], params_in(&initial, Game::Er)[SIBLING]);
}

#[test]
fn a_ds3_param_edit_keeps_an_externally_changed_stay_param() {
    let world = world_of("ds3", |_| ());
    world.load().unwrap();
    world.change("GameProgressParam");
    let (mut binder, compression) =
        sb_containers::decrypt_regulation(&bytes_of(&world, "game/Data0.bdt"), Game::Ds3, &Default::default()).unwrap();
    let entry = binder.files.iter_mut().find(|entry| entry.name.as_deref().unwrap().ends_with(".stayparam")).unwrap();
    entry.bytes[0] ^= 1;
    let changed = entry.bytes.clone();
    fs::write(
        world.folder.join("project/Data0.bdt"),
        sb_containers::encrypt_regulation(&binder, compression, Game::Ds3, None).unwrap(),
    )
    .unwrap();
    assert!(world.save().failed.is_empty());
    assert_eq!(params_in(&bytes_of(&world, "project/Data0.bdt"), Game::Ds3)["EnemyCommonParam.stayparam"], changed);
}

#[test]
fn converting_ds2_to_loose_keeps_a_newer_sibling_in_the_regulation() {
    const FILE: &str = "project/enc_regulation.bnd.dcx";
    const LOOSE: &str = "project/Param/MapStateActParam.param";
    let world = world_of("ds2s_first_loose", |_| ());
    world.load().unwrap();
    world.change("EnemyParam");
    let (mut binder, _) = sb_containers::decrypt_regulation(
        &bytes_of(&world, "game/enc_regulation.bnd.dcx"),
        Game::Ds2s,
        &Default::default(),
    )
    .unwrap();
    let changed = from_base64(&fixture("ds2s_repack").files[LOOSE]);
    let entry = binder
        .files
        .iter_mut()
        .find(|entry| entry.name.as_deref().unwrap().ends_with("MapStateActParam.param"))
        .unwrap();
    assert_ne!(entry.bytes, changed);
    entry.bytes.clone_from(&changed);
    fs::write(world.folder.join(FILE), binder.to_bytes().unwrap()).unwrap();
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert!(!world.folder.join(LOOSE).exists());
    assert!(world.folder.join("project/Param/EnemyParam.param").exists());
    let (saved, _) = sb_containers::read_file::<Bnd4>(&bytes_of(&world, FILE)).unwrap();
    assert!(saved.files.iter().any(|entry| entry.bytes == changed));
}

#[test]
fn forcing_a_first_ds2_extraction_keeps_a_loose_sibling_added_after_load() {
    const LOOSE: &str = "project/Param/MapStateActParam.param";
    let world = world_of("ds2s_first_loose", |settings| settings.ParamEditor_Allow_Unmodified_Save = true);
    world.load().unwrap();
    let other = from_base64(&fixture("ds2s_repack").files[LOOSE]);
    fs::create_dir_all(world.folder.join("project/Param")).unwrap();
    fs::write(world.folder.join(LOOSE), &other).unwrap();
    world.change("EnemyParam");
    for _ in 0..2 {
        let report = world.save();
        assert!(report.failed.is_empty(), "{report:?}");
        assert!(world.unsaved().is_empty());
        assert!(world.folder.join("project/Param/EnemyParam.param").exists());
        assert_eq!(bytes_of(&world, LOOSE), other);
        let data = bytes_of(&world, "project/enc_regulation.bnd.dcx");
        let (saved, _) = sb_containers::read_file::<Bnd4>(&data).unwrap();
        assert!(saved.files.iter().any(|entry| entry.name.as_deref().unwrap().ends_with("MapStateActParam.param")));
    }

    // Editing the param itself still replaces the loose copy and backs it up.
    world.change("MapStateActParam");
    assert!(world.save().failed.is_empty());
    assert_ne!(bytes_of(&world, LOOSE), other);
    assert_eq!(bytes_of(&world, &format!("{LOOSE}.prev")), other);
}

#[test]
fn forcing_a_ds2_save_only_normalizes_the_last_extraction() {
    const LOOSE: &str = "project/Param/MapStateActParam.param";
    for fixture in ["ds2_encrypted", "ds2s_first_loose"] {
        let world = world_of(fixture, |settings| {
            settings.ParamEditor_Loose_Param_Mode_DS2 = true;
            settings.ParamEditor_Row_Name_Strip_DS2 = true;
        });
        world.load().unwrap();
        world.change("EnemyParam");
        assert!(world.save().failed.is_empty());
        let stripped = bytes_of(&world, LOOSE);
        world.set_settings(|settings| {
            settings.ParamEditor_Allow_Unmodified_Save = true;
            settings.ParamEditor_Row_Name_Strip_DS2 = false;
        });
        assert!(world.save().failed.is_empty());
        assert_ne!(bytes_of(&world, LOOSE), stripped, "{fixture}");

        // Another writer restores the previous revision after the member left the regulation.
        fs::write(world.folder.join(LOOSE), &stripped).unwrap();
        assert!(world.save().failed.is_empty());
        assert_eq!(bytes_of(&world, LOOSE), stripped, "{fixture}");
    }
}

#[test]
fn forcing_a_reopened_ds2_save_respects_changed_loose_siblings() {
    const LOOSE: &str = "project/Param/MapStateActParam.param";
    for fixture in ["ds2_encrypted", "ds2s_first_loose"] {
        let world = world_of(fixture, |settings| {
            settings.ParamEditor_Loose_Param_Mode_DS2 = true;
            settings.ParamEditor_Row_Name_Strip_DS2 = false;
        });
        world.load().unwrap();
        world.change("EnemyParam");
        assert!(world.save().failed.is_empty());
        let original = bytes_of(&world, LOOSE);
        world.load().unwrap();

        // The loaded revision, then our last successful write, can still be normalized.
        world.set_settings(|settings| {
            settings.ParamEditor_Allow_Unmodified_Save = true;
            settings.ParamEditor_Row_Name_Strip_DS2 = true;
        });
        assert!(world.save().failed.is_empty());
        let stripped = bytes_of(&world, LOOSE);
        assert_ne!(stripped, original, "{fixture}");
        world.set_settings(|settings| settings.ParamEditor_Row_Name_Strip_DS2 = false);
        assert!(world.save().failed.is_empty());
        assert_eq!(bytes_of(&world, LOOSE), original, "{fixture}");

        // A later external change survives both a sibling edit and a second forced save.
        fs::write(world.folder.join(LOOSE), &stripped).unwrap();
        world.change("EnemyParam");
        for _ in 0..2 {
            let report = world.save();
            assert!(report.failed.is_empty(), "{fixture}: {report:?}");
            assert!(world.unsaved().is_empty());
            assert_eq!(bytes_of(&world, LOOSE), stripped, "{fixture}");
        }
        // An explicit edit still takes precedence and backs up the previous loose file.
        world.set_settings(|settings| settings.ParamEditor_Allow_Unmodified_Save = false);
        world.change("MapStateActParam");
        assert!(world.save().failed.is_empty());
        assert_ne!(bytes_of(&world, LOOSE), stripped);
        assert_eq!(bytes_of(&world, &format!("{LOOSE}.prev")), stripped);
    }
}

#[test]
fn ds2_regulation_mode_protects_standalone_params_on_forced_save_and_retry() {
    const GENERATOR: &str = "generatorparam_m10_02_00_00";
    const LOOSE: &str = "project/Param/generatorparam_m10_02_00_00.param";
    for fixture in ["ds2_encrypted", "ds2s_encrypted"] {
        let world = world_of(fixture, |settings| {
            settings.ParamEditor_Loose_Param_Mode_DS2 = false;
            settings.ParamEditor_Allow_Unmodified_Save = true;
            settings.ParamEditor_Row_Name_Strip_DS2 = false;
        });
        world.load().unwrap();
        assert!(world.save().failed.is_empty());
        let original = bytes_of(&world, LOOSE);
        world.set_settings(|settings| settings.ParamEditor_Row_Name_Strip_DS2 = true);
        assert!(world.save().failed.is_empty());
        assert_ne!(bytes_of(&world, LOOSE), original);

        // Replace our last successful write between preparing and publishing the next one.
        world.change("MapStateActParam");
        world.set_settings(|settings| settings.ParamEditor_Row_Name_Strip_DS2 = false);
        let target = world.folder.join(LOOSE);
        hook(&world, move |path| {
            if path.ends_with("generatorparam_m10_02_00_00.param") {
                fs::write(&target, b"another writer")?;
            }
            Ok(())
        });
        let report = world.save();
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict, "{fixture}: {report:?}");
        assert_eq!(world.unsaved(), ["MapStateActParam"]);
        hook(&world, |_| Ok(()));
        for _ in 0..2 {
            let report = world.save();
            assert!(report.failed.is_empty(), "{fixture}: {report:?}");
            assert!(world.unsaved().is_empty());
            assert_eq!(bytes_of(&world, LOOSE), b"another writer");
        }
        // A deliberate edit still takes precedence and backs up what was actually there.
        world.change(GENERATOR);
        assert!(world.save().failed.is_empty());
        assert_eq!(bytes_of(&world, &format!("{LOOSE}.prev")), b"another writer");
    }
}

#[test]
fn a_missing_ds2_loose_override_does_not_consume_its_regulation_member() {
    const LOOSE: &str = "project/Param/MapStateActParam.param";
    const FILE: &str = "project/enc_regulation.bnd.dcx";
    for always in [false, true] {
        let world = world_of("ds2s_first_loose", |settings| settings.ParamEditor_Allow_Unmodified_Save = always);
        let target = world.folder.join(LOOSE);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, from_base64(&fixture("ds2s_repack").files[LOOSE])).unwrap();
        world.load().unwrap();
        fs::rename(&target, target.with_extension("moved")).unwrap();
        world.change("EnemyParam");
        let report = world.save();
        assert!(report.failed.is_empty(), "{report:?}");
        assert!(!target.exists());
        let (saved, _) = sb_containers::read_file::<Bnd4>(&bytes_of(&world, FILE)).unwrap();
        assert!(saved.files.iter().any(|entry| entry.name.as_deref().unwrap().ends_with("MapStateActParam.param")));
        world.load().unwrap();
        assert!(world.read(|_, banks| banks.primary.get("MapStateActParam").is_some()));
    }
}

#[test]
fn a_reopened_ds2_loose_destination_is_reviewed_before_sibling_writes() {
    const LOOSE: &str = "project/Param/MapStateActParam.param";
    let world = world_of("ds2s_first_loose", |settings| settings.ParamEditor_Allow_Unmodified_Save = true);
    world.load().unwrap();
    world.change("EnemyParam");
    assert!(world.save().failed.is_empty());
    world.load().unwrap();
    world.change("EnemyParam");
    let target = world.folder.join(LOOSE);
    hook(&world, move |path| {
        if path.ends_with("EnemyParam.param") {
            fs::write(&target, b"another writer")?;
        }
        Ok(())
    });
    let report = world.save();
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict, "{report:?}");
    assert_eq!(bytes_of(&world, LOOSE), b"another writer");
    assert_eq!(world.unsaved(), ["EnemyParam"]);
    hook(&world, |_| Ok(()));
    assert!(world.save().failed.is_empty());
    assert!(world.unsaved().is_empty());
    assert_eq!(bytes_of(&world, LOOSE), b"another writer");
}

#[test]
fn a_save_that_fails_leaves_the_files_and_the_marks() {
    let world = world_of("er_project", |settings| settings.ParamEditor_Row_Name_Strip_ER = true);
    world.load().unwrap();
    world.change("SeActivationRangeParam");
    world.change("ReverbAuxSendBusParam_System");
    let before = bytes_of(&world, "project/regulation.bin");

    // Only the regulation: the other file is saved all the same
    hook(&world, |path| match path.ends_with("regulation.bin") {
        true => Err(AppError::refused("in use")),
        false => Ok(()),
    });
    let report = world.save();
    assert_eq!(report.failed.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(), ["regulation.bin"]);
    assert_eq!(world.unsaved(), ["SeActivationRangeParam"]);
    assert_eq!(bytes_of(&world, "project/regulation.bin"), before);

    // The names: nothing is written without them
    world.change("SeActivationRangeParam");
    world.change("SeActivationRangeParam");
    world.change("ReverbAuxSendBusParam_System");
    world.edit(|project| {
        let banks = project.parts.get::<ParamBanks>()?;
        let doc = banks.primary.get("SeActivationRangeParam").unwrap();
        let data = doc.param().row_data(2)?.to_vec();
        let action = Change { doc: doc.id, data, name: Some("another".to_owned()) };
        project.execute(HISTORY, Box::new(action)).map(drop)
    });
    let system = bytes_of(&world, "project/param/systemparam/systemparam.parambnd.dcx");
    hook(&world, |path| match path.ends_with(".json") {
        true => Err(AppError::refused("in use")),
        false => Ok(()),
    });
    let report = world.save();
    assert!(report.saved.is_empty() && report.failed.len() == 3, "{report:?}");
    assert_eq!(world.unsaved().len(), 2);
    assert_eq!(bytes_of(&world, "project/regulation.bin"), before);
    assert_eq!(bytes_of(&world, "project/param/systemparam/systemparam.parambnd.dcx"), system);

    hook(&world, |_| Ok(()));
    assert!(world.save().failed.is_empty());
    assert!(world.unsaved().is_empty());
}

#[test]
fn an_edit_during_a_save_stays_unsaved() {
    let world = Arc::new(world_of("er", |_| ()));
    world.load().unwrap();
    world.change("SeActivationRangeParam");
    let (host, id) = (Arc::downgrade(&world.host), world.id);
    hook(&world, move |_| {
        host.upgrade().unwrap().edit_project(id, |project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get("SeActivationRangeParam").unwrap();
            let action = Change { doc: doc.id, data: vec![7; doc.param().row_size().unwrap() as usize], name: None };
            project.execute(HISTORY, Box::new(action)).map(drop)
        })
    });
    let saved = world.read(|_, banks| banks.primary.get("SeActivationRangeParam").unwrap().param().to_bytes().unwrap());
    assert!(world.save().failed.is_empty());
    assert_eq!(world.unsaved(), ["SeActivationRangeParam"]);
    let written = params_in(&bytes_of(&world, "project/regulation.bin"), Game::Er);
    assert_eq!(written["SeActivationRangeParam.param"], saved, "the state when the save began");
    world.edit(|project| project.undo(HISTORY).map(drop));
    assert!(world.unsaved().is_empty(), "undone back to what was saved");
}

/// Another program or editor changed the file. Its other entries stay, and a param that is gone isn't lost silently.
#[test]
fn a_file_that_was_changed_since() {
    let world = world_of("er_project", |_| ());
    world.load().unwrap();
    world.change("SeActivationRangeParam");
    let path = world.folder.join("project/regulation.bin");
    let (mut binder, compression) =
        sb_containers::decrypt_regulation(&fs::read(&path).unwrap(), Game::Er, &Default::default()).unwrap();
    let write = |binder: &Bnd4| {
        fs::write(&path, sb_containers::encrypt_regulation(binder, compression, Game::Er, None).unwrap()).unwrap();
    };
    binder.files.last_mut().unwrap().bytes = b"changed".to_vec();
    write(&binder);
    assert!(world.save().failed.is_empty());
    let written = params_in(&fs::read(&path).unwrap(), Game::Er);
    assert_eq!(written["other.bin"], b"changed");

    world.change("SeActivationRangeParam");
    binder.files.retain(|file| !file.name.as_ref().unwrap().contains("SeActivation"));
    write(&binder);
    let before = fs::read(&path).unwrap();
    let report = world.save();
    assert!(report.failed[0].error.message.contains("SeActivationRangeParam"), "{report:?}");
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(world.unsaved(), ["SeActivationRangeParam"]);

    // After an upgrade that is how it should be, and the game's file is the one to start from
    world.edit(|project| {
        project.parts.get_mut::<ParamBanks>()?.start_from_vanilla = true;
        Ok(())
    });
    assert!(world.save().failed.is_empty());
    assert!(params_in(&fs::read(&path).unwrap(), Game::Er).contains_key("SeActivationRangeParam.param"));
    assert!(!world.read(|_, banks| banks.start_from_vanilla));
}

#[test]
fn stored_row_names_are_never_lost() {
    const FILE: &str = "project/.smithbox/Project/Stripped Row Names/SeActivationRangeParam.json";
    let first_name = |world: &World| {
        world.read(|_, banks| banks.primary.get("SeActivationRangeParam").unwrap().param().rows()[0].name.clone())
    };
    let world = world_of("er_stripped", |_| ());
    world.load().unwrap();
    world.change("SeActivationRangeParam");
    world.save();
    let stored = bytes_of(&world, FILE);

    // Loaded without them: a save keeps the names that it doesn't know
    world.set_settings(|settings| settings.ParamEditor_Stripped_Row_Name_Load_ER = false);
    world.load().unwrap();
    assert_eq!(first_name(&world).unwrap_or_default(), "");
    world.edit(|project| {
        let doc = project.parts.get::<ParamBanks>()?.primary.get("SeActivationRangeParam").unwrap().id;
        project.execute(HISTORY, Box::new(Change { doc, data: vec![1; 4], name: None })).map(drop)
    });
    assert!(world.save().failed.is_empty());
    assert_eq!(bytes_of(&world, FILE), stored);

    // A file that can't be read is kept beside the new one
    world.set_settings(|settings| settings.ParamEditor_Stripped_Row_Name_Load_ER = true);
    fs::write(world.folder.join(FILE), b"{\"Name\": damaged").unwrap();
    world.load().unwrap();
    assert_eq!(first_name(&world).unwrap_or_default(), "");
    world.change("SeActivationRangeParam");
    assert!(world.save().failed.is_empty());
    assert_eq!(bytes_of(&world, &format!("{FILE}.bak")), b"{\"Name\": damaged");
    world.load().unwrap();
    assert_eq!(first_name(&world).unwrap(), "renamed 名");

    // From before there was a folder
    let world = world_of("er_stripped", |_| ());
    fs::create_dir_all(world.folder.join("project/.smithbox/Project")).unwrap();
    let old = r#"{"Params":[{"Name":"SeActivationRangeParam","Entries":[{"ID":300,"Index":0,"Name":"old"},{"ID":100,"Index":0,"Name":"no"}]}]}"#;
    fs::write(world.folder.join("project/.smithbox/Project/Stripped Row Names.json"), old).unwrap();
    world.load().unwrap();
    let names = world.read(|_, banks| loaded(banks).params);
    let names = &names.iter().find(|param| param.name == "SeActivationRangeParam").unwrap().rows;
    assert_eq!(names[0], "100:SeActivationRangeParam 0", "a name in the file wins");
    assert_eq!(names[3], "300:old");
}

struct Rows(DocId, Vec<(usize, u32, DetachedRow)>);

/// Takes the rows out or puts them in.
struct Toggle {
    rows: Rows,
    are_in: bool,
}

impl Action for Toggle {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        let mut doc = project.parts.get_mut::<ParamBanks>()?.edit(self.rows.0)?;
        let ids: Vec<_> = self.rows.1.iter().map(|(_, uid, _)| *uid).collect();
        if self.are_in {
            self.rows.1 = doc.remove(&ids)?;
        } else {
            doc.insert(self.rows.1.clone())?;
        }
        self.are_in = !self.are_in;
        Ok(Changes { docs: vec![self.rows.0], ids: ChangedIds::These(ids), reveal: None })
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.apply(project, true)
    }
    fn describe(&self) -> Description {
        Description::new("rows")
    }
}

#[test]
fn rows_keep_their_ids() {
    let world = world_of("er_project", |_| ());
    world.load().unwrap();
    let snapshot = |project: &Project| {
        let doc = project.parts.get::<ParamBanks>().unwrap().primary.get("seactivationrangeparam").unwrap();
        (doc.param().to_bytes().unwrap(), doc.rows().to_vec())
    };
    world.edit(|project| {
        let new = project.ids(2);
        let banks = project.parts.get::<ParamBanks>()?;
        let doc = banks.primary.get("SeActivationRangeParam").unwrap();
        let (id, uids) = (doc.id, doc.rows().to_vec());
        assert_eq!(doc.rows_with_id(100).collect::<Vec<_>>(), [0, 1]);
        assert_eq!((doc.occurrence(1), doc.rows_with_id(7).len()), (1, 0));
        // 100, 100, 200, 300, 400, 500 against 100, 100, 200, 300, 500
        let status = |row: usize| banks.status(uids[row]);
        assert_eq!(
            (status(0), status(3), status(4)),
            (VanillaStatus::Unchanged, VanillaStatus::Modified, VanillaStatus::Added)
        );
        let last = doc.param().columns().last().unwrap().field_index();
        assert_eq!(banks.field_status(uids[4], last), VanillaStatus::Added);
        let fields = doc.param().columns().iter().filter(|c| banks.field_differs(uids[3], c.field_index())).count();
        assert_eq!(fields, 1);
        let (vanilla, index) = banks.vanilla_row(uids[5]).unwrap();
        assert_eq!((vanilla.id, index), (banks.vanilla.get("SeActivationRangeParam").unwrap().id, 4));
        assert_eq!(banks.find(vanilla.row_uid(index)).unwrap().1, 4, "rows of the game have ids too");
        assert_eq!(banks.changed_rows(vanilla.id, Against::Project).len(), 1);
        assert_eq!(banks.status(new.start), VanillaStatus::None);

        // In the middle and at the end
        let row = |id| doc.param().new_row(id, Some("new".to_owned()));
        let rows = vec![(1, new.start, row(150)), (7, new.start + 1, row(-1))];
        assert_undo(project, HISTORY, Box::new(Toggle { rows: Rows(id, rows), are_in: false }), snapshot);
        let banks = project.parts.get::<ParamBanks>()?;
        assert_eq!(banks.find(new.start).map(|(doc, index)| (doc.id, index)), Some((id, 1)));
        assert_eq!(banks.find(uids[1]).unwrap().1, 2);
        assert_eq!(banks.status(new.start + 1), VanillaStatus::Added);

        let removed =
            [uids[5], uids[0], new.start].map(|uid| (0, uid, DetachedRow { id: 0, name: None, data: vec![] }));
        assert_undo(project, HISTORY, Box::new(Toggle { rows: Rows(id, removed.to_vec()), are_in: true }), snapshot);
        let banks = project.parts.get_mut::<ParamBanks>()?;
        assert!(banks.find(uids[0]).is_none());
        assert_eq!(banks.doc_of(uids[0]), Some(id));

        // What can't be done changes nothing
        let size = banks.primary.get("SeActivationRangeParam").unwrap().param().row_size().unwrap() as usize;
        let vanilla = banks.vanilla.get("SeActivationRangeParam").unwrap();
        let (vanilla, foreign) = (vanilla.id, vanilla.row_uid(0));
        assert!(banks.edit(vanilla).is_err());
        let row = |len| DetachedRow { id: 1, name: None, data: vec![0; len] };
        let mut edit = banks.edit(id)?;
        let before = (edit.doc().rows().to_vec(), edit.doc().changes());
        for wrong in [
            vec![(9, new.end + 5, row(size))],
            vec![(0, foreign, row(size))],
            vec![(0, uids[1], row(size))],
            vec![(0, uids[0], row(size + 1))],
            vec![(1, uids[0], row(size)), (0, uids[5], row(size))],
            vec![(0, uids[0], row(size)), (1, uids[0], row(size))],
        ] {
            assert!(edit.insert(wrong).is_err());
        }
        assert!(edit.remove(&[uids[1], uids[0]]).is_err());
        assert!(edit.reorder(&before.0[1..]).is_err());
        assert!(edit.reorder(&vec![before.0[0]; before.0.len()]).is_err());
        assert_eq!((edit.doc().rows().to_vec(), edit.doc().changes()), before);

        let reversed: Vec<_> = before.0.iter().rev().copied().collect();
        assert_eq!(edit.reorder(&reversed)?, before.0);
        assert_eq!(edit.doc().index(before.0[0]), Some(before.0.len() - 1));
        edit.set_id(before.0[0], 4321)?;
        assert_eq!(edit.doc().rows_with_id(4321).collect::<Vec<_>>(), [before.0.len() - 1]);
        Ok(())
    });

    // Another project of the game, and closing everything
    let files = world.read(|project, _| project.parts.get::<ProjectModel>().unwrap().files.clone());
    for _ in 0..2 {
        assert_eq!(load_other(&world.cx(), "other", &files).unwrap().len(), 1, "the param without a paramdef");
    }
    world.edit(|project| {
        let banks = project.parts.get_mut::<ParamBanks>()?;
        assert_eq!(banks.others.len(), 1);
        let row = banks.others[0].get("ChrModelParam").unwrap().row_uid(1);
        assert_eq!(banks.find(row).unwrap().1, 1);
        assert_eq!(banks.status(row), VanillaStatus::Unchanged);
        banks.remove_other("other");
        assert!(banks.find(row).is_none());
        ParamEditor.unload(project);
        assert!(project.documents().ids().next().is_none());
        assert!(project.parts.get::<ParamBanks>().is_err());
        Ok(())
    });
}

#[test]
fn params_of_maps_and_enemies() {
    let world = world_of("ds2s_encrypted", |_| ());
    world.load().unwrap();
    world.read(|_, banks| {
        assert!(banks.primary.map_param(MapParam::Generator, "m10_02_00_00").is_some());
        assert!(banks.primary.map_param(MapParam::Event, "m10_02_00_00").is_none());
        assert_eq!(banks.primary.enemy_model(100), None, "the stand-in has no models");
    });
}

#[test]
fn what_cannot_be_loaded() {
    let world = world_of("er", |_| ());
    fs::write(world.folder.join("project/regulation.bin"), b"damaged, and long enough to have an IV").unwrap();
    let error = world.load().unwrap_err();
    assert!(error.details.unwrap().contains("regulation.bin"));
    assert!(world.host.read_project(world.id, |p| Ok(p.parts.contains::<ParamBanks>())).is_ok_and(|there| !there));

    let world = world_of("nr", |_| ());
    fs::rename(world.folder.join("game/regulation.bin"), world.folder.join("game/regulation.old")).unwrap();
    let error = world.load().unwrap_err();
    assert!(error.message.contains("regulation.bin"), "{error:?}");

    // A smaller file is only a warning, now and when saving
    let world = world_of("nr", |_| ());
    fs::rename(world.folder.join("game/param/systemparam"), world.folder.join("game/param/other")).unwrap();
    world.load().unwrap();
    world.change("SfxBlockResShareParam");
    let report = world.save();
    assert_eq!((report.saved.len(), report.failed.len(), report.warnings.len()), (1, 0, 1), "{report:?}");
}

/// Oodle can't be distributed, so this uses the stand-in of `sb-containers`. The only test here that needs the folder of the
/// library, which is a setting of the whole process.
#[test]
fn kraken_needs_the_library() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("param_bank_oodle");
    let without = folder.join("none");
    fs::create_dir_all(&without).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-containers/tests/fake_oodle/lib.rs");
    let mut rustc = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()));
    rustc.args(["--edition=2021", "--crate-type=cdylib", "--crate-name=fake_oodle", "-Adead_code", "-o"]);
    assert!(rustc.arg(folder.join(oodle::library_file_name(8))).arg(source).status().unwrap().success());

    oodle::set_folder(Some(folder.clone()));
    let case = fixture("er_project");
    let mut files: BTreeMap<_, _> = case.files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect();
    for path in ["game/regulation.bin", "project/regulation.bin"] {
        let (binder, _) = sb_containers::decrypt_regulation(&files[path], Game::Er, &Default::default()).unwrap();
        let data = sb_containers::encrypt_regulation(&binder, DcxType::DcxKrak, Game::Er, None).unwrap();
        files.insert(path.to_owned(), data);
    }
    let world = World::new(ProjectType::ER, ParamEditorSettings::default(), &files);
    world.load().unwrap();
    assert_eq!(world.read(|_, banks| loaded(banks)), case.loaded);
    world.change("SeActivationRangeParam");
    let before = bytes_of(&world, "project/regulation.bin");

    // The library disappears, or is there for the first time only when saving
    oodle::set_folder(Some(without));
    let report = world.save();
    let error = &report.failed[0].error;
    assert_eq!(error.code, ErrorCode::Unsupported);
    assert!(error.message.contains(&oodle::library_file_name(8)), "{error:?}");
    assert_eq!(bytes_of(&world, "project/regulation.bin"), before);
    assert_eq!(world.unsaved(), ["SeActivationRangeParam"]);
    let other = World::new(ProjectType::ER, ParamEditorSettings::default(), &files);
    let error = other.load().unwrap_err();
    assert_eq!(error.code, ErrorCode::Unsupported);
    assert!(error.message.contains(&oodle::library_file_name(8)), "{error:?}");

    oodle::set_folder(Some(folder));
    assert!(world.save().failed.is_empty());
    let (compression, _, _) = content("ER", "regulation.bin", &bytes_of(&world, "project/regulation.bin"));
    assert_eq!(compression, DcxType::DcxKrak);
    let edited = world.read(|_, banks| loaded(banks));
    world.load().unwrap();
    assert_eq!(world.read(|_, banks| loaded(banks)), edited);
    oodle::set_folder(None);
}

/// Set `SMITHBOX_GAME_DATA` to a file with lines such as `ER=C:\Games\ELDEN RING\Game` (`game_data.txt`). The games
/// aren't changed: the project is in a folder of its own.
#[test]
#[ignore = "needs installed games"]
fn installed_games_survive_a_save() {
    for (game, path) in game_data::installed("param") {
        let name = game.folder();
        oodle::set_folder(Some(path.clone()));
        let folder = game_data::scratch("param", name);
        fs::create_dir_all(folder.join("project")).unwrap();
        let world = World::open(game, ParamEditorSettings::default(), folder, &path);
        let start = Instant::now();
        world.load().unwrap();
        let loading = start.elapsed();
        let param = world.read(|_, banks| {
            let changed = banks.primary.docs().filter(|doc| !banks.changed_rows(doc.id, Against::Vanilla).is_empty());
            assert_eq!(changed.count(), 0, "{name}: an empty project is the game");
            banks
                .primary
                .docs()
                .find(|doc| doc.rows().len() > 2)
                .unwrap_or_else(|| panic!("{name}: no editable param with three rows"))
                .name
                .clone()
        });
        world.change(&param);
        let edited = world.read(|_, banks| loaded(banks));
        let start = Instant::now();
        let report = world.save();
        println!(
            "{name}: {} params, loaded in {loading:?}, {:?} in {:?}",
            edited.params.len(),
            report.saved,
            start.elapsed()
        );
        assert!(report.failed.is_empty(), "{name}: {report:?}");
        assert!(!report.saved.is_empty(), "{name}: no files saved");
        world.load().unwrap();
        assert_eq!(world.read(|_, banks| loaded(banks)), edited, "{name}");
    }
    oodle::set_folder(None);
}

/// `cargo test --release -p ed-param --test param_bank -- --ignored --nocapture speed`
#[test]
#[ignore = "a measurement"]
fn speed_with_a_regulation_like_that_of_elden_ring() {
    let case = fixture("er");
    let mut files: BTreeMap<_, _> = case.files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect();
    let regulation = &files["game/regulation.bin"];
    let (mut binder, compression) =
        sb_containers::decrypt_regulation(regulation, Game::Er, &Default::default()).unwrap();
    let settings = ParamEditorSettings::default();
    let defs = sb_settings::Assets::path("PARAM");
    let (assets, _) = ed_param::assets::ParamAssets::load_from(ProjectType::ER, &defs, None, &settings, &english());
    let template = Param::from_bytes(&binder.files[0].bytes).unwrap();
    binder.files.clear();
    let mut total = 0;
    let mut seed = 1_u32;
    for def in assets.defs.values() {
        let mut param = Param::from_paramdef(def.clone(), false, 11_601_000).unwrap();
        (param.format_2d, param.format_2e) = (template.format_2d, template.format_2e);
        param.paramdef_format_version = template.paramdef_format_version;
        let size = param.row_size().unwrap();
        // Elden Ring's has about 60 MB, half of it in a few params
        let count = (330_000 / size.max(8)).clamp(50, 12_000);
        for id in 0..count {
            let mut row = param.new_row(id as i32 * 10, Some(format!("Row {id}")));
            for byte in row.data.iter_mut().step_by(5) {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *byte = (seed >> 28) as u8;
            }
            param.add_row(row).unwrap();
        }
        total += count;
        let name = format!("{}.param", def.param_type);
        let bytes = param.to_bytes().unwrap();
        binder.files.push(sb_containers::BinderFile { name: Some(name), bytes, ..Default::default() });
    }
    let size: usize = binder.files.iter().map(|file| file.bytes.len()).sum();
    let data = sb_containers::encrypt_regulation(&binder, compression, Game::Er, None).unwrap();
    println!("{} params, {total} rows, {} MB, {} MB packed", binder.files.len(), size >> 20, data.len() >> 20);
    files.insert("game/regulation.bin".to_owned(), data.clone());
    files.insert("project/regulation.bin".to_owned(), data);
    let world = World::new(ProjectType::ER, settings, &files);
    for _ in 0..3 {
        let start = Instant::now();
        world.load().unwrap();
        let loading = start.elapsed();
        let param = world.read(|_, banks| banks.primary.docs().next().unwrap().name.clone());
        world.change(&param);
        let start = Instant::now();
        let report = world.save();
        assert!(report.failed.is_empty(), "{report:?}");
        println!("loaded in {loading:?}, saved in {:?}", start.elapsed());
    }
}

/// C# makes the loose file from `Data0.bdt` each time and drops what only the loose one has.
#[test]
fn what_only_the_loose_file_of_ds3_has_stays() {
    const FILE: &str = "project/param/gameparam/gameparam_dlc2.parambnd.dcx";
    let world = world_of("ds3_loose", |_| ());
    let (mut binder, compression) = sb_containers::read_file::<Bnd4>(&bytes_of(&world, FILE)).unwrap();
    for name in ["Unreadable.param", "Unknown.param"] {
        let (name, bytes) = (Some(name.to_owned()), b"mine".to_vec());
        binder.files.push(sb_containers::BinderFile { name, bytes, ..binder.files[0].clone() });
    }
    fs::write(world.folder.join(FILE), sb_containers::write_file(&binder, compression).unwrap()).unwrap();
    world.load().unwrap();
    // An external writer replaces the first copy, keeping a second different copy.
    let original = binder.files[0].clone();
    let changed = params_in(&bytes_of(&world, "game/Data0.bdt"), Game::Ds3)["BulletCreateLimitParam.param"].clone();
    assert_ne!(original.bytes, changed);
    binder.files[0].bytes.clone_from(&changed);
    binder.files.push(original.clone());
    fs::write(world.folder.join(FILE), sb_containers::write_file(&binder, compression).unwrap()).unwrap();
    world.change("GameProgressParam");
    assert!(world.save().failed.is_empty());
    let (binder, _) = sb_containers::read_file::<Bnd4>(&bytes_of(&world, FILE)).unwrap();
    let kept = binder.files.iter().filter(|file| file.bytes == b"mine");
    assert_eq!(kept.count(), 2);
    let copies: Vec<_> =
        binder.files.into_iter().filter(|entry| entry.name == original.name).map(|entry| entry.bytes).collect();
    assert_eq!(copies, [changed, original.bytes]);
}

/// Takes the last rows out until there are `count`, or puts new ones behind them.
fn set_row_count(world: &World, param: &str, count: usize) {
    world.edit(|project| {
        let new = project.ids(count as u32);
        let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
        let (id, old) = (doc.id, doc.rows().len());
        let empty = DetachedRow { id: 0, name: None, data: vec![] };
        let rows: Vec<_> = match count < old {
            true => doc.rows()[count..].iter().map(|uid| (0, *uid, empty.clone())).collect(),
            false => (old..count).zip(new).map(|(i, uid)| (i, uid, doc.param().new_row(i as i32, None))).collect(),
        };
        project.execute(HISTORY, Box::new(Toggle { rows: Rows(id, rows), are_in: count < old })).map(drop)
    });
}

/// The files of the project without the copies.
fn own_files(world: &World) -> BTreeMap<String, Vec<u8>> {
    let is_own = |path: &str| path.starts_with("project/") && !path.contains("/.smithbox/");
    world.files().into_iter().filter(|(path, _)| is_own(path)).collect()
}

#[test]
fn a_param_that_could_not_be_loaded_again_is_refused() {
    let check = |name: &str| {
        let case = fixture(name);
        let world = World::of(&case);
        world.load().unwrap();
        for param in case.edits.iter().map(|edit| &edit.param) {
            if world.read(|_, banks| banks.primary.get(param).is_none()) {
                continue;
            }
            let before = own_files(&world);
            set_row_count(&world, param, 0);
            let report = world.save();
            let error = &report.failed[0].error;
            assert_eq!((report.failed.len(), error.code), (1, ErrorCode::Refused), "{name}: {report:?}");
            assert!(error.message.contains(param.as_str()) && error.message.contains("no rows"), "{error:?}");
            assert!(own_files(&world) == before, "{name}: {param}");
            assert_eq!(&world.unsaved(), std::slice::from_ref(param), "{name}");
            world.edit(|project| project.undo(HISTORY).map(drop));

            // A single row is found in another way when reading
            set_row_count(&world, param, 1);
            assert!(world.save().failed.is_empty(), "{name}");
            let edited = world.read(|_, banks| loaded(banks));
            world.load().unwrap();
            assert_eq!(world.read(|_, banks| loaded(banks)), edited, "{name}: {param}");
        }
    };
    let names = [
        "des",
        "ds1",
        "ds1r",
        "ds2_encrypted",
        "ds2s_first_loose",
        "ds2s_plain",
        "ds3",
        "ds3_first_loose",
        "bb",
        "sdt",
        "er_project",
        "ac6",
        "nr",
        "db",
        "db_nt",
    ];
    std::thread::scope(|scope| {
        names.chunks(4).for_each(|names| drop(scope.spawn(|| names.iter().for_each(|n| check(n)))))
    });

    let world = world_of("er_project", |_| ());
    world.load().unwrap();
    let before = own_files(&world);
    set_row_count(&world, "SeActivationRangeParam", 65_536);
    let report = world.save();
    assert!(report.failed[0].error.message.contains("65536 rows, but a param can only have 65535"), "{report:?}");
    assert!(own_files(&world) == before);
    world.edit(|project| project.undo(HISTORY).map(drop));
    set_row_count(&world, "SeActivationRangeParam", 65_535);
    assert!(world.save().failed.is_empty());
    world.load().unwrap();
    let count = world.read(|_, banks| banks.primary.get("SeActivationRangeParam").unwrap().rows().len());
    assert_eq!(count, 65_535);
}

#[test]
fn names_of_rows_survive_a_deletion_that_is_not_saved() {
    let world = world_of("er_stripped", |_| ());
    world.load().unwrap();
    world.change("SeActivationRangeParam");
    assert!(world.save().failed.is_empty());
    let saved = world.read(|_, banks| loaded(banks));
    set_row_count(&world, "SeActivationRangeParam", 2);
    hook(&world, |path| match path.ends_with("regulation.bin") {
        true => Err(AppError::refused("in use")),
        false => Ok(()),
    });
    assert_eq!(world.save().failed.len(), 1);
    // The user gives up
    world.load().unwrap();
    assert_eq!(world.read(|_, banks| loaded(banks)), saved);
}

#[test]
fn a_zstd_preference_from_another_game_keeps_the_ds3_regulation_codec() {
    let world =
        world_of("ds3", |settings| settings.ParamEditor_CompressionOverride = ParamSaveCompressionType::DCX_ZSTD);
    world.load().unwrap();
    let source = "game/Data0.bdt";
    let (codec, encrypted, before) = content("DS3", source, &bytes_of(&world, source));
    assert_eq!((codec, encrypted), (DcxType::DcxDflt10000_44_9, true));
    world.change("GameProgressParam");
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let saved = "project/Data0.bdt";
    let (written, encrypted, after) = content("DS3", saved, &bytes_of(&world, saved));
    assert_eq!((written, encrypted), (codec, true));
    assert_ne!(before, after);
    assert!(world.unsaved().is_empty());
    assert_eq!(
        world.host.shared.get::<Settings>().param_editor.ParamEditor_CompressionOverride,
        ParamSaveCompressionType::DCX_ZSTD
    );
}

/// The Game File Check browser test needs a source file already using an incompatible codec.
/// Its input is the C# case's unpacked BND4 written with `sb_containers::write_file(_, DcxType::DcxZstd)`.
#[test]
fn the_game_read_sample_is_the_ds3_regulation_repacked_with_zstd() {
    let source = "game/Data0.bdt";
    let original = from_base64(&fixture("ds3").files[source]);
    let (plain, codec) = sb_containers::decompress(include_bytes!("fixtures/game_read/ds3-zstd.dcx")).unwrap();
    assert_eq!(codec, DcxType::DcxZstd);
    assert_eq!(plain, content("DS3", source, &original).2);
}

#[test]
fn the_compression_of_a_regulation_can_be_chosen_again() {
    for name in ["er_project", "ds3", "ac6", "nr"] {
        let case = fixture(name);
        let world = World::of(&case);
        world.load().unwrap();
        let file = if case.game == "DS3" { "project/Data0.bdt" } else { "project/regulation.bin" };
        let steps = [
            (ParamSaveCompressionType::None, DcxType::None),
            (ParamSaveCompressionType::DCX_DFLT_10000_44_9, DcxType::DcxDflt10000_44_9),
        ];
        for (setting, expected) in steps {
            world.set_settings(|settings| settings.ParamEditor_CompressionOverride = setting);
            world.change(&case.edits[0].param);
            assert!(world.save().failed.is_empty());
            let (compression, is_encrypted, _) = content(&case.game, file, &bytes_of(&world, file));
            assert_eq!((compression, is_encrypted), (expected, true), "{name}");
            world.load().unwrap();
        }
    }
}

/// Which of two entries with the same name a game takes isn't known.
#[test]
fn copies_of_a_param_in_a_binder_are_kept_the_same() {
    let world = world_of("er_project", |_| ());
    let path = world.folder.join("project/regulation.bin");
    let read = || sb_containers::decrypt_regulation(&fs::read(&path).unwrap(), Game::Er, &Default::default()).unwrap();
    let (mut binder, compression) = read();
    let index = binder.files.iter().position(|file| file.name.as_ref().unwrap().contains("SeActivation")).unwrap();
    let original = binder.files[index].clone();
    binder.files.push(original.clone());
    binder.files.push(sb_containers::BinderFile { bytes: b"another".to_vec(), ..original.clone() });
    // The first one can't be read, so that the second is loaded
    binder.files[index].bytes = b"damaged".to_vec();
    binder.files.push(original.clone());
    fs::write(&path, sb_containers::encrypt_regulation(&binder, compression, Game::Er, None).unwrap()).unwrap();

    world.load().unwrap();
    world.change("SeActivationRangeParam");
    assert!(world.save().failed.is_empty());
    let saved = world.read(|_, banks| banks.primary.get("SeActivationRangeParam").unwrap().param().to_bytes().unwrap());
    let all: Vec<_> = read().0.files.into_iter().filter(|file| file.name == original.name).map(|f| f.bytes).collect();
    assert_eq!(all, [b"damaged".to_vec(), saved.clone(), b"another".to_vec(), saved]);
}

/// Dark Souls II, loose mode: a file that couldn't be read isn't replaced by the regulation's param until that is edited.
#[test]
fn a_loose_param_that_cannot_be_read_stays() {
    const FILE: &str = "project/Param/MapStateActParam.param";
    let world = world_of("ds2s_first_loose", |_| ());
    fs::create_dir_all(world.folder.join("project/Param")).unwrap();
    fs::write(world.folder.join(FILE), b"damaged").unwrap();
    world.load().unwrap();
    let count = world.read(|_, banks| banks.primary.docs().len());
    world.change("EnemyParam");
    assert!(world.save().failed.is_empty());
    assert_eq!(bytes_of(&world, FILE), b"damaged");
    let in_regulation = || {
        let data = bytes_of(&world, "project/enc_regulation.bnd.dcx");
        let (binder, _) = sb_containers::read_file::<Bnd4>(&data).unwrap();
        let names = binder.files.into_iter().filter_map(|file| file.name).filter(|name| name.contains(".param"));
        names.collect::<Vec<_>>()
    };
    let left = in_regulation();
    assert!(
        left.len() == 1 && left[0].contains("MapStateActParam"),
        "what has a file of its own is taken out: {left:?}"
    );
    world.load().unwrap();
    assert_eq!(world.read(|_, banks| banks.primary.docs().len()), count, "it is still in the regulation");

    world.change("MapStateActParam");
    let edited = world.read(|_, banks| loaded(banks));
    assert!(world.save().failed.is_empty());
    assert_eq!(bytes_of(&world, &format!("{FILE}.prev")), b"damaged");
    assert!(in_regulation().is_empty());
    world.load().unwrap();
    assert_eq!(world.read(|_, banks| loaded(banks)), edited);
}
