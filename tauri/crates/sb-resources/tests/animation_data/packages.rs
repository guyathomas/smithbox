//! The animations of made-up characters and assets, with one folder for each game.

use crate::clips::{check_clip, check_skeleton};
use crate::{file, game, integer, json, list, number, numbers, path, text, Values, OPTIONS};
use sb_contract::{ProjectType, Result};
use sb_project::vfs::{FileSystem, Listed, Source, VfsPath};
use sb_resources::animation_data::{
    animation_set_names, find_character_binders, find_nested_anibnd, is_animation_file, is_supported_game, skeleton_id,
    uses_legacy_binders, AnimatedModel, AnimationPackage, GameBinder, ModelKind,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::{self, Write};
use std::sync::{Arc, Barrier, Mutex};
use tracing::field::{Field, Visit};
use tracing::{span, Event, Metadata, Subscriber};

/// The files of a project, in memory.
#[derive(Default)]
pub struct Files(BTreeMap<String, (VfsPath, Arc<[u8]>)>);

impl Files {
    pub fn add(&mut self, path: &str, data: Vec<u8>) {
        let path = VfsPath::new(path).unwrap();
        self.0.insert(path.key().to_owned(), (path, data.into()));
    }

    /// The anibnds of a game in the fixtures.
    pub fn of(game: &str) -> Self {
        let mut files = Self::default();
        for folder in std::fs::read_dir(path("anibnds").join(game)).unwrap().map(Result::unwrap) {
            for file in std::fs::read_dir(folder.path()).unwrap().map(Result::unwrap) {
                let path = [folder.file_name(), file.file_name()].map(|name| name.into_string().unwrap()).join("/");
                files.add(&path, std::fs::read(file.path()).unwrap());
            }
        }
        files
    }
}

impl FileSystem for Files {
    fn try_read(&self, path: &VfsPath) -> Result<Option<Arc<[u8]>>> {
        Ok(self.0.get(path.key()).map(|(_, data)| Arc::clone(data)))
    }

    fn exists(&self, path: &VfsPath) -> bool {
        self.0.contains_key(path.key())
    }

    fn list(&self, folder: &VfsPath) -> Result<Vec<Listed>> {
        let files = self.0.values().filter(|(path, _)| path.parent() == *folder);
        Ok(files.map(|(path, _)| Listed { name: path.file_name().to_owned(), is_folder: false }).collect())
    }

    fn source(&self, _: &VfsPath) -> Option<Source> {
        None
    }
}

/// Keeps the messages and their priorities as the generator does those of the C#.
#[derive(Default, Clone)]
pub struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    /// What `run` returns and logs.
    pub fn of<T>(run: impl FnOnce() -> T) -> (T, Vec<String>) {
        let log = Self::default();
        let result = tracing::subscriber::with_default(log.clone(), run);
        let lines = std::mem::take(&mut *log.0.lock().unwrap());
        (result, lines)
    }
}

#[derive(Default)]
struct Line {
    priority: String,
    message: String,
}

impl Visit for Line {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        match field.name() {
            "priority" => write!(self.priority, "{value:?}").unwrap(),
            "message" => write!(self.message, "{value:?}").unwrap(),
            _ => {}
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.record_debug(field, &format_args!("{value}"));
    }
}

impl Subscriber for Log {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.is_event() && metadata.target().starts_with("sb_resources")
    }

    fn event(&self, event: &Event<'_>) {
        let mut line = Line::default();
        event.record(&mut line);
        self.0.lock().unwrap().push(format!("{}: {}", line.priority, line.message));
    }

    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }
    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
    fn enter(&self, _: &span::Id) {}
    fn exit(&self, _: &span::Id) {}
}

fn load(files: &Files, game: ProjectType, model: &AnimatedModel) -> Option<AnimationPackage> {
    AnimationPackage::load(files, game, &OPTIONS, model).unwrap()
}

fn character<'a>(name: &'a str, container: &'a VfsPath) -> AnimatedModel<'a> {
    AnimatedModel { kind: ModelKind::Character, name, container, animation_source: None }
}

