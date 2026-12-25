//! What the tests of this crate share.
#![allow(dead_code)]

pub mod gfx;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use ed_texture::bank::{Container, TextureBank, TextureEditor};
use parking_lot::Mutex;
use sb_assets::tpf::{Platform, Texture};
use sb_assets::Tpf;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, DcxType};
use sb_contract::services::ProjectExtension;
use sb_contract::*;
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{english, VfsPath};
use sb_settings::Settings;
use serde::de::DeserializeOwned;
use serde_json::{json, Value as Json};

/// A file made by `parity-app/Generators/VisualTextureCore.cs`.
pub fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/core").join(name);
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

pub fn from_base64(text: &str) -> Vec<u8> {
    STANDARD.decode(text).unwrap()
}

/// FNV-1a.
pub fn hash(bytes: &[u8]) -> String {
    let hash = |hash: u64, byte: &u8| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3);
    format!("{:016x}", bytes.iter().fold(0xcbf2_9ce4_8422_2325, hash))
}

/// The TPFs of a container with their textures, as `Dump` of the generator has them.
pub fn dump(container: &Container) -> Vec<String> {
    let mut lines = Vec::new();
    for (file, content) in container.tpfs() {
        let tpf = &content.tpf;
        let platform = format!("{:?}", tpf.platform).to_uppercase();
        lines.push(format!("{}|{}|{platform}|{}|{}", file.name, file.number, tpf.encoding, tpf.flag2));
        for (_, texture) in content.textures() {
            let floats = texture.float_struct.as_ref().map_or("-".to_owned(), |floats| {
                let values: Vec<_> = floats.values.iter().map(f32::to_string).collect();
                format!("{}:{}", floats.unk00, values.join(","))
            });
            let Texture { name, format, r#type, mipmaps, flags1, bytes, .. } = texture;
            lines.push(format!("  {name}|{format}|{:?}|{mipmaps}|{flags1}|{floats}|{}", r#type, hash(bytes)));
        }
    }
    lines
}

#[derive(Default)]
pub struct Events(Mutex<Vec<Event>>);

impl EventSink for Events {
    fn send(&self, event: &Event) {
        self.0.lock().push(event.clone());
    }
}

/// A project in a folder of its own. Its containers aren't open.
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
    /// `files` are in the folders `game`, `project` and `images`.
    pub fn new(game: ProjectType, files: &BTreeMap<String, Vec<u8>>) -> Self {
        Self::with(game, files, |_| {})
    }

    pub fn with(game: ProjectType, files: &BTreeMap<String, Vec<u8>>, more: impl FnOnce(&mut Registry)) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("ed-texture-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project", "images"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_texture::register(&mut registry);
        more(&mut registry);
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
            enable_texture_viewer: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok::<_, sb_contract::AppError>(())
        };
        let extensions = host.shared.services::<dyn ProjectExtension>();
        let id = host.add_project(|project: &mut Project| {
            fill(project)?;
            extensions.iter().try_for_each(|extension| extension.opened(&host, project))
        });
        let id = id.unwrap();
        let world = Self { host, id, folder, events };
        world.load().unwrap();
        world
    }

    pub fn put(&self, path: &str, data: &[u8]) {
        put(&self.folder, path, data);
    }

    pub fn disk(&self, path: &str) -> Vec<u8> {
        fs::read(self.folder.join(path)).unwrap()
    }

    pub fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    pub fn load(&self) -> Result<()> {
        TextureEditor.load(&self.cx())
    }

    pub fn save(&self) -> SaveReport {
        TextureEditor.save(&self.cx(), SaveScope::All).unwrap()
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

    pub fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        self.host.edit_project(self.id, edit)
    }

    pub fn read<R>(&self, read: impl FnOnce(&Project, &TextureBank) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<TextureBank>()?))).unwrap()
    }

    /// Opens a container and shows it in the first view.
    pub fn open(&self, path: &str) -> DocId {
        self.get("texture/view/select-container", json!({ "view": 0, "path": path }));
        self.get("texture/view/read", json!({ "view": 0 }));
        self.container(path).doc
    }

    /// An open one.
    pub fn container(&self, path: &str) -> Container {
        self.read(|_, bank| bank.find(&VfsPath::new(path).unwrap()).unwrap_or_else(|| panic!("no {path}")).clone())
    }

    pub fn dump(&self, path: &str) -> Vec<String> {
        dump(&self.container(path))
    }

    /// The id of the TPF at an index in a container, and those of its textures.
    pub fn tpf(&self, path: &str, index: usize) -> (u32, Vec<u32>) {
        let container = self.container(path);
        let (file, content) = container.tpfs().nth(index).unwrap();
        (file.id, content.ids().to_vec())
    }

    /// The names of the textures of a TPF.
    pub fn names(&self, tpf: u32) -> Vec<String> {
        self.read(|_, bank| bank.tpf(tpf).unwrap().2.tpf.textures.iter().map(|texture| texture.name.clone()).collect())
    }

    /// The path, TPF and texture that a view shows.
    pub fn shown(&self, view: u32) -> (Option<String>, Option<u32>, Option<u32>) {
        let state = self.get("texture/view/state", json!({ "view": view }));
        let number = |key: &str| state[key].as_u64().map(|number| number as u32);
        (state["container"].as_str().map(str::to_owned), number("tpf"), number("texture"))
    }

    /// Edits a property in the first view.
    pub fn set(&self, texture: u32, path: &str, text: &str) -> Result<Json> {
        let target = json!({ "source": ed_texture::props::TEXTURE, "objects": [texture], "view": 0 });
        let edit = json!({ "kind": "Set", "path": path, "text": [text] });
        self.call("props/edit", json!({ "target": target, "history": history(), "edit": edit }))
    }

    pub fn undo(&self) -> Json {
        self.get("edit/undo", history())
    }

    pub fn redo(&self) -> Json {
        self.get("edit/redo", history())
    }

    pub fn settings(&self, change: impl FnOnce(&mut Settings)) {
        self.host.shared.update::<Settings, _>(change);
    }

    pub fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| TextureEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }

    /// Everything on the disk but the settings and images.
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

