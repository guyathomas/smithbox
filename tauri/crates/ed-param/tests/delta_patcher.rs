//! `tests/fixtures/delta_patcher` is made by `parity-app/Generators/ParamDeltaPatcher.cs`: many small params of Sekiro with
//! random edits, and hashes of the patches that the C# exports and of what its imports make of the params.

use std::alloc::{GlobalAlloc, Layout, System};
use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::assets::ParamAssets;
use ed_param::bank::{Against, ParamBanks, ParamDoc, ParamEditor};
use ed_param::delta_patcher::*;
use ed_param::edit_core::{position_of, HISTORY};
use sb_contract::*;
use sb_edit::testing::assert_undo;
use sb_edit::Edit;
use sb_params::Param;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::json::NEWLINE;
use sb_settings::{Localization, ParamEditorSettings, Settings};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value as Json};

#[path = "../../sb-settings/tests/common/fixture_json.rs"]
mod fixture_json;

const GAME_PARAM: &str = "param/gameparam/gameparam.parambnd.dcx";

/// Counts the memory that each thread has in use, and the most it had.
struct Counting;

thread_local! {
    static MEMORY: Cell<(isize, isize)> = const { Cell::new((0, 0)) };
}

fn count(change: isize) {
    // Fails while the thread ends, when nothing is measured
    let _ = MEMORY.try_with(|memory| {
        let (now, most) = memory.get();
        memory.set((now + change, most.max(now + change)));
    });
}

// SAFETY: only passes on to the system's allocator, and the counters don't allocate
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        System.dealloc(pointer, layout);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// How many bytes `act` needed at once.
fn memory_of<R>(act: impl FnOnce() -> R) -> (R, isize) {
    let (before, _) = MEMORY.get();
    MEMORY.set((before, before));
    let result = act();
    (result, MEMORY.get().1 - before)
}

fn fixture(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/delta_patcher").join(name)).unwrap()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Hashes {
    exports: Exports,
    /// By project. For each patch the params after an import with some of the options.
    imports: BTreeMap<String, Vec<String>>,
    odd: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Exports {
    modified: String,
    modified_without_tables: String,
    all: String,
    params: Vec<String>,
    selected: Vec<String>,
    older: Vec<String>,
}

fn hashes() -> Hashes {
    serde_json::from_slice(&fixture("hashes.json")).unwrap()
}

/// A project of Sekiro in a folder of its own, with its params loaded.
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
    /// `params` is the fixture that the project has. The game always has `vanilla`.
    fn new(params: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-delta-patcher-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (place, params) in [("game", "vanilla"), ("project", params)] {
            let path = folder.join(place).join(GAME_PARAM);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, fixture(&format!("{params}.dcx"))).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        ed_param::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: ProjectType::SDT,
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
        ParamEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        let world = Self { host, id, folder };
        world.edit(|project| project.parts.insert(DeltaPatches::in_folder(PatchFolder::at(world.patches()))));
        world
    }

    fn patches(&self) -> PathBuf {
        self.folder.join("patches")
    }

    fn call<T: DeserializeOwned>(&self, name: &str, args: Json) -> Result<T> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?.into_json()?;
        Ok(serde_json::from_str(&answer).unwrap())
    }

    fn task<T: DeserializeOwned>(&self, name: &str, args: Json) -> Result<T> {
        let task = TaskId(self.call(name, args)?);
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?).unwrap())
    }

    fn set(&self, change: impl FnOnce(&mut ParamEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.param_editor));
    }

    /// All rows of a list, from its first line on.
    fn list(&self, source: &str, args: Json) -> Vec<Json> {
        let list: Json = self.call("list/open", json!({ "source": source, "args": args })).unwrap();
        let window = json!({ "list": list["list"], "first": 0, "count": list["count"] });
        let rows: Json = self.call("list/window", window).unwrap();
        rows["rows"].as_array().unwrap().clone()
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &ParamBanks) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<ParamBanks>()?))).unwrap()
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> R) -> R {
        self.host.edit_project(self.id, |project| Ok(edit(project))).unwrap()
    }

    /// The deltas of all params, each with its hash as a patch of its own.
    fn export(&self, which: ExportRows, as_tables: bool) -> Vec<ParamDelta> {
        self.read(|_, banks| {
            let delta = |(index, doc): (usize, &ParamDoc)| {
                // For `Selected`, every second row
                let selected: HashSet<_> = doc.rows().iter().copied().step_by(2).collect();
                let vanilla = banks.vanilla.get(&doc.name).unwrap().param();
                export_param(doc, vanilla, as_tables && index % 2 == 1, which, &selected).unwrap()
            };
            banks.primary.docs().enumerate().map(delta).collect()
        })
    }

    fn import(&self, delta: &ParamDelta, options: ImportOptions) -> Result<ParamChange> {
        self.read(|project, banks| {
            let index: usize = delta.name.trim_start_matches("Case").parse().unwrap();
            let doc = banks.primary.get(&delta.name).unwrap();
            let target = ImportTarget {
                doc,
                vanilla: banks.vanilla.get(&delta.name).map(ParamDoc::param),
                is_table: index % 2 == 1,
                modified: &banks.changed_rows(doc.id, Against::Vanilla),
            };
            import_param(&target, delta, options, &project.shared.get::<Localization>())
        })
    }

    /// The param after an import, which is taken back.
    fn imported(&self, delta: &ParamDelta, options: ImportOptions) -> String {
        let change = self.import(delta, options).unwrap();
        self.edit(|project| {
            let dump = |project: &Project| {
                dump(project.parts.get::<ParamBanks>().unwrap().primary.get(&delta.name).unwrap().param())
            };
            let before = dump(project);
            let Some(action) = ImportPatch::new(project, vec![change], Description::new("Import")).unwrap() else {
                return before;
            };
            project.execute(HISTORY, Box::new(action)).unwrap();
            let after = dump(project);
            assert_ne!(after, before, "{} was called changed", delta.name);
            project.undo(HISTORY).unwrap();
            assert_eq!(dump(project), before, "{} wasn't undone", delta.name);
            after
        })
    }
}

