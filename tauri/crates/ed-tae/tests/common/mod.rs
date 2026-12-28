//! Projects from the fixtures, for the tests of both parts. Not every test uses all of it.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{fs, thread};

use ed_tae::tae_data::*;
use sb_contract::{
    Call, Descriptor, Editor, Event, EventSink, Host, Project, ProjectId, ProjectType, Registry, Result, SaveReport,
    SaveScope, Shared, TaskContext,
};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{english, Text};
use sb_settings::{Localization, Settings};
use serde_json::Value;

/// `name` with its folder: `tae_data/er`.
pub fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(format!("{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

pub fn name_of(game: ProjectType) -> String {
    format!("{game:?}").to_ascii_lowercase()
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

pub fn hash(data: &[u8]) -> String {
    let hash =
        data.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, b| (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

pub fn join(items: impl IntoIterator<Item = impl ToString>, separator: &str) -> String {
    items.into_iter().map(|item| item.to_string()).collect::<Vec<_>>().join(separator)
}

/// The first difference is easier to read than two whole values.
#[track_caller]
pub fn assert_same(found: &Value, expected: &Value, at: &str) {
    match (found, expected) {
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>(), "{at}");
            for (key, value) in a {
                assert_same(value, &b[key], &format!("{at}/{key}"));
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (index, (a, b)) in a.iter().zip(b).enumerate() {
                assert_same(a, b, &format!("{at}/{index}"));
            }
        }
        _ => assert_eq!(found, expected, "{at}"),
    }
}

/// The files of a project in a fixture.
pub fn files_of(case: &Value) -> BTreeMap<String, Vec<u8>> {
    let files = case["Files"].as_object().unwrap().iter();
    files.map(|(path, data)| (path.clone(), from_base64(data.as_str().unwrap()))).collect()
}

/// A project in a folder of its own.
pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl World {
    pub fn animation_files(&self, source: u32, with_shared_sets: bool) -> AnimationFiles {
        let (of, files, format) = self.read(|project, banks| {
            let files = project.parts.get::<ProjectModel>().unwrap().files.clone();
            let format = Reading::of(project).unwrap().format;
            (AnimationFilesOf::new(banks.source(source).unwrap()), files, format)
        });
        of.open(files.fs(), &format, with_shared_sets).unwrap()
    }

    pub fn pending_clip(&self, source: u32, id: i64, bytes: &[u8]) -> Arc<PendingAnimationFile> {
        let files = self.animation_files(source, false);
        files.pending_file(id, bytes.to_vec(), files.home_of(id)).unwrap()
    }

    /// Another tool took the slot after this animation was duplicated or baked.
    pub fn check_new_clip_conflict(&self, source: u32, id: i64) {
        use sb_containers::{binder::FileFlags, read_file, write_file, BinderFile, Bnd4};
        let (path, number, name) = self.read(|_, banks| {
            let source = banks.source(source).unwrap();
            let path = source.pending()[&id].binders[0].clone();
            (path, source.rules.animation_file_id(id), format!("{}.hkx", source.rules.animation_name(id)))
        });
        let target = self.folder.join(format!("project{path}"));
        let bytes = fs::read(&target).or_else(|_| fs::read(self.folder.join(format!("game{path}")))).unwrap();
        let (mut binder, compression) = read_file::<Bnd4>(&bytes).unwrap();
        assert!(binder.files.iter().all(|member| member.id != number));
        binder.files.push(BinderFile::new(FileFlags::FLAG1, number, Some(name), b"other".to_vec()));
        let changed = write_file(&binder, compression).unwrap();
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, &changed).unwrap();
        let report = self.save(SaveScope::All);
        assert_eq!(report.failed[0].error.code, sb_contract::ErrorCode::Conflict, "{report:?}");
        assert_eq!(fs::read(target).unwrap(), changed);
        assert!(self.read(|_, banks| banks.source(source).unwrap().pending().contains_key(&id)));
    }

    pub fn new(game: ProjectType, files: &BTreeMap<String, Vec<u8>>) -> Self {
        Self::with(game, files, |_| ())
    }

    pub fn with(game: ProjectType, files: &BTreeMap<String, Vec<u8>>, change: impl FnOnce(&mut Settings)) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("tae-data-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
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
        sb_core::register(&mut registry);
        sb_render::register(&mut registry);
        ed_tae::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        host.shared.update::<Settings, _>(change);
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_time_act_editor: true,
            enable_havok_editor: true,
            enable_behavior_editor: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(ed_preview::composition::CharacterFiles::default());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        Self { host, id, folder }
    }

    /// The project of a fixture with all of its sources open.
    pub fn of(game: ProjectType, case: &Value) -> Self {
        Self::opened(Self::new(game, &files_of(case)))
    }

    pub fn opened(self) -> Self {
        self.load();
        self.open_all();
        self
    }

    pub fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    pub fn load(&self) {
        TimeActEditor.load(&self.cx()).unwrap();
        let start = Instant::now();
        while self.read(|_, banks| banks.is_scanning()) {
            assert!(start.elapsed() < Duration::from_secs(60), "the scan doesn't end");
            thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn open_all(&self) {
        for source in self.read(|_, banks| banks.all_sources().map(|source| source.uid).collect::<Vec<_>>()) {
            open_source(&self.cx(), source).unwrap();
        }
    }

    pub fn read<R>(&self, read: impl FnOnce(&Project, &TimeActBanks) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<TimeActBanks>()?))).unwrap()
    }

    pub fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    /// Calls a query or an edit as the page does.
    pub fn call(&self, name: &str, args: Value) -> Result<Value> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?.into_json()?;
        Ok(serde_json::from_str(&answer)?)
    }

    /// Calls a task and waits for its result.
    pub fn task(&self, name: &str, args: Value) -> Result<Value> {
        let task = serde_json::from_value(self.call(name, args)?)?;
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?)?)
    }

    pub fn text(&self) -> Text {
        text_of(self.host.shared.get::<Localization>())
    }

    pub fn source(&self, name: &str) -> u32 {
        self.read(|_, banks| banks.model_sources().find(|source| source.name == name).unwrap().uid)
    }

    pub fn save(&self, scope: SaveScope) -> SaveReport {
        TimeActEditor.save(&self.cx(), scope).unwrap()
    }

    pub fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| TimeActEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }
}

/// Every event that a host sends, in order.
#[derive(Default)]
pub struct Events(parking_lot::Mutex<Vec<Event>>);

impl EventSink for Events {
    fn send(&self, event: &Event) {
        self.0.lock().push(event.clone());
    }
}

impl Events {
    pub fn of(host: &Host) -> Arc<Self> {
        let events = Arc::<Self>::default();
        host.subscribe(events.clone());
        events
    }

    /// Those since the last time.
    pub fn take(&self) -> Vec<Event> {
        std::mem::take(&mut self.0.lock())
    }
}
