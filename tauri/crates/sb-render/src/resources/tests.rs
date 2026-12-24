//! Rules that can't be seen from outside, compared with what the C# program says: `parity-app/Generators/RendererResources.cs`

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_contract::{Descriptor, ProjectType};
use sb_project::project_model::{new_descriptor, ProjectModel};
use sb_project::vfs::{english, VfsPath};
use sb_settings::Settings;
use serde::de::DeserializeOwned;
use serde::Deserialize;

use super::budget::Budget;
use super::classify::{format_of, kind_of, Format};
use super::missing::Plan;
use super::options::memory_profile;
use super::pool_state::{Arrival, Outcome, PoolInner};
use super::progress::estimate;
use super::queue::Queue;
use super::slot::Slot;
use super::{AccessLevel, Container, Kind, Kinds, Load, LoadOptions, MissingTextures, Source};

fn lines<T: DeserializeOwned>(name: &str) -> Vec<T> {
    let path = format!("{}/tests/fixtures/resources/{name}.jsonl", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).unwrap();
    text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Class {
    name: String,
    container: String,
    /// The containers, with `loose:` before them for a file by itself, by a letter for each set of wanted kinds
    kinds: HashMap<String, Vec<String>>,
}

#[test]
fn files_are_what_their_names_say() {
    // In the order of the flags in the C#
    let flags = [Kind::Model, Kind::Texture, Kind::Collision, Kind::Navmesh, Kind::HavokNavmesh];
    let letter = |kind| match kind {
        None => '-',
        Some(Kind::Model) => 'M',
        Some(Kind::Collision) => 'C',
        Some(Kind::Navmesh) => 'N',
        Some(Kind::HavokNavmesh) => 'H',
        Some(Kind::Texture) => 'T',
    };
    let classes = lines::<Class>("classes");
    assert!(classes.len() > 30);
    for class in classes {
        let format = match format_of(&class.name) {
            Format::File => "None",
            Format::Binder => "Binder",
            Format::SplitBinder => "BinderSplit",
            Format::Tpf => "Tpf",
        };
        assert_eq!(format, class.container, "{}", class.name);
        for (letters, containers) in class.kinds {
            for container in containers {
                let path = container.strip_prefix("loose:");
                let kinds = (0..32).map(|set| {
                    let wanted = flags.into_iter().enumerate().filter(|(bit, _)| set & 1 << bit != 0);
                    let wanted = wanted.fold(Kinds::NONE, |all, (_, kind)| all | kind.into());
                    letter(kind_of(&class.name, path.unwrap_or(&container), path.is_some(), wanted))
                });
                assert_eq!(kinds.collect::<String>(), letters, "{} in {container}", class.name);
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Profile {
    profile: i32,
    number: i32,
    budget: u64,
    readers: String,
}

#[test]
fn memory_profiles_are_those_of_the_program() {
    for Profile { profile, number, budget, readers } in lines::<Profile>("profiles") {
        for cores in [1, 2, 5, 16] {
            let expected = match readers.as_str() {
                "half" => (cores / 2).max(2),
                "all" => cores.max(2),
                number => number.parse().unwrap(),
            };
            let (megabytes, readers) = memory_profile(profile, number, number, cores);
            assert_eq!(
                (megabytes << 20, readers),
                (budget, expected),
                "profile {profile} with {number}, {cores} cores"
            );
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Estimate {
    found: usize,
    containers: usize,
    read: usize,
    estimate: usize,
    is_estimate: bool,
}

#[test]
fn unread_containers_count_as_much_as_those_that_were_read() {
    for Estimate { found, containers, read, estimate: expected, is_estimate } in lines::<Estimate>("estimates") {
        assert_eq!(estimate(found, containers, read), expected, "{found} in {read} of {containers}");
        assert_eq!(read < containers, is_estimate);
    }
}

#[test]
fn a_reader_goes_on_without_room_after_a_while_and_at_once_when_it_is_closed() {
    let patience = Duration::from_millis(50);
    let budget = Budget::new(Some(100), patience);
    let first = budget.take(150).unwrap();
    let start = Instant::now();
    let second = budget.take(10).unwrap();
    assert!(start.elapsed() >= patience);
    assert_eq!((budget.memory().now, budget.memory().peak), (160, 160));
    drop((first, second));
    assert_eq!((budget.memory().now, budget.memory().peak), (0, 160));

    let budget = Budget::new(Some(100), Duration::from_secs(60));
    let first = budget.take(100).unwrap();
    let is_waiting = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let waits = || {
            is_waiting.store(true, SeqCst);
            budget.take(1).map(drop)
        };
        // One goes on when there is room, one when there is no limit any more, and one when it is closed
        let ends: [&dyn Fn(); 3] = [&|| budget.set_limit(Some(101)), &|| budget.set_limit(None), &|| budget.close()];
        for (number, end) in ends.into_iter().enumerate() {
            budget.set_limit(Some(100));
            is_waiting.store(false, SeqCst);
            let reader = scope.spawn(waits);
            while !is_waiting.load(SeqCst) {
                std::thread::yield_now();
            }
            std::thread::sleep(Duration::from_millis(20));
            assert!(!reader.is_finished());
            end();
            assert_eq!(reader.join().unwrap().is_some(), number < 2);
        }
    });
    drop(first);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Missing {
    game: ProjectType,
    game_files: Vec<String>,
    project_files: Vec<String>,
    /// Map pieces, objects, characters
    rules: [bool; 3],
    /// The textures that someone has asked for
    names: Vec<String>,
    /// Those that are there, with where they came from
    loaded: HashMap<String, String>,
    searches: Vec<Search>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Search {
    /// Before it, these containers are there in full, and these textures have come
    complete: Vec<String>,
    arrived: Vec<String>,
    found: Found,
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(rename_all = "PascalCase")]
struct Found {
    better: Vec<String>,
    by_rule: Vec<String>,
    containers: Vec<String>,
    count: usize,
}

struct TempFolder(PathBuf);

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Puts a texture into the pool as if it had been loaded
fn arrive(pool: &Arc<PoolInner>, name: &str, container: &str) {
    let container = Container::from(VfsPath::new(container).unwrap());
    let options = LoadOptions { only: Some([name].iter().collect()), ..Default::default() };
    let mut state = pool.state.lock();
    let Some(super::pool_state::Start::New { sequence, job }) = state.start(&container, &options) else {
        panic!("{name} is loading")
    };
    let load = Load::finished();
    state.run(sequence, job, &options, &load);
    let arrival = Arrival {
        kind: Kind::Texture,
        resource: Arc::new(()),
        source: Arc::new(Source::new(name, &container, u64::from(sequence) << 32)),
        access: AccessLevel::Drawing,
        job,
        is_reload: false,
    };
    let number = job;
    assert!(matches!(state.register(pool, arrival, number), Outcome::Taken(..)));
    state.finish(sequence, job, true);
}

/// Puts a container into the pool as if all of it had been loaded
fn complete(pool: &Arc<PoolInner>, path: &str) {
    let container = Container::from(VfsPath::new(path).unwrap());
    let options = LoadOptions::default();
    let mut state = pool.state.lock();
    if let Some(super::pool_state::Start::New { sequence, job }) = state.start(&container, &options) {
        state.run(sequence, job, &options, &Load::finished());
        state.finish(sequence, job, true);
    }
}

fn search(project: &ProjectModel, rules: MissingTextures, pool: &Arc<PoolInner>) -> Found {
    let plan = Plan::new(project, rules, pool.clone());
    let slots = |slots: &Vec<Arc<Slot>>| slots.iter().map(|slot| slot.name.clone()).collect::<Vec<_>>();
    let mut better: Vec<_> = plan.better.iter().flat_map(|(_, replaced)| slots(replaced)).collect();
    let pairs = plan.by_rule.iter().flat_map(|(path, names)| names.iter().map(move |name| (path, name)));
    let mut by_rule: Vec<_> =
        pairs.map(|(path, name)| format!("{}|{name}", path.key().trim_start_matches('/'))).collect();
    better.sort();
    by_rule.sort();
    let effects = plan.better.iter().map(|(path, _)| path);
    let rules = plan.by_rule.iter().map(|(path, _)| path);
    let containers = effects.chain(rules).chain(&plan.by_index).chain(&plan.loose);
    // One can be there for an effect and for a missing texture. The C# only says once that it is loaded.
    let mut known = HashSet::new();
    let containers = containers.map(|path| path.key().trim_start_matches('/').to_owned());
    let containers = containers.filter(|path| known.insert(path.clone())).collect();
    let found = Found { better, by_rule, containers, count: plan.len() };
    plan.has_begun();
    found
}

/// None of the containers brings anything, so each search must go on where the last one ended
#[test]
fn missing_textures_are_looked_for_where_the_program_does() {
    let folder = TempFolder(std::env::temp_dir().join(format!("sb-render-missing-{}", std::process::id())));
    let cases: Vec<_> = lines::<Missing>("missing").into_iter().enumerate().collect();
    std::thread::scope(|scope| {
        for cases in cases.chunks(12) {
            scope.spawn(|| cases.iter().for_each(|(number, case)| search_all(&folder.0, *number, case)));
        }
    });
}

fn search_all(folder: &Path, number: usize, case: &Missing) {
    let root = folder.join(number.to_string());
    for (place, files) in [("project", &case.project_files), ("game", &case.game_files)] {
        std::fs::create_dir_all(root.join(place)).unwrap();
        for file in files {
            assert!(!file.starts_with('/'), "{file} would be outside of the folder");
            let path = root.join(place).join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
    }
    let descriptor = Descriptor {
        project_path: root.join("project").display().to_string(),
        data_path: root.join("game").display().to_string(),
        project_type: case.game,
        ..new_descriptor()
    };
    let (project, _) = ProjectModel::open(&descriptor, &Settings::default(), &english(), |_| Ok(())).unwrap();
    let pool = PoolInner::new("test", false, Arc::new(Queue::default()));
    // As a model does that needs them
    let slots: Vec<_> = case.names.iter().map(|name| pool.slot(Kind::Texture, name)).collect();
    for name in &case.names {
        if let Some(container) = case.loaded.get(name) {
            arrive(&pool, name, container);
        }
    }
    let [map_pieces, objects, characters] = case.rules;
    for (at, Search { complete: loaded, arrived, found }) in case.searches.iter().enumerate() {
        loaded.iter().for_each(|path| complete(&pool, path));
        arrived.iter().for_each(|name| arrive(&pool, name, "chr/c0000.chrbnd"));
        let ours = search(&project, MissingTextures { map_pieces, objects, characters }, &pool);
        assert_eq!(ours, *found, "line {}, search {} in {:?}", number + 1, at + 1, case.game);
    }
    drop(slots);
}
