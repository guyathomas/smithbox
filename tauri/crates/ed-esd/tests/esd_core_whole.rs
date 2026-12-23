//! All that the crate does with an ESD, one after the other: with small binders, and with installed games.

mod esd_core_common;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use ed_esd::esd_core::bank::{edit, load, open, set_comment, EsdEditor, EsdFile};
use ed_esd::esd_core::catalog::{ArgDef, KindCatalog};
use ed_esd::esd_core::expr::Expr;
use ed_esd::esd_core::structure::Code;
use ed_esd::esd_core::{checks, compare, expr_text, layout, search, structure_edit};
use ed_esd::esd_core::{Editing, EsdModel, ObjectId};
use esd_core_common::{binder_of, World};
use sb_containers::oodle;
use sb_contract::*;
use sb_scripts::Esd;

/// The files of all containers by path and name.
type Files = BTreeMap<(String, String), Arc<EsdModel>>;

/// What was found in all files of a project.
#[derive(Debug, Default)]
struct Counts {
    files: usize,
    machines: usize,
    states: usize,
    rows: usize,
    expressions: usize,
    /// Their text gives other bytes.
    changed_by_text: usize,
    undecoded: usize,
    problems: usize,
    calls: usize,
    unread_containers: usize,
    unread_files: usize,
}

impl Counts {
    fn add(&mut self, name: &str, game: ProjectType, model: &EsdModel, catalog: Option<&KindCatalog>) {
        self.files += 1;
        self.machines += model.machines().len();
        self.problems += checks::check(model, catalog).len();
        self.calls += search::find(model, 0, game, catalog, false).len();
        for (id, machine) in model.machines() {
            self.states += machine.len();
            self.rows += layout::rows(model, machine).len();
            let code = Code::new(model, machine);
            assert!(!code.is_cut(), "{name}: machine {id} is too large to be shown whole");
            assert!(code.rows(model, machine).len() > machine.len(), "{name}: machine {id}");
            for command in model.commands_of(machine) {
                let command = &model[command];
                let def = catalog.and_then(|catalog| catalog.def_of(command));
                for (index, code) in command.args.iter().enumerate() {
                    self.expression(name, code, catalog, def.and_then(|def| def.args.get(index)));
                }
            }
            for condition in model.reference_counts(machine).into_keys() {
                self.expression(name, &model[condition].evaluator, catalog, None);
            }
        }
    }

    fn expression(&mut self, name: &str, code: &[u8], catalog: Option<&KindCatalog>, arg: Option<&ArgDef>) {
        self.expressions += 1;
        let Some(expr) = Expr::decode(code) else {
            self.undecoded += 1;
            return;
        };
        let text = expr_text::format(&expr, catalog, arg);
        let again = expr_text::recompile(code, &text, catalog, arg);
        if again.as_deref() != Ok(code) {
            self.changed_by_text += 1;
            if self.changed_by_text <= 10 {
                println!("{name}: {text}: {code:02x?} becomes {again:02x?}");
            }
        }
    }
}

/// Opens all containers.
fn read_all(world: &World, counts: &mut Counts) -> Files {
    let docs: Vec<_> = world.read(|_, bank| bank.containers().map(|one| (one.doc, one.path.to_string())).collect());
    for (doc, path) in docs {
        if let Err(error) = open(&world.cx(), doc) {
            counts.unread_containers += 1;
            println!("{path}: {error}");
        }
    }
    world.read(|_, bank| {
        let mut files = Files::new();
        for container in bank.containers() {
            for file in bank.files_of(container) {
                match &file.content {
                    Ok(model) => drop(files.insert((container.path.to_string(), file.name.clone()), model.clone())),
                    Err(error) => {
                        counts.unread_files += 1;
                        println!("{} {}: {error}", container.path.as_str(), file.name);
                    }
                }
            }
        }
        files
    })
}

