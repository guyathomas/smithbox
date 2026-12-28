//! `tests/fixtures/upgrader` is made by `parity-app/Generators/ParamUpgrader.cs`: three versions of a regulation with random
//! params, a project made from the oldest, and what C# makes of them.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;

use ed_param::assets::ParamTypeInfo;
use ed_param::bank::{ParamBanks, ParamEditor};
use ed_param::edit_core::{ParamView, ParamViews};
use ed_param::upgrader::*;
use sb_containers::{decompress, decrypt_regulation, encrypt_regulation, BinderFile, Bnd4, DcxType, Game, ReadOptions};
use sb_contract::list::SelectMode;
use sb_contract::*;
use sb_io::SoulsFile;
use sb_params::{FormatFlags1, FormatFlags2, Param, ParamDef, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Assets, Localization, ParamEditorSettings, Settings};
use serde_json::{json, Value as Json};
use sha2::{Digest, Sha256};

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-param/upgrader", ed_param::upgrader::register);
}

/// The files that the generator packed, by name.
struct Cases(BTreeMap<String, Vec<u8>>);

const VERSIONS: [u64; 3] = [11000001, 11000002, 11000003];

impl Cases {
    fn new() -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/upgrader/cases.bnd.dcx");
        let (data, _) = decompress(&fs::read(path).unwrap()).unwrap();
        let files = Bnd4::from_bytes(&data).unwrap().files;
        Self(files.into_iter().map(|file| (file.name.unwrap(), file.bytes)).collect())
    }

    fn text(&self, name: &str) -> &str {
        std::str::from_utf8(&self.0[name]).unwrap()
    }

    fn lines(&self, name: &str) -> Vec<&str> {
        self.text(name).split('\n').filter(|line| !line.is_empty()).collect()
    }

    fn context(&self, words: Arc<Localization>) -> Context {
        let defs = self.0.iter().filter(|(name, _)| name.ends_with(".xml")).map(|(name, xml)| {
            (name.trim_end_matches(".xml").to_owned(), Arc::new(ParamDef::from_xml(xml, true).unwrap()))
        });
        Context {
            game: ProjectType::ER,
            defs: defs.collect(),
            type_info: ParamTypeInfo::default(),
            options: ReadOptions::default(),
            words,
        }
    }

    fn regulation(&self, name: &str, context: &Context) -> Regulation {
        let binder = Bnd4::from_bytes(&self.0[&format!("{name}.bnd")]).unwrap();
        Regulation::read(&encrypted(&binder), context).unwrap()
    }

    fn diffs(&self, words: &Localization) -> Vec<RegulationDiff> {
        let read =
            |pair: &[u64]| RegulationDiff::from_json(&self.0[&format!("{}-{}.json", pair[0], pair[1])], words).unwrap();
        VERSIONS.windows(2).map(read).collect()
    }
}

fn encrypted(binder: &Bnd4) -> Vec<u8> {
    // Always the same bytes
    encrypt_regulation(binder, DcxType::DcxZstd, Game::Er, Some([7; 16])).unwrap()
}

/// A host for what needs no project.
fn empty_host() -> Arc<Host> {
    let host = Host::new(Shared::default(), Registry::default());
    sb_settings::load_from(&host.shared, &std::env::temp_dir().join("no-such-settings"));
    host
}

fn sorted_lines(text: &[&str]) -> Vec<String> {
    let mut lines: Vec<_> = text.iter().map(|line| (*line).to_owned()).collect();
    lines.sort_unstable();
    lines
}

/// For the browser test, which needs the files of a project and a copy that was kept: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/upgrader/project");
    let files = [
        ("game/regulation.bin", new()),
        ("game/param/systemparam/systemparam.parambnd.dcx", system()),
        ("project/regulation.bin", modded()),
        ("kept/regulation.bin", old()),
    ];
    for (path, data) in files {
        let path = folder.join(path);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &data).unwrap();
        }
        assert!(fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
    }
}

/// The same diffs as C# makes, to the byte.
#[test]
fn diffs_as_in_csharp() {
    let cases = Cases::new();
    let host = empty_host();
    let context = cases.context(host.shared.get());
    let regulations = ["1", "2", "3"].map(|name| cases.regulation(name, &context));
    assert!(regulations[0].unloaded.contains("P13") && regulations[2].unloaded.contains("P14"));
    for pair in regulations.windows(2) {
        let name = format!("{}-{}", pair[0].version, pair[1].version);
        let built = build(&pair[0], &pair[1], "Fixture", &context, &TaskContext::detached(&host, None)).unwrap();
        assert_eq!(sorted_lines(&built.notes.iter().map(String::as_str).collect::<Vec<_>>()), {
            sorted_lines(&cases.lines(&format!("{name}.notes")))
        });
        let theirs = cases.text(&format!("{name}.json"));
        let first = built.json.bytes().zip(theirs.bytes()).position(|(ours, theirs)| ours != theirs);
        let near = |text: &str| {
            let at = first.unwrap_or_default();
            String::from_utf8_lossy(&text.as_bytes()[at.saturating_sub(200)..text.len().min(at + 100)]).into_owned()
        };
        assert_eq!(near(&built.json), near(theirs), "{name}");
        assert_eq!(built.json.len(), theirs.len(), "{name}");
    }
}

