//! `tests/fixtures/model_core/bank` is made by `parity-app/Generators/VisualModelBank.cs`: small projects of every game, which
//! models C# finds in them, what it reads with each, and the files it saves after edits.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_model::model_core::{self, *};
use sb_assets::flver::flver2::Flver2;
use sb_assets::flver::Dummy;
use sb_containers::{Bnd3, Bnd4, DcxType};
use sb_contract::*;
use sb_edit::Edit;
use sb_havok::Record;
use sb_io::{SoulsFile, Vector3};
use sb_mapfiles::acb::AssetKind;
use sb_mapfiles::edge::{Edge, EdgeEntry, EdgeType};
use sb_mapfiles::grass::{BoundingBox, Face, Grass, Vertex, Volume};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{english, VfsPath};
use sb_settings::settings::HavokCollisionType;
use sb_settings::Settings;
use serde::Deserialize;

type Files = BTreeMap<String, String>;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    is_high: bool,
    allows_unmodified: bool,
    files: Files,
    /// How many files each list has, with those of the game that aren't here.
    counts: BTreeMap<String, usize>,
    containers: Vec<Container>,
    sidecars: Option<Sidecars>,
    models: Vec<Loaded>,
    /// What changes on the disk after the models were opened.
    meanwhile: Files,
    rounds: Vec<Round>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Container {
    list: String,
    path: String,
    name: String,
    map: Option<String>,
    models: Vec<String>,
}

/// The files of each list that have one.
type Sidecars = BTreeMap<String, WithSidecar>;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WithSidecar {
    edge: Vec<String>,
    grass: Vec<String>,
}