fn hash(data: impl AsRef<[u8]>) -> String {
    let start = 0xcbf2_9ce4_8422_2325_u64;
    let data = data.as_ref().iter();
    let hash = data.fold(start, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3));
    format!("{:08x}", hash as u32)
}

fn dump(param: &Param) -> String {
    let row = |(index, row): (usize, &sb_params::Row)| {
        let data: String = param.row_data(index).unwrap().iter().map(|byte| format!("{byte:02X}")).collect();
        // One that isn't there is an empty one in the file
        format!("{}:{}:{data}", row.id, row.name.as_deref().unwrap_or_default())
    };
    param.rows().iter().enumerate().map(row).collect::<Vec<_>>().join("\n")
}

fn patch(params: Vec<ParamDelta>) -> DeltaPatch {
    DeltaPatch { project_type: ProjectType::SDT.number(), param_version: 0, tag: None, params }
}

fn expected_json(name: &str) -> Vec<u8> {
    String::from_utf8(fixture(name)).unwrap().replace('\n', NEWLINE).into_bytes()
}

/// The C# hashes of exported patches were recorded with LF.
fn patch_hash(bytes: Vec<u8>) -> String {
    let native = String::from_utf8(bytes).unwrap();
    hash(fixture_json::with_lf(&native))
}

fn written(params: Vec<ParamDelta>) -> String {
    patch_hash(patch(params).write().unwrap())
}

/// The bits as `Options` in the generator has them.
fn options(bits: usize) -> ImportOptions {
    ImportOptions {
        add_rows: bits & 1 == 0,
        modify_rows: bits & 2 == 0,
        delete_rows: bits & 4 == 0,
        restrict_add: bits & 8 != 0,
        restrict_modify: bits & 16 != 0,
        allow_overwrite: bits & 32 == 0,
        mode: if bits & 64 == 0 { ImportMode::Conditional } else { ImportMode::Overwrite },
    }
}

/// C# adds the rows that a patch deletes in this mode, so its results are without them.
fn without_deleted(delta: &ParamDelta, options: ImportOptions) -> ParamDelta {
    let mut delta = delta.clone();
    if options.mode == ImportMode::Overwrite {
        delta.rows.retain(|row| row.state != DeltaState::Deleted);
    }
    delta
}

fn is_empty(delta: &ParamDelta) -> bool {
    delta.rows.is_empty() && delta.groups.is_empty()
}

#[test]
fn an_export_is_the_file_that_csharp_writes() {
    let (world, expected) = (World::new("mine"), hashes().exports);
    let modified = world.export(ExportRows::Modified, true);
    let changed: Vec<_> = modified.iter().filter(|delta| !is_empty(delta)).cloned().collect();
    let hashes: Vec<_> = changed.iter().map(|delta| written(vec![delta.clone()])).collect();
    assert_eq!(hashes, expected.params);
    let whole = |params: Vec<ParamDelta>| {
        let tag = Some("Täg & more".to_owned());
        DeltaPatch { param_version: 13_010_000, tag, ..patch(params) }.write().unwrap()
    };
    assert_eq!(patch_hash(whole(changed.clone())), expected.modified);
    assert_eq!(whole(changed[..8].to_vec()), expected_json("sample.json"));
    let is_table = |delta: &ParamDelta| !delta.groups.is_empty();
    let plain = changed.into_iter().filter(|delta| !is_table(delta)).collect();
    assert_eq!(patch_hash(whole(plain)), expected.modified_without_tables);
    assert_eq!(patch_hash(whole(world.export(ExportRows::All, true))), expected.all);

    let selected = world.export(ExportRows::Selected, true).into_iter().map(|delta| written(vec![delta]));
    assert_eq!(selected.collect::<Vec<_>>(), expected.selected);
    let older = world.export(ExportRows::Modified, false).into_iter().skip(1).step_by(2);
    assert_eq!(older.map(|delta| written(vec![delta])).collect::<Vec<_>>(), expected.older);
}