/// The same params and conflicts.
#[test]
fn upgrades_as_in_csharp() {
    let cases = Cases::new();
    let host = empty_host();
    let cx = TaskContext::detached(&host, None);
    let context = cases.context(host.shared.get());
    let [oldest, newest, project] = ["1", "3", "project"].map(|name| cases.regulation(name, &context));
    let diffs = cases.diffs(&context.words);
    let versions = all_versions(newest.params.clone(), &diffs, &context, &cx).unwrap();
    assert_eq!(versions.len(), 3);
    for (name, param) in &oldest.params {
        assert_eq!(hash(&versions[0][name]).unwrap(), hash(param).unwrap(), "{name}");
    }
    // A param that is the same in two versions is there once
    let shared = versions[2]
        .iter()
        .filter(|(name, param)| versions[1].get(*name).is_some_and(|older| Arc::ptr_eq(older, param)));
    assert!(shared.count() > 3);

    let (params, conflicts) = upgrade(project.params.clone(), &diffs, &versions, &cx).unwrap();
    let hashes = params.iter().map(|(name, param)| {
        let file: String = Sha256::digest(param.to_bytes().unwrap()).iter().map(|byte| format!("{byte:02X}")).collect();
        format!("{name} {} {file}", hash(param).unwrap())
    });
    assert_eq!(hashes.collect::<Vec<_>>(), cases.lines("result"));
    let lines = conflicts.iter().flat_map(|Conflict { version, param, row, fields }| {
        let place = format!("{version} {param} {}", row.id);
        let mut lines: Vec<_> = fields
            .iter()
            .map(|FieldConflict { field, ours, old, new }| format!("{place} {field}|{ours}|{old}|{new}"))
            .collect();
        if lines.is_empty() {
            lines.push(place);
        }
        lines
    });
    let expected = cases.lines("conflicts");
    assert!(expected.iter().any(|line| line.contains('|')) && expected.iter().any(|line| !line.contains('|')));
    assert_eq!(lines.collect::<Vec<_>>(), expected);

    // The row that a conflict names has the project's value, before the upgrade and after it
    let value = |param: &Param, row: RowKey, field: &str| {
        let index = param.rows().iter().enumerate().filter(|(_, other)| other.id == row.id).nth(row.index as usize)?.0;
        param.value(index, param.column(field)?).ok()
    };
    let mut repeated = 0;
    for conflict in &conflicts {
        for FieldConflict { field, .. } in &conflict.fields {
            let of = |params: &Params| value(params.get(&conflict.param)?, conflict.row, field);
            let Some((before, after)) = of(&project.params).zip(of(&params)) else { continue };
            assert_eq!(before, after, "{conflict:?}");
            repeated += usize::from(conflict.row.index > 0);
        }
    }
    assert!(repeated > 3, "{repeated}");
}

#[test]
fn chains_as_in_csharp() {
    let cases = Cases::new();
    for line in cases.lines("chains") {
        let [steps, from, to, expected] = line.split(';').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let steps: Vec<_> = steps
            .split_whitespace()
            .map(|step| step.split_once('-').unwrap())
            .map(|(from, to)| Step { from: from.parse().unwrap(), to: to.parse().unwrap() })
            .collect();
        let found = match find_chain(&steps, from.parse().unwrap(), to.parse().unwrap()) {
            Ok(chain) => chain.iter().map(usize::to_string).collect::<Vec<_>>().join(" "),
            Err(missing) => format!("missing {missing}"),
        };
        assert_eq!(found, expected, "{line}");
    }
}

/// Every diff that comes with the program.
#[test]
fn bundled_diffs_are_written_as_they_were() {
    let words = empty_host().shared.get::<Localization>();
    let mut files = Vec::new();
    for game in ["ER", "AC6", "NR"] {
        let folder = Assets::path("PARAM").join(game).join("Upgrader Diffs");
        files.extend(fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()));
    }
    assert!(files.len() > 50);
    for path in files {
        let data = fs::read(&path).unwrap();
        let diff = RegulationDiff::from_json(&data, &words).unwrap();
        let steps = format!("{}-{}.json", diff.from_version, diff.to_version);
        assert_eq!(path.file_name().unwrap(), steps.as_str());
        assert!(diff.to_json().unwrap().as_bytes() == data.trim_ascii_end(), "{}", path.display());
    }
}

/// A file with other bytes in it is refused or makes other params, but nothing worse.
#[test]
fn damaged_diffs() {
    let cases = Cases::new();
    let host = empty_host();
    let cx = TaskContext::detached(&host, None);
    let context = cases.context(host.shared.get());
    let newest = cases.regulation("3", &context);
    let text = cases.text(&format!("{}-{}.json", VERSIONS[1], VERSIONS[2]));
    let project = cases.regulation("2", &context);

    let mut random = 7_u64;
    let mut next = |below: usize| {
        random = random.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (random >> 33) as usize % below
    };
    let mut worked = 0;
    for _ in 0..150 {
        let mut data = text.as_bytes().to_vec();
        for _ in 0..next(3) + 1 {
            let digits: Vec<_> = (0..200).map(|_| next(data.len())).filter(|at| data[*at].is_ascii_digit()).collect();
            for at in digits.iter().take(1 + next(4)) {
                data[*at] = b"0123456789-.ANx"[next(15)];
            }
        }
        let Ok(diff) = RegulationDiff::from_json(&data, &context.words) else { continue };
        let Ok(versions) = all_versions(newest.params.clone(), std::slice::from_ref(&diff), &context, &cx) else {
            continue;
        };
        worked += usize::from(upgrade(project.params.clone(), &[diff], &versions, &cx).is_ok());
    }
    assert!(worked > 0);
    for cut in [0, 1, 2, text.len() / 2, text.len() - 1] {
        assert!(RegulationDiff::from_json(&text.as_bytes()[..cut], &context.words).is_err());
    }
}

/// The versions of the projects below. No diff that comes with the program is for them.
const OLD: u64 = 19000001;
const MIDDLE: u64 = 19000002;
const NEW: u64 = 19000003;

/// Rows of `EquipParamAccessory` as `(ID, weight, sellValue)`, for what the tests change.
type Rows<'a> = &'a [(i32, f32, i32)];

fn def(name: &str) -> Arc<ParamDef> {
    def_of("ER", name)
}

fn def_of(game: &str, name: &str) -> Arc<ParamDef> {
    let path = Assets::path("PARAM").join(game).join("Defs").join(format!("{name}.xml"));
    Arc::new(ParamDef::from_xml(&fs::read(path).unwrap(), true).unwrap())
}

fn empty(name: &str, version: u64) -> Param {
    let mut param = Param::from_paramdef(def(name), false, version).unwrap();
    // As the files of Elden Ring
    (param.format_2d, param.format_2e) = (FormatFlags1(0x85), FormatFlags2(0x07));
    param.paramdef_format_version = 203;
    param
}

fn accessories(version: u64, rows: Rows) -> Vec<u8> {
    let mut param = empty("EquipParamAccessory", version);
    let columns = ["weight", "sellValue"].map(|field| *param.column(field).unwrap());
    for (id, weight, value) in rows {
        let mut row = param.new_row(*id, Some(format!("Row {id}")));
        for (column, value) in columns.iter().zip([Value::F32(*weight), Value::I32(*value)]) {
            column.write(&mut row.data, false, &value).unwrap();
        }
        param.add_row(row).unwrap();
    }
    param.to_bytes().unwrap()
}