fn history() -> Json {
    json!({ "editor": "texture", "view": 0 })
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

/// A project of the fixtures: `des`, `ds1`, `ds1r`, `bb` or `er`.
pub fn project(name: &str) -> World {
    let case: Json = fixture(&format!("project_{name}.json"));
    let game = ProjectType::GAMES.into_iter().find(|game| game.to_string() == case["Game"]).unwrap();
    let files = case["Files"].as_object().unwrap().iter();
    World::new(game, &files.map(|(path, data)| (path.clone(), from_base64(data.as_str().unwrap()))).collect())
}

/// An uncompressed DDS of one colour, with one level.
pub fn dds(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    let mut data = b"DDS ".to_vec();
    let mut put = |numbers: &[u32]| numbers.iter().for_each(|number| data.extend(number.to_le_bytes()));
    put(&[124, 0x100F, height, width, width * 4, 0, 1]);
    put(&[0; 11]);
    put(&[32, 0x41, 0, 32, 0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]);
    put(&[0x1000, 0, 0, 0, 0]);
    data.extend(color.repeat((width * height) as usize));
    data
}

/// A TPF for the PC with a small texture of its own colour for each name.
pub fn tpf(names: &[&str]) -> Tpf {
    let texture = |(index, name): (usize, &&str)| Texture {
        name: (*name).to_owned(),
        platform: Platform::Pc,
        format: 9,
        mipmaps: 1,
        bytes: dds(8, 4, [index as u8, 2, 3, 255]).into(),
        ..Texture::default()
    };
    Tpf {
        platform: Platform::Pc,
        encoding: 1,
        flag2: 3,
        layout: None,
        textures: names.iter().enumerate().map(texture).collect(),
    }
}

/// A binder of Elden Ring with these TPFs.
pub fn binder(tpfs: &[(&str, Tpf)]) -> Vec<u8> {
    let file = |(id, (name, tpf)): (usize, &(&str, Tpf))| {
        BinderFile::new(FileFlags::FLAG1, id as i32, Some(format!(r"N:\GR\{name}.tpf")), tpf.to_bytes().unwrap())
    };
    let files = tpfs.iter().enumerate().map(file).collect();
    sb_containers::compress(&Bnd4 { files, ..Bnd4::default() }.to_bytes().unwrap(), DcxType::DcxDflt11000_44_9).unwrap()
}

fn cell(name: &str, [x, y, width, height]: [i32; 4]) -> String {
    format!("\t<SubTexture name=\"{name}\" x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" half=\"0\"/>\r\n")
}

/// A layout file.
pub fn layout(sheet: &str, size: &str, cells: &[(&str, [i32; 4])]) -> String {
    let cells: String = cells.iter().map(|(name, rect)| cell(name, *rect)).collect();
    format!("<TextureAtlas imagePath=\"W:\\Menu\\{sheet}.tif\"{size}>\r\n{cells}</TextureAtlas>\r\n")
}

/// A binder of layout files.
pub fn layout_binder(files: &[(&str, String)]) -> Vec<u8> {
    let file = |(id, (name, data)): (usize, &(&str, String))| {
        BinderFile::new(FileFlags::FLAG1, id as i32 * 10, Some(format!(r"N:\GR\{name}")), data.clone().into_bytes())
    };
    let binder =
        Bnd4 { files: files.iter().enumerate().map(file).collect(), version: "07D7R6".to_owned(), ..Bnd4::default() };
    sb_containers::compress(&binder.to_bytes().unwrap(), DcxType::DcxDflt11000_44_9).unwrap()
}
