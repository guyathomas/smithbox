//! `tests/fixtures/delta_patcher` is made by `parity-app/Generators/ParamDeltaPatcher.cs`: many small params of Sekiro with
//! random edits, and hashes of the patches that the C# exports and of what its imports make of the params.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::bank::{Against, ParamBanks, ParamDoc, ParamEditor};
use ed_param::delta_patcher::*;
use ed_param::edit_core::HISTORY;
use sb_contract::*;
use sb_edit::Edit;
use sb_params::Param;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Localization, Settings};
use serde::Deserialize;

const GAME_PARAM: &str = "param/gameparam/gameparam.parambnd.dcx";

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
        Self { host, id, folder }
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
        format!("{}:{}:{data}", row.id, row.name.as_deref().unwrap_or("-"))
    };
    param.rows().iter().enumerate().map(row).collect::<Vec<_>>().join("\n")
}

fn patch(params: Vec<ParamDelta>) -> DeltaPatch {
    DeltaPatch { project_type: ProjectType::SDT.number(), param_version: 0, tag: None, params }
}

fn written(params: Vec<ParamDelta>) -> String {
    hash(patch(params).write().unwrap())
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
    assert_eq!(hash(whole(changed.clone())), expected.modified);
    assert_eq!(whole(changed[..8].to_vec()), fixture("sample.json"));
    let is_table = |delta: &ParamDelta| !delta.groups.is_empty();
    let plain = changed.into_iter().filter(|delta| !is_table(delta)).collect();
    assert_eq!(hash(whole(plain)), expected.modified_without_tables);
    assert_eq!(hash(whole(world.export(ExportRows::All, true))), expected.all);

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
    assert_eq!(odd.write().unwrap(), fixture("odd.json"));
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
