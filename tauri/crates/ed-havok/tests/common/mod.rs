//! A project with Havok files, used as the page uses it.
#![allow(dead_code)]

pub mod page;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_havok::bank::HavokEditor;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, DcxType};
use sb_contract::*;
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::Settings;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    files: BTreeMap<String, String>,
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

/// By their paths, with `game` or `project` in front.
pub type Files = BTreeMap<String, Vec<u8>>;

pub fn sample(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/behavior").join(name)).unwrap()
}

pub fn binder(files: &[(&str, &[u8])]) -> Vec<u8> {
    let file = |(id, (name, data)): (i32, &(&str, &[u8]))| {
        let name = format!(r"N:\GR\data\INTERROOT_win64\{name}");
        BinderFile::new(FileFlags::FLAG1, id, Some(name), data.to_vec())
    };
    let binder = Bnd4 { files: (0..).zip(files).map(file).collect(), version: "07D7R6".to_owned(), ..Bnd4::default() };
    sb_containers::write_file(&binder, DcxType::None).unwrap()
}

/// A character of Elden Ring with a compressed file and one of another editor, and two binders with behaviors. The project has
/// changed the graph of one.
pub fn elden_ring() -> Files {
    let (graph, changed, small) = (sample("er.hkx"), sample("er_mod.hkx"), sample("er_odd.hkx"));
    let packed = sb_containers::compress(&small, DcxType::DcxDflt11000_44_9).unwrap();
    let behaviors = |graph: &[u8]| {
        binder(&[(r"chr\c2010\Behaviors\c9997.hkx", graph), (r"chr\c2010\Characters\c2010.hkx", &small)])
    };
    let character =
        [(r"chr\c2010\c2010.hkx", &*small), (r"chr\c2010\c2010_c.hkx.dcx", &packed), (r"chr\c2010\c2010.txt", b"text")];
    Files::from([
        ("game/chr/c2010.chrbnd.dcx".to_owned(), binder(&character)),
        ("game/chr/c2010.behbnd.dcx".to_owned(), behaviors(&graph)),
        ("game/chr/c0000.behbnd.dcx".to_owned(), binder(&[(r"chr\c0000\Behaviors\c0000.hkx", &graph)])),
        ("project/chr/c2010.behbnd.dcx".to_owned(), behaviors(&changed)),
    ])
}

/// A project in a folder of its own.
pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
}

impl World {
    /// The small project of Sekiro.
    pub fn new() -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bank/cases.json");
        let fixture: Fixture = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        let files = fixture.files.into_iter().map(|(path, data)| (path, from_base64(&data))).collect();
        Self::of(ProjectType::SDT, &files)
    }

    pub fn of(game: ProjectType, files: &Files) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("havok-ui-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("project")).unwrap();
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        registry.module("sb-core/props", sb_core::props::register);
        sb_render::register(&mut registry);
        ed_preview::register(&mut registry);
        ed_havok::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(ed_preview::composition::CharacterFiles::default());
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let world = Self { host, id, folder };
        for editor in [HavokEditor::Havok, HavokEditor::Behavior] {
            editor.load(&TaskContext::detached(&world.host, Some(world.id))).unwrap();
        }
        world
    }

    pub fn call<R: DeserializeOwned>(&self, command: &str, args: Value) -> Result<R> {
        let call = Call { name: command.to_owned(), project: Some(self.id), args };
        Ok(serde_json::from_str(&self.host.call(call)?.into_json()?).unwrap())
    }

    pub fn task<R: DeserializeOwned>(&self, command: &str, args: Value) -> Result<R> {
        let task = self.call(command, args)?;
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?).unwrap())
    }

    pub fn info(&self, editor: &str) -> Value {
        self.call("havok/view/info", json!({ "editor": editor, "view": 0 })).unwrap()
    }

    pub fn list(&self, source: &str, args: &Value) -> Value {
        self.call("list/open", json!({ "source": source, "args": args })).unwrap()
    }

    pub fn rows(&self, source: &str, args: Value) -> Vec<Value> {
        let opened = self.list(source, &args);
        let window = json!({ "list": opened["list"], "first": 0, "count": 1000 });
        let window: Value = self.call("list/window", window).unwrap();
        window["rows"].as_array().unwrap().clone()
    }

    pub fn names(&self, source: &str, args: Value) -> Vec<String> {
        self.rows(source, args).iter().map(|row| row["cells"][0].as_str().unwrap().to_owned()).collect()
    }

    pub fn select(&self, source: &str, args: Value, name: &str, mode: &str) {
        let rows = self.rows(source, args.clone());
        let row = rows.iter().find(|row| row["cells"][0] == name).unwrap_or_else(|| panic!("{name} in {rows:?}"));
        let list = &self.list(source, &args)["list"];
        let what = json!({ "list": list, "rows": { "kind": "One", "id": row["id"] }, "mode": mode });
        self.call::<Value>("list/select", what).unwrap();
    }

    /// What the page does with what a click or a link asks for.
    pub fn follow(&self, editor: &str) -> Result<()> {
        let asked = self.info(editor)["asked"].clone();
        assert!(!asked.is_null(), "nothing is asked for");
        self.task("havok/view/show", asked)
    }

    /// Opens a binder of the Havok Editor, and maybe a file of it.
    pub fn open(&self, category: &str, binder: &str, file: Option<&str>) {
        self.call::<()>("havok/view/category", json!({ "view": 0, "category": category })).unwrap();
        self.select("havok/binders", json!({ "view": 0 }), binder, "Replace");
        self.follow("hkx").unwrap();
        if let Some(file) = file {
            self.select("havok/files", json!({ "view": 0 }), file, "Replace");
            self.follow("hkx").unwrap();
        }
    }

    pub fn change(&self, edit: Value) -> Result<usize> {
        self.task("havok/files/change", json!({ "editor": "hkx", "view": 0, "edit": edit }))
    }

    pub fn navigate(&self, editor: &'static str, command: &[&str]) -> Result<()> {
        let editor = self.host.shared.editor(editor).unwrap().clone();
        self.host.edit_project(self.id, |project| editor.navigate(project, command))
    }

    pub fn undo(&self) {
        let history = HistoryId { editor: "hkx", view: 0 };
        self.host.edit_project(self.id, |project| project.undo(history).map(drop)).unwrap();
    }

    pub fn set(&self, change: impl FnOnce(&mut Settings)) {
        self.host.shared.update(change);
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}