/// The files beside a model are as they are written.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Loaded {
    /// `path|name`, as wherever a model is meant.
    model: String,
    mark: String,
    /// That of the model in the game.
    vanilla: Option<String>,
    clm2: Option<String>,
    hkxpwv: Option<String>,
    edge: Option<String>,
    grass: Option<String>,
    acb: Option<String>,
    is_edge_of_map: bool,
    collision: Option<LoadedCollision>,
    edge_placements: Vec<Placement>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LoadedCollision {
    name: String,
    binder: Option<String>,
    /// None when it can't be read.
    mark: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Placement {
    map_piece: String,
    collision: String,
    to_model: Vec<f32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Round {
    /// The model that is saved. All of them when there is none.
    only: Option<String>,
    edits: Vec<EditOf>,
    /// Before the save.
    sidecars: Option<Sidecars>,
    saved: Files,
    unsaved: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EditOf {
    model: String,
    kind: String,
    value: i32,
}

fn fixture(name: &str) -> Case {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/model_core/bank");
    serde_json::from_slice(&fs::read(folder.join(format!("{name}.json"))).unwrap()).unwrap()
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

fn hex<T: SoulsFile>(file: &Sidecar<T>) -> String {
    file.data.to_bytes().unwrap().iter().map(|byte| format!("{byte:02X}")).collect()
}

/// A project in a folder of its own.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    fn new(case: &Case) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("model-bank-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        put(&folder, &case.files);

        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("ed-model/model_core", model_core::register);
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        host.shared.update::<Settings, _>(|all| {
            all.model_editor.ModelEditor_Allow_Unmodified_Save = case.allows_unmodified;
        });
        if case.is_high {
            host.shared.update::<Settings, _>(|all| all.viewport.CurrentHavokCollisionType = HavokCollisionType::High);
        }
        let game = ProjectType::GAMES.into_iter().find(|game| game.folder() == case.game);
        let descriptor = Descriptor {
            project_type: game.unwrap(),
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_model_editor: true,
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
        ModelEditor.load(&world.cx()).unwrap();
        world
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &ModelBank) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<ModelBank>()?))).unwrap()
    }

    /// The file of a model, and its name in it.
    fn find<'a>(&self, model: &'a str) -> (u32, &'a str) {
        let (path, name) = model.split_once('|').unwrap();
        let path = VfsPath::new(path).unwrap();
        (self.read(|_, bank| bank.container_at(&path).unwrap_or_else(|| panic!("{path:?}")).id), name)
    }

    fn doc(&self, model: &str) -> DocId {
        let (container, name) = self.find(model);
        self.read(|_, bank| {
            // `am_f_0000_l` of Demon's Souls is opened by the name of its file, which is `AM_F_0000`
            let mut others = bank.docs().filter(|doc| doc.container == container);
            bank.find(container, name).or_else(|| others.next()).unwrap_or_else(|| panic!("{model}")).id
        })
    }

    /// Everything on the disk but the copies that are made before a save.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        fn add(folder: &Path, root: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    add(&path, root, files);
                } else if path.extension().is_none_or(|extension| extension != "prev") {
                    let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
                    files.insert(name, fs::read(&path).unwrap());
                }
            }
        }
        let mut files = BTreeMap::new();
        add(&self.folder, &self.folder, &mut files);
        files
    }

    fn change(&self, edit: &EditOf) {
        let action = Change { doc: self.doc(&edit.model), kind: edit.kind.clone(), value: edit.value };
        let view = self.read(|project, _| project.parts.get::<ModelViews>().unwrap().showing(action.doc)).unwrap();
        self.edit(|project| project.execute(history(view), Box::new(action)).map(drop));
    }

    /// Which files of the lists have an EDGE or GRASS file.
    fn sidecars(&self) -> Sidecars {
        ModelList::ALL.into_iter().for_each(|list| index_sidecars(&self.cx(), list).unwrap());
        self.read(|project, bank| {
            let index = project.parts.get::<SidecarIndex>().unwrap();
            let with = |list, kind| {
                let files = bank.list(list).filter(|file| index.has(bank, list, file.id, kind));
                files.map(|file| file.path.as_str().to_owned()).collect()
            };
            let of = |list| WithSidecar { edge: with(list, SidecarKind::Edge), grass: with(list, SidecarKind::Grass) };
            ModelList::ALL.into_iter().map(|list| (format!("{list:?}"), of(list))).collect()
        })
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn put(folder: &Path, files: &Files) {
    for (path, data) in files {
        fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
        fs::write(folder.join(path), from_base64(data)).unwrap();
    }
}

/// Changes a model as the generator does. It isn't undone here.
struct Change {
    doc: DocId,
    kind: String,
    value: i32,
}

impl Action for Change {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        let id = ModelBank::new_objects(project, self.doc, 1)?.start;
        let doc = project.parts.get_mut::<ModelBank>()?.open_mut(self.doc)?;
        let value = self.value;
        let changed = match self.kind.as_str() {
            "Move" => {
                doc.flver_mut().nodes[0].translation = Vector3::new(value as f32, 0.0, 0.0);
                doc.objects(ObjectKind::Node)[0]
            }
            "Dummy" => {
                let dummy = Dummy { reference_id: value as i16, ..Dummy::default() };
                doc.insert(doc.objects(ObjectKind::Dummy).len(), id, ModelObject::Dummy(dummy))?;
                id
            }
            "NewEdge" => {
                doc.insert(0, id, ModelObject::Edge(Sidecar::created(edge_file(value))))?;
                id
            }
            "NewGrass" => {
                doc.insert(0, id, ModelObject::Grass(Sidecar::created(grass_file(value))))?;
                id
            }
            kind => {
                let kind = ObjectKind::ALL.into_iter().find(|of| format!("{of:?}") == kind).unwrap();
                let object = doc.objects(kind)[0];
                let (_, mut file) = doc.remove(object)?;
                match &mut file {
                    ModelObject::Clm2(file) => file.data_mut().meshes[0].entries[0].unk00 = value as i16,
                    ModelObject::Hkxpwv(file) => file.data_mut().bone_map_entries[0].unknown_value_a = value,
                    ModelObject::Edge(file) => file.data_mut().edges[0].unk30 = value,
                    ModelObject::Grass(file) => file.data_mut().vertices[0].grass_densities[0] = value as f32,
                    ModelObject::Acb(file) => {
                        let AssetKind::Model(model) = &mut file.data_mut().assets[0].kind else { panic!() };
                        model.draw_distance = value;
                    }
                    other => panic!("{other:?}"),
                }
                doc.insert(0, object, file)?;
                object
            }
        };
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::These(vec![changed]), reveal: None })
    }
    fn undo(&mut self, _: &mut Project) -> Result<Changes> {
        unimplemented!()
    }
    fn describe(&self) -> Description {
        Description::new("change")
    }
}

fn edge_file(id: i32) -> Edge {
    let entry = EdgeEntry {
        v1: Vector3::new(1.0, 1.0, 1.0),
        v2: Vector3::new(1.0, 0.0, 0.0),
        v3: Vector3::new(0.0, 0.0, 1.0),
        unk30: id,
        r#type: EdgeType::Hang,
        ..EdgeEntry::default()
    };
    Edge { id, edges: vec![entry] }
}

