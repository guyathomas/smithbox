//! A project in a folder of its own, and the actions that the other packages would do.

use ed_fx::core::binders::SfxBinder;
use ed_fx::core::*;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, DcxType, ReadOptions};
use sb_contract::*;
use sb_edit::{Compound, Edit};
use sb_fxmodel::fx_model::FxEffect;
use sb_project::project_model::{FileEntry, FileKind, ProjectModel};
use sb_project::vfs::{english, ProjectFiles, VfsPath};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

pub const HISTORY: HistoryId = HistoryId { editor: EDITOR, view: 0 };

pub fn fixture<T: for<'a> Deserialize<'a>>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/core").join(format!("{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// An effect of the tests of `sb-fx`.
pub fn sample(name: &str) -> Vec<u8> {
    let folder = match name {
        _ if name.ends_with(".fxr") => "fxr3",
        _ if name.starts_with("des") || name.starts_with("ds2") => "ffxdlse",
        _ => "fxr1",
    };
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-fx/tests/fixtures").join(folder).join(name)).unwrap()
}

pub fn from_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|l| *l == letter).unwrap() as u32;
    let mut data = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

/// Half of a 64-bit FNV-1a, as the generator writes it.
pub fn hash(data: &[u8]) -> String {
    let add = |hash: u64, byte: &u8| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3);
    format!("{:016x}", data.iter().fold(0xcbf2_9ce4_8422_2325_u64, add))[..12].to_owned()
}

/// A binder of the newer games with these files.
pub fn bnd4(files: &[(i32, &str, &[u8])]) -> Vec<u8> {
    let file = |(id, name, bytes): &(i32, &str, &[u8])| {
        BinderFile::new(FileFlags::FLAG1, *id, Some((*name).to_owned()), bytes.to_vec())
    };
    let binder = Bnd4 { files: files.iter().map(file).collect(), version: "07D7R6".to_owned(), ..Bnd4::default() };
    sb_containers::write_file(&binder, DcxType::None).unwrap()
}

fn file_name(file: &BinderFile) -> &str {
    file.name.as_deref().unwrap().rsplit(['\\', '/']).next().unwrap()
}

/// By their paths, with `game` or `project` in front.
pub type Files = BTreeMap<String, Vec<u8>>;

pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
}

