//! Loads what the C# program loaded, in the same steps, and compares what is in the pool then. `parity-app/Generators/RendererResources.cs`
//! writes the files and says what is there.

use sb_containers::read_file;
use serde::Deserialize;

use super::*;

#[derive(Deserialize, Debug)]
#[serde(rename_all = "PascalCase")]
struct Case {
    steps: Vec<Step>,
    /// After each step
    states: Option<Vec<Vec<String>>>,
    digests: Option<Vec<String>>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "PascalCase")]
struct Step {
    origin: Origin,
    containers: Vec<String>,
    kinds: Option<Vec<String>>,
    only: Option<Vec<String>>,
    full: bool,
    reload: bool,
    release: Option<Vec<String>>,
}

#[derive(Deserialize, Debug, Clone, Copy)]
enum Origin {
    Vfs,
    External,
    Memory,
}

fn fixture(name: &str) -> Vec<u8> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/resources/");
    std::fs::read(format!("{folder}{name}")).unwrap()
}

fn kind_named(name: &str) -> Kind {
    let kinds = [Kind::Model, Kind::Texture, Kind::Collision, Kind::Navmesh, Kind::HavokNavmesh];
    kinds.into_iter().find(|kind| format!("{kind:?}") == name).unwrap()
}

/// The files of a binder that has all of them
struct Made(Vec<(String, Vec<u8>)>);

impl Made {
    fn bytes(&self, path: &str) -> Vec<u8> {
        self.0.iter().find(|(known, _)| known == path).unwrap().1.clone()
    }
}

impl Project {
    fn outside(&self) -> PathBuf {
        self.folder.0.join("outside")
    }

    fn put_all(&self, files: &Made) {
        for (number, (path, bytes)) in files.0.iter().enumerate() {
            let place = if number % 3 == 0 { "project" } else { "game" };
            for root in [place, "outside"] {
                let file = self.folder.0.join(root).join(path);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, bytes).unwrap();
            }
        }
    }

    fn step(&self, pool: &Pool, step: &Step, files: &Made) {
        if let Some(names) = &step.release {
            release::<Model>(pool, names);
            release::<Collision>(pool, names);
            release::<Navmesh>(pool, names);
            release::<HavokNavmesh>(pool, names);
            release::<TextureResource>(pool, names);
        }
        let kinds = step.kinds.as_ref().map(|names| names.iter().map(|name| kind_named(name).into()));
        let options = LoadOptions {
            kinds: kinds.map(|kinds| kinds.fold(Kinds::NONE, |all, kind: Kinds| all | kind)).unwrap_or_default(),
            only: step.only.as_ref().map(Names::from_iter),
            access: if step.full { AccessLevel::Full } else { AccessLevel::Drawing },
            reload: step.reload,
            ..all()
        };
        let load = match step.origin {
            Origin::Vfs => {
                pool.load_containers(step.containers.iter().map(|path| VfsPath::new(path).unwrap()), &options)
            }
            Origin::External => {
                pool.load_containers(step.containers.iter().map(|path| self.outside().join(path)), &options)
            }
            Origin::Memory => {
                let load = |path: &String| pool.load_data(&format!("memory/{path}"), files.bytes(path), &options);
                Load::all(step.containers.iter().map(load).collect::<Vec<_>>())
            }
        };
        finish(&load);
    }

    /// As the C# writes it
    fn state(&self, pool: &Pool, files: &Made) -> Vec<String> {
        let mut resources = Vec::new();
        let outside = self.outside().display().to_string();
        let short = |path: &str| path.replace(&outside, "outside").replace("outside\\", "outside/");
        describe::<Model>(pool, &mut resources, short, |model| model.0.clone());
        describe::<Navmesh>(pool, &mut resources, short, |mesh| mesh.0.clone());
        describe::<HavokNavmesh>(pool, &mut resources, short, |mesh| mesh.0.clone());
        describe::<TextureResource>(pool, &mut resources, short, |_| String::new());
        describe::<Collision>(pool, &mut resources, short, |collision| match &collision.types {
            Some(types) => format!("{}+{types}", collision.text),
            None => collision.text.clone(),
        });
        resources.sort();
        let mut complete = Vec::new();
        for (path, _) in &files.0 {
            if pool.is_container_loaded(VfsPath::new(path).unwrap()) {
                complete.push(path.clone());
            }
            if pool.is_container_loaded(self.outside().join(path)) {
                complete.push(format!("outside/{path}"));
            }
        }
        complete.sort();
        resources.extend(complete);
        resources
    }
}

fn release<T: Resource>(pool: &Pool, names: &[String]) {
    let is_named = |handle: &Handle<T>| names.iter().any(|name| name == handle.name());
    pool.release_priority(&pool.handles::<T>().into_iter().filter(is_named).collect::<Vec<_>>());
}

fn describe<T: Resource>(
    pool: &Pool,
    lines: &mut Vec<String>,
    short: impl Fn(&str) -> String,
    text: impl Fn(&T) -> String,
) {
    for handle in pool.handles::<T>() {
        let (Some(resource), Some(source)) = (handle.get(), handle.source()) else { continue };
        let access = if handle.access() == Some(AccessLevel::Full) { "full" } else { "drawing" };
        let (order, entry, container) = (source.order, short(&source.entry), short(&source.container.path()));
        let text = text(&resource);
        lines.push(format!("{:?} {}: {order:x} {entry} in {container}, {access}, {text}", T::KIND, handle.name()));
    }
}

/// FNV-1a over the lines
fn digest(lines: &[String]) -> String {
    let bytes = lines.iter().flat_map(|line| line.bytes().chain([b'\n']));
    let hash =
        bytes.fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    format!("{} {hash:016x}", lines.len())
}

fn compare(game: ProjectType, files: Vec<BinderFile>) {
    let Some(project) = open(game) else { return };
    let files = Made(files.into_iter().map(|file| (file.name.unwrap(), file.bytes.to_vec())).collect());
    project.put_all(&files);
    let mut steps = 0;
    for (number, line) in String::from_utf8(fixture("pool.jsonl")).unwrap().lines().enumerate() {
        let case: Case = serde_json::from_str(line).unwrap();
        let pool = project.resources.new_pool("test", false);
        for (at, step) in case.steps.iter().enumerate() {
            project.step(&pool, step, &files);
            let state = project.state(&pool, &files);
            let place = || format!("line {}, step {} of {game:?}: {:#?}", number + 1, at + 1, &case.steps[..=at]);
            if let Some(states) = &case.states {
                assert_eq!(state, states[at], "{}", place());
            }
            if let Some(digests) = &case.digests {
                assert_eq!(digest(&state), digests[at], "{}\n{state:#?}", place());
            }
            steps += 1;
        }
    }
    assert!(steps > 700, "{steps}");
}

#[test]
fn pools_have_what_the_program_has() {
    let (files, _) = read_file::<Bnd4>(&fixture("files.bnd")).unwrap();
    compare(ProjectType::ER, files.files);
}

#[test]
fn pools_have_what_the_program_has_from_older_binders() {
    let (files, _) = read_file::<sb_containers::Bnd3>(&fixture("old_files.bnd")).unwrap();
    compare(ProjectType::DS1, files.files);
}