fn grass_file(value: i32) -> Grass {
    let corners = [Vector3::new(0.0, 0.0, 0.0), Vector3::new(1.0, 0.0, 0.0), Vector3::new(0.0, 0.0, 1.0)];
    let box_of = BoundingBox { min: corners[0], max: Vector3::new(1.0, 1.0, 1.0) };
    let up = Vector3::new(0.0, 1.0, 0.0);
    Grass {
        bounding_volume_hierarchy: vec![Volume { end_face_index: 1, bounding_box: box_of, ..Volume::default() }],
        vertices: corners
            .map(|position| Vertex { position, grass_densities: [value as f32, 0.0, 0.0, 0.0, 0.0, 0.0] })
            .into(),
        faces: vec![Face { vertex_index_a: 0, vertex_index_b: 1, vertex_index_c: 2, normal: up }],
    }
}

fn loaded(model: &str, vanilla: Option<String>, doc: &ModelDoc) -> Loaded {
    let collision = |collision: &Collision| {
        let mark = |variants: &[Record]| variants[0].str("name").unwrap().unwrap().to_owned();
        let document = collision.document.as_ref();
        LoadedCollision {
            name: collision.name.clone(),
            binder: collision.binder.clone(),
            mark: document.map(|document| mark(document.root().list("namedVariants").unwrap())),
        }
    };
    let placement = |placement: &EdgePlacement| {
        let m = &placement.to_model;
        Placement {
            map_piece: placement.map_piece.clone(),
            collision: placement.collision.clone(),
            to_model: vec![
                m.m11, m.m12, m.m13, m.m14, m.m21, m.m22, m.m23, m.m24, m.m31, m.m32, m.m33, m.m34, m.m41, m.m42,
                m.m43, m.m44,
            ],
        }
    };
    Loaded {
        model: model.to_owned(),
        mark: doc.flver().nodes[0].name.clone(),
        vanilla,
        clm2: doc.clm2().map(hex),
        hkxpwv: doc.hkxpwv().map(hex),
        edge: doc.edge().map(hex),
        grass: doc.grass().map(hex),
        acb: doc.acb().map(hex),
        is_edge_of_map: doc.is_edge_of_map(),
        collision: doc.collision().map(collision),
        edge_placements: doc.edge_placements().iter().map(placement).collect(),
    }
}

/// The two agree but for the last digits of the placements: sines and cosines are those of the system.
fn assert_loaded(name: &str, ours: &Loaded, theirs: &Loaded) {
    let without_numbers = |loaded: &Loaded| {
        let mut loaded = loaded.clone();
        loaded.edge_placements.iter_mut().for_each(|placement| placement.to_model.clear());
        loaded
    };
    assert_eq!(without_numbers(ours), without_numbers(theirs), "{name}");
    for (ours, theirs) in ours.edge_placements.iter().zip(&theirs.edge_placements) {
        let is_close = |(a, b): (&f32, &f32)| (a - b).abs() <= 1e-5 * b.abs().max(1.0);
        assert!(ours.to_model.iter().zip(&theirs.to_model).all(is_close), "{name}: {ours:?} {theirs:?}");
    }
}

/// A file and those in it without their compression, which was of these types. C# and this program compress to different
/// bytes; anything else has to be the same.
fn plain(data: &[u8]) -> (Vec<DcxType>, Vec<u8>) {
    let (data, compression) = if sb_containers::is_dcx(data) {
        sb_containers::decompress(data).unwrap()
    } else {
        (data.to_vec(), DcxType::None)
    };
    let mut types = vec![compression];
    let mut unpack = |files: &mut Vec<sb_containers::BinderFile>| {
        let packed: Vec<_> = files.iter_mut().filter(|file| sb_containers::is_dcx(&file.bytes)).collect();
        let is_packed = !packed.is_empty();
        for file in packed {
            let (inner, content) = plain(&file.bytes);
            types.extend(inner);
            file.bytes = content;
        }
        is_packed
    };
    let unpacked = if Bnd4::is(&data) {
        let mut binder = Bnd4::from_bytes(&data).unwrap();
        unpack(&mut binder.files).then(|| binder.to_bytes().unwrap())
    } else if Bnd3::is(&data) {
        let mut binder = Bnd3::from_bytes(&data).unwrap();
        unpack(&mut binder.files).then(|| binder.to_bytes().unwrap())
    } else {
        None
    };
    (types, unpacked.unwrap_or(data))
}