impl World {
    /// Its effects aren't looked for yet.
    pub fn unread(game: ProjectType, files: &Files) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("ed-fx-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        ed_fx::register(&mut registry);
        // For what uses effects
        registry.module("ed-param/bank", ed_param::bank::register);
        registry.module("ed-tae/data", ed_tae::tae_data::register);
        // As the package of the effect list will have it. Progress is sent only 50 ms after the task's start
        registry.module("ed-fx/test", |r| {
            r.task("test/index", |cx, (): ()| {
                std::thread::sleep(std::time::Duration::from_millis(60));
                index(&cx)
            });
        });
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            ..Descriptor::default()
        };
        let id = host
            .add_project(|project| {
                let settings = project.shared.get::<sb_settings::Settings>();
                let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
                project.parts.insert(model.files.clone());
                project.parts.insert(model);
                Ok(())
            })
            .unwrap();
        let world = Self { host, id, folder };
        load(&world.cx()).unwrap();
        world
    }

    pub fn new(game: ProjectType, files: &Files) -> Self {
        let world = Self::unread(game, files);
        index(&world.cx()).unwrap();
        world
    }

    /// The project of a fixture before its first step.
    pub fn of(name: &str) -> Self {
        let case: Case = fixture(name);
        Self::new(case.game(), &case.files())
    }

    pub fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    pub fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    pub fn read<R>(&self, read: impl FnOnce(&FxBank) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project.parts.get::<FxBank>()?))).unwrap()
    }

    pub fn execute(&self, action: impl Action + 'static) {
        self.edit(|project| project.execute(HISTORY, Box::new(action)).map(drop));
    }

    pub fn undo(&self) {
        self.edit(|project| project.undo(HISTORY)).expect("there is a step");
    }

    pub fn main(&self, id: i32) -> DocId {
        self.read(|bank| bank.get(id).unwrap_or_else(|| panic!("there is no {id}")).id())
    }

    pub fn is_unsaved(&self, doc: DocId) -> bool {
        self.host.read_project(self.id, |project| Ok(project.documents().is_unsaved(doc))).unwrap()
    }

    /// What the question before closing lists.
    pub fn unsaved(&self) -> Vec<String> {
        let unsaved = |project: &Project| Ok(FxEditor.unsaved(project).into_iter().map(|file| file.name).collect());
        self.host.read_project(self.id, unsaved).unwrap()
    }

    pub fn save(&self) -> SaveReport {
        FxEditor.save(&self.cx(), SaveScope::All).unwrap()
    }

    /// A save that leaves nothing. Gives the binders that it wrote.
    pub fn save_all(&self) -> Vec<String> {
        let report = self.save();
        assert!(report.failed.is_empty() && report.warnings.is_empty(), "{report:?}");
        assert_eq!(self.unsaved(), [""; 0]);
        report.saved
    }

    pub fn binder(&self, path: &str) -> FileEntry {
        let path = VfsPath::new(path).unwrap();
        let find = |project: &Project| {
            let files = &project.parts.get::<ProjectModel>()?.locator;
            Ok(files.list(FileKind::Effects).iter().find(|file| file.path == path).cloned())
        };
        self.host.read_project(self.id, find).unwrap().unwrap_or_else(|| panic!("{path}"))
    }

    pub fn project_files(&self) -> ProjectFiles {
        self.host.read_project(self.id, |project| Ok(project.parts.get::<ProjectFiles>()?.clone())).unwrap()
    }

    /// Runs before each file is written.
    pub fn before_write(&self, run: impl Fn(&str) -> Result<()> + Send + Sync + 'static) {
        self.project_files().before_write(move |written| written.iter().try_for_each(|(path, _)| run(path.as_str())));
    }

    /// Once, when the save writes the first file.
    pub fn during_the_save(&self, change: impl FnOnce(&mut Project) -> Result<()> + Send + 'static) {
        let (host, id) = (Arc::downgrade(&self.host), self.id);
        let change = std::sync::Mutex::new(Some(change));
        self.before_write(move |_| match change.lock().unwrap().take() {
            Some(change) => host.upgrade().unwrap().edit_project(id, change),
            None => Ok(()),
        });
    }

    pub fn file(&self, path: &str) -> Vec<u8> {
        fs::read(self.folder.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    pub fn write(&self, path: &str, data: &[u8]) {
        fs::write(self.folder.join(path), data).unwrap();
    }

    /// The names of the files in a binder of the project, without folders.
    pub fn names_in(&self, path: &str) -> Vec<String> {
        let (binder, _) = SfxBinder::read(&self.file(path), true, &ReadOptions::default()).unwrap();
        binder.files().iter().map(|file| file_name(file).to_owned()).collect()
    }

    /// The bytes of a file in a binder of the project.
    pub fn bytes_in(&self, path: &str, name: &str) -> Vec<u8> {
        let (binder, _) = SfxBinder::read(&self.file(path), true, &ReadOptions::default()).unwrap();
        let file = binder.files().iter().find(|file| file_name(file) == name);
        file.unwrap_or_else(|| panic!("{path} has no {name}")).bytes.clone()
    }

    pub fn files(&self) -> Files {
        fn add(folder: &Path, root: &Path, files: &mut Files) {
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
        files.retain(|name, _| name.contains("ffxbnd") && !name.ends_with(".prev"));
        files
    }

    /// Another effect with the id of the first, which it replaces.
    pub fn put(&self, doc: DocId, bytes: &[u8]) {
        let effect = self.effect_for(doc, bytes);
        self.execute(Replace { doc, effect });
    }

    pub fn effect_for(&self, doc: DocId, bytes: &[u8]) -> Arc<FxEffect> {
        self.read(|bank| {
            let mut effect = bank.format().read(bytes, false).unwrap();
            effect.set_effect_id(bank.entry(doc).unwrap().effect_id());
            Arc::new(effect)
        })
    }

    pub fn presence(&self, docs: &[DocId], add: bool) {
        docs.iter().for_each(|main| self.execute(Presence { main: *main, add }));
    }

    /// A new effect in these binders. It isn't in the bank yet.
    pub fn make(&self, id: i32, bytes: &[u8], binders: &[&str]) -> DocId {
        let binders: Vec<_> = binders.iter().map(|path| self.binder(path)).collect();
        self.edit(|project| {
            let bank = project.parts.get::<FxBank>()?;
            let stem = bank.stem_for(id);
            let new = NewEntry {
                effect_id: id,
                effect: bank.format().read(bytes, false)?,
                binders: binders.iter().map(|binder| bank.new_place_in(binder, &stem)).collect(),
                resource_list: ResourceList::default(),
                record: RecordState::default(),
                alias: String::new(),
            };
            new_entry(project, new)
        })
    }

    pub fn move_to(&self, doc: DocId, binders: &[&str]) {
        let binders: Vec<_> = binders.iter().map(|path| self.binder(path)).collect();
        let places = self.read(|bank| {
            let entry = bank.entry(doc).unwrap();
            binders.iter().map(|binder| bank.place_in(binder, entry)).collect()
        });
        self.execute(Move { doc, binders: places });
    }

    /// Imports a file as the inspector does, but for the reading of it.
    pub fn stage(
        &self,
        doc: DocId,
        id: i32,
        kind: ResourceKind,
        texture_type: Option<&str>,
        bytes: Vec<u8>,
    ) -> Arc<PendingResource> {
        let first = self.read(|bank| bank.resource_binders(bank.entry(doc).unwrap())[0].clone());
        let sample = self.sample_of(kind, &first);
        self.edit(|project| {
            let bank = project.parts.get_mut::<FxBank>()?;
            let resource = bank.stage(doc, id, kind, texture_type, bytes, sample.as_deref())?;
            project.update_unsaved();
            Ok(resource)
        })
    }

    pub fn sample_of(&self, kind: ResourceKind, binder: &FileEntry) -> Option<Arc<ResourceSample>> {
        let source = self.read(|bank| bank.sample_source(kind, binder))?;
        source.read(&self.project_files(), &ReadOptions::default()).unwrap()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

// ---- Fixtures of projects ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Case {
    game: String,
    files: BTreeMap<String, String>,
    pub found: Vec<String>,
    pub steps: Vec<Step>,
}

impl Case {
    pub fn game(&self) -> ProjectType {
        ProjectType::GAMES.into_iter().find(|game| game.folder() == self.game).unwrap()
    }

    pub fn files(&self) -> Files {
        self.files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", default)]
#[derive(Default)]
pub struct Step {
    pub step: String,
    pub id: i32,
    pub version: usize,
    pub to: i32,
    pub like: i32,
    pub list_of: i32,
    pub sample: Option<String>,
    pub bytes: String,
    pub binders: Vec<String>,
    pub table: Option<String>,
    pub record: String,
    pub kind: String,
    pub resource: i32,
    pub r#type: Option<String>,
    pub name: String,
    pub file: String,
    pub left_out: Vec<String>,
    pub ids: Option<Vec<i32>>,
    pub waiting: Vec<String>,
    pub is_saved: bool,
    pub written: BTreeMap<String, Vec<String>>,
    pub index: Vec<String>,
}

// ---- Actions ----

fn changes(docs: Vec<DocId>) -> Changes {
    Changes { docs, ids: ChangedIds::All, reveal: None }
}

/// Puts an effect in the bank or takes it out.
pub struct Presence {
    pub main: DocId,
    pub add: bool,
}

impl Presence {
    fn set(&self, project: &mut Project, add: bool) -> Result<Changes> {
        let bank = project.parts.get_mut::<FxBank>()?;
        match add {
            true => bank.add(self.main)?,
            false => bank.remove(self.main)?,
        }
        Ok(changes(bank.entry(self.main)?.versions().to_vec()))
    }
}

impl Action for Presence {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        self.set(project, self.add)
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.set(project, !self.add)
    }
    fn describe(&self) -> Description {
        Description::new("presence")
    }
}

/// An action that exchanges a value for the old one, and so undoes itself.
macro_rules! exchange {
    ($name:ident, $field:ident: $type:ty, $method:ident) => {
        pub struct $name {
            pub doc: DocId,
            pub $field: $type,
        }

        impl Action for $name {
            fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
                self.$field = project.parts.get_mut::<FxBank>()?.$method(self.doc, self.$field.clone())?;
                Ok(changes(vec![self.doc]))
            }
            fn undo(&mut self, project: &mut Project) -> Result<Changes> {
                self.apply(project, true)
            }
            fn describe(&self) -> Description {
                Description::new(stringify!($name))
            }
        }
    };
}

exchange!(Replace, effect: Arc<FxEffect>, replace_effect);
exchange!(Move, binders: Vec<BinderRef>, set_binders);
exchange!(Rename, alias: String, set_alias);
exchange!(SetList, list: ResourceList, set_resource_list);
exchange!(SetRecord, record: RecordState, set_record);

/// Changes a loaded effect in place.
pub struct SetId {
    pub doc: DocId,
    pub id: i32,
}

impl Action for SetId {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        let effect = project.parts.get_mut::<FxBank>()?.edit(self.doc)?;
        let old = effect.effect_id();
        effect.set_effect_id(self.id);
        self.id = old;
        Ok(changes(vec![self.doc]))
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.apply(project, true)
    }
    fn describe(&self) -> Description {
        Description::new("id")
    }
}

/// Deletes one effect and adds another.
pub fn exchange(old: DocId, new: DocId) -> Compound {
    let step = |main, add| Box::new(Presence { main, add }) as Box<dyn Action>;
    Compound::new(Description::new("exchange"), vec![step(old, false), step(new, true)])
}
