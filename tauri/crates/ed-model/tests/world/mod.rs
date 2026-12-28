//! A small project with models that are made here, for the tests of what happens in the editor.
#![allow(dead_code, reason = "Not every test uses all of it")]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ed_model::model_core::*;
use ed_project::metadata_ui;
use parking_lot::Mutex;
use sb_assets::flver::flver2::*;
use sb_assets::flver::*;
use sb_containers::binder::{Bnd4, FileFlags};
use sb_containers::BinderFile;
use sb_contract::*;
use sb_edit::Edit;
use sb_io::{SoulsFile, Vector3};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{english, ProjectFiles, Reservation, VfsPath};
use sb_settings::{Localization, ModelEditorSettings, Settings};
use serde::de::DeserializeOwned;

/// A row of a list, as the page gets it.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Row {
    pub id: u32,
    pub cells: Vec<String>,
    pub depth: u8,
    pub open: Option<bool>,
    pub selected: bool,
    pub active: bool,
}

#[derive(Default)]
pub struct Events(Mutex<Vec<Event>>);

impl EventSink for Events {
    fn send(&self, event: &Event) {
        self.0.lock().push(event.clone());
    }
}

/// A project in a folder of its own, with the Model Editor loaded.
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
    /// One of Sekiro. `files` are those of the game.
    pub fn new(files: &[(&str, Vec<u8>)]) -> Self {
        Self::of(ProjectType::SDT, files, &[])
    }

    pub fn of(project_type: ProjectType, game: &[(&str, Vec<u8>)], project: &[(&str, Vec<u8>)]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("ed-model-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (root, files) in [("game", game), ("project", project)] {
            for (path, data) in files {
                let path = folder.join(root).join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, data).unwrap();
            }
        }
        fs::create_dir_all(folder.join("project")).unwrap();
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_render::register(&mut registry);
        ed_preview::register(&mut registry);
        registry.module("ed-project/metadata_ui", metadata_ui::register);
        registry.module("sb-core/props", sb_core::props::register);
        ed_model::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let events = Arc::new(Events::default());
        host.subscribe(events.clone());
        let descriptor = Descriptor {
            project_type,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_model_editor: true,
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
        let world = Self { host, id, folder, events };
        metadata_ui::ProjectEditor.load(&world.cx()).unwrap();
        ModelEditor.load(&world.cx()).unwrap();
        world
    }

    /// With the characters c1000 and c1010, which are alike.
    pub fn characters() -> Self {
        Self::new(&[
            ("chr/c1000.chrbnd.dcx", binder(&[("c1000", model())])),
            ("chr/c1010.chrbnd.dcx", binder(&[("c1010", model())])),
            ("chr/c1020.chrbnd.dcx", binder(&[("c1020", model())])),
        ])
    }

    /// A Sekiro map piece with a read-only EDGE file and three placements
    /// in the C# bank fixture, with optional extra files in the mod.
    pub fn with_map_edge(project: &[(&str, Vec<u8>)]) -> (Self, DocId) {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../fixtures/model_core/bank/sdt.json")).unwrap();
        let files: Vec<_> = fixture["Files"]
            .as_object()
            .unwrap()
            .iter()
            .filter_map(|(key, bytes)| {
                let key = key.strip_prefix("game/")?;
                key.starts_with("map/").then(|| (key, STANDARD.decode(bytes.as_str().unwrap()).unwrap()))
            })
            .collect();
        let world = Self::of(ProjectType::SDT, &files, project);
        let id = world.show(0, "m11_00_00_00_000003").unwrap().unwrap();
        (world, id)
    }

    /// With c1000 shown in view 0, which is always there.
    pub fn with_model() -> (Self, DocId) {
        let world = Self::characters();
        let model = world.show(0, "c1000").unwrap().unwrap();
        (world, model)
    }

    pub fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    pub fn call<T: DeserializeOwned>(&self, name: &str, args: serde_json::Value) -> Result<T> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?.into_json()?;
        Ok(serde_json::from_str(&answer).unwrap())
    }

    /// Starts a task and waits for its answer.
    pub fn task<T: DeserializeOwned>(&self, name: &str, args: serde_json::Value) -> Result<T> {
        let task = self.call(name, args)?;
        let answer = self.host.shared.tasks().wait(task)?.into_json()?;
        Ok(serde_json::from_str(&answer).unwrap())
    }

    pub fn try_edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        self.host.edit_project(self.id, edit)
    }

    pub fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.try_edit(edit).unwrap()
    }

    pub fn read<R>(&self, read: impl FnOnce(&Project) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project))).unwrap()
    }

    pub fn doc<R>(&self, model: DocId, read: impl FnOnce(&ModelDoc) -> R) -> R {
        self.read(|project| read(bank(project).open(model).unwrap()))
    }

    pub fn view<R>(&self, view: u32, read: impl FnOnce(&ModelView) -> R) -> R {
        self.read(|project| read(project.parts.get::<ModelViews>().unwrap().get(view).unwrap()))
    }

    pub fn set(&self, change: impl FnOnce(&mut ModelEditorSettings)) {
        self.host.shared.update::<Settings, _>(|all| change(&mut all.model_editor));
    }

    /// The id of the file that is called so.
    pub fn file(&self, name: &str) -> u32 {
        self.read(|project| bank(project).containers().find(|file| file.name == name).unwrap().id)
    }

    pub fn show(&self, view: u32, name: &str) -> Result<Option<DocId>> {
        show_model(&self.cx(), view, self.file(name), name)
    }

    pub fn objects(&self, model: DocId, kind: ObjectKind) -> Vec<u32> {
        self.doc(model, |doc| doc.objects(kind).to_vec())
    }

    pub fn text(&self, key: &str, arguments: &[&dyn sb_settings::localization::Argument]) -> String {
        self.host.shared.get::<Localization>().format(key, arguments)
    }

    /// What the last step of a view's history is called.
    pub fn last_step(&self, view: u32) -> String {
        self.read(|project| project.steps(history(view)).undo[0].name.clone())
    }

    pub fn is_unsaved(&self, model: DocId) -> bool {
        self.read(|project| project.documents().is_unsaved(model))
    }

    pub fn save(&self, scope: SaveScope) -> SaveReport {
        ModelEditor.save(&self.cx(), scope).unwrap()
    }

    /// Simulate a Game File Check that must be approved by repeating the model save.
    pub fn expect_held_save(&self, path: &'static str) {
        let files = self.read(|p| p.parts.get::<ProjectFiles>().unwrap().clone());
        files.before_checked_write(move |given, check| {
            assert_eq!(given[0].0.relative(), path);
            assert!(matches!(check, sb_project::vfs::WriteCheck::Edit));
            Err(AppError::new(ErrorCode::Held, "Review this model save"))
        });
        let report = self.save(SaveScope::All);
        assert!(report.saved.is_empty());
        assert_eq!(report.failed[0].error.code, ErrorCode::Held);
        files.before_write(|_| Ok(()));
    }

    /// A file of the project.
    pub fn saved(&self, path: &str) -> Vec<u8> {
        fs::read(self.folder.join("project").join(path)).unwrap()
    }

    /// Whoever reads or writes the file waits until this is dropped, as during a save.
    pub fn hold(&self, path: &str) -> Reservation {
        let files = self.read(|project| project.parts.get::<ProjectFiles>().unwrap().clone());
        files.reserve(&[VfsPath::new(path).unwrap()])
    }

    /// The rows of a list.
    pub fn rows(&self, source: &str, args: serde_json::Value) -> Vec<Row> {
        let opened: serde_json::Value =
            self.call("list/open", serde_json::json!({ "source": source, "args": args })).unwrap();
        let window = serde_json::json!({ "list": opened["list"], "first": 0, "count": 1000 });
        let window: serde_json::Value = self.call("list/window", window).unwrap();
        serde_json::from_value(window["rows"].clone()).unwrap()
    }

    /// As a click on a row of a list does.
    pub fn click(&self, source: &str, args: serde_json::Value, rows: serde_json::Value, mode: &str) -> Result<()> {
        let opened: serde_json::Value =
            self.call("list/open", serde_json::json!({ "source": source, "args": args }))?;
        self.call("list/select", serde_json::json!({ "list": opened["list"], "rows": rows, "mode": mode }))
    }

    /// Until a view reads files.
    pub fn wait_for_load(&self, view: u32) {
        let start = Instant::now();
        while self.view(view, |view| view.loading().is_none()) {
            assert!(start.elapsed() < Duration::from_secs(60), "The view doesn't load");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    pub fn events(&self) -> Vec<Event> {
        std::mem::take(&mut self.events.0.lock())
    }
}

pub fn bank(project: &Project) -> &ModelBank {
    project.parts.get().unwrap()
}

/// The same bytes each time.
pub fn binder(models: &[(&str, Flver2)]) -> Vec<u8> {
    let file = |(id, (name, model)): (i32, &(&str, Flver2))| {
        let path = format!("N:\\NTC\\data\\Target\\INTERROOT_win64\\chr\\{name}\\{name}.flver");
        BinderFile::new(FileFlags::FLAG1, 200 + id, Some(path), model.to_bytes().unwrap())
    };
    let files = (0..).zip(models).map(file).collect();
    Bnd4 { files, version: "07D7R6".to_owned(), ..Bnd4::default() }.to_bytes().unwrap()
}

fn vector(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(x, y, z)
}

/// ```text
/// 0 Master             dummies 0, 1
/// ├ 1 Pelvis
/// │ ├ 2 Spine
/// │ │ └ 3 Hand
/// │ └ 5 Tail
/// └ 4 Body             meshes 0 (skinned to 1, 2 and 3) and 1 (all of it on 3)
/// 6 Unused
/// ```
/// Dummy 0 follows Hand, dummy 1 nothing, and dummy 2 is under Spine and follows it. Material 1 belongs to mesh 0 and
/// material 0 to mesh 1.
pub fn model() -> Flver2 {
    let node = |name: &str, [parent, child, previous, next]: [i16; 4], flags: i32, place: [f32; 9]| Node {
        name: name.to_owned(),
        parent_index: parent,
        first_child_index: child,
        previous_sibling_index: previous,
        next_sibling_index: next,
        flags,
        translation: vector(place[0], place[1], place[2]),
        rotation: vector(place[3], place[4], place[5]),
        scale: vector(place[6], place[7], place[8]),
        ..Node::default()
    };
    let dummy = |id: i16, parent: i16, attach: i16, position: Vector3| Dummy {
        reference_id: id,
        parent_bone_index: parent,
        attach_bone_index: attach,
        follow_attach_bone: attach != -1,
        use_upward_vector: true,
        position,
        forward: Vector3::UNIT_X,
        upward: Vector3::UNIT_Y,
        unk30: i32::from(id),
        unk34: 7,
        ..Dummy::default()
    };
    let member = |r#type, semantic, index| LayoutMember { r#type, semantic, index, ..LayoutMember::default() };
    let layout = vec![
        member(LayoutType::Float3, LayoutSemantic::Position, 0),
        member(LayoutType::UByte4, LayoutSemantic::Normal, 0),
        member(LayoutType::UByte4, LayoutSemantic::BoneIndices, 0),
        member(LayoutType::Short4Norm, LayoutSemantic::BoneWeights, 0),
    ];
    let without_bones = layout[..2].to_vec();
    let vertex = |position: Vector3, bones: [i32; 4], normal_w: i32| Vertex {
        position,
        normal: Vector3::UNIT_Z,
        normal_w,
        bone_indices: bones,
        bone_weights: [0.5, 0.5, 0.0, 0.0],
        ..Vertex::default()
    };
    let mesh = |layout: i32, skinned: bool, material: i32, node: i32, bones: &[i32], vertices: Vec<Vertex>| Mesh {
        use_bone_weights: skinned,
        material_index: material,
        node_index: node,
        bone_indices: bones.to_vec(),
        face_sets: vec![FaceSet { indices: (0..vertices.len() as i32).collect(), ..FaceSet::default() }],
        vertex_buffers: vec![VertexBuffer { layout_index: layout, ..<_>::default() }],
        vertices,
        bounding_box: Some(BoundingBoxes::default()),
    };
    let bone = |node: i32, parent: i16| SkeletonBone { node_index: node, parent_index: parent, ..<_>::default() };
    let material = |name: &str, gx_index: i32| Material {
        name: name.to_owned(),
        mtd: format!("N:\\{name}.mtd"),
        gx_index,
        textures: vec![Texture { param_name: "g_Diffuse".to_owned(), path: format!("{name}_a.tif"), ..<_>::default() }],
        ..Material::default()
    };
    Flver2 {
        header: Header { version: 0x2001A, ..Header::default() },
        dummies: vec![
            dummy(100, 0, 3, vector(1.0, 2.0, 3.0)),
            dummy(101, 0, -1, vector(0.0, 0.5, 0.0)),
            dummy(100, 2, 2, vector(0.25, 0.0, 0.0)),
        ],
        materials: vec![material("Cloth", -1), material("Skin", -1)],
        gx_lists: Vec::new(),
        nodes: vec![
            node("Master", [-1, 1, -1, 6], 2, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0]),
            node("Pelvis", [0, 2, -1, 4], 8, [0.0, 1.0, 0.0, 0.0, 0.5, 0.0, 1.0, 1.0, 1.0]),
            node("Spine", [1, 3, -1, 5], 10, [0.0, 0.5, 0.0, 0.25, 0.0, 0.0, 1.0, 1.0, 1.0]),
            node("Hand", [2, -1, -1, -1], 10, [1.0, 0.0, 0.0, 0.0, 0.0, 0.75, 1.0, 1.0, 1.0]),
            node("Body", [0, -1, 1, -1], 4, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0]),
            node("Tail", [1, -1, 2, -1], 8, [0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 2.0, 2.0, 2.0]),
            node("Unused", [-1, -1, 0, -1], 1, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0]),
        ],
        meshes: vec![
            mesh(
                0,
                true,
                1,
                4,
                &[1, 2, 3],
                vec![
                    vertex(vector(0.0, 1.0, 0.0), [0, 1, 0, 0], 0),
                    vertex(vector(1.0, 1.0, 0.0), [1, 2, 0, 0], 0),
                    vertex(vector(0.0, 2.0, 0.0), [2, 0, 0, 0], 0),
                ],
            ),
            mesh(
                1,
                false,
                0,
                4,
                &[],
                vec![
                    vertex(vector(0.0, 0.0, 0.0), [0; 4], 3),
                    vertex(vector(0.5, 0.0, 0.0), [0; 4], 3),
                    vertex(vector(0.0, 0.5, 0.0), [0; 4], 3),
                ],
            ),
        ],
        buffer_layouts: vec![BufferLayout(layout), BufferLayout(without_bones)],
        skeletons: Some(SkeletonSet {
            base_skeleton: vec![bone(1, -1), bone(2, 0), bone(3, 1)],
            all_skeletons: vec![bone(0, -1), bone(1, 0), bone(5, 1)],
        }),
    }
}