fn check_lists(name: &str, case: &Case, world: &World) {
    let source = world.read(|project, _| Source::of(project).unwrap());
    let counts: BTreeMap<_, _> = world.read(|_, bank| {
        ModelList::ALL.into_iter().map(|list| (format!("{list:?}"), bank.list(list).count())).collect()
    });
    assert_eq!(counts, case.counts, "{name}");
    let is_here = |file: &&ModelContainer| {
        ["game", "project"].iter().any(|part| case.files.contains_key(&format!("{part}{}", file.path.as_str())))
    };
    let containers: Vec<_> = world.read(|_, bank| {
        let files = |list| bank.list(list).filter(is_here).map(move |file| (list, file.clone()));
        ModelList::ALL.into_iter().flat_map(files).collect()
    });
    let containers = containers.into_iter().map(|(list, file)| Container {
        list: format!("{list:?}"),
        path: file.path.as_str().to_owned(),
        // One that isn't a binder has none in C#, and says why here
        models: model_names(&source, &file).unwrap_or_default(),
        name: file.name,
        map: file.map,
    });
    assert_eq!(containers.collect::<Vec<_>>(), case.containers, "{name}");
}

/// Everything C# does with the files of a project. `also_unsaved` names any edits
/// that C# drops but Smithbox keeps pending for a retry.
fn check(name: &str, also_unsaved: &[&str]) -> Vec<SaveReport> {
    let case = fixture(name);
    let world = World::new(&case);
    check_lists(name, &case, &world);
    if let Some(sidecars) = &case.sidecars {
        assert_eq!(world.sidecars(), *sidecars, "{name}");
    }

    let models: Vec<&str> = case.models.iter().map(|model| model.model.as_str()).collect();
    for (at, expected) in case.models.iter().enumerate() {
        let view = if at == 0 { 0 } else { world.edit(ModelViews::open) };
        let (container, model) = world.find(&expected.model);
        let doc = show_model(&world.cx(), view, container, model).unwrap_or_else(|error| panic!("{name}: {error}"));
        let vanilla = vanilla_flver(&world.cx(), container, model).unwrap().map(|flver| flver.nodes[0].name.clone());
        let read = world.read(|_, bank| loaded(&expected.model, vanilla, bank.doc(doc.unwrap()).unwrap()));
        assert_loaded(name, &read, expected);
    }
    let unsaved = || -> BTreeSet<_> {
        let is_unsaved = |model: &&&str| {
            let doc = world.doc(model);
            world.read(|project, _| project.documents().is_unsaved(doc))
        };
        models.iter().filter(is_unsaved).map(|model| (*model).to_owned()).collect()
    };
    assert!(unsaved().is_empty(), "{name}");
    assert_eq!(ModelEditor.save(&world.cx(), SaveScope::All).unwrap(), SaveReport::default(), "{name}");

    put(&world.folder, &case.meanwhile);
    let mut reports = Vec::new();
    for round in &case.rounds {
        round.edits.iter().for_each(|edit| world.change(edit));
        if let Some(sidecars) = &round.sidecars {
            assert_eq!(world.sidecars(), *sidecars, "{name}");
        }
        let before = world.files();
        let scope = match &round.only {
            None => SaveScope::All,
            Some(model) => {
                let doc = world.doc(model);
                let view = world.read(|project, _| project.parts.get::<ModelViews>().unwrap().showing(doc));
                SaveScope::Current { view: view.unwrap() }
            }
        };
        let report = ModelEditor.save(&world.cx(), scope).unwrap();
        // Successful models of a partially written binder are clean, as in C#.
        let expected = round.unsaved.iter().cloned().chain(also_unsaved.iter().map(|model| (*model).to_owned()));
        assert_eq!(unsaved(), expected.collect::<BTreeSet<_>>(), "{name}");
        reports.push(report);

        let after = world.files();
        let written = after.iter().filter(|(path, data)| before.get(*path) != Some(data)).map(|(path, _)| path);
        assert_eq!(written.collect::<Vec<_>>(), round.saved.keys().collect::<Vec<_>>(), "{name}");
        for (path, data) in &round.saved {
            let (ours, theirs) = (plain(&after[path]), plain(&from_base64(data)));
            assert!(ours == theirs, "{name}: {path} {:?} {:?}", (&ours.0, ours.1.len()), (&theirs.0, theirs.1.len()));
        }
    }

    // What was found in the files is kept when the models are closed
    let views = world.read(|project, _| project.parts.get::<ModelViews>().unwrap().open_views().count());
    (0..views as u32).for_each(|view| world.edit(|project| ModelViews::unload(project, view)));
    if let Some(sidecars) = case.rounds.last().unwrap().sidecars.as_ref() {
        assert_eq!(world.read(|_, bank| bank.docs().count()), 0, "{name}");
        assert_eq!(world.sidecars(), *sidecars, "{name}");
    }
    reports
}

