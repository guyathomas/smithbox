//! `tests/fixtures/break_data` is made by `parity-app/Generators/BreakData.cs`: what the C# writes for small maps of each
//! game, and what it says in the log.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use base64::prelude::{Engine, BASE64_STANDARD};
use ed_map::actions::{delete, set_field};
use ed_map::break_data::*;
use ed_map::session::*;
use parking_lot::Mutex;
use sb_contract::*;
use sb_mapfiles::{breakgeom, BreakGeom, BreakObj, BreakPieces};
use sb_project::project_model::{FileData, FileEntry, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::Settings;
use serde::Deserialize;
use serde_json::json;

/// The log is that of the whole program.
static LOG: Mutex<()> = Mutex::new(());

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    maps: Vec<String>,
    files: BTreeMap<String, String>,
    runs: Vec<Run>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Run {
    log: Vec<String>,
    files: BTreeMap<String, String>,
}

fn case(name: &str) -> Case {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/break_data/{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

type Files = BTreeMap<String, Vec<u8>>;

fn listed(path: &str) -> FileEntry {
    let file = path.strip_suffix(".dcx").unwrap_or(path);
    let (name, extension) = file.rsplit_once('/').unwrap().1.split_once('.').unwrap();
    FileEntry::from(FileData {
        path: VfsPath::new(path).unwrap(),
        name: name.to_owned(),
        extension: extension.into(),
        archive: "game".into(),
        is_added: false,
    })
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    fn new(game: ProjectType, files: &Files) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        sb_core::app_host::log::init();
        let name = format!("ed-map-break-data-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("project")).unwrap();
        fs::create_dir_all(folder.join("game")).unwrap();
        for (path, data) in files {
            let file = folder.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, data).unwrap();
        }
        let shared = Shared::default();
        sb_settings::load_from(&shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_map_editor: true,
            ..Descriptor::default()
        };
        let text = sb_project::vfs::english();
        let mut model = ProjectModel::open(&descriptor, &shared.get::<Settings>(), &text, |_| Ok(())).unwrap().0;
        // The real games don't have all of these maps
        let in_game = files.keys().filter_map(|path| path.strip_prefix("game"));
        model.locator.add(in_game.map(listed).collect());
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        ed_map::register(&mut registry);
        let host = Host::new(shared, registry);
        let fill = |project: &mut Project| {
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let world = Self { host, id, folder };
        world.host.shared.editor("map").unwrap().clone().load(&world.cx()).unwrap();
        world
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    /// The break data in the project, by its path.
    fn written(&self) -> Files {
        fn walk(folder: &Path, root: &Path, files: &mut Files) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, root, files);
                } else if path.to_str().unwrap().ends_with(".prev") {
                    // The backup of one that was replaced
                } else if path.file_name().unwrap().to_str().unwrap().contains(".break") {
                    let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
                    files.insert(format!("/{name}"), fs::read(&path).unwrap());
                }
            }
        }
        let (root, mut files) = (self.folder.join("project"), Files::new());
        walk(&root, &root, &mut files);
        files
    }

    /// What was logged about break data. Why a file can't be read isn't compared.
    fn generate(&self, maps: Option<&[String]>) -> (BreakDataReport, Vec<String>) {
        let after = sb_core::app_host::log::lines(0).last().map_or(0, |line| line.number);
        let report = generate(&self.cx(), maps).unwrap();
        let lines = sb_core::app_host::log::lines(after);
        let texts = lines.iter().map(|line| match line.text.as_str() {
            text if text.starts_with("Skipped vanilla") => text[..text.find(':').unwrap()].to_owned(),
            text if text.starts_with("Failed to generate") => {
                text[..text.find(". ").expect("there is a reason") + 1].to_owned()
            }
            text => text.to_owned(),
        });
        (report, texts.filter(|text| text.to_lowercase().contains("break data")).collect())
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn unpacked(data: &[u8]) -> String {
    let (data, compression) = match sb_containers::is_dcx(data) {
        true => sb_containers::decompress(data).unwrap(),
        false => (data.to_vec(), sb_containers::DcxType::None),
    };
    let compression = match compression {
        sb_containers::DcxType::None => "None",
        sb_containers::DcxType::DcxEdge => "DCX_EDGE",
        sb_containers::DcxType::DcxDflt10000_24_9 => "DCX_DFLT_10000_24_9",
        sb_containers::DcxType::DcxDflt10000_44_9 => "DCX_DFLT_10000_44_9",
        other => panic!("{other:?}"),
    };
    format!("{compression} {}", BASE64_STANDARD.encode(data))
}

fn game_of(case: &Case) -> ProjectType {
    use ProjectType::{BB, DES, DS1, DS1R, DS2, DS2S, DS3, ER, NR};
    let games = [DES, DS1, DS1R, DS2, DS2S, BB, DS3, ER, NR];
    games.into_iter().find(|game| format!("{game:?}") == case.game).unwrap()
}

fn files_of(case: &Case) -> Files {
    case.files.iter().map(|(path, data)| (path.clone(), BASE64_STANDARD.decode(data).unwrap())).collect()
}

fn check(case: &Case, files: &Files) {
    let world = World::new(game_of(case), files);
    for run in &case.runs {
        let (report, log) = world.generate(Some(&case.maps));
        assert_eq!(log, run.log, "{}", case.game);
        let written: BTreeMap<_, _> = world.written().into_iter().map(|(path, data)| (path, unpacked(&data))).collect();
        for (path, data) in &run.files {
            assert!(written.get(path) == Some(data), "{} {path}", case.game);
        }
        assert_eq!(written.len(), run.files.len(), "{}", case.game);
        let count = |start: &str| run.log.iter().filter(|line| line.starts_with(start)).count();
        assert_eq!(report.maps, case.maps.len());
        assert_eq!(report.written.len(), count("Generated the"));
        assert_eq!(report.failed.len(), count("Failed"));
        assert_eq!(report.warnings.len(), count("Skipped the"));
    }
}

#[test]
fn break_data_is_that_of_csharp() {
    let _log = LOG.lock();
    for name in ["des", "ds1", "ds1r", "ds2", "ds2s", "bb", "ds3", "er", "nr"] {
        let case = case(name);
        let files = files_of(&case);
        check(&case, &files);
        if case.runs.len() == 1 {
            // The C# can't read them when they aren't compressed. New ones are like them
            let (mut case, mut files) = (case, files);
            for run in &mut case.runs {
                let plain = run.files.iter().map(|(path, data)| {
                    let (_, data) = data.split_once(' ').unwrap();
                    (path.trim_end_matches(".dcx").to_owned(), format!("None {data}"))
                });
                run.files = plain.collect();
            }
            for (path, data) in &mut files {
                if path.contains("breakobj") && sb_containers::is_dcx(data) {
                    *data = sb_containers::decompress(data).unwrap().0;
                }
            }
            check(&case, &files);
            let world = World::new(game_of(&case), &files);
            world.generate(Some(&case.maps));
            assert!(world.generate(Some(&case.maps)).0.written.is_empty());
        }
    }
}

#[test]
fn all_maps_of_a_project_are_done_without_a_list() {
    let _log = LOG.lock();
    let case = case("ds3");
    let world = World::new(game_of(&case), &files_of(&case));
    let call = Call { name: "map/break-data/available".to_owned(), project: Some(world.id), args: json!(null) };
    let Answer::Json(answer) = world.host.call(call).unwrap() else { panic!() };
    assert_eq!(answer, "true");
    let (report, _) = world.generate(None);
    // The others of the game aren't here
    assert_eq!((report.written.len(), report.failed.len()), (6, 1));
    assert_eq!(report.warnings.len(), report.maps - 8);
    assert_eq!(report.failed[0].name, "m74_00_00_00");
    assert!(report.failed[0].error.details.as_deref().unwrap().contains("m74_00_00_00.breakobj.dcx"));
    // Only the replaced one has an old version
    let old = world.folder.join("project/map/breakobj/m76_00_00_00.breakobj.dcx.prev");
    assert!(old.exists());

    let (report, log) = world.generate(Some(&[]));
    assert_eq!(report, BreakDataReport::default());
    assert_eq!(log, ["No maps to generate Break Data for. Load a map first."]);

    let world = World::new(ProjectType::SDT, &Files::new());
    let error = generate(&world.cx(), None).unwrap_err();
    assert_eq!(error.code, ErrorCode::Unsupported);
}

#[test]
fn break_data_is_made_of_what_is_saved() {
    let _log = LOG.lock();
    let case = case("ds3");
    let world = World::new(game_of(&case), &files_of(&case));
    let map = "m71_00_00_00".to_owned();
    world.generate(None);
    let before = world.written();
    world.edit(|project| load_map(project, 0, &map, LoadOptions { select: false, at_once: true }));
    let tasks = world.host.shared.tasks();
    while let Some(task) = tasks.list().into_iter().find(|task| task.command == "map/load-file") {
        tasks.wait(task.id).unwrap();
    }
    let objects = world.edit(|project| Ok(project.parts.get::<MapSession>()?.find(&map).unwrap().objects().to_vec()));
    world.edit(|project| {
        let first = objects[0];
        set_field(project, &[first], &"Name".parse().unwrap(), &"other".to_owned().into())?.unwrap().run(project)?;
        delete(project, &[objects[1]], false)?.unwrap().run(project)
    });

    let maps = [map.clone()];
    let (report, _) = world.generate(Some(&maps));
    let warning =
        format!("{map} has unsaved changes, which aren't included in its Break Data. Save the map and generate again.");
    assert_eq!(report.warnings, [warning]);
    assert!(report.written.is_empty() && world.written() == before);

    assert!(save_maps(&world.cx(), None).unwrap().failed.is_empty());
    let (report, _) = world.generate(Some(&maps));
    assert!(report.warnings.is_empty());
    assert_eq!(report.written, maps);
    let changed: Vec<_> = world.written().into_iter().filter(|(path, data)| before.get(path) != Some(data)).collect();
    assert_eq!(changed.len(), 1);
}

#[test]
fn bindings_are_current() {
    sb_contract::bindings::assert_bindings("ed-map/break-data", ed_map::break_data::register);
}

#[test]
fn asset_models_have_numbers() {
    for (model, id) in [("AEG231_021", 10231021), ("aeg001_002", 10001002), ("AEG999_999", 10999999)] {
        assert_eq!(asset_model_id(model), Some(id));
    }
    for model in [
        "",
        "AEG231_02",
        "AEG231_0211",
        "AEG231-021",
        "AET231_021",
        "AEG+31_021",
        "AEG231_0 1",
        "AEGé1_021",
        "ÀEG01_021",
    ] {
        assert_eq!(asset_model_id(model), None, "{model}");
    }
}

#[test]
fn a_template_is_the_first_of_its_model() {
    let part = |name: &str, model: &str, id| BreakPart { name: name.to_owned(), model: model.to_owned(), id };
    let pieces = |n: u64| BreakPieces { pieces: vec![n], ..BreakPieces::default() };
    let mut library = TemplateLibrary::default();
    let file = |objects| BreakObj { version: 5, objects, ..BreakObj::default() };
    library.add_break_obj(&[part("a", "o1", 0)], BreakObj { version: 9, ..file(vec![Some(pieces(1)), None]) });
    library.add_break_obj(&[part("a", "o1", 0), part("b", "O1", 0)], file(vec![None, Some(pieces(2))]));
    library.add_break_obj(&[part("a", "o1", 0)], file(vec![Some(pieces(3))]));
    let vanilla = Vanilla { parts: None, file: None };
    let (made, counts) = break_obj(&[part("c", "o1", 0), part("d", "o2", 0)], vanilla, &library);
    // The layout is that of the first file, also when it fits no map
    assert_eq!(made, BreakObj { version: 9, objects: vec![Some(pieces(2)), None], ..BreakObj::default() });
    assert_eq!(counts, Counts { kept: 0, added: 1 });

    // The file that most of the game's are in. The more detailed of two
    let entry = |instance_id| breakgeom::Entry { model_id: 10001001, instance_id, ..<_>::default() };
    let geom = |ids: &[i32]| BreakGeom { entries: ids.iter().copied().map(entry).collect(), ..BreakGeom::default() };
    let lod_of = |files: [&[i32]; 3]| {
        let mut library = TemplateLibrary::default();
        files.iter().enumerate().for_each(|(lod, ids)| library.add_break_geom(lod, geom(ids)));
        let vanilla = Vanilla { parts: None, file: &[None, None, None] };
        let (files, _) = break_geom("m70_00_00_00", &[part("a", "AEG001_001", 7)], vanilla, &library).unwrap();
        let counts: HashMap<_, _> =
            files.iter().enumerate().map(|(lod, file)| (lod, file.as_ref().map(|file| file.entries.len()))).collect();
        (0..3).find(|lod| counts[lod] == Some(1)).unwrap()
    };
    assert_eq!(lod_of([&[1], &[2, 3], &[4]]), 1);
    assert_eq!(lod_of([&[1], &[2, 3], &[4, 5]]), 1);
    assert_eq!(lod_of([&[1], &[], &[4]]), 0);

    // A map whose name isn't one has no file
    let vanilla = Vanilla { parts: None, file: &[None, None, None] };
    assert!(break_geom("test", &[], vanilla, &library).is_err());
}
