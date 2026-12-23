//! The model over FXR1, against what C# has for the same effects and the same edits
//! (`parity-app/Generators/VisualFxModelFxr1.cs`).

#[path = "fx_model_fxr1/build.rs"]
mod build;
#[path = "fx_model_fxr1/damaged.rs"]
mod damaged;
#[path = "fx_model_fxr1/edit.rs"]
mod edit;
#[path = "fx_model_fxr1/exact.rs"]
mod exact;
#[path = "fx_model/text.rs"]
mod shared_text;
#[path = "fx_model_fxr1/structure.rs"]
mod structure;
#[path = "fx_model/support.rs"]
mod support;
#[path = "fx_model_fxr1/text.rs"]
mod text;
#[path = "fx_model_fxr1/unusual.rs"]
mod unusual;

use sb_fx::ffxdlse::{FfxGame, FfxSchema};
use sb_fx::fxr1::Fxr1;
use sb_fxmodel::fx_model::{usage, FxActionRole, FxContent, FxEffect, Fxr1Effect, ItemId};
use sb_io::SoulsFile;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use support::{check, hash, schema_text, Rng};

const GAMES: [FfxGame; 3] = [FfxGame::DS1, FfxGame::DS1R, FfxGame::BB];

fn game(name: &str) -> FfxGame {
    FfxGame::from_name(name).unwrap()
}

fn schema() -> Arc<FfxSchema> {
    static SCHEMA: OnceLock<Arc<FfxSchema>> = OnceLock::new();
    Arc::clone(SCHEMA.get_or_init(|| Arc::new(FfxSchema::parse(&schema_text("ffx_schema.json")).unwrap())))
}

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fx_model_fxr1")
}