#[test]
fn reads_and_saves_as_csharp_for_every_game() {
    for name in ["des", "ds1", "ds1r", "ds2s", "ds3", "bb", "sdt", "er", "ac6", "nr", "unmodified"] {
        for report in check(name, &[]) {
            assert!(report.failed.is_empty() && report.warnings.is_empty(), "{name}: {report:?}");
        }
    }
}

/// The user edited a CLM2 that someone else then removed. C# saves the other edits
/// and forgets this one. Keep the model dirty so the sidecar edit can be retried.
#[test]
fn models_go_into_the_file_as_it_is_now() {
    let reports = check("meanwhile", &["/chr/c1000.chrbnd.dcx|c1000"]);
    let [report] = &reports[..] else { panic!("{reports:?}") };
    let [failed] = &report.failed[..] else { panic!("{report:?}") };
    assert!(report.warnings.is_empty());
    assert_eq!(failed.name, "chr/c1000.chrbnd.dcx");
    assert_eq!(failed.error.code, ErrorCode::NotFound);
    assert!(failed.error.message.contains("c1000.clm2"), "{report:?}");
}

/// Opens the first model edited this way in the fixture and makes only that edit.
fn before_recovery(case: &str, kind: &str) -> (World, String, Bnd4) {
    let case = fixture(case);
    let edit = case.rounds[0].edits.iter().find(|edit| edit.kind == kind).unwrap();
    let world = World::new(&case);
    let (container, name) = world.find(&edit.model);
    show_model(&world.cx(), 0, container, name).unwrap().unwrap();
    world.change(edit);
    let path = edit.model.split_once('|').unwrap().0.trim_start_matches('/');
    let bytes = from_base64(&case.files[&format!("game/{path}")]);
    (world, path.to_owned(), Bnd4::from_bytes(&plain(&bytes).1).unwrap())
}

/// The external revision becomes the current project file before the crash.
fn recover(world: &World, path: &str, binder: &Bnd4) -> (SaveReport, PathBuf) {
    let revision = binder.to_bytes().unwrap();
    let live = world.folder.join("project").join(path);
    fs::create_dir_all(live.parent().unwrap()).unwrap();
    fs::write(&live, &revision).unwrap();
    let folder = world.folder.join("recovered");
    world.read(|project, _| project.parts.get::<ProjectModel>().unwrap().files.redirect_writes(&folder).unwrap());
    let report = ModelEditor.save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(fs::read(&live).unwrap(), revision);
    (report, folder.join(path))
}

#[test]
fn recovery_of_a_sidecar_keeps_the_newer_unedited_model() {
    for (case, kind) in [("ds3", "Clm2"), ("ds3", "Hkxpwv"), ("ds2s", "Acb")] {
        let (world, path, mut binder) = before_recovery(case, kind);
        let model = binder.files.iter_mut().find(|file| Flver2::is(&file.bytes)).unwrap();
        let mut newer = Flver2::from_bytes(&model.bytes).unwrap();
        newer.nodes[0].name = "External".to_owned();
        model.bytes = newer.to_bytes().unwrap();
        let (report, copy) = recover(&world, &path, &binder);
        assert!(report.failed.is_empty(), "{kind}: {report:?}");
        let saved = Bnd4::from_bytes(&plain(&fs::read(copy).unwrap()).1).unwrap();
        assert_eq!(saved.files.len(), binder.files.len());
        let changes: Vec<_> = saved
            .files
            .iter()
            .zip(&binder.files)
            .filter(|(new, old)| new.bytes != old.bytes)
            .map(|(new, _)| new.name.as_ref().unwrap().to_lowercase())
            .collect();
        assert_eq!(changes.len(), 1, "{kind}: {changes:?}");
        assert!(changes[0].ends_with(&kind.to_lowercase()), "{kind}: {changes:?}");
    }
}