/// Looks at everything, changes one ESD in each container, saves, and reads all again.
fn survives_a_save(world: &World, name: &str, game: ProjectType) -> Counts {
    let mut counts = Counts::default();
    let start = Instant::now();
    load(&world.cx()).unwrap();
    let listed = start.elapsed();
    let start = Instant::now();
    let files = read_all(world, &mut counts);
    let read = start.elapsed();

    let start = Instant::now();
    world.read(|_, bank| {
        for container in bank.containers() {
            let catalog = bank.catalog.as_ref().and_then(|catalog| catalog.of(container.kind));
            for file in bank.files_of(container) {
                if let Some(model) = file.model() {
                    counts.add(&format!("{} {}", container.path.as_str(), file.name), game, model, catalog);
                }
            }
        }
    });
    let looked_at = start.elapsed();

    let first_files: Vec<_> = world.read(|_, bank| {
        let first =
            |container| bank.files_of(container).find(|file| file.model().is_some_and(has_a_state)).map(|file| file.id);
        bank.containers().filter_map(first).collect()
    });
    for file in &first_files {
        let model = world.read(|_, bank| bank.model(*file).unwrap().clone());
        let (machine, states) = model.machines().iter().find(|(_, states)| !states.is_empty()).unwrap();
        let first = *states.keys().next().unwrap();
        let change = |esd: &mut Editing| {
            let refused = |refusal: structure_edit::Refusal| AppError::refused(refusal.key());
            structure_edit::insert_after(esd, *machine, first).map_err(refused)
        };
        let (new, _) = world.edit(|project| edit(project, 0, *file, "ESD_Edit_Name", change)).unwrap().unwrap();
        set_comment(&world.cx(), new.state.uid(), "a comment").unwrap();
    }
    let edited = read_all(world, &mut Counts::default());
    let start = Instant::now();
    let report = EsdEditor.save(&world.cx(), SaveScope::All).unwrap();
    println!(
        "{name}: {counts:?}, listed in {listed:?}, read in {read:?}, looked at in {looked_at:?}, {} saved in {:?}",
        report.saved.len(),
        start.elapsed()
    );
    assert!(report.failed.is_empty(), "{name}: {report:?}");

    load(&world.cx()).unwrap();
    let again = read_all(world, &mut Counts::default());
    assert!(again.keys().eq(edited.keys()), "{name}: files are missing");
    let mut changed = 0;
    for (path, model) in &again {
        assert!(compare::same_file(model, &edited[path]), "{name}: {path:?} isn't as it was saved");
        changed += usize::from(!compare::same_file(model, &files[path]));
    }
    assert_eq!(changed, first_files.len(), "{name}: something else than what was edited is changed");
    let comments = world
        .read(|_, bank| bank.containers().flat_map(|container| bank.files_of(container)).map(commented).sum::<usize>());
    assert_eq!(comments, first_files.len(), "{name}: comments");
    counts
}

fn has_a_state(model: &EsdModel) -> bool {
    model.machines().values().any(|states| !states.is_empty())
}

/// How many states of a file have the comment.
fn commented(file: &EsdFile) -> usize {
    let Some(model) = file.model() else { return 0 };
    let states = model.machines().values().flat_map(|machine| machine.values());
    states.filter(|state| file.comment(state.uid()) == Some("a comment")).count()
}

#[test]
fn small_binders_survive_a_save() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut samples = Vec::new();
    // Those of the first folder have no valid code
    let folders = ["../sb-scripts/tests/fixtures/esd", "tests/fixtures/esd_core/text"];
    for entry in folders.iter().flat_map(|folder| std::fs::read_dir(crates.join(folder)).unwrap()) {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "bin") {
            samples.push(sb_containers::read_file::<Esd>(&std::fs::read(path).unwrap()).unwrap().0);
        }
    }
    let binder = |name: &str| {
        let files = samples.iter().zip(1..).map(|(esd, number)| (format!("{name}{number}"), esd.clone()));
        binder_of(files.collect::<Vec<_>>())
    };
    let files = [
        ("project/script/talk/m30_00_00_00.talkesdbnd.dcx", binder("t30000")),
        ("project/script/talk/m31_00_00_00.talkesdbnd.dcx", binder("t31000")),
    ];
    let world = World::new(ProjectType::DS3, files);
    let counts = survives_a_save(&world, "samples", ProjectType::DS3);
    assert_eq!(counts.files, 2 * samples.len(), "{counts:?}");
    // The rest are functions and numbers that have no text, such as f-5 and NaN
    assert!(counts.expressions - counts.undecoded - counts.changed_by_text > 1000, "{counts:?}");
    assert_eq!(counts.unread_files, 0, "{counts:?}");
}

/// Set `SMITHBOX_GAME_DATA` to a file with lines such as `ER=C:\Games\ELDEN RING\Game` (`game_data.txt`). The games
/// aren't changed: the project is in a folder of its own.
#[test]
#[ignore = "needs installed games"]
fn installed_games_survive_a_save() {
    let list = std::fs::read_to_string(std::env::var("SMITHBOX_GAME_DATA").expect("SMITHBOX_GAME_DATA")).unwrap();
    for line in list.lines() {
        let Some((name, path)) = line.split_once('=').map(|(name, path)| (name.trim(), path.trim().trim_matches('"')))
        else {
            continue;
        };
        let game = (0..100).filter_map(ProjectType::from_number).find(|game| game.folder() == name);
        let (Some(game), true) = (game, Path::new(path).is_dir()) else { continue };
        oodle::set_folder(Some(path.into()));
        let world = World::of_game(game, Path::new(path));
        survives_a_save(&world, name, game);
    }
    oodle::set_folder(None);
}