#[test]
fn an_import_changes_what_it_does_in_csharp() {
    let mine = World::new("mine");
    // In a table param those of before there were groups, too
    let older = mine.export(ExportRows::Modified, false).into_iter().skip(1).step_by(2);
    let modified = mine.export(ExportRows::Modified, true).into_iter().filter(|delta| !is_empty(delta));
    let patches: Vec<_> = modified.chain(older).collect();
    for (project, expected) in hashes().imports {
        let world = World::new(&project);
        assert_eq!(patches.len(), expected.len());
        for (at, (delta, expected)) in patches.iter().zip(expected).enumerate() {
            for (i, expected) in expected.split(' ').enumerate() {
                let options = match i {
                    0 => options(32),
                    1 => ImportOptions::MERGE,
                    _ => options((at * 37 + i * 11) % 128),
                };
                let result = world.imported(&without_deleted(delta, options), options);
                assert_eq!(hash(&result), expected, "{} into {project}: {options:?}\n{result}", delta.name);
            }
        }
    }
}

#[test]
fn a_patch_with_odd_values_does_what_it_does_in_csharp() {
    let odd = DeltaPatch::read(&fixture("odd.json")).unwrap();
    assert_eq!(odd.write().unwrap(), expected_json("odd.json"));
    for (project, expected) in hashes().odd {
        let world = World::new(&project);
        for (delta, expected) in odd.params.iter().zip(expected) {
            for (i, expected) in expected.split(' ').enumerate() {
                let options = options(i * 4);
                let result = world.imported(&without_deleted(delta, options), options);
                assert_eq!(hash(&result), expected, "{} into {project}: {options:?}\n{result}", delta.name);
            }
        }
    }
}

#[test]
fn an_older_patch_is_one_with_groups() {
    let (mine, world) = (World::new("mine"), World::new("theirs"));
    for delta in mine.export(ExportRows::Modified, false).iter().skip(1).step_by(2) {
        let groups = world.read(|_, banks| {
            let param = banks.primary.get(&delta.name).unwrap().param();
            convert_position_rows(delta, param).unwrap()
        });
        assert!(groups.rows.is_empty() && groups.groups.is_empty() == delta.rows.is_empty());
        let changed = |delta| world.import(delta, ImportOptions::MERGE).unwrap();
        assert_eq!(changed(&groups), changed(delta), "{}", delta.name);
    }
}

#[test]
fn rows_that_are_like_that_already_do_not_change() {
    let world = World::new("vanilla");
    // Patches have an empty name for one that isn't there
    world.edit(|project| {
        let banks = project.parts.get_mut::<ParamBanks>().unwrap();
        let docs: Vec<_> = banks.primary.docs().cloned().collect();
        for doc in docs {
            let mut edit = banks.edit(doc.id).unwrap();
            doc.rows().iter().for_each(|row| drop(edit.set_name(*row, None).unwrap()));
        }
    });
    for delta in world.export(ExportRows::All, true) {
        // An import puts the rows of a group together
        let is_sorted = delta.groups.is_empty()
            || world
                .read(|_, banks| banks.primary.get(&delta.name).unwrap().param().rows().is_sorted_by_key(|row| row.id));
        let change = world.import(&delta, ImportOptions::MERGE).unwrap();
        assert_eq!(change.is_empty(), is_sorted, "{}", delta.name);
    }
}

#[test]
fn bindings_are_current() {
    assert_bindings("ed-param/delta_patcher", ed_param::delta_patcher::register);
}

#[test]
fn an_import_of_several_params_is_one_step() {
    let world = World::new("theirs");
    let changes: Vec<_> = DeltaPatch::read(&fixture("sample.json"))
        .unwrap()
        .params
        .iter()
        .map(|delta| world.import(delta, ImportOptions::MERGE).unwrap())
        .collect();
    let kinds = |change: &ParamChange| (change.changed.len(), change.added.len(), change.removed.len());
    let [changed, added, removed] =
        changes.iter().map(kinds).fold([0; 3], |sum, (a, b, c)| [sum[0] + a, sum[1] + b, sum[2] + c]);
    assert!(changed > 0 && added > 0 && removed > 0, "{changed} {added} {removed}");
    let snapshot = |project: &Project| {
        let docs = project.parts.get::<ParamBanks>().unwrap().primary.docs();
        docs.map(|doc| (doc.name.clone(), dump(doc.param()), doc.rows().to_vec())).collect::<Vec<_>>()
    };
    world.edit(|project| {
        let action = ImportPatch::new(project, changes, Description::new("Import")).unwrap().unwrap();
        let reports = assert_undo(project, HISTORY, Box::new(action), snapshot);
        assert!(reports.applied.docs.len() > 1);
    });
}