#[test]
fn packages_of_every_game() {
    let mut values = Values::read("packages.bin");
    for expected in list(&json("packages.json")) {
        let name = text(&expected["Name"]);
        let what = format!("{name} of {}", expected["Folder"]);
        let model = AnimatedModel {
            kind: if expected["Kind"] == "Asset" { ModelKind::Asset } else { ModelKind::Character },
            name,
            container: &VfsPath::new(text(&expected["Container"])).unwrap(),
            animation_source: expected["Source"].as_str(),
        };
        let files = Files::of(text(&expected["Folder"]));
        let ((), log) = Log::of(|| {
            let package = load(&files, game(&expected["Game"]), &model);
            check_package(package.as_ref(), &expected["Package"], &mut values, &what);
        });
        assert_eq!(expected["Log"], Value::from(log), "{what}");
    }
    values.finish();
}

fn check_package(package: Option<&AnimationPackage>, expected: &Value, values: &mut Values, what: &str) {
    let Some(package) = package else {
        assert!(expected.is_null(), "{what} has no animations.");
        return;
    };
    assert_eq!(expected["SourceModel"], package.source_model(), "{what}");
    check_skeleton(package.skeleton(), &expected["Skeleton"]);
    match package.retarget_skeleton() {
        Some(skeleton) => check_skeleton(skeleton, &expected["Retarget"]),
        None => assert!(expected["Retarget"].is_null(), "{what} has no skeleton of its own."),
    }
    let animations: Vec<_> = package.animations().iter().map(|a| format!("{}/{}", a.name, a.id)).collect();
    assert_eq!(expected["Animations"], Value::from(animations), "{what}");
    let found = [0, 3000, 3001, 999_999, -1].map(|id| package.find_animation(id));
    assert_eq!(expected["Found"], numbers(found), "{what}");
    for (index, expected) in list(&expected["Clips"]).iter().enumerate() {
        let what = format!("{what}, {}", package.animations()[index].name);
        check_clip(package.clip(index).as_deref(), package.skeleton(), expected, values, &what);
    }
    assert!(package.clip(package.animations().len()).is_none());
}

#[test]
fn names() {
    let expected = json("names.json");
    let mut files = Files::default();
    for name in list(&expected["Folder"]) {
        files.add(&format!("chr/{}", text(name)), Vec::new());
    }
    let container = VfsPath::new("/chr/c2010.chrbnd.dcx").unwrap();
    for binders in list(&expected["Binders"]) {
        let found = find_character_binders(&files, &container, text(&binders["Model"])).unwrap();
        let found: Vec<_> = found.iter().map(VfsPath::as_str).collect();
        assert_eq!(binders["Files"], Value::from(found), "{}", binders["Model"]);
    }
    for sets in list(&expected["Sets"]) {
        let model = text(&sets["Model"]);
        assert_eq!(sets["Character"], Value::from(animation_set_names(ModelKind::Character, model)));
        assert_eq!(sets["Asset"], Value::from(animation_set_names(ModelKind::Asset, model)));
    }
    for nested in list(&expected["Nested"]) {
        let found = find_nested_anibnd(list(&nested["Files"]).iter().map(text), "Aeg001_420");
        assert_eq!(number(found), integer(&nested["Index"]), "{nested}");
    }
    for file in list(&expected["Animations"]) {
        let is = is_animation_file(game(&file["Game"]), integer(&file["Id"]) as i32, text(&file["Name"]));
        assert_eq!(file["Is"], is, "{file}");
    }
    for expected in list(&expected["HasAnimations"]) {
        let game = game(&expected["Game"]);
        let file = file(&format!("anibnds/{}", text(&expected["File"])));
        let binder = GameBinder::open(game, file, &OPTIONS).unwrap();
        assert_eq!(expected["Has"], binder.has_animations(game), "{expected}");
    }
    let ids = [skeleton_id([1, 4_000_000, 1_000_000]), skeleton_id([])];
    assert_eq!(expected["SkeletonIds"], Value::from(ids.to_vec()));

    let games = |name: &str| list(&expected[name]).iter().map(game).collect::<Vec<_>>();
    for game in ProjectType::GAMES {
        assert_eq!(is_supported_game(game), games("Supported").contains(&game), "{game:?}");
        assert_eq!(uses_legacy_binders(game), games("Legacy").contains(&game), "{game:?}");
    }
}