fn fixture(name: &str) -> String {
    let path = folder().join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn stored(name: &str) -> Fxr1 {
    let bytes = std::fs::read(folder().join(format!("{name}.bin"))).unwrap_or_else(|e| panic!("{name}: {e}"));
    let file = Fxr1::from_bytes(&bytes).unwrap();
    assert_eq!(file.to_bytes().unwrap(), bytes, "{name}");
    file
}

/// The words of each line.
fn rows(name: &str) -> Vec<Vec<String>> {
    fixture(name).lines().map(|line| line.split(' ').map(String::from).collect()).collect()
}

/// A file of sb-fx, or a random one, by its name in the fixtures. Without the empty nodes of its lists, which C# can't
/// show.
fn file(name: &str) -> Fxr1 {
    let mut file = match name.split_once('-').unwrap() {
        ("random", seed) => stored(&format!("random_{seed}")),
        (_, name) => {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-fx/tests/fixtures/fxr1");
            let bytes = std::fs::read(path.join(format!("{name}.bin"))).unwrap_or_else(|e| panic!("{name}: {e}"));
            Fxr1::from_bytes(&bytes).unwrap()
        }
    };
    file.containers.iter_mut().for_each(|(_, container)| container.nodes.retain(Option::is_some));
    file
}

fn random(seed: usize) -> Fxr1 {
    file(&format!("random-{seed}"))
}

fn open(file: Fxr1, game: FfxGame) -> Fxr1Effect {
    Fxr1Effect::new(file, schema(), game)
}

/// As the game it was made for.
fn open_own(file: Fxr1) -> Fxr1Effect {
    let game = match (file.version, file.wide) {
        (2, _) => FfxGame::BB,
        (_, true) => FfxGame::DS1R,
        (_, false) => FfxGame::DS1,
    };
    open(file, game)
}

fn bytes(effect: &FxEffect) -> String {
    hash(&effect.to_bytes().unwrap())
}

#[test]
fn reads_every_file_as_every_game() {
    let rows = rows("files.txt");
    assert!(rows.len() > 250);
    for row in rows {
        let [name, game_name, model, flat, uses] = &row[..] else { panic!("{row:?}") };
        let effect = FxEffect::from(open(file(name), game(game_name)));
        let label = format!("fxr1-{name}-{game_name}");
        check(&label, model, &text::effect(&effect));
        // What C# can't do right with a file isn't compared
        let has_wrapped_call = text::has_wrapped_call(&effect);
        assert_eq!(flat == "-", has_wrapped_call || text::has_twin(&effect), "{name}");
        if flat != "-" {
            check(&format!("{label}-flat"), flat, &text::flat(&effect));
        }
        assert_eq!(uses == "-", has_wrapped_call, "{name}");
        if uses != "-" {
            let types: Vec<i32> = usage::actions(&effect).iter().map(|action| action.type_id).collect();
            let resources: Vec<String> = usage::resources(&effect).into_iter().collect();
            let lines = [shared_text::joined(&types, " "), shared_text::joined(&usage::targets(&effect), " ")];
            check(&format!("{label}-uses"), uses, &lines.into_iter().chain([resources.join(" ")]).collect::<Vec<_>>());
        }
    }
}

#[test]
fn reads_these_files() {
    for seed in [3, 4, 5] {
        let effect = FxEffect::from(open_own(random(seed)));
        assert_eq!(text::effect(&effect).join("\n") + "\n", fixture(&format!("random_{seed}.model.txt")));
        assert_eq!(text::flat(&effect).join("\n") + "\n", fixture(&format!("random_{seed}.compare.txt")));
    }
    // Every type of node
    let effect = FxEffect::from(open_own(file("fxr1-bb_nodes")));
    let action = effect.states()[0].actions[0];
    assert_eq!(text::action(&effect, action).join("\n") + "\n", fixture("nodes_BB.txt"));
}

/// Each field has its own number, so this also shows that each is under its own name.
#[test]
fn values_of_records_have_their_names() {
    for game in ["DS1", "DS1R"] {
        let effect = FxEffect::from(open_own(stored(&format!("names_{game}"))));
        let mut lines = Vec::new();
        for id in effect.states()[0].actions.iter().flat_map(|&id| effect.action(id).unwrap().calls) {
            let record = effect.action(id).unwrap();
            let role = if record.role == FxActionRole::ActionData { "ActionData" } else { "Modifier" };
            let values = effect.values(id).unwrap().into_iter().map(|value| {
                let FxContent::Numbers(numbers) = value.content else { panic!("{}", value.name) };
                format!("{}={}", value.name, numbers[0])
            });
            let [name, slot] = [&record.name, &record.slot].map(|text| text.as_deref().unwrap_or("-"));
            let values: Vec<String> = values.collect();
            lines.push(format!("{role} {} {name} {slot}: {}", record.type_id, values.join(", ")));
        }
        assert_eq!(lines.join("\n") + "\n", fixture(&format!("names_{game}.txt")));
    }
}

#[test]
fn edits_every_action_and_record() {
    let mut count = 0;
    for name in ["typed_DS1", "typed_DS1R", "typed_BB", "records_DS1", "records_DS1R"] {
        let game_name = name.split_once('_').unwrap().1;
        // Its number in C#
        let game_number = [("DS1", 3), ("DS1R", 4), ("BB", 5)].into_iter().find(|(name, _)| *name == game_name);
        let mut effect = FxEffect::from(open(stored(name), game(game_name)));
        let first = build::fxr1(&effect).file().clone();
        let actions = text::actions(&effect);
        let rows = rows(&format!("{name}.txt"));
        assert_eq!(rows.len(), actions.len());
        count += rows.len();
        for (number, (row, action)) in rows.iter().zip(actions).enumerate() {
            assert_eq!(row[0], number.to_string());
            let mut rng = Rng(number as u64 * 8 + game_number.unwrap().1);
            edits_one_action(&mut effect, action, &mut rng, &format!("fxr1-{name}-{number}"), &row[1..]);
            assert_eq!(build::fxr1(&effect).file(), &first, "{name} {number}");
        }
    }
    assert!(count > 400, "{count}");
}

fn edits_one_action(effect: &mut FxEffect, action: ItemId, rng: &mut Rng, label: &str, expected: &[String]) {
    check(label, &expected[0], &text::action(effect, action));
    let before = effect.snapshot(action).unwrap();
    let count = effect.values(action).unwrap().len();
    // The generator chooses all of them before the first change
    let some: Vec<usize> = (0..if count == 0 { 0 } else { 8 }).map(|_| rng.below(count)).collect();
    for (step, values, expected) in [("each", (0..count).collect(), &expected[1..3]), ("some", some, &expected[3..5])] {
        let done: String = values.into_iter().map(|index| edit::value(rng, effect, action, index)).collect();
        let lines: Vec<String> = [done].into_iter().chain(text::action(effect, action)).collect();
        check(&format!("{label}-{step}"), &expected[0], &lines);
        assert_eq!(bytes(effect), expected[1], "{label}-{step}");
        effect.restore(&before).unwrap();
    }
}

#[test]
fn edits_values_and_exits_of_every_file() {
    let mut letters = String::new();
    for (seed, row) in rows("edits.txt").into_iter().enumerate() {
        let [name, model, written, diff] = &row[..] else { panic!("{row:?}") };
        assert_eq!(*name, seed.to_string());
        let first = FxEffect::from(open_own(random(seed)));
        let mut effect = first.clone();
        let mut rng = Rng(seed as u64);
        let actions = text::actions(&effect);
        let exits = text::exits(&effect);
        let mut done = String::new();
        let mut undo = Vec::new();
        for _ in 0..24 {
            let action = actions[rng.below(actions.len())];
            let count = effect.values(action).unwrap().len();
            if count > 0 {
                undo.push(effect.snapshot(action).unwrap());
                let index = rng.below(count);
                done.push(edit::value(&mut rng, &mut effect, action, index));
            }
            if !exits.is_empty() {
                let (exit, state_count) = exits[rng.below(exits.len())];
                undo.push(effect.snapshot(exit).unwrap());
                done.push(edit::exit(&mut rng, &mut effect, exit, state_count));
            }
        }
        letters += &done;
        let label = format!("fxr1-edits-{seed}");
        let lines: Vec<String> = [done].into_iter().chain(text::effect(&effect)).collect();
        check(&label, model, &lines);
        assert_eq!(&bytes(&effect), written, "{name}");
        if diff != "-" {
            check(&format!("{label}-diff"), diff, &text::diff(&first, &effect));
        }
        if seed == 4 {
            assert_eq!(text::diff(&first, &effect).join("\n") + "\n", fixture("random_4.diff.txt"));
        }

        // All items are still there, with what they had first
        assert_eq!((text::actions(&effect), text::exits(&effect)), (actions.clone(), exits));
        undo.iter().rev().for_each(|snapshot| effect.restore(snapshot).unwrap());
        assert_eq!(effect.to_bytes().unwrap(), first.to_bytes().unwrap(), "{name}");
        assert_eq!(text::nodes(&effect), text::nodes(&first));
        for id in actions {
            assert_eq!(effect.action(id), first.action(id));
        }
    }
    for letter in "sfratln-xoca".chars() {
        assert!(letters.contains(letter), "{letter}");
    }
}

#[test]
fn compares_different_effects() {
    for row in rows("diffs.txt") {
        let seed: usize = row[0].parse().unwrap();
        let [a, b] = [seed, seed + 1].map(|seed| FxEffect::from(open_own(random(seed))));
        check(&format!("fxr1-diff-{seed}"), &row[1], &text::diff(&a, &b));
    }
}

#[test]
fn finds_and_changes_ids() {
    for row in rows("references.txt") {
        let [name, id, signature, target, retargeted, after, renamed] = &row[..] else { panic!("{row:?}") };
        let mut fxr1 = open_own(file(name));
        assert_eq!(&fxr1.signature().replace(' ', "_"), signature);
        let count = fxr1.retarget_calls(target.parse().unwrap(), 4321);
        assert_eq!(&count.to_string(), retargeted, "{name}");
        let mut effect = FxEffect::from(fxr1);
        assert_eq!(&effect.effect_id().to_string(), id);
        assert_eq!(&bytes(&effect), after, "{name}");
        effect.set_effect_id(-77);
        assert_eq!(effect.effect_id(), if effect.root().is_none() { -1 } else { -77 });
        assert_eq!(&bytes(&effect), renamed, "{name}");
    }
    for row in rows("stems.txt") {
        let id = row[0].parse().unwrap();
        assert_eq!(GAMES.map(|game| Fxr1Effect::file_stem(game, id)), [&row[1], &row[1], &row[2]].map(String::as_str));
    }
}