#[test]
fn a_change_made_for_other_rows_changes_nothing() {
    let world = World::new("vanilla");
    let delta = |name: &str, state| ParamDelta {
        name: name.to_owned(),
        rows: vec![RowDelta { id: 1000, state, ..RowDelta::default() }],
        groups: Vec::new(),
    };
    let first = world.import(&delta("Case00", DeltaState::Deleted), ImportOptions::MERGE).unwrap();
    let second = world.import(&delta("Case02", DeltaState::Deleted), ImportOptions::MERGE).unwrap();
    world.edit(|project| {
        let mut import = |changes| {
            let action = ImportPatch::new(project, changes, Description::new("Import")).unwrap().unwrap();
            project.execute(HISTORY, Box::new(action)).map(|changes| changes.docs)
        };
        import(vec![second.clone()]).unwrap();
        // The row of the second is gone, so the first stays as well
        assert_eq!(import(vec![first.clone(), second]).unwrap_err().code, ErrorCode::Conflict);
        import(vec![first]).unwrap();
    });
}

#[test]
fn a_row_that_another_takes_the_place_of_keeps_its_id() {
    let world = World::new("vanilla");
    let (rows, id) = world.read(|_, banks| {
        let doc = banks.primary.get("Case01").unwrap();
        (doc.rows().to_vec(), doc.param().rows()[0].id)
    });
    let row = |name: &str| RowDelta { name: Some(name.to_owned()), ..RowDelta::default() };
    let group = GroupDelta { id, state: DeltaState::Modified, rows: vec![row("first"), row(" "), row("third")] };
    let delta = ParamDelta { name: "Case01".to_owned(), rows: Vec::new(), groups: vec![group] };
    let change = world.import(&delta, ImportOptions::MERGE).unwrap();
    assert_eq!(change.changed[0].0, rows[0]);
    assert_eq!(change.changed[0].2.as_deref(), Some("first"));
    let count = world.read(|_, banks| banks.primary.get("Case01").unwrap().rows_with_id(id).len());
    assert_eq!((change.added.len(), change.removed.len()), (3_usize.saturating_sub(count), count.saturating_sub(3)));
}

#[test]
fn positions_are_those_of_the_lists() {
    let world = World::new("mine");
    world.read(|_, banks| {
        for doc in banks.primary.docs() {
            let places = position_of(doc.param());
            for ((id, index), row) in position_map(doc.param()) {
                assert_eq!(places[row], (id, index as usize), "{}", doc.name);
            }
        }
    });
}

#[test]
fn groups_with_the_same_content() {
    let field = |field: &str, value: &str| FieldDelta { field: field.into(), value: value.to_owned() };
    let row = |fields: &[(&str, &str)]| RowDelta {
        fields: fields.iter().map(|(name, value)| field(name, value)).collect(),
        ..RowDelta::default()
    };
    let group = |state, rows: &[RowDelta]| GroupDelta { id: 1, state, rows: rows.to_vec() };
    let (a, b) = (row(&[("x", "1"), ("y", "2")]), row(&[("y", "2"), ("x", "1")]));
    let other = row(&[("x", "1"), ("y", "3")]);
    assert!(a.has_same_fields(&b) && !a.has_same_fields(&other) && !a.has_same_fields(&row(&[("x", "1")])));
    let both = group(DeltaState::Modified, &[a.clone(), other.clone()]);
    assert!(both.has_same_content(&group(DeltaState::Added, &[b.clone(), other.clone()])));
    assert!(!both.has_same_content(&group(DeltaState::Modified, &[other, a])));
    assert!(!both.has_same_content(&group(DeltaState::Deleted, &[])));
    assert!(group(DeltaState::Modified, &[]).has_same_content(&group(DeltaState::Deleted, &[b])));
}

#[test]
fn damaged_patches() {
    let sample = fixture("sample.json");
    for text in [
        "",
        "[]",
        "null",
        "{\"Params\":5}",
        "{\"Params\":[null]}",
        "{\"ParamVersion\":-1}",
        "{\"ProjectType\":\"SDT\"}",
    ] {
        assert!(DeltaPatch::read(text.as_bytes()).is_err(), "{text}");
    }
    let nulls =
        br#"{"Params":[{"Name":null,"Rows":null},{"Rows":[{"Fields":null,"State":null,"More":[1]}]}],"Tag":null}"#;
    let read = DeltaPatch::read(nulls).unwrap();
    assert_eq!((read.params.len(), read.params[1].rows[0].state), (2, DeltaState::Modified));

    let world = World::new("vanilla");
    let mut seed = 1_u32;
    let mut random = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 8) as usize % below
    };
    for _ in 0..300 {
        let mut data = sample.clone();
        for _ in 0..5 {
            let at = random(data.len());
            data[at] = b"019-,{}[]\"\\ \xff"[random(13)];
        }
        data.truncate(if random(4) == 0 { random(data.len()) } else { data.len() });
        let Ok(patch) = DeltaPatch::read(&data) else { continue };
        for delta in patch.params.iter().filter(|delta| world.read(|_, banks| banks.primary.get(&delta.name).is_some()))
        {
            world.imported(delta, ImportOptions::MERGE);
        }
    }

    // A few bytes for each row in the file, but a whole one in the param
    let rows = vec![RowDelta { id: 1000, state: DeltaState::Added, ..RowDelta::default() }; 200_000];
    let many = ParamDelta { name: "Case00".to_owned(), rows, groups: Vec::new() };
    assert_eq!(world.import(&many, ImportOptions::MERGE).unwrap_err().code, ErrorCode::Refused);
    // As many as a param can have, but this one has some already
    let fewer = ParamDelta { rows: many.rows[..65_535].to_vec(), ..many.clone() };
    let options = ImportOptions { allow_overwrite: false, ..ImportOptions::MERGE };
    assert_eq!(world.import(&fewer, options).unwrap_err().code, ErrorCode::Refused);

    // In a table param each of them stands for a row with a text for every field
    let older =
        |count: usize| ParamDelta { name: "Case03".to_owned(), rows: many.rows[..count].to_vec(), ..many.clone() };
    let (many, few) = (older(200_000), older(60_000));
    let (result, memory) = memory_of(|| world.import(&many, ImportOptions::MERGE));
    assert!(memory < 32 << 20, "{memory}");
    assert_eq!(result.unwrap_err().code, ErrorCode::Refused);
    let (result, memory) = memory_of(|| world.import(&few, ImportOptions::MERGE));
    assert!(memory < 32 << 20, "{memory}");
    assert_eq!(result.unwrap().added.len(), 60_000);
}

