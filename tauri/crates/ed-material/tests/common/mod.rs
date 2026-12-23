//! What the tests of this crate share.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_material::bank::{MaterialBank, MaterialEditor};
use ed_material::material::{short_name, Entry, EntryList, EntryRef, Material, MaterialSource, Value, ValueType};
use ed_material::props::{PARAMETERS, TEXTURES};
use parking_lot::Mutex;
use sb_containers::DcxType;
use sb_contract::*;
use sb_params::format_f32;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::Settings;
use serde::de::DeserializeOwned;
use serde_json::{json, Value as Json};

/// A file made by `parity-app/Generators/VisualMaterialCore.cs`.
pub fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/core").join(name);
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

/// FNV-1a, of the UTF-8 bytes of a text or of its UTF-16 units.
pub fn hash(units: impl Iterator<Item = u16>) -> String {
    let hash =
        units.fold(0xcbf2_9ce4_8422_2325_u64, |hash, unit| (hash ^ u64::from(unit)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

/// Which kind of material the bytes are.
pub fn read(data: &[u8]) -> Material {
    let source = if data.starts_with(b"MAB\0") { MaterialSource::Matbin } else { MaterialSource::Mtd };
    Material::read(source, data).unwrap()
}

/// Every field as text, as `MaterialEntries.Signature` has it.
pub fn signature(material: &Material) -> String {
    let head = match material {
        Material::Mtd(mtd) => format!("{}|{}", mtd.shader_path, mtd.description),
        Material::Matbin(matbin) => format!("{}|{}|{}", matbin.shader_path, matbin.source_path, matbin.key),
    };
    let entries = material.entries().map(|(.., entry)| entry_signature(entry) + "\n");
    format!("{head}\n{}", entries.collect::<String>())
}

pub fn entry_signature(entry: EntryRef) -> String {
    let key = |key: u32| key.to_string();
    match entry {
        EntryRef::MtdParam(param) => ["P", &param.name, &type_and_value(entry)].join("|"),
        EntryRef::MatbinParam(param) => {
            let value = type_and_value(entry);
            let (ty, value) = value.split_once('|').unwrap();
            ["P", &param.name, ty, &key(param.key), value].join("|")
        }
        EntryRef::Sampler(sampler) => {
            let (x, y) = (format_f32(sampler.unk14.x), format_f32(sampler.unk14.y));
            format!("S|{}|{}|{}|<{x}, {y}>", sampler.r#type, sampler.path, sampler.key)
        }
        EntryRef::Texture(texture) => {
            let extended = if texture.extended { "True" } else { "False" };
            let floats: Vec<_> = texture.unk_floats.iter().map(|value| format_f32(*value)).collect();
            let numbers = format!("{}|{}", texture.uv_number, texture.shader_data_index);
            ["T", &texture.r#type, extended, &numbers, &texture.path, &floats.join(",")].join("|")
        }
    }
}

fn type_and_value(entry: EntryRef) -> String {
    let value = entry.value().unwrap();
    let ty = value.value_type().unwrap_or(ValueType::None);
    format!("{}|{}", ty.name(), value_text(&value))
}

pub fn value_text(value: &Value) -> String {
    match value {
        Value::None => String::new(),
        Value::Bool(value) => if *value { "True" } else { "False" }.to_owned(),
        Value::Ints(values) => values.iter().map(i32::to_string).collect::<Vec<_>>().join(","),
        Value::Floats(values) => values.iter().map(|value| format_f32(*value)).collect::<Vec<_>>().join(","),
    }
}

/// What a template gives, in the form of the generator.
pub fn template_text(list: EntryList, entry: &Entry) -> String {
    let entry = entry.as_ref();
    match (list, entry) {
        (EntryList::Params, _) => format!("P|{}|{}", entry.name(), type_and_value(entry)),
        (_, EntryRef::Sampler(sampler)) => {
            format!("S|{}|<{}, {}>", sampler.r#type, format_f32(sampler.unk14.x), format_f32(sampler.unk14.y))
        }
        _ => entry_signature(entry),
    }
}

#[derive(Default)]
pub struct Events(Mutex<Vec<Event>>);

impl EventSink for Events {
    fn send(&self, event: &Event) {
        self.0.lock().push(event.clone());
    }
}

/// A project in a folder of its own, with its materials loaded.
pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
    events: Arc<Events>,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl World {
    /// `files` are in the folders `game` and `project`.
    pub fn new(game: ProjectType, files: &BTreeMap<String, Vec<u8>>) -> Self {
        let world = Self::unloaded(game, files);
        world.load().unwrap();
        world
    }

    pub fn unloaded(game: ProjectType, files: &BTreeMap<String, Vec<u8>>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("ed-material-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_material::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let events = Arc::new(Events::default());
        host.subscribe(events.clone());
        for (path, data) in files {
            put(&folder, path, data);
        }
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_material_editor: true,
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
        Self { host, id, folder, events }
    }

    pub fn put(&self, path: &str, data: &[u8]) {
        put(&self.folder, path, data);
    }

    pub fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    pub fn load(&self) -> Result<()> {
        MaterialEditor.load(&self.cx())
    }

    pub fn save(&self) -> SaveReport {
        MaterialEditor.save(&self.cx(), SaveScope::All).unwrap()
    }

    /// The result of a command, a task too.
    pub fn answer(&self, name: &str, args: Json) -> Result<Answer> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        let kind = self.host.registry().commands().find(|(command, _)| *command == name).unwrap().1;
        if kind != CommandKind::Task {
            return Ok(answer);
        }
        self.host.shared.tasks().wait(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    pub fn call(&self, name: &str, args: Json) -> Result<Json> {
        Ok(serde_json::from_str(&self.answer(name, args)?.into_json()?).unwrap())
    }

    /// One that works.
    pub fn get(&self, name: &str, args: Json) -> Json {
        self.call(name, args).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    /// An edit that does something.
    pub fn run(&self, name: &str, args: Json) {
        assert!(!self.get(name, args).is_null(), "{name} did nothing");
    }

    pub fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        self.host.edit_project(self.id, edit)
    }

    pub fn read<R>(&self, read: impl FnOnce(&Project, &MaterialBank) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<MaterialBank>()?))).unwrap()
    }

    pub fn settings(&self, change: impl FnOnce(&mut Settings)) {
        self.host.shared.update::<Settings, _>(change);
    }

    /// The first file with this key, or with this short name.
    pub fn file(&self, name: &str) -> u32 {
        self.read(|_, bank| {
            let mut files = bank.binders().iter().flat_map(|binder| binder.files());
            files.find(|file| *file.key == *name || short_name(&file.key) == name).map(|file| file.id)
        })
        .unwrap_or_else(|| panic!("no {name}"))
    }

    pub fn material(&self, file: u32) -> Material {
        self.read(|_, bank| Material::clone(bank.material(file).unwrap().2))
    }

    /// Edits a property in the first view.
    pub fn set(&self, file: u32, edit: Json) -> Result<Json> {
        let path = edit["path"].as_str().unwrap();
        let is_texture = path.starts_with("Samplers") || path.starts_with("Textures");
        let source = if is_texture { TEXTURES } else { PARAMETERS };
        let target = json!({ "source": source, "objects": [file], "view": 0 });
        let history = json!({ "editor": "material", "view": 0 });
        self.call("props/edit", json!({ "target": target, "history": history, "edit": edit }))
    }

    pub fn undo(&self) -> Json {
        self.get("edit/undo", json!({ "editor": "material", "view": 0 }))
    }

    pub fn redo(&self) -> Json {
        self.get("edit/redo", json!({ "editor": "material", "view": 0 }))
    }

    pub fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| MaterialEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }

    /// Everything on the disk but the settings.
    pub fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let mut files = BTreeMap::new();
        let mut folders = vec![self.folder.join("game"), self.folder.join("project")];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let name = path.strip_prefix(&self.folder).unwrap().to_str().unwrap().replace('\\', "/");
                    files.insert(name, fs::read(&path).unwrap());
                }
            }
        }
        files
    }

    pub fn events(&self) -> Vec<Event> {
        std::mem::take(&mut *self.events.0.lock())
    }
}

fn put(folder: &Path, path: &str, data: &[u8]) {
    fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
    fs::write(folder.join(path), data).unwrap();
}

/// What a file has in it, and how it is packed: C# and this program compress to different bytes.
pub fn content(data: &[u8]) -> (DcxType, Vec<u8>) {
    if sb_containers::is_dcx(data) {
        let (plain, compression) = sb_containers::decompress(data).unwrap();
        (compression, plain)
    } else {
        (DcxType::None, data.to_vec())
    }
}

/// A project of the fixtures: `des`, `ds1`, `ds3`, `sdt`, `er` or `ac6`.
pub fn project(name: &str) -> World {
    let case: Json = fixture(&format!("project_{name}.json"));
    let game = ProjectType::GAMES.into_iter().find(|game| game.to_string() == case["Game"]).unwrap();
    World::new(game, &files_of(&case))
}

pub fn files_of(case: &Json) -> BTreeMap<String, Vec<u8>> {
    let files = case["Files"].as_object().unwrap().iter();
    files.map(|(path, data)| (path.clone(), from_base64(data.as_str().unwrap()))).collect()
}