/// A folder can have the name of a binder.
#[test]
fn folders_are_not_binders() {
    struct Folder;
    impl FileSystem for Folder {
        fn try_read(&self, _: &VfsPath) -> Result<Option<Arc<[u8]>>> {
            unreachable!()
        }
        fn exists(&self, _: &VfsPath) -> bool {
            true
        }
        fn list(&self, _: &VfsPath) -> Result<Vec<Listed>> {
            Ok(vec![Listed { name: "c2010.anibnd".to_owned(), is_folder: true }])
        }
        fn source(&self, _: &VfsPath) -> Option<Source> {
            None
        }
    }
    let container = VfsPath::new("/chr/c2010.chrbnd").unwrap();
    assert_eq!(find_character_binders(&Folder, &container, "c2010").unwrap(), []);
}

/// Threads that ask for the same clip get the same one, and it is read once.
#[test]
fn clips_are_read_once() {
    let container = VfsPath::new("/chr/c2040.chrbnd.dcx").unwrap();
    let package = load(&Files::of("des"), ProjectType::DES, &character("c2040", &container)).unwrap();
    let start = Barrier::new(4);
    let (_, log) = Log::of(|| {
        let dispatch = tracing::dispatcher::get_default(Clone::clone);
        let clips = || {
            tracing::dispatcher::with_default(&dispatch, || {
                start.wait();
                (0..5).map(|index| package.clip(index)).collect::<Vec<_>>()
            })
        };
        let clips: Vec<_> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..4).map(|_| scope.spawn(clips)).collect();
            threads.into_iter().map(|thread| thread.join().unwrap()).collect()
        });
        for other in &clips {
            let is_same = |(a, b): (&Option<Arc<_>>, &Option<Arc<_>>)| match (a, b) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (a, b) => a.is_none() && b.is_none(),
            };
            assert!(clips[0].iter().zip(other).all(is_same));
        }
        assert!(clips[0][0].is_some());
    });
    // One file is of another version and one is damaged
    assert_eq!(log.len(), 2, "{log:?}");
}

#[test]
fn havok_files_of_a_package() {
    let container = VfsPath::new("/chr/c2000.chrbnd.dcx").unwrap();
    let package = load(&Files::of("er"), ProjectType::ER, &character("c2000", &container)).unwrap();
    assert_eq!(&package.file(0).unwrap()[4..8], b"TAG0");
    assert!(package.compendium(0).is_some());
    // The other binder has none
    assert!(package.compendium(1).is_none());
    assert_eq!(package.file(2).unwrap_err().message, "There is no such animation.");
    assert!(package.compendium(2).is_none());
}

/// The model is found again after the file was replaced by a damaged one: an error rather than a model without
/// animations.
#[test]
fn damaged_binders_are_errors() {
    let container = VfsPath::new("/chr/c2000.chrbnd").unwrap();
    let mut files = Files::of("ds1");
    let whole = files.try_read(&VfsPath::new("/chr/c2000.anibnd").unwrap()).unwrap().unwrap();
    files.add("/chr/c2000.anibnd", whole[..100].to_vec());
    let load = |files: &Files, model: AnimatedModel| AnimationPackage::load(files, ProjectType::DS1, &OPTIONS, &model);
    assert!(load(&files, character("c2000", &container)).is_err());

    // Its own binder counts even if it plays the animations of another
    let container = VfsPath::new("/chr/c2041.chrbnd").unwrap();
    let model = AnimatedModel { animation_source: Some("c2000"), ..character("c2041", &container) };
    let mut files = Files::of("ds1");
    assert!(load(&files, model).is_ok_and(|package| package.is_some()));
    files.add("/chr/c2041.anibnd", whole[..100].to_vec());
    assert!(load(&files, model).is_err());
}