// ---- The commands ----

fn cells(rows: &[Json]) -> Vec<Vec<&str>> {
    rows.iter()
        .map(|row| row["cells"].as_array().unwrap().iter().map(|cell| cell.as_str().unwrap()).collect())
        .collect()
}

fn texts(rows: &[Json]) -> Vec<&str> {
    cells(rows).into_iter().map(|cells| cells[0]).collect()
}

/// The id of the row that begins with a text.
fn id(rows: &[Json], text: &str) -> Json {
    let row = rows.iter().find(|row| row["cells"][0].as_str().unwrap().starts_with(text));
    row.unwrap_or_else(|| panic!("{text} in {:?}", texts(rows)))["id"].clone()
}

impl World {
    fn put(&self, name: &str, data: impl AsRef<[u8]>) {
        fs::create_dir_all(self.patches()).unwrap();
        fs::write(self.patches().join(name), data).unwrap();
    }

    fn put_patch(&self, name: &str, tag: Option<&str>, params: Vec<ParamDelta>) {
        let patch = DeltaPatch { tag: tag.map(str::to_owned), param_version: 11_601_000, ..patch(params) };
        self.put(&format!("{name}.json"), patch.write().unwrap());
    }

    fn files(&self) -> Vec<Json> {
        self.list("param/delta/files", json!({ "closed": [] }))
    }

    fn lines(&self, preview: &Json) -> Vec<Json> {
        self.list("param/delta/preview", json!({ "preview": preview["preview"] }))
    }
}

#[test]
fn the_list_of_patches() {
    let world = World::new("vanilla");
    world.task::<()>("param/delta/files/read", Json::Null).unwrap();
    assert!(world.files().is_empty());

    world.put("b sample.json", fixture("sample.json"));
    world.put_patch("c none", None, Vec::new());
    world.put_patch("A empty", Some(""), Vec::new());
    world.put("d broken.json", "{ \"Tag\": ");
    world.put("e.json.temp", "");
    let other = DeltaPatch { project_type: 8, tag: Some("Other".to_owned()), ..DeltaPatch::default() };
    world.put("other.json", other.write().unwrap());
    world.task::<()>("param/delta/files/read", Json::Null).unwrap();
    let files = world.files();
    assert_eq!(
        texts(&files),
        [
            "General",
            "A empty [1.16.0.1000]",
            "c none [1.16.0.1000]",
            "d broken",
            "Täg & more",
            "b sample [1.30.1.0000]"
        ]
    );
    assert_eq!(cells(&files)[5][1..], ["b sample", "Täg & more", "", ""]);
    assert!(cells(&files)[3][4].contains("EOF"), "{files:?}");
    let panel: Json = world.call("param/delta/files/panel", Json::Null).unwrap();
    assert_eq!(panel, json!({ "selected": null, "hidden": 1 }));

    let closed = world.list("param/delta/files", json!({ "closed": [files[0]["id"]] }));
    assert_eq!(texts(&closed), ["General", "Täg & more", "b sample [1.30.1.0000]"]);
    assert_eq!((&closed[0]["open"], &closed[1]["open"]), (&json!(false), &json!(true)));

    world.set(|settings| settings.ParamEditor_DeltaPatcher_Import_Display_All_Entries = true);
    let all = world.files();
    assert_eq!(cells(&all).last().unwrap(), &["other [Unknown Version]", "other", "Other", "ER", ""]);
}

