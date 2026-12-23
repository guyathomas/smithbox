use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Once};

use ed_havok::bhv_backend::{BhvBank, BhvEditor, BhvFile};
use sb_containers::{write_file, BinderFile, Bnd4, DcxType};
use sb_contract::*;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{BehaviorEditorSettings, Localization, Settings};
use serde::de::DeserializeOwned;
use serde::Deserialize;

/// What C# says about a file. See the generator for what is in the lines.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Case {
    pub bytes: String,
    pub kind: String,
    pub kind_label: String,
    pub tables: Vec<Vec<String>>,
    pub records: Vec<String>,
    pub checks: Vec<String>,
    pub checks_with_data: Vec<String>,
    pub state_refs: Vec<String>,
    pub animation_refs: Vec<usize>,
    pub remaps: BTreeMap<String, String>,
    pub finds: BTreeMap<String, Vec<usize>>,
    pub no_labels: Vec<String>,
    pub edits: Vec<String>,
    pub session: Vec<String>,
}

pub const CASES: [&str; 9] = [
    "weapon_v5",
    "weapon_v6",
    "weapon_v10",
    "weapon_v12",
    "base_v10",
    "base_v12",
    "unknown_v12",
    "empty_v12",
    "damaged_v12",
];

pub fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bhv_backend").join(format!("{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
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

pub fn from_hex(text: &str) -> Vec<u8> {
    text.as_bytes().chunks(2).map(|two| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16).unwrap()).collect()
}

/// As the generator gives a hash.
pub fn hash(data: &[u8]) -> String {
    let hash = data
        .iter()
        .fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01B3));
    format!("{hash:016x}")
}

pub fn words() -> Arc<Localization> {
    static TEXTS: std::sync::OnceLock<Arc<Localization>> = std::sync::OnceLock::new();
    let load = || {
        listen();
        let shared = Shared::default();
        sb_settings::load_from(&shared, &std::env::temp_dir().join("bhv-backend-no-settings"));
        shared.get::<Localization>()
    };
    TEXTS.get_or_init(load).clone()
}

pub const FOLDER: &str = "N:\\FNR\\data\\INTERROOT_win64\\chr\\";

/// A binder with these entries, compressed.
pub fn binder(entries: &[(&str, i32, &[u8])]) -> Vec<u8> {
    let mut binder = Bnd4::default();
    for (name, id, bytes) in entries {
        let flags = sb_containers::binder::FileFlags::FLAG1;
        binder.files.push(BinderFile::new(flags, *id, Some(format!("{FOLDER}{name}")), bytes.to_vec()));
    }
    write_file(&binder, DcxType::DcxDflt11000_44_9_15).unwrap()
}

/// A project in a folder of its own.
pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
}

impl World {
    /// The names of the files begin with `game/` or `project/`.
    pub fn new(files: &BTreeMap<String, Vec<u8>>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("bhv-backend-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        listen();
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("ed-havok/bhv_backend", ed_havok::bhv_backend::register);
        registry.editor(Arc::new(OtherEditor));
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: ProjectType::AC6,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_behavior_editor: true,
            ..Descriptor::default()
        };
        for (path, data) in files {
            put(&folder, path, data);
        }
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

    /// With one binder that has these entries, and loaded.
    pub fn of(entries: &[(&str, i32, &[u8])]) -> Self {
        let world = Self::new(&BTreeMap::from([("game/chr/c0000.behbnd.dcx".to_owned(), binder(entries))]));
        BhvEditor.load(&world.cx()).unwrap();
        world
    }

    pub fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    pub fn put(&self, path: &str, data: &[u8]) {
        put(&self.folder, path, data);
    }

    pub fn get(&self, path: &str) -> Vec<u8> {
        fs::read(self.folder.join(path)).unwrap()
    }

    pub fn save(&self, scope: SaveScope) -> SaveReport {
        BhvEditor.save(&self.cx(), scope).unwrap()
    }

    pub fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    pub fn read<R>(&self, read: impl FnOnce(&Project, &BhvBank) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<BhvBank>()?))).unwrap()
    }

    pub fn set(&self, change: impl FnOnce(&mut BehaviorEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.behavior_editor));
    }

    /// The document of `c0200 w001.bhv`.
    pub fn doc(&self, name: &str) -> DocId {
        self.read(|_, bank| file(bank, name).id)
    }

    pub fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| BhvEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

pub fn file<'a>(bank: &'a BhvBank, name: &str) -> &'a BhvFile {
    let (binder, file) = name.split_once(' ').unwrap();
    bank.linked(&["select", binder, file]).unwrap().0
}

fn put(folder: &Path, path: &str, data: &[u8]) {
    let path = folder.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

thread_local! {
    static LINES: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    static NEXT_LINE: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    pub static OTHER_PANICS: Cell<bool> = const { Cell::new(false) };
}

/// Another editor of the project, which can panic when it is asked for its files.
struct OtherEditor;

impl Editor for OtherEditor {
    fn id(&self) -> &'static str {
        "test"
    }
    fn available(&self, _: &Descriptor) -> Availability {
        Availability::Available
    }
    fn unsaved(&self, _: &Project) -> Vec<UnsavedFile> {
        assert!(!OTHER_PANICS.get(), "as the test wants it");
        Vec::new()
    }
}

/// Runs something and gives what it logged on this thread, as the generator does.
pub fn logged(run: impl FnOnce()) -> Vec<String> {
    listen();
    LINES.set(Some(Vec::new()));
    run();
    LINES.take().unwrap()
}

/// Runs something as soon as this thread logs a line.
pub fn at_next_line(run: impl FnOnce() + 'static) {
    listen();
    NEXT_LINE.set(Some(Box::new(run)));
}

/// There is one subscriber for all tests. `tracing` remembers of each line in the code whether anyone wants it, and with
/// subscribers for single threads it is right only for the thread that gets there first.
fn listen() {
    static START: Once = Once::new();
    START.call_once(|| tracing::subscriber::set_global_default(Log).unwrap());
}

struct Log;

impl tracing::Subscriber for Log {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        *metadata.level() <= tracing::Level::INFO
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        struct Message(String);
        impl tracing::field::Visit for Message {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    write!(self.0, "{value:?}").unwrap();
                }
            }
        }
        let level = match *event.metadata().level() {
            tracing::Level::ERROR => "Error",
            tracing::Level::WARN => "Warning",
            _ => "Information",
        };
        let mut message = Message(format!("{level}: "));
        event.record(&mut message);
        LINES.with_borrow_mut(|lines| lines.iter_mut().for_each(|lines| lines.push(message.0.clone())));
        if let Some(run) = NEXT_LINE.take() {
            run();
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}