fn binder(version: u64, params: &[(&str, Vec<u8>)]) -> Bnd4 {
    let files = params.iter().zip(0..).map(|((name, data), id)| BinderFile {
        id,
        name: Some(format!("N:\\GR\\data\\Param\\param\\GameParam\\{name}.param")),
        bytes: data.clone(),
        ..BinderFile::default()
    });
    Bnd4 { version: version.to_string(), files: files.collect(), ..Bnd4::default() }
}

fn regulation(version: u64, params: &[(&str, Vec<u8>)]) -> Vec<u8> {
    encrypted(&binder(version, params))
}

/// A param with rows that have nothing but zeroes.
fn plain(name: &'static str, version: u64, rows: i32) -> (&'static str, Vec<u8>) {
    let mut param = empty(name, version);
    for index in 0..rows {
        param.add_row(param.new_row(index * 10, Some(format!("Row {index}")))).unwrap();
    }
    (name, param.to_bytes().unwrap())
}

/// The oldest version, in which the project was made.
fn old() -> Vec<u8> {
    let rows = [(100, 1.0, 10), (200, 2.0, 20), (200, 2.5, 25), (300, 3.0, 30)];
    regulation(
        OLD,
        &[
            ("EquipParamAccessory", accessories(OLD, &rows)),
            plain("EquipMtrlSetParam", OLD, 3),
            plain("ActionButtonParam", OLD, 2),
        ],
    )
}

fn middle() -> Vec<u8> {
    let rows = [(100, 1.0, 11), (200, 2.0, 20), (200, 2.5, 26), (300, 3.0, 30)];
    regulation(
        MIDDLE,
        &[
            ("EquipParamAccessory", accessories(MIDDLE, &rows)),
            plain("EquipMtrlSetParam", MIDDLE, 3),
            plain("ActionButtonParam", MIDDLE, 2),
        ],
    )
}

/// `ActionButtonParam` is gone and `EquipParamGoods` is new.
fn new() -> Vec<u8> {
    let rows = [(100, 9.0, 12), (200, 2.0, 20), (200, 2.5, 26), (250, 7.0, 7), (300, 3.0, 33)];
    regulation(
        NEW,
        &[
            ("EquipParamAccessory", accessories(NEW, &rows)),
            plain("EquipMtrlSetParam", NEW, 4),
            plain("EquipParamGoods", NEW, 1),
        ],
    )
}

/// Changes the weight of the first row, which the game changes too, the value of the second one with the ID 200, and has rows
/// of its own.
fn modded() -> Vec<u8> {
    let rows = [(100, 5.0, 10), (200, 2.0, 20), (200, 2.5, 99), (250, 1.5, 1), (300, 3.0, 30), (400, 4.0, 40)];
    regulation(
        OLD,
        &[
            ("EquipParamAccessory", accessories(OLD, &rows)),
            plain("EquipMtrlSetParam", OLD, 3),
            plain("ActionButtonParam", OLD, 2),
        ],
    )
}