#[test]
fn recovery_needs_the_original_binder_entry_to_be_unambiguous() {
    for scenario in ["missing", "unrelated", "duplicate", "sidecar"] {
        let (world, path, mut binder) =
            if scenario == "sidecar" { before_recovery("ds3", "Clm2") } else { before_recovery("same_name", "Move") };
        match scenario {
            "missing" => {
                binder.files.remove(1);
            }
            "unrelated" => {
                binder.files.remove(1);
                binder.files[0].name = Some("different.flver".to_owned());
            }
            "duplicate" => binder.files[0].name = binder.files[1].name.clone(),
            _ => {
                // The DS3 fixture loads the last readable cloth file.
                let file =
                    binder.files.iter().find(|file| file.name.as_ref().unwrap().ends_with("c1000_c.clm2")).unwrap();
                let mut duplicate = file.clone();
                duplicate.id += 500;
                binder.files.push(duplicate);
            }
        }
        let (report, copy) = recover(&world, &path, &binder);
        assert_eq!(report.failed.len(), 1, "{scenario}: {report:?}");
        assert!(!copy.exists());
        assert_eq!(world.read(|project, _| ModelEditor.unsaved(project)).len(), 1);
    }
}

/// The model is written, but stays unsaved. A new file that was added with it isn't new in the next save.
#[test]
fn a_new_file_that_cant_be_added_is_an_error() {
    for name in ["grass_meanwhile", "no_number", "two_new"] {
        let reports = check(name, &[]);
        assert!(reports.iter().all(|report| report.failed.len() == 1), "{name}: {reports:?}");
    }
}

/// C# lists a name as often as there are files with it, and writes the model into all of them. Here the others stay.
#[test]
fn a_model_goes_only_where_it_was_read_from() {
    let case = fixture("same_name");
    let world = World::new(&case);
    let model = &case.models[0];
    let (container, name) = world.find(&model.model);
    let source = world.read(|project, _| Source::of(project).unwrap());
    let file = world.read(|_, bank| bank.container(container).unwrap().clone());
    assert_eq!(case.containers[0].models, [name, name]);
    assert_eq!(model_names(&source, &file).unwrap(), [name]);

    let doc = show_model(&world.cx(), 0, container, name).unwrap().unwrap();
    world.read(|_, bank| assert_eq!(bank.doc(doc).unwrap().flver().nodes[0].name, model.mark));
    world.change(&case.rounds[0].edits[0]);
    assert!(ModelEditor.save(&world.cx(), SaveScope::All).unwrap().failed.is_empty());

    let models = |data: &[u8]| -> Vec<(String, f32)> {
        let files = Bnd4::from_bytes(&plain(data).1).unwrap().files;
        let nodes = files[..2].iter().map(|file| Flver2::from_bytes(&file.bytes).unwrap().nodes.remove(0));
        nodes.map(|node| (node.name, node.translation.x)).collect()
    };
    let (path, theirs) = case.rounds[0].saved.first_key_value().unwrap();
    let of = |name: &str, x| (name.to_owned(), x);
    assert_eq!(models(&from_base64(theirs)), [of("second", 1.0), of("second", 1.0)]);
    assert_eq!(models(&world.files()[path]), [of("first", 0.0), of("second", 1.0)]);
}

/// Only a load into a view reads the map for them, as in C#: a tool can change hundreds of map pieces.
#[test]
fn a_model_of_a_tool_gets_its_edge_placements_when_it_is_shown() {
    let case = fixture("sdt");
    let world = World::new(&case);
    let placed = case.models.iter().find(|model| !model.edge_placements.is_empty()).unwrap();
    let (container, name) = world.find(&placed.model);
    let doc = load_for_edit(&world.cx(), container, name).unwrap();
    let count = || world.read(|_, bank| bank.doc(doc).unwrap().edge_placements().len());
    assert!(world.read(|_, bank| bank.doc(doc).unwrap().is_edge_of_map()) && count() == 0);
    // Otherwise the view would read it again
    world.edit(|project| {
        project.mark_unsaved(doc);
        Ok(())
    });
    assert_eq!(show_model(&world.cx(), 0, container, name).unwrap(), Some(doc));
    assert_eq!(count(), placed.edge_placements.len());
}