#[test]
fn a_patch_gets_another_name_or_goes() {
    let world = World::new("vanilla");
    world.put("one.json", fixture("sample.json"));
    world.put_patch("two", None, Vec::new());
    let read = || {
        world.task::<()>("param/delta/files/read", Json::Null).unwrap();
        world.files()
    };
    let files = read();
    let list: Json =
        world.call("list/open", json!({ "source": "param/delta/files", "args": { "closed": [] } })).unwrap();
    let one = json!({ "kind": "One", "id": id(&files, "one") });
    world.call::<()>("list/select", json!({ "list": list["list"], "rows": one, "mode": "Replace" })).unwrap();
    let rename = |file: &str, name: &str, tag: &str| {
        let args = json!({ "file": id(&world.files(), file), "name": name, "tag": tag });
        world.task::<()>("param/delta/files/rename", args)
    };
    let taken = rename("one", "two", "").unwrap_err();
    assert_eq!((taken.code, &*taken.message), (ErrorCode::Conflict, "There is already a patch named 'two'."));
    for name in ["", " ", "a/b", "..", "con", "C:x"] {
        assert_eq!(rename("one", name, "").unwrap_err().code, ErrorCode::Invalid, "{name}");
    }
    assert_eq!(fs::read(world.patches().join("one.json")).unwrap(), fixture("sample.json"));

    rename("one", "three", "New").unwrap();
    rename("two", "Two", "New").unwrap();
    let files = world.files();
    assert_eq!(texts(&files), ["New", "three [1.30.1.0000]", "Two [1.16.0.1000]"]);
    assert_eq!(files[1]["selected"], true);
    let mut names: Vec<_> = fs::read_dir(world.patches()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(names, ["Two.json", "three.json"]);
    let renamed = DeltaPatch::read(&fs::read(world.patches().join("three.json")).unwrap()).unwrap();
    let sample = DeltaPatch::read(&fixture("sample.json")).unwrap();
    assert_eq!(renamed, DeltaPatch { tag: Some("New".to_owned()), ..sample });

    world.task::<()>("param/delta/files/delete", json!({ "file": id(&files, "three") })).unwrap();
    assert_eq!(texts(&world.files()), ["New", "Two [1.16.0.1000]"]);
    let gone = world.task::<Json>("param/delta/preview/import", json!({ "file": id(&files, "three") }));
    assert_eq!(gone.unwrap_err().code, ErrorCode::NotFound);
    fs::remove_file(world.patches().join("Two.json")).unwrap();
    let gone = world.task::<Json>("param/delta/preview/import", json!({ "file": id(&world.files(), "Two") }));
    assert_eq!(gone.unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn an_export_with_a_preview() {
    let world = World::new("mine");
    world.edit(|project| {
        let tables = &mut project.parts.get_mut::<ParamAssets>().unwrap().table_params;
        tables.extend((0..48).step_by(2).map(|index| format!("Case{:02}", index + 1)));
    });
    let export = |name: &str, params: &str, rows: &str, overwrite: bool| {
        let args = json!({
            "view": 0, "name": name, "tag": "Täg & more", "params": params, "rows": rows, "overwrite": overwrite,
        });
        world.task::<Json>("param/delta/preview/export", args)
    };
    let write = |preview: &Json, overwrite: bool| {
        world.task::<()>("param/delta/export", json!({ "preview": preview["preview"], "overwrite": overwrite }))
    };
    assert_eq!(export(" ", "All", "Modified", false).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(export("../up", "All", "Modified", false).unwrap_err().code, ErrorCode::Invalid);
    // No param is shown yet
    assert_eq!(export("mine", "Selected", "All", false).unwrap_err().code, ErrorCode::Refused);

    let expected = hashes().exports;
    let written = |name: &str| patch_hash(fs::read(world.patches().join(format!("{name}.json"))).unwrap());
    let preview = export("mine", "All", "Modified", false).unwrap();
    assert_eq!((&preview["game"], &preview["version"]), (&json!("SDT"), &json!("13010000")));
    assert_eq!(world.lines(&preview).len(), preview["params"].as_u64().unwrap() as usize);
    write(&preview, false).unwrap();
    assert_eq!(written("mine"), expected.modified_without_tables);
    assert_eq!(write(&preview, false).unwrap_err().code, ErrorCode::NotFound, "it is closed");

    world.set(|settings| settings.ParamEditor_DeltaPatcher_Export_Ignore_Indexed_Rows = false);
    assert_eq!(export("mine", "All", "Modified", false).unwrap_err().code, ErrorCode::Conflict);
    let preview = export("mine", "All", "Modified", true).unwrap();
    assert_eq!(write(&preview, false).unwrap_err().code, ErrorCode::Conflict);
    write(&preview, true).unwrap();
    assert_eq!(written("mine"), expected.modified);

    let (doc, rows) = world.read(|_, banks| {
        let doc = banks.primary.get("Case04").unwrap();
        (doc.id, doc.rows().iter().copied().step_by(2).collect::<Vec<_>>())
    });
    world.call::<()>("param/view/select-param", json!({ "view": 0, "param": doc })).unwrap();
    let rows = json!({ "view": 0, "rows": rows, "mode": "Replace", "active": null });
    world.call::<()>("param/view/select-rows", rows).unwrap();
    let selected =
        DeltaPatch { param_version: 13_010_000, ..patch(vec![world.export(ExportRows::Selected, true)[4].clone()]) };
    for (name, params) in [("one", "Selected"), ("all", "All")] {
        write(&export(name, params, "Selected", false).unwrap(), false).unwrap();
        let patch = DeltaPatch::read(&fs::read(world.patches().join(format!("{name}.json"))).unwrap()).unwrap();
        assert_eq!(DeltaPatch { tag: None, ..patch }, selected);
    }
}

/// A tree with its lines by their text.
struct Lines {
    tree: PatchTree,
    words: Arc<Localization>,
}

impl Lines {
    fn line(&self, text: &str) -> u32 {
        let is_it = |line: &u32| self.tree.line(*line, &self.words).unwrap().text.starts_with(text);
        (0..self.tree.count()).find(is_it).unwrap()
    }

    fn open(&mut self, text: &str) {
        self.tree.expand(self.line(text), true);
    }

    /// How many params are on after a switch.
    fn switch(&mut self, text: &str, on: bool) -> usize {
        self.tree.switch(Some(self.line(text)), on);
        self.tree.params_on()
    }

    fn shown(&self) -> Vec<String> {
        let text = |line: u32| {
            let line = self.tree.line(line, &self.words).unwrap();
            let switch = match line.switch {
                None => "    ",
                Some(Switch::Off) => "[ ] ",
                Some(Switch::On) => "[x] ",
                Some(Switch::Mixed) => "[-] ",
            };
            format!("{switch}{}{}", "  ".repeat(line.depth.into()), line.text)
        };
        self.tree.shown().into_iter().map(text).collect()
    }
}

#[test]
fn only_what_is_on_is_taken_from_a_patch() {
    let row = |id, state, fields: &[&str]| RowDelta {
        id,
        state,
        name: Some(format!("r{id}")),
        fields: fields.iter().map(|name| FieldDelta { field: (*name).into(), value: "1".to_owned() }).collect(),
        ..RowDelta::default()
    };
    let (added, modified, deleted) = (DeltaState::Added, DeltaState::Modified, DeltaState::Deleted);
    let group = GroupDelta { id: 7, state: added, rows: vec![row(7, added, &["f", "g"]), row(7, added, &["h"])] };
    let first = ParamDelta {
        name: "First".to_owned(),
        rows: vec![row(1, modified, &["a", "b", "c"]), row(2, deleted, &[]), row(3, added, &[])],
        groups: vec![group.clone()],
    };
    let second = ParamDelta { name: "Second".to_owned(), rows: vec![row(4, added, &["d"])], groups: Vec::new() };
    let tree = PatchTree::new(Arc::new(patch(vec![first.clone(), second.clone()])));
    let mut lines = Lines { tree, words: World::new("vanilla").host.shared.get::<Localization>() };
    assert_eq!(lines.shown(), ["[x] First", "[x] Second"]);
    for text in ["First", "[Added] Group", "Row 1", "[Modified]"] {
        lines.open(text);
    }
    let everything = [
        "[x] First",
        "[x]   [Added] Group ID=7 (2 rows)",
        "        Row 0 (r7)",
        "        Row 1 (r7)",
        "          h: 1",
        "[x]   [Modified] ID=1 (r1)",
        "[x]     a: 1",
        "[x]     b: 1",
        "[x]     c: 1",
        "[x]   [Deleted] ID=2 (r2)",
        "[x]   [Added] ID=3 (r3)",
        "[x] Second",
    ];
    assert_eq!(lines.shown(), everything);
    let on = |lines: &Lines| lines.tree.enabled_patch().into_owned().params;
    // An added row without fields says nothing
    let whole = ParamDelta { rows: first.rows[..2].to_vec(), ..first.clone() };
    assert_eq!(on(&lines), [whole.clone(), second.clone()]);

    assert_eq!(lines.switch("b:", false), 2);
    assert_eq!(lines.switch("b:", false), 2);
    assert_eq!(lines.shown()[5..9], ["[-]   [Modified] ID=1 (r1)", "[x]     a: 1", "[ ]     b: 1", "[x]     c: 1"]);
    let part = |rows: Vec<RowDelta>| ParamDelta { rows, groups: Vec::new(), ..first.clone() };
    assert_eq!(on(&lines)[0].rows, [row(1, modified, &["a", "c"]), row(2, deleted, &[])]);
    lines.switch("[Added] Group", false);
    lines.switch("[Deleted]", false);
    lines.switch("Second", false);
    assert_eq!(on(&lines), [part(vec![row(1, modified, &["a", "c"])])]);
    lines.switch("[Added] ID=3", false);
    lines.switch("a:", false);
    assert_eq!(lines.switch("c:", false), 0);
    assert!(
        lines.shown().iter().all(|line| !line.starts_with("[x]") && !line.starts_with("[-]")),
        "{:?}",
        lines.shown()
    );
    assert!(on(&lines).is_empty());

    // A field takes its row and param with it
    assert_eq!(lines.switch("b:", true), 1);
    assert_eq!(lines.shown()[0], "[-] First");
    assert_eq!(on(&lines), [part(vec![row(1, modified, &["b"])])]);
    lines.switch("[Modified]", true);
    assert_eq!(lines.shown()[5..9], everything[5..9]);
    lines.tree.switch(None, false);
    assert_eq!(lines.tree.params_on(), 0);
    lines.tree.switch(None, true);
    assert_eq!((lines.tree.params_on(), on(&lines)), (2, vec![whole.clone(), second]));
    lines.tree.expand(lines.line("First"), false);
    assert_eq!(lines.shown(), ["[x] First", "[x] Second"]);
    // Nothing is copied when nothing is left out
    let all = PatchTree::new(Arc::new(patch(vec![whole])));
    assert!(matches!(all.enabled_patch(), Cow::Borrowed(_)));
}

#[test]
fn an_import_with_a_preview() {
    let world = World::new("vanilla");
    world.put("sample.json", fixture("sample.json"));
    world.put_patch("same", None, vec![ParamDelta { name: "Case00".to_owned(), ..ParamDelta::default() }]);
    world.put("broken.json", "{");
    world.task::<()>("param/delta/files/read", Json::Null).unwrap();
    let preview =
        |name: &str| world.task::<Json>("param/delta/preview/import", json!({ "file": id(&world.files(), name) }));
    let import = |preview: &Json| {
        let args = json!({ "preview": preview["preview"], "mode": "Conditional" });
        world.task::<Json>("param/delta/import", args)
    };
    let params = || world.read(|_, banks| banks.primary.docs().map(|doc| dump(doc.param())).collect::<Vec<_>>());
    let edited =
        |params: &[String], before: &[String]| params.iter().zip(before).filter(|(now, before)| now != before).count();
    let error = preview("broken").unwrap_err();
    assert!(error.message.contains("broken.json"), "{error:?}");
    let before = params();

    let sample = preview("sample").unwrap();
    let info = json!({ "name": "sample", "game": "SDT", "version": "13010000", "params": 8, "isForeign": false });
    for (key, value) in info.as_object().unwrap() {
        assert_eq!(&sample[key], value, "{key}");
    }
    let lines = world.lines(&sample);
    assert_eq!(cells(&lines)[6], ["Case07", "on", ""]);
    let change = |command: &str, args: Json| {
        let mut all = json!({ "preview": sample["preview"] });
        all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        world.call::<Json>(&format!("param/delta/preview/{command}"), all).unwrap()
    };
    // Only a table param, without its first group
    assert_eq!(change("switch", json!({ "line": null, "on": false })), 0);
    assert_eq!(change("switch", json!({ "line": lines[6]["id"], "on": true })), 1);
    change("expand", json!({ "line": lines[6]["id"], "open": true }));
    let open = world.lines(&sample);
    assert_eq!((&open[6]["open"], &open[7]["depth"]), (&json!(true), &json!(1)));
    assert_eq!(cells(&open)[7][1..], ["on", "group"]);
    assert_eq!(change("switch", json!({ "line": open[7]["id"], "on": false })), 1);
    assert_eq!(cells(&world.lines(&sample))[6][1], "mixed");
    let counts = import(&sample).unwrap();
    assert_eq!(counts["params"], 1);
    assert_eq!(edited(&params(), &before), 1);
    let steps = || world.read(|project, _| project.steps(HISTORY).undo);
    assert_eq!(steps()[0].name, "Import patch: sample");
    // It is closed, so it can't be applied twice
    assert_eq!(import(&sample).unwrap_err().code, ErrorCode::NotFound);

    world.set(|settings| settings.ParamEditor_DeltaPatcher_Import_Restrict_Row_Modify = true);
    let counts = import(&preview("sample").unwrap()).unwrap();
    assert!(counts["params"].as_u64() > Some(1), "{counts}");
    assert_eq!(steps().len(), 2);
    world.edit(|project| (project.undo(HISTORY).unwrap(), project.undo(HISTORY).unwrap()));
    assert_eq!(params(), before);

    let nothing = import(&preview("same").unwrap()).unwrap();
    assert_eq!(nothing, json!({ "params": 0, "changed": 0, "added": 0, "deleted": 0 }));
    assert!(steps().is_empty());

    let (first, second) = (preview("sample").unwrap(), preview("sample").unwrap());
    assert_eq!(import(&first).unwrap_err().code, ErrorCode::NotFound);
    world.task::<()>("param/delta/preview/close", json!({ "preview": first["preview"] })).unwrap();
    assert_eq!(world.lines(&second).len(), 8);
    world.task::<()>("param/delta/preview/close", json!({ "preview": second["preview"] })).unwrap();
    assert_eq!(import(&second).unwrap_err().code, ErrorCode::NotFound);
}

#[path = "merge/patches.rs"]
mod merge_patches;