/// The params that are in a file of their own.
fn system() -> Vec<u8> {
    binder(NEW, &[plain("GestureParam", NEW, 2)]).to_bytes().unwrap()
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    /// The project of [`modded`] with the newest game.
    fn new() -> Self {
        Self::of(&new(), &modded())
    }

    fn of(game: &[u8], project: &[u8]) -> Self {
        Self::with(
            ProjectType::ER,
            &[
                ("game/regulation.bin", game),
                ("project/regulation.bin", project),
                ("game/param/systemparam/systemparam.parambnd.dcx", &system()),
            ],
        )
    }

    fn with(game: ProjectType, files: &[(&str, &[u8])]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-upgrader-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("project")).unwrap();
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        ed_param::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        host.shared.provide(Arc::new(LocalFolder::at(folder.join("local"))));
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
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
        let world = Self { host, id, folder };
        world.load();
        world
    }

    fn load(&self) {
        ParamEditor.load(&TaskContext::detached(&self.host, Some(self.id))).unwrap();
    }

    fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    /// Runs a task to its end.
    fn run(&self, name: &str, args: Json) -> Result<Json> {
        let task = TaskId(self.call(name, args)?.as_u64().unwrap() as u32);
        let answer = self.host.shared.tasks().wait(task)?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    fn state(&self) -> Json {
        self.call("param/upgrade", Json::Null).unwrap()
    }

    fn check_state(&self) -> Json {
        self.state()["check"]["state"].clone()
    }

    fn write(&self, name: &str, data: &[u8]) -> Json {
        let path = self.folder.join(name);
        fs::write(&path, data).unwrap();
        json!({ "kind": "File", "path": path })
    }

    /// Makes the diff of a step.
    fn make_diff(&self, older: &[u8], newer: &[u8]) {
        let (older, newer) = (self.write("older.bin", older), self.write("newer.bin", newer));
        self.run("param/upgrade/generate", json!({ "older": older, "newer": newer })).unwrap();
    }

    fn make_diffs(&self) {
        self.make_diff(&old(), &middle());
        self.make_diff(&middle(), &new());
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &ParamBanks) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<ParamBanks>()?))).unwrap()
    }

    fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| ParamEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }

    fn file(&self, path: &str) -> Vec<u8> {
        fs::read(self.folder.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    fn conflicts(&self, open: Json) -> (Json, Vec<Json>) {
        let args = json!({ "source": "param/upgrade/conflicts", "args": { "view": 0, "open": open } });
        let list = self.call("list/open", args).unwrap()["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 100 })).unwrap();
        (list, window["rows"].as_array().unwrap().clone())
    }

    /// Until the next call no file with this ending can be written.
    fn fail_to_write(&self, suffix: &'static str) {
        let files = self.read(|project, _| project.parts.get::<ProjectModel>().unwrap().files.clone());
        files.before_write(move |writes| match writes.iter().any(|(path, _)| path.as_str().ends_with(suffix)) {
            true => Err(AppError::new(ErrorCode::Io, "The disk is full")),
            false => Ok(()),
        });
    }

    /// Renames the first row of a param as the user does.
    fn rename(&self, param: &str) {
        let doc = self.read(|_, banks| banks.primary.get(param).unwrap().id.0);
        self.call("param/view/select-param", json!({ "view": 0, "param": doc })).unwrap();
        let row = self.read(|_, banks| banks.primary.get(param).unwrap().row_uid(0));
        let rows = json!({ "view": 0, "rows": [row], "mode": "Replace", "active": row });
        self.call("param/view/select-rows", rows).unwrap();
        self.call("param/row/rename", json!({ "view": 0, "rows": null, "name": "Mine" })).unwrap();
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// What the rows of the accessories have, from the bank or from a file.
fn rows_of(param: &Param) -> Vec<(i32, f32, i32)> {
    let value = |index: usize, field: &str| param.value(index, param.column(field).unwrap()).unwrap();
    let number = |value: Value| match value {
        Value::F32(value) => value,
        value => panic!("{value:?}"),
    };
    let rows = param.rows().iter().enumerate();
    rows.map(|(index, row)| (row.id, number(value(index, "weight")), value(index, "sellValue").to_i32().unwrap()))
        .collect()
}

/// The version and the params of a written regulation.
fn written(data: &[u8]) -> (String, BTreeMap<String, Param>) {
    let (binder, _) = decrypt_regulation(data, Game::Er, &ReadOptions::default()).unwrap();
    let params = binder.files.into_iter().map(|file| {
        let name = file.name.unwrap();
        let name = name.rsplit('\\').next().unwrap().trim_end_matches(".param").to_owned();
        let mut param = Param::from_bytes(&file.bytes).unwrap();
        param.apply_paramdef(def(&name), NEW).unwrap();
        (name, param)
    });
    (binder.version, params.collect())
}

/// The project's changes, and the game's where the project has none.
const UPGRADED: Rows = &[(100, 5.0, 12), (200, 2.0, 20), (200, 2.5, 99), (250, 1.5, 1), (300, 3.0, 33), (400, 4.0, 40)];

#[test]
fn an_upgrade_from_start_to_end() {
    let world = World::new();
    // The game's regulation is kept, because no diff begins at its version
    let kept = world.folder.join("local/ER/Snapshots").join(NEW.to_string()).join("regulation.bin");
    assert!(fs::read(&kept).unwrap() == new());
    let state = world.state();
    assert_eq!((&state["isSupported"], &state["isNeeded"], &state["check"]), (&json!(true), &json!(true), &Json::Null));
    assert_eq!((&state["projectVersion"], &state["gameVersion"]), (&json!("1.90.0.0001"), &json!("1.90.0.0003")));

    // One step after the other is missing
    world.run("param/upgrade/check", Json::Null).unwrap();
    assert_eq!(world.state()["missing"], "1.90.0.0003");
    let middle_file = world.write("middle.bin", &middle());
    let made = json!({ "older": middle_file, "newer": { "kind": "Game" } });
    world.run("param/upgrade/generate", made).unwrap();
    let path = world.folder.join("local/ER/Diffs/19000002-19000003.json").display().to_string();
    assert_eq!(
        world.state()["generated"]["text"],
        format!("Made the upgrade data for 1.90.0.0002 to 1.90.0.0003: {path}")
    );
    assert_eq!(world.state()["missing"], Json::Null);
    world.run("param/upgrade/check", Json::Null).unwrap();
    assert_eq!(world.state()["missing"], "1.90.0.0002");
    world.make_diffs();

    world.run("param/upgrade/check", Json::Null).unwrap();
    let versions = json!(["1.90.0.0001", "1.90.0.0002", "1.90.0.0003"]);
    assert_eq!(
        world.state()["check"],
        json!({
            "versions": versions, "conflicts": 3, "replaced": [], "removed": ["ActionButtonParam"], "state": "Ready",
        })
    );
    assert!(world.unsaved().is_empty());

    // The rows of the project that are still there keep their ids
    let ids = |param: &str| world.read(|_, banks| banks.primary.get(param).map(|doc| (doc.id, doc.rows().to_vec())));
    let before = ids("EquipParamAccessory").unwrap();
    // One view shows the param that the upgrade takes out, the other one two rows of a param that stays
    let gone = ids("ActionButtonParam").unwrap().0;
    let other = world.call("param/view/open", Json::Null).unwrap();
    world.call("param/view/select-param", json!({ "view": other, "param": gone })).unwrap();
    world.call("param/view/select-param", json!({ "view": 0, "param": before.0 })).unwrap();
    let rows = json!({ "view": 0, "rows": before.1[1..3], "mode": "Replace", "active": before.1[2] });
    world.call("param/view/select-rows", rows).unwrap();
    let old_file = world.file("project/regulation.bin");
    world.run("param/upgrade/apply", Json::Null).unwrap();
    assert_eq!(ids("EquipParamAccessory").unwrap(), before);
    let views = world.read(|project, _| {
        let views = project.parts.get::<ParamViews>().unwrap();
        views.open_views().map(|(_, view)| (view.param(), view.rows().to_vec(), view.active_row())).collect::<Vec<_>>()
    });
    let rows = before.1[1..3].to_vec();
    assert_eq!(views, [(Some(before.0), rows, Some(before.1[2])), (None, Vec::new(), None)]);
    assert!(ids("ActionButtonParam").is_none() && ids("EquipParamGoods").is_some());
    let found = world.read(|_, banks| rows_of(banks.primary.get("EquipParamAccessory").unwrap().param()));
    assert_eq!(found, UPGRADED);

    // It is saved, from the game's new regulation
    let (version, params) = written(&world.file("project/regulation.bin"));
    assert_eq!(version, NEW.to_string());
    assert_eq!(params.keys().collect::<Vec<_>>(), ["EquipMtrlSetParam", "EquipParamAccessory", "EquipParamGoods"]);
    assert_eq!(rows_of(&params["EquipParamAccessory"]), UPGRADED);
    assert_eq!(params["EquipMtrlSetParam"].rows().len(), 4);
    assert!(world.file("project/regulation.bin.prev") == old_file);
    assert!(world.unsaved().is_empty());
    assert!(!world.read(|_, banks| banks.start_from_vanilla));
    // Params of other files stay, and aren't copied into the project
    assert!(ids("GestureParam").is_some() && !world.folder.join("project/param").exists());

    let state = world.state();
    assert_eq!((&state["isNeeded"], &state["check"]["state"]), (&json!(false), &json!("Applied")));
    assert_eq!(state["projectVersion"], "1.90.0.0003");
    let error = world.run("param/upgrade/check", Json::Null).unwrap_err();
    assert_eq!((error.code, error.message.as_str()), (ErrorCode::Refused, "The params don't need upgrading."));
    world.load();
    assert_eq!(world.read(|_, banks| rows_of(banks.primary.get("EquipParamAccessory").unwrap().param())), UPGRADED);
}

#[test]
fn conflicts_are_a_tree() {
    let world = World::new();
    assert!(world.conflicts(json!([])).1.is_empty());
    world.make_diffs();
    world.run("param/upgrade/check", Json::Null).unwrap();
    let (_, closed) = world.conflicts(json!([]));
    let [param] = &closed[..] else { panic!("{closed:?}") };
    assert_eq!(
        (&param["cells"], &param["heading"], &param["open"]),
        (&json!(["EquipParamAccessory (3)"]), &json!(true), &json!(false))
    );
    let (list, rows) = world.conflicts(json!([param["id"]]));
    let texts: Vec<_> = rows.iter().map(|row| row["cells"][0].as_str().unwrap()).collect();
    assert_eq!(
        texts[1..],
        [
            "Row 200, sellValue (1.90.0.0002): yours 99, was 25, update 26. Yours is kept.",
            "Row 100, weight (1.90.0.0003): yours 5, was 1, update 9. Yours is kept.",
            "Row 250: added by both your project and the 1.90.0.0003 update. Your row is kept.",
        ]
    );

    // A click shows the row
    let select = |row: &Json| {
        let args = json!({ "list": list, "rows": { "kind": "One", "id": row["id"] }, "mode": "Replace" });
        world.call("list/select", args).unwrap();
    };
    select(&rows[3]);
    let selected: Vec<_> = world.conflicts(json!([param["id"]])).1.iter().map(|row| row["selected"].clone()).collect();
    assert_eq!(selected, [false, false, false, true]);
    let shown = || {
        world.read(|project, banks| {
            let view = project.parts.get::<ParamViews>().unwrap().get(0).unwrap();
            let (doc, index) = banks.find(view.active_row().unwrap()).unwrap();
            (doc.name.clone(), index)
        })
    };
    assert_eq!(shown(), ("EquipParamAccessory".to_owned(), 3));
    // Two rows have the ID 200, and this is about the second one
    select(&rows[1]);
    assert_eq!(shown(), ("EquipParamAccessory".to_owned(), 2));
    world.run("param/upgrade/apply", Json::Null).unwrap();
    select(&rows[1]);
    assert_eq!(shown(), ("EquipParamAccessory".to_owned(), 2));
    select(&rows[2]);
    assert_eq!(shown(), ("EquipParamAccessory".to_owned(), 0));
}

/// What was changed after the check isn't lost.
#[test]
fn a_change_after_the_check() {
    let world = World::new();
    world.make_diffs();
    world.run("param/upgrade/check", Json::Null).unwrap();
    world.rename("EquipMtrlSetParam");
    assert_eq!(world.check_state(), "Outdated");
    let error = world.run("param/upgrade/apply", Json::Null).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert!(error.message.contains("changed after the check"), "{error}");
    assert!(world.file("project/regulation.bin") == modded());
    assert_eq!(world.state()["projectVersion"], "1.90.0.0001");

    world.run("param/upgrade/check", Json::Null).unwrap();
    assert_eq!(world.check_state(), "Ready");
    world.run("param/upgrade/apply", Json::Null).unwrap();
    let (_, params) = written(&world.file("project/regulation.bin"));
    assert_eq!(params["EquipMtrlSetParam"].rows()[0].name.as_deref(), Some("Mine"));
    // The step would put back a row that isn't the same any more
    let steps = world.call("edit/steps", json!({ "editor": "param", "view": 0 })).unwrap();
    assert_eq!(steps["undo"].as_array().unwrap().len(), 0, "{steps}");
}

/// Without a backup nothing is changed.
#[test]
fn a_backup_that_fails() {
    let world = World::new();
    world.make_diffs();
    world.run("param/upgrade/check", Json::Null).unwrap();
    world.fail_to_write(".prev");
    let error = world.run("param/upgrade/apply", Json::Null).unwrap_err();
    assert!(error.message.contains("backup regulation.bin.prev couldn't be written"), "{error}");
    assert!(error.details.unwrap().contains("The disk is full"));
    assert_eq!(world.check_state(), "Ready");
    assert!(world.file("project/regulation.bin") == modded());
    assert!(world.unsaved().is_empty());

    // A save that fails can be tried again
    world.fail_to_write("regulation.bin");
    let error = world.run("param/upgrade/apply", Json::Null).unwrap_err();
    assert!(error.message.contains("saving them failed"), "{error}");
    assert_eq!(world.check_state(), "NotSaved");
    assert!(world.file("project/regulation.bin") == modded());
    assert_eq!(world.unsaved().len(), 3);
    world.fail_to_write("nothing");
    ParamEditor.save(&TaskContext::detached(&world.host, Some(world.id)), SaveScope::All).unwrap();
    let (version, params) = written(&world.file("project/regulation.bin"));
    assert_eq!((version, rows_of(&params["EquipParamAccessory"])), (NEW.to_string(), UPGRADED.to_vec()));
    assert_eq!((world.check_state(), &world.state()["error"]), (json!("Applied"), &Json::Null));
}

/// The upgrade is saved, but not what was unsaved in another file.
#[test]
fn another_file_that_cannot_be_saved() {
    let world = World::new();
    world.make_diffs();
    world.rename("GestureParam");
    world.run("param/upgrade/check", Json::Null).unwrap();
    world.fail_to_write("systemparam.parambnd.dcx");
    let error = world.run("param/upgrade/apply", Json::Null).unwrap_err();
    assert_eq!((world.check_state(), &world.state()["error"]), (json!("Applied"), &json!(error)));
    assert_eq!(written(&world.file("project/regulation.bin")).0, NEW.to_string());
    assert_eq!(world.unsaved(), ["GestureParam"]);
}

/// The game was updated while the project is open.
#[test]
fn a_game_with_another_version() {
    let world = World::of(&middle(), &modded());
    world.make_diff(&old(), &middle());
    world.run("param/upgrade/check", Json::Null).unwrap();
    fs::write(world.folder.join("game/regulation.bin"), new()).unwrap();
    for task in ["param/upgrade/apply", "param/upgrade/check"] {
        let error = world.run(task, Json::Null).unwrap_err();
        assert!(error.message.contains("is not version 1.90.0.0002"), "{error}");
        // Also for a page that is opened afterwards
        assert_eq!(world.state()["error"], json!(error));
    }
    assert!(world.file("project/regulation.bin") == modded());
    // Until the next try
    fs::write(world.folder.join("game/regulation.bin"), middle()).unwrap();
    world.run("param/upgrade/check", Json::Null).unwrap();
    assert_eq!((world.check_state(), &world.state()["error"]), (json!("Ready"), &Json::Null));
}

#[test]
fn making_a_diff() {
    let world = World::new();
    let generate =
        |older: &Json, newer: &Json| world.run("param/upgrade/generate", json!({ "older": older, "newer": newer }));
    let game = json!({ "kind": "Game" });
    let kept = world.run("param/upgrade/snapshots", Json::Null).unwrap();
    assert_eq!(kept, json!([{ "version": "19000003", "text": "1.90.0.0003" }]));
    let snapshot = json!({ "kind": "Snapshot", "version": "19000003" });
    let error = generate(&snapshot, &game).unwrap_err();
    assert_eq!(
        error.message,
        "The older regulation (1.90.0.0003) must be an older version than the newer one (1.90.0.0003)."
    );
    for nothing in [json!({ "kind": "File", "path": "" }), json!({ "kind": "Snapshot", "version": "1" })] {
        assert_eq!(generate(&nothing, &game).unwrap_err().message, "Select a regulation.bin for both sides.");
    }
    let broken = world.write("broken.bin", &[1; 100]);
    let error = generate(&broken, &game).unwrap_err();
    assert!(error.message.starts_with("Failed to make the upgrade data: "), "{error}");
    // A page that is opened later says so too
    let state = world.state();
    assert_eq!((&state["generatorError"]["message"], &state["generated"]), (&json!(error.message), &Json::Null));

    let folder = world.run("param/upgrade/folder", Json::Null).unwrap();
    assert!(Path::new(folder.as_str().unwrap()).is_dir());

    // One param can't be read, and the rows of another have a size that isn't that of its paramdef
    let mut other_size = empty("EquipParamGoods", OLD);
    other_size.param_type = Some("EQUIP_MTRL_SET_PARAM_ST".to_owned());
    other_size.add_row(other_size.new_row(1, None)).unwrap();
    let files = [
        ("EquipParamAccessory", accessories(OLD, &[(1, 1.0, 1)])),
        ("Nothing", vec![1; 20]),
        ("EquipMtrlSetParam", other_size.to_bytes().unwrap()),
    ];
    let odd = world.write("odd.bin", &regulation(OLD, &files));
    generate(&odd, &game).unwrap();
    let state = world.state();
    assert_eq!(state["generatorError"], Json::Null);
    let notes = state["generated"]["notes"].as_array().unwrap();
    assert!(notes[0].as_str().unwrap().starts_with("1.90.0.0001: Nothing: could not be read ("), "{notes:?}");
    let size = "1.90.0.0001: EquipMtrlSetParam: the paramdef does not fit (";
    assert!(notes[1].as_str().unwrap().starts_with(size), "{notes:?}");
}

/// A name leads to other versions than the diff in the file.
#[test]
fn a_diff_with_the_wrong_name() {
    let world = World::new();
    world.make_diffs();
    let folder = world.folder.join("local/ER/Diffs");
    fs::copy(folder.join("19000001-19000002.json"), folder.join("19000002-19000003.json")).unwrap();
    let error = world.run("param/upgrade/check", Json::Null).unwrap_err();
    assert_eq!(error.message, "The upgrade failed: The diff file isn't for the versions in its name.");
    assert!(error.details.unwrap().contains("19000002-19000003.json"));
}

#[test]
fn copies_of_the_game_are_kept_only_when_they_are_needed() {
    // A diff that comes with the program begins at the first version, the user has one for the second
    let world = World::of(&regulation(11601000, &[plain("EquipMtrlSetParam", 11601000, 1)]), &old());
    let snapshots = world.folder.join("local/ER/Snapshots");
    assert!(!snapshots.exists());
    world.make_diff(&old(), &middle());
    fs::write(world.folder.join("game/regulation.bin"), old()).unwrap();
    world.load();
    assert!(!snapshots.exists());

    fs::write(world.folder.join("game/regulation.bin"), middle()).unwrap();
    let keep = |keep: bool| {
        world.host.shared.update::<Settings, _>(|all| {
            all.param_editor.ParamEditor_Upgrader_Keep_Regulation_Snapshots = keep;
        });
    };
    keep(false);
    world.load();
    assert!(!snapshots.exists());
    keep(true);
    // A copy that can't be made doesn't hold the load
    fs::write(&snapshots, "a file").unwrap();
    world.load();
    fs::remove_file(&snapshots).unwrap();
    world.load();
    assert!(fs::read(snapshots.join("19000002/regulation.bin")).unwrap() == middle());
}

#[test]
fn other_games_have_no_upgrades() {
    let mut param = Param::from_paramdef(def_of("SDT", "EquipMtrlSetParam"), false, 0).unwrap();
    param.add_row(param.new_row(1, None)).unwrap();
    let params = binder(1, &[("EquipMtrlSetParam", param.to_bytes().unwrap())]).to_bytes().unwrap();
    let path = "game/param/gameparam/gameparam.parambnd.dcx";
    let world = World::with(ProjectType::SDT, &[(path, &params)]);
    let state = world.state();
    assert_eq!((&state["isSupported"], &state["isNeeded"]), (&json!(false), &json!(false)));
    for task in ["param/upgrade/check", "param/upgrade/snapshots", "param/upgrade/folder"] {
        let error = world.run(task, Json::Null).unwrap_err();
        assert_eq!(error.code, ErrorCode::Unsupported);
        assert!(error.message.contains("supports Elden Ring, Armored Core VI and Nightreign"), "{error}");
    }
}

/// What the project can lose is named before the upgrade is applied.
#[test]
fn params_that_are_lost() {
    let mut broken = plain("EquipMtrlSetParam", OLD, 3).1;
    broken.truncate(broken.len() / 2);
    let files = [
        ("EquipParamAccessory", accessories(OLD, &[(100, 5.0, 10)])),
        ("EquipMtrlSetParam", broken),
        plain("ActionButtonParam", OLD, 2),
        ("OnlyInProject", plain("EquipMtrlSetParam", OLD, 1).1),
        // Which the game got later
        plain("EquipParamGoods", OLD, 3),
    ];
    let world = World::of(&new(), &regulation(OLD, &files));
    world.make_diffs();
    world.run("param/upgrade/check", Json::Null).unwrap();
    let check = &world.state()["check"];
    assert_eq!(check["replaced"], json!(["EquipMtrlSetParam", "EquipParamGoods"]));
    assert_eq!(check["removed"], json!(["ActionButtonParam", "OnlyInProject"]));

    world.run("param/upgrade/apply", Json::Null).unwrap();
    let (_, params) = written(&world.file("project/regulation.bin"));
    let rows: Vec<_> = params.iter().map(|(name, param)| (name.as_str(), param.rows().len())).collect();
    assert_eq!(rows, [("EquipMtrlSetParam", 4), ("EquipParamAccessory", 2), ("EquipParamGoods", 1)]);
}

/// The tool speaks of the params that are loaded, not of those from before.
#[test]
fn params_that_are_loaded_again() {
    let world = World::new();
    world.make_diffs();
    world.run("param/upgrade/check", Json::Null).unwrap();
    world.run("param/upgrade/apply", Json::Null).unwrap();
    assert_eq!(world.check_state(), "Applied");
    let folder = world.folder.join("project");
    fs::copy(folder.join("regulation.bin.prev"), folder.join("regulation.bin")).unwrap();
    world.load();
    let state = world.state();
    assert_eq!((&state["projectVersion"], &state["isNeeded"]), (&json!("1.90.0.0001"), &json!(true)));
    assert_eq!((&state["check"], &state["generated"]), (&Json::Null, &Json::Null));
    assert!(world.conflicts(json!([])).1.is_empty());

    // Nor of an upgrade that couldn't be saved
    world.run("param/upgrade/check", Json::Null).unwrap();
    world.fail_to_write("regulation.bin");
    world.run("param/upgrade/apply", Json::Null).unwrap_err();
    assert_eq!(world.check_state(), "NotSaved");
    world.load();
    let state = world.state();
    assert_eq!((&state["isNeeded"], &state["check"], &state["error"]), (&json!(true), &Json::Null, &Json::Null));
}

/// Only a view that leads to a param that the upgrade takes out forgets something.
#[test]
fn views_after_an_upgrade() {
    let world = World::new();
    world.make_diffs();
    let docs = ["EquipParamAccessory", "EquipMtrlSetParam", "ActionButtonParam"]
        .map(|name| world.read(|_, banks| banks.primary.get(name).map(|doc| (doc.id, doc.rows().to_vec())).unwrap()));
    let [(accessories, rows), (materials, other_rows), (gone, _)] = &docs;
    let select = |view: &mut ParamView, doc: DocId, rows: &[u32]| {
        view.select_param(doc);
        view.select(&rows[1..3], SelectMode::Replace, Some(rows[2]));
        view.set_compare_row(Some(rows[0]));
    };
    let fill = |project: &mut Project| {
        assert_eq!(ParamViews::open(project)?, 1);
        ParamViews::update(project, 1, |view| view.select_param(*gone))?;
        for number in [0, 1] {
            ParamViews::update(project, number, |view| {
                select(view, *materials, other_rows);
                select(view, *accessories, rows);
            })?;
        }
        Ok(())
    };
    world.host.edit_project(world.id, fill).unwrap();
    world.run("param/upgrade/check", Json::Null).unwrap();
    world.run("param/upgrade/apply", Json::Null).unwrap();

    let views = world.read(|project, _| project.parts.get::<ParamViews>().unwrap().clone());
    let [mut first, mut second] = [0, 1].map(|number| views.get(number).unwrap().clone());
    let selected = |view: &ParamView| (view.param(), view.rows().to_vec(), view.active_row(), view.compare_row());
    let expected = |doc: DocId, rows: &[u32]| (Some(doc), rows[1..3].to_vec(), Some(rows[2]), Some(rows[0]));
    assert_eq!(selected(&first), expected(*accessories, rows));
    assert_eq!(selected(&second), expected(*accessories, rows));
    first.select_param(*materials);
    assert_eq!(selected(&first), expected(*materials, other_rows));
    let mut before = Vec::new();
    while second.can_go_back() {
        second.back(|_| true);
        before.push(second.param().unwrap());
    }
    assert!(before.contains(materials) && !before.contains(gone), "{before:?}");
}

/// Merging an older regulation needs the versions too.
#[test]
fn versions_for_other_tools() {
    let world = World::new();
    let cx = TaskContext::detached(&world.host, Some(world.id));
    assert_eq!(rebuild_from(&cx, OLD).unwrap().err(), Some(NEW));
    world.make_diffs();
    let Rebuilt { diffs, versions, .. } = rebuild_from(&cx, OLD).unwrap().unwrap_or_else(|missing| panic!("{missing}"));
    assert_eq!(diffs.iter().map(|diff| diff.to_version).collect::<Vec<_>>(), [MIDDLE, NEW]);
    let values = versions.iter().map(|params| rows_of(&params["EquipParamAccessory"])[0]).collect::<Vec<_>>();
    assert_eq!(values, [(100, 1.0, 10), (100, 1.0, 11), (100, 9.0, 12)]);
    // The newest one is what is in memory already
    let is_same = |banks: &ParamBanks| {
        let loaded = banks.vanilla.get("EquipParamAccessory").unwrap().param();
        std::ptr::eq(loaded, &*versions[2]["EquipParamAccessory"])
    };
    assert!(world.read(|_, banks| is_same(banks)));
}

/// What is wrong in a diff is said in the user's language.
#[test]
fn values_that_a_field_cannot_have() {
    let world = World::new();
    world.make_diffs();
    let file = world.folder.join("local/ER/Diffs/19000001-19000002.json");
    let text = fs::read_to_string(&file).unwrap();
    let value = r#""Fields":{"sellValue":"10"}"#;
    assert!(text.contains(value), "{text}");
    for (wrong, expected) in [
        (r#""Fields":{"sellValue":"ten"}"#, "The diff has \"ten\" for sellValue, which that field can't have."),
        (r#""Data":"0G""#, "The diff has bytes for row 100 that aren't hexadecimal."),
    ] {
        fs::write(&file, text.replace(value, wrong)).unwrap();
        let error = world.run("param/upgrade/check", Json::Null).unwrap_err();
        assert_eq!(error.message, format!("The upgrade failed: {expected}"));
    }
}

/// The files of Armored Core VI often have a type that isn't theirs, or none.
#[test]
fn params_of_armored_core_get_their_type() {
    let def = |name: &str| {
        let xml = format!(
            "<PARAMDEF XmlVersion=\"2\"><ParamType>{name}</ParamType><DataVersion>1</DataVersion><BigEndian>False</BigEndian>\
             <Unicode>True</Unicode><FormatVersion>203</FormatVersion><Fields><Field Def=\"s32 a\" /></Fields></PARAMDEF>"
        );
        Arc::new(ParamDef::from_xml(xml.as_bytes(), true).unwrap())
    };
    let defs: Vec<_> = ["ONE_ST", "TWO_ST"].map(|name| (name.to_owned(), def(name))).into();
    let file = |of_type: &str| {
        let mut param = Param::from_paramdef(defs[0].1.clone(), false, 1).unwrap();
        param.param_type = Some(of_type.to_owned());
        param.add_row(param.new_row(1, None)).unwrap();
        param.to_bytes().unwrap()
    };
    let files = [
        ("Own", "ONE_ST"),
        ("Mapped", "??"),
        ("Exception", "ONE_ST"),
        ("EquipParamWeapon_Npc", "ONE_ST"),
        ("Lost", "??"),
    ];
    let files = files.map(|(name, of_type)| (name, file(of_type)));
    let mapping =
        ["Mapped", "Exception", "EquipParamWeapon_Npc", "Own"].map(|name| (name.to_owned(), "TWO_ST".to_owned()));
    let host = empty_host();
    let context = Context {
        game: ProjectType::AC6,
        defs: defs.iter().cloned().collect(),
        type_info: ParamTypeInfo { mapping: mapping.into(), exceptions: vec!["Exception".to_owned()] },
        options: ReadOptions::default(),
        words: host.shared.get(),
    };
    let data = encrypt_regulation(&binder(10100129, &files), DcxType::DcxZstd, Game::Ac6, None).unwrap();
    let regulation = Regulation::read(&data, &context).unwrap();
    let types: Vec<_> =
        regulation.params.iter().map(|(name, param)| (name.as_str(), param.param_type.as_deref().unwrap())).collect();
    let expected =
        [("Own", "ONE_ST"), ("Mapped", "TWO_ST"), ("Exception", "TWO_ST"), ("EquipParamWeapon_Npc", "TWO_ST")];
    assert_eq!(types, expected);
    assert_eq!(regulation.warnings, ["Lost: no paramdef for param type \"??\"."]);
}

/// `cargo test --release -p ed-param --test upgrader -- --ignored --nocapture speed`
#[test]
#[ignore = "a measurement"]
fn speed_with_ten_versions_like_those_of_elden_ring() {
    const VERSIONS: [u64; 11] =
        [11220021, 11240023, 11310027, 11320031, 11410033, 11501000, 11601000, 11611000, 11701000, 11711000, 11730034];
    let host = empty_host();
    let cx = TaskContext::detached(&host, None);
    let folder = Assets::path("PARAM");
    let (assets, _) = ed_param::assets::ParamAssets::load_from(
        ProjectType::ER,
        &folder,
        None,
        &ParamEditorSettings::default(),
        &english(),
    );
    let context = Context {
        game: ProjectType::ER,
        defs: assets.defs.clone(),
        type_info: ParamTypeInfo::default(),
        options: ReadOptions::default(),
        words: host.shared.get(),
    };
    let mut seed = 1_u32;
    let mut next = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as usize
    };
    let regulations: Vec<_> = VERSIONS
        .iter()
        .map(|version| {
            let params = context.defs.values().map(|def| {
                let mut param = Param::from_paramdef(def.clone(), false, *version).unwrap();
                (param.format_2d, param.format_2e) = (FormatFlags1(0x85), FormatFlags2(0x07));
                let size = param.row_size().unwrap();
                // Elden Ring's has about 60 MB, half of it in a few params
                let count = (330_000 / size.max(8)).clamp(50, 12_000);
                for id in 0..count {
                    let mut row = param.new_row(id as i32 * 10, Some(format!("Row {id}")));
                    row.data.iter_mut().step_by(5).for_each(|byte| *byte = id as u8);
                    if next() % 100 == 0 && !row.data.is_empty() {
                        let at = next() % row.data.len();
                        row.data[at] = next() as u8;
                    }
                    param.add_row(row).unwrap();
                }
                (def.param_type.as_str(), param.to_bytes().unwrap())
            });
            let params: Vec<_> = params.collect();
            regulation(*version, &params)
        })
        .collect();

    let start = Instant::now();
    let read = |data: &Vec<u8>| Regulation::read(data, &context).unwrap();
    let regulations: Vec<_> = regulations.iter().map(read).collect();
    println!("reading {} regulations: {:?}, {} params", VERSIONS.len(), start.elapsed(), regulations[0].params.len());
    let start = Instant::now();
    let diffs: Vec<_> =
        regulations.windows(2).map(|pair| build(&pair[0], &pair[1], "Test", &context, &cx).unwrap()).collect();
    println!("building {} diffs: {:?}", diffs.len(), start.elapsed());
    let start = Instant::now();
    let diffs: Vec<_> =
        diffs.iter().map(|diff| RegulationDiff::from_json(diff.json.as_bytes(), &context.words).unwrap()).collect();
    println!("reading them: {:?}", start.elapsed());
    let start = Instant::now();
    let versions = all_versions(regulations.last().unwrap().params.clone(), &diffs, &context, &cx).unwrap();
    println!("making the versions: {:?}", start.elapsed());
    let start = Instant::now();
    let (_, conflicts) = upgrade(regulations[0].params.clone(), &diffs, &versions, &cx).unwrap();
    println!("an upgrade without changes: {:?}, {} conflicts", start.elapsed(), conflicts.len());
    let start = Instant::now();
    let (_, conflicts) = upgrade(regulations[1].params.clone(), &diffs, &versions, &cx).unwrap();
    println!("one with changes in every param: {:?}, {} conflicts", start.elapsed(), conflicts.len());
}

#[path = "merge/direct.rs"]
mod direct;
