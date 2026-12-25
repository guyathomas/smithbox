//! The lists of the Havok Editor and the Behavior Editor, as the page uses them, with the files of `tests/bank.rs`.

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

/// By their paths, with `game` or `project` in front.
type Files = BTreeMap<String, Vec<u8>>;

fn sample(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/behavior").join(name)).unwrap()
}

fn binder(files: &[(&str, &[u8])]) -> Vec<u8> {
    let file = |(id, (name, data)): (i32, &(&str, &[u8]))| {
        let name = format!(r"N:\GR\data\INTERROOT_win64\{name}");
        BinderFile::new(FileFlags::FLAG1, id, Some(name), data.to_vec())
    };
    let binder = Bnd4 { files: (0..).zip(files).map(file).collect(), version: "07D7R6".to_owned(), ..Bnd4::default() };
    sb_containers::write_file(&binder, DcxType::None).unwrap()
}

/// A character of Elden Ring with a compressed file and one of another editor, and two binders with behaviors. The project has
/// changed the graph of one.
fn elden_ring() -> Files {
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
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    /// The small project of Sekiro.
    fn new() -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bank/cases.json");
        let fixture: Fixture = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        let files = fixture.files.into_iter().map(|(path, data)| (path, from_base64(&data))).collect();
        Self::of(ProjectType::SDT, &files)
    }

    fn of(game: ProjectType, files: &Files) -> Self {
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

    fn call<R: DeserializeOwned>(&self, command: &str, args: Value) -> Result<R> {
        let call = Call { name: command.to_owned(), project: Some(self.id), args };
        Ok(serde_json::from_str(&self.host.call(call)?.into_json()?).unwrap())
    }

    fn task<R: DeserializeOwned>(&self, command: &str, args: Value) -> Result<R> {
        let task = self.call(command, args)?;
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?).unwrap())
    }

    fn info(&self, editor: &str) -> Value {
        self.call("havok/view/info", json!({ "editor": editor, "view": 0 })).unwrap()
    }

    fn list(&self, source: &str, args: &Value) -> Value {
        self.call("list/open", json!({ "source": source, "args": args })).unwrap()
    }

    fn rows(&self, source: &str, args: Value) -> Vec<Value> {
        let opened = self.list(source, &args);
        let window = json!({ "list": opened["list"], "first": 0, "count": 1000 });
        let window: Value = self.call("list/window", window).unwrap();
        window["rows"].as_array().unwrap().clone()
    }

    fn names(&self, source: &str, args: Value) -> Vec<String> {
        self.rows(source, args).iter().map(|row| row["cells"][0].as_str().unwrap().to_owned()).collect()
    }

    fn select(&self, source: &str, args: Value, name: &str, mode: &str) {
        let rows = self.rows(source, args.clone());
        let row = rows.iter().find(|row| row["cells"][0] == name).unwrap_or_else(|| panic!("{name} in {rows:?}"));
        let list = &self.list(source, &args)["list"];
        let what = json!({ "list": list, "rows": { "kind": "One", "id": row["id"] }, "mode": mode });
        self.call::<Value>("list/select", what).unwrap();
    }

    /// What the page does with what a click or a link asks for.
    fn follow(&self, editor: &str) -> Result<()> {
        let asked = self.info(editor)["asked"].clone();
        assert!(!asked.is_null(), "nothing is asked for");
        self.task("havok/view/show", asked)
    }

    /// Opens a binder of the Havok Editor, and maybe a file of it.
    fn open(&self, category: &str, binder: &str, file: Option<&str>) {
        self.call::<()>("havok/view/category", json!({ "view": 0, "category": category })).unwrap();
        self.select("havok/binders", json!({ "view": 0 }), binder, "Replace");
        self.follow("hkx").unwrap();
        if let Some(file) = file {
            self.select("havok/files", json!({ "view": 0 }), file, "Replace");
            self.follow("hkx").unwrap();
        }
    }

    fn change(&self, edit: Value) -> Result<usize> {
        self.task("havok/files/change", json!({ "editor": "hkx", "view": 0, "edit": edit }))
    }

    fn navigate(&self, editor: &'static str, command: &[&str]) -> Result<()> {
        let editor = self.host.shared.editor(editor).unwrap().clone();
        self.host.edit_project(self.id, |project| editor.navigate(project, command))
    }

    fn undo(&self) {
        let history = HistoryId { editor: "hkx", view: 0 };
        self.host.edit_project(self.id, |project| project.undo(history).map(drop)).unwrap();
    }

    fn set(&self, change: impl FnOnce(&mut Settings)) {
        self.host.shared.update(change);
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn the_page_has_the_types_of_the_commands() {
    assert_bindings("ed-havok/editor_ui", ed_havok::editor_ui::register);
}

const VIEW: &str = r#"{ "view": 0 }"#;

fn view() -> Value {
    serde_json::from_str(VIEW).unwrap()
}

fn outline(editor: &str) -> Value {
    json!({ "editor": editor, "view": 0 })
}

#[test]
fn a_binder_and_a_file_are_shown() {
    let world = World::new();
    assert!(world.rows("havok/binders", view()).is_empty(), "no category");
    world.open("Character", "c0000", None);
    let info = world.info("hkx");
    assert_eq!(info["binder"]["path"], "/chr/c0000.chrbnd.dcx");
    assert!(info["binder"]["doc"].is_number() && info["file"].is_null() && info["asked"].is_null());
    let row = &world.rows("havok/binders", json!({ "view": 0, "text": "player" }))[0];
    assert_eq!(row["cells"], json!(["c0000", "Player", "", "/chr/c0000.chrbnd.dcx"]));
    assert_eq!(row["selected"], true);

    world.set(|all| {
        all.havok_editor.HavokEditor_BinderList_Display_Full_Path = true;
        all.havok_editor.HavokEditor_BinderList_Display_Aliases = false;
        all.havok_editor.HavokEditor_FileList_Display_Full_Path = true;
    });
    assert!(world.rows("havok/binders", json!({ "view": 0, "text": "player" })).is_empty());
    assert_eq!(world.names("havok/binders", json!({ "view": 0, "text": "c0000.chr" })), ["/chr/c0000.chrbnd.dcx"]);
    assert_eq!(world.names("havok/files", view()), ["a.hkx", "b.hkx", "sub/c.hkx"]);

    world.select("havok/files", view(), "sub/c.hkx", "Replace");
    let info = world.info("hkx");
    assert_eq!(info["file"]["name"], "c");
    assert!(info["file"]["doc"].is_null(), "not before the page has read it");
    world.follow("hkx").unwrap();
    assert!(world.info("hkx")["file"]["doc"].is_number());

    // Others can be added, and the first one stays on the screen
    world.select("havok/files", view(), "a.hkx", "Toggle");
    let info = world.info("hkx");
    assert_eq!((&info["file"]["name"], info["picked"].as_array().unwrap().len()), (&json!("c"), 2));
    assert!(info["asked"].is_null());
    world.select("havok/files", view(), "a.hkx", "Toggle");
    assert_eq!(world.info("hkx")["picked"].as_array().unwrap().len(), 1);

    // Another category begins with nothing
    world.call::<()>("havok/view/category", json!({ "view": 0, "category": "Map_Collision" })).unwrap();
    let info = world.info("hkx");
    assert!(info["binder"].is_null() && info["file"].is_null());
    assert!(world.rows("havok/outline", outline("hkx")).is_empty());
    let error = world.call::<()>("havok/view/category", json!({ "view": 0, "category": "Behavior" })).unwrap_err();
    assert_eq!(error.code, ErrorCode::Invalid);
}

#[test]
fn a_binder_that_cannot_be_read_says_why() {
    let world = World::new();
    world.call::<()>("havok/view/category", json!({ "view": 0, "category": "Character" })).unwrap();
    world.select("havok/binders", view(), "c1000", "Replace");
    assert!(world.follow("hkx").is_err());
    let info = world.info("hkx");
    assert_eq!(info["binder"]["name"], "c1000");
    assert!(info["binder"]["doc"].is_null() && info["error"]["message"].is_string());
    world.select("havok/binders", view(), "c0000", "Replace");
    world.follow("hkx").unwrap();
    assert!(world.info("hkx")["error"].is_null());
}

#[test]
fn collisions_are_listed_by_their_type() {
    let world = World::new();
    world.call::<()>("havok/view/category", json!({ "view": 0, "category": "Map_Collision" })).unwrap();
    let all = world.names("havok/binders", view()).len();
    for (setting, start) in [(1, "l"), (2, "h"), (3, "f")] {
        world.set(|settings| settings.havok_editor.HavokEditor_FileList_Collision_Type_Filter = setting);
        let names = world.names("havok/binders", view());
        assert!(!names.is_empty() && names.len() < all && names.iter().all(|name| name.starts_with(start)));
    }
    // A link shows all of them again when the filter would hide its binder
    world.navigate("hkx", &["select", "Map_Collision", "M10", "h0001"]).unwrap();
    world.follow("hkx").unwrap();
    assert_eq!(world.names("havok/binders", view()).len(), all);
    let info = world.info("hkx");
    assert_eq!((&info["file"]["path"], &info["jumps"]), (&json!("h0001.hkx.dcx"), &json!(1)));
}

#[test]
fn links_find_files_by_their_names() {
    let world = World::new();
    world.navigate("hkx", &["select", "Character", "c0000", "C.HKX"]).unwrap();
    world.follow("hkx").unwrap();
    let info = world.info("hkx");
    assert_eq!((&info["category"], &info["file"]["path"]), (&json!("Character"), &json!("sub/c.hkx")));

    world.navigate("behavior", &["select", "c0000", "c0001"]).unwrap();
    world.follow("behavior").unwrap();
    let info = world.info("behavior");
    assert_eq!((&info["file"]["path"], &info["file"]["isBehavior"]), (&json!("Behaviors/c0001.hkx.dcx"), &json!(true)));

    world.navigate("hkx", &["select", "Character", "c0000", "missing"]).unwrap();
    assert_eq!(world.follow("hkx").unwrap_err().message, "Havok Editor: c0000 has no file named missing.");
    assert!(world.info("hkx")["error"]["message"].is_string());
    let error = world.navigate("hkx", &["select", "Character", "c12", "a"]).unwrap_err();
    assert_eq!(error.message, "Havok Editor: there is no binder named c12.");
    for (editor, link) in
        [("hkx", vec!["select", "Behavior", "c0000", "c0000"]), ("hkx", vec!["load"]), ("behavior", vec!["select"])]
    {
        assert!(world.navigate(editor, &link).is_err(), "{link:?}");
    }
}

#[test]
fn files_are_changed_and_an_undo_shows_where() {
    let world = World::new();
    world.open("Character", "c0000", Some("a"));
    world.select("havok/files", view(), "b", "Add");
    world.call::<()>("havok/files/copy", json!({ "editor": "hkx", "view": 0 })).unwrap();
    assert_eq!(world.info("hkx")["canPaste"], true);
    assert_eq!(world.change(json!({ "kind": "paste" })).unwrap(), 2);
    assert_eq!(world.names("havok/files", view()), ["a", "b", "c", "a_1", "b_1"]);
    assert_eq!(world.rows("havok/binders", json!({ "view": 0, "text": "c0000", "exact": true }))[0]["cells"][2], "1");

    let path = world.info("hkx")["file"]["path"].clone();
    let rename = |path: &Value, name: &str| world.change(json!({ "kind": "rename", "path": path, "name": name }));
    assert_eq!(rename(&path, "hero").unwrap(), 1);
    assert_eq!(world.info("hkx")["file"]["name"], "hero");
    assert_eq!(rename(&path, "again").unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(rename(&world.info("hkx")["file"]["path"], "b").unwrap_err().code, ErrorCode::Refused);

    assert_eq!(world.change(json!({ "kind": "compress" })).unwrap(), 2);
    assert_eq!(world.info("hkx")["compressed"], 2);
    let kind = |compression: &str| json!({ "kind": "recompress", "compression": compression });
    assert_eq!(world.change(kind("DCX_DFLT_10000_44_9")).unwrap(), 2);
    assert_eq!(world.change(kind("DCX_KRAK_MAX")).unwrap_err().code, ErrorCode::Invalid);

    let folder = world.folder.join("out");
    fs::create_dir_all(&folder).unwrap();
    let args = json!({ "editor": "hkx", "view": 0, "folder": folder.display().to_string() });
    assert_eq!(world.task::<usize>("havok/files/export", args).unwrap(), 2);
    let mut paths: Vec<_> = fs::read_dir(&folder).unwrap().map(|file| file.unwrap().path()).collect();
    paths.sort();
    let paths: Vec<_> = paths.iter().map(|path| path.display().to_string()).collect();
    assert_eq!(world.change(json!({ "kind": "insert", "paths": paths })).unwrap(), 2);

    // A deleted file isn't shown any more, and an undo in another category goes back to the binder
    assert_eq!(world.change(json!({ "kind": "delete" })).unwrap(), 2);
    let info = world.info("hkx");
    assert!(info["file"].is_null() && info["picked"] == json!([]));
    let names = world.names("havok/files", view());
    world.call::<()>("havok/view/category", json!({ "view": 0, "category": "Map_Collision" })).unwrap();
    world.undo();
    let info = world.info("hkx");
    assert_eq!((&info["category"], &info["binder"]["name"]), (&json!("Character"), &json!("c0000")));
    assert_eq!(world.names("havok/files", view()).len(), names.len() + 2);
}

#[test]
fn the_behavior_editor_lists_the_files_of_all_binders() {
    let world = World::new();
    assert!(world.rows("havok/behavior-files", view()).is_empty(), "nothing is known");
    world.task::<()>("havok/behavior-files/index", json!(null)).unwrap();
    let info = world.info("behavior");
    assert_eq!(info["index"]["done"], info["index"]["total"]);
    assert_eq!(world.names("havok/behavior-files", view()), ["c0000", "c0000: c0001"]);
    assert_eq!(world.rows("havok/behavior-files", view())[0]["cells"][1], "Player");
    world.set(|all| all.behavior_editor.BehaviorEditor_FileList_Show_Support_Files = true);
    let names = ["c0000", "c0000: c0001", "c0000 (Character Data)", "c0000 (Project Data)"];
    assert_eq!(world.names("havok/behavior-files", view()), names);

    world.select("havok/behavior-files", view(), "c0000: c0001", "Replace");
    world.follow("behavior").unwrap();
    world.select("havok/behavior-files", view(), "c0000", "Toggle");
    let info = world.info("behavior");
    assert_eq!((&info["file"]["name"], info["picked"].as_array().unwrap().len()), (&json!("c0001"), 2));
    assert_eq!(world.rows("havok/behavior-files", view())[1]["id"], info["file"]["row"]);
    let is_selected = |row: &Value| row["selected"] == true;
    assert_eq!(world.rows("havok/behavior-files", view()).iter().filter(|row| is_selected(row)).count(), 2);
    world.set(|all| all.behavior_editor.BehaviorEditor_FileList_Display_Full_Path = true);
    let names = world.names("havok/behavior-files", json!({ "view": 0, "text": "c0001" }));
    assert_eq!(names, ["/chr/c0000.behbnd.dcx : Behaviors/c0001.hkx.dcx"]);
}

#[test]
fn the_objects_of_a_file_are_a_tree() {
    let world = World::of(ProjectType::ER, &elden_ring());
    world.open("Character", "c2010", Some("c2010"));
    let rows = world.rows("havok/outline", outline("hkx"));
    let shown = |rows: &[Value]| -> Vec<String> {
        let line = |row: &Value| {
            let name = row["cells"][0].as_str().unwrap();
            format!(
                "{}{name} {}",
                "  ".repeat(row["depth"].as_u64().unwrap() as usize),
                row["cells"][1].as_str().unwrap()
            )
        };
        rows.iter().map(|row| line(row).trim_end().to_owned()).collect()
    };
    let closed = ["hkRootLevelContainer", "  First hkbBehaviorGraph", "  Second hkbBehaviorGraph"];
    assert_eq!(shown(&rows), closed);

    // The whole file is shown until an object is picked
    let picked = || world.call::<Value>("havok/outline/selected", outline("hkx")).unwrap();
    assert!(picked().is_null());
    let first = rows[1]["id"].clone();
    let open = |open: bool| {
        let args = json!({ "editor": "hkx", "view": 0, "row": first, "open": open });
        world.call::<()>("havok/outline/open", args).unwrap();
    };
    open(true);
    let children = world.rows("havok/outline", outline("hkx"));
    assert!(children.len() > rows.len() && children[2]["depth"] == 2, "{:?}", shown(&children));
    let child = shown(&children)[2].trim().split(' ').next().unwrap().to_owned();
    world.select("havok/outline", outline("hkx"), &child, "Replace");
    let object = picked();
    assert!(object["doc"].is_number() && object["object"].is_number(), "{object}");
    open(false);
    assert_eq!(shown(&world.rows("havok/outline", outline("hkx"))), closed);
    assert_eq!(picked(), object, "it stays when its parent is closed");

    // A search shows what is found with everything above it
    let found = world.rows("havok/outline", json!({ "editor": "hkx", "view": 0, "text": "second" }));
    assert_eq!(shown(&found), [closed[0], closed[2], "    Second_SM hkbStateMachine"]);

    // Another file has a tree of its own
    world.select("havok/files", view(), "c2010_c", "Replace");
    world.follow("hkx").unwrap();
    assert!(picked().is_null());
    assert_eq!(shown(&world.rows("havok/outline", outline("hkx"))), closed);
}

#[test]
fn views_have_their_own_files() {
    let world = World::new();
    let ask = |command: &str| world.call::<Value>(command, json!({ "editor": "hkx" })).unwrap();
    assert_eq!(ask("havok/views"), json!([0]));
    assert_eq!(ask("havok/view/open"), 1);
    world.open("Character", "c0000", Some("a"));
    let second: Value = world.call("havok/view/info", json!({ "editor": "hkx", "view": 1 })).unwrap();
    assert!(second["category"].is_null());
    let behaviors: Value = world.call("havok/views", json!({ "editor": "behavior" })).unwrap();
    assert_eq!(behaviors, json!([0]));
    let close = |view: u32| world.call::<()>("havok/view/close", json!({ "editor": "hkx", "view": view }));
    close(0).unwrap();
    assert_eq!(close(1).unwrap_err().code, ErrorCode::Refused);
    assert_eq!(ask("havok/views"), json!([1]));
    assert_eq!(ask("havok/view/open"), 0);
    assert!(world.info("hkx")["binder"].is_null());
}

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project");
    for (name, data) in elden_ring() {
        let path = folder.join(name);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &data).unwrap();
        }
        assert!(fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
    }
}
