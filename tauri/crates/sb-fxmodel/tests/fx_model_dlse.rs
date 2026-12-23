//! The model over DLSE, against what C# has for the same effects and the same edits
//! (`parity-app/Generators/VisualFxModelDlse.cs`).

#[path = "fx_model_dlse/damaged.rs"]
mod damaged;
#[path = "fx_model_dlse/edit.rs"]
mod edit;
#[path = "fx_model_dlse/exact.rs"]
mod exact;
#[path = "fx_model_dlse/make.rs"]
mod make;
#[path = "fx_model/text.rs"]
mod shared_text;
#[path = "fx_model_dlse/structure.rs"]
mod structure;
#[path = "fx_model/support.rs"]
mod support;
#[path = "fx_model_dlse/text.rs"]
mod text;

use sb_fx::ffxdlse::{Action, FfxDlse, FfxGame, FfxSchema, ParamList, State, StreamFormat};
use sb_fxmodel::fx_model::{usage, DlseEffect, FxEffect};
use sb_io::SoulsFile;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use support::{check, hash, schema_text, Rng};

const GAMES: [FfxGame; 3] = [FfxGame::DES, FfxGame::DS2, FfxGame::DS2S];

fn game(name: &str) -> FfxGame {
    FfxGame::from_name(name).unwrap()
}

fn schema() -> Arc<FfxSchema> {
    static SCHEMA: OnceLock<Arc<FfxSchema>> = OnceLock::new();
    Arc::clone(SCHEMA.get_or_init(|| Arc::new(FfxSchema::parse(&schema_text("ffx_schema.json")).unwrap())))
}

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fx_model_dlse").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The words of each line.
fn rows(name: &str) -> Vec<Vec<String>> {
    fixture(name).lines().map(|line| line.split(' ').map(String::from).collect()).collect()
}

/// A file of sb-fx by folder and name, or a random one by its number.
fn file(name: &str) -> FfxDlse {
    let (folder, name) = name.split_once('-').unwrap();
    if folder == "random" {
        return make::random(name.parse().unwrap());
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-fx/tests/fixtures").join(folder);
    let bytes = std::fs::read(path.join(format!("{name}.bin"))).unwrap_or_else(|e| panic!("{name}: {e}"));
    FfxDlse::from_bytes_with(&bytes, folder == "ffxdlse_lenient").unwrap()
}

fn open(file: FfxDlse, game: FfxGame) -> DlseEffect {
    DlseEffect::new(file, schema(), game)
}

/// As the game it was made for.
fn open_own(file: FfxDlse) -> DlseEffect {
    let game = if file.format == StreamFormat::DES { FfxGame::DES } else { FfxGame::DS2 };
    open(file, game)
}

fn bytes(effect: &FxEffect) -> String {
    hash(&effect.to_bytes().unwrap())
}

#[test]
fn reads_every_file_as_every_game() {
    let rows = rows("files.txt");
    assert!(rows.len() > 400);
    for row in rows {
        let [name, game_name, model, flat, uses] = &row[..] else { panic!("{row:?}") };
        let effect = FxEffect::from(open(file(name), game(game_name)));
        let label = format!("dlse-{name}-{game_name}");
        check(&label, model, &text::effect(&effect));
        check(&format!("{label}-flat"), flat, &text::flat(&effect));
        let types: Vec<i32> = usage::actions(&effect).iter().map(|action| action.type_id).collect();
        let resources: Vec<String> = usage::resources(&effect).into_iter().collect();
        let lines = [&types, &usage::targets(&effect)]
            .map(|ids| shared_text::joined(ids, " "))
            .into_iter()
            .chain([resources.join(" ")]);
        check(&format!("{label}-uses"), uses, &lines.collect::<Vec<_>>());
    }
}

#[test]
fn reads_these_files() {
    for (seed, game) in [(3, FfxGame::DS2S), (4, FfxGame::DES), (6, FfxGame::DES)] {
        let effect = FxEffect::from(open(make::random(seed), game));
        assert_eq!(text::effect(&effect).join("\n") + "\n", fixture(&format!("random_{seed}.model.txt")));
        assert_eq!(text::flat(&effect).join("\n") + "\n", fixture(&format!("random_{seed}.compare.txt")));
    }
}

/// An effect with one state, which has one action.
fn with_action(format: StreamFormat, id: i32, param_list: ParamList) -> FfxDlse {
    let mut file = FfxDlse { format, ..FfxDlse::default() };
    let action = Action { class_version: None, id, param_list };
    file.effect.state_map.states.push(State { actions: vec![action], ..State::default() });
    FfxDlse::from_bytes(&file.to_bytes().unwrap()).unwrap()
}

/// Every action of the schema, with every number of values that it can have.
#[test]
fn edits_every_action_of_the_schema() {
    let rows = rows("typed.txt");
    assert!(rows.len() > 230);
    for row in rows {
        let [game_name, id, count] = &row[..3] else { panic!("{row:?}") };
        let (game, id, count): (_, i32, usize) = (game(game_name), id.parse().unwrap(), count.parse().unwrap());
        let game_number = GAMES.iter().position(|&g| g == game).unwrap() as u64;
        let mut rng = Rng(id as u64 * 1000 + count as u64 * 8 + game_number);
        let format = if game == FfxGame::DES { StreamFormat::DES } else { StreamFormat::DS2 };
        let schema = schema();
        let slots = schema.layout(id, game).unwrap().for_count(count);
        let params = slots.iter().take(count).map(|def| {
            let file_type = def.types[rng.below(def.types.len())];
            make::param(&mut rng, format, file_type, 2)
        });
        let list = ParamList { params: params.collect(), ..ParamList::default() };
        edits_one_action(with_action(format, id, list), game, &mut rng, &row);
    }
}

fn edits_one_action(file: FfxDlse, game: FfxGame, rng: &mut Rng, row: &[String]) {
    let label = format!("dlse-typed-{}-{}-{}", row[0], row[1], row[2]);
    let mut effect = FxEffect::from(open(file, game));
    let first = effect.to_bytes().unwrap();
    let action = effect.states()[0].actions[0];
    assert!(effect.action(action).unwrap().is_typed, "{label}");
    check(&label, &row[3], &text::action(&effect, action));
    assert_eq!(hash(&first), row[4], "{label}");

    let before = effect.snapshot(action).unwrap();
    let count = effect.values(action).unwrap().len();
    for (step, expected) in [("each", &row[5..7]), ("some", &row[7..9])] {
        let values: Vec<usize> = match step {
            "each" => (0..count).collect(),
            _ => (0..if count == 0 { 0 } else { 8 }).map(|_| rng.below(count)).collect(),
        };
        let done: String = values.into_iter().map(|index| edit::value(rng, &mut effect, action, index)).collect();
        let lines: Vec<String> = [done].into_iter().chain(text::action(&effect, action)).collect();
        check(&format!("{label}-{step}"), &expected[0], &lines);
        assert_eq!(bytes(&effect), expected[1], "{label}-{step}");
        effect.restore(&before).unwrap();
        assert_eq!(effect.to_bytes().unwrap(), first, "{label}-{step}");
    }
}

#[test]
fn edits_values_and_exits_of_every_file() {
    let mut letters = String::new();
    for (i, row) in rows("edits.txt").into_iter().enumerate() {
        let [name, model, written, diff] = &row[..] else { panic!("{row:?}") };
        let first = FxEffect::from(open_own(file(name)));
        let mut effect = first.clone();
        let mut rng = Rng(i as u64);
        let whole = text::whole(&effect);
        let actions: Vec<_> = whole.iter().flat_map(|one| text::actions(&effect, one)).collect();
        let states = whole.iter().flat_map(|one| one.states.iter().map(|state| (state, one.states.len())));
        let exits: Vec<_> = states.flat_map(|(s, count)| s.transitions.iter().map(move |t| (t.id, count))).collect();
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
        let label = format!("dlse-edits-{name}");
        let lines: Vec<String> = [done].into_iter().chain(text::effect(&effect)).collect();
        check(&label, model, &lines);
        assert_eq!(&bytes(&effect), written, "{name}");
        check(&format!("{label}-diff"), diff, &text::diff(&first, &effect));
        if name == "random-4" {
            assert_eq!(text::diff(&first, &effect).join("\n") + "\n", fixture("random_4.diff.txt"));
        }

        // All items are still there, with what they had first
        assert_eq!(
            text::whole(&effect).iter().map(|one| one.root).collect::<Vec<_>>(),
            whole.iter().map(|one| one.root).collect::<Vec<_>>()
        );
        undo.iter().rev().for_each(|snapshot| effect.restore(snapshot).unwrap());
        assert_eq!(effect.to_bytes().unwrap(), first.to_bytes().unwrap(), "{name}");
        assert_eq!(text::whole(&effect), whole);
        let calls = |effect: &FxEffect| actions.iter().map(|&id| effect.action(id).unwrap().calls).collect::<Vec<_>>();
        assert_eq!(calls(&effect), calls(&first));
    }
    for letter in "sfratln-xoca".chars() {
        assert!(letters.contains(letter), "{letter}");
    }
}

#[test]
fn compares_different_effects() {
    for row in rows("diffs.txt") {
        let seed: u64 = row[0].parse().unwrap();
        let [a, b] = [seed, seed + 1].map(|seed| FxEffect::from(open_own(make::random(seed))));
        check(&format!("dlse-diff-{seed}"), &row[1], &text::diff(&a, &b));
    }
}

#[test]
fn completes_the_lists_and_changes_ids() {
    let mut wrapped = 0;
    for row in rows("references.txt") {
        let [name, id, signature, added, completed, retargeted, after, renamed, target] = &row[..] else {
            panic!("{row:?}")
        };
        let mut dlse = open_own(file(name));
        assert_eq!(&dlse.signature().replace(' ', "_"), signature);
        assert_eq!(&dlse.complete_lists().to_string(), added, "{name}");
        assert_eq!(dlse.complete_lists(), 0);
        let mut effect = FxEffect::from(dlse.clone());
        assert_eq!(&effect.effect_id().to_string(), id);
        assert_eq!(&bytes(&effect), completed, "{name}");
        let count = dlse.retarget_calls(target.parse().unwrap(), 4321);
        if retargeted == "-" {
            // C# misses the calls that are wrapped
            wrapped += 1;
            continue;
        }
        assert_eq!(&count.to_string(), retargeted, "{name}");
        effect = dlse.into();
        assert_eq!(&bytes(&effect), after, "{name}");
        effect.set_effect_id(-77);
        assert_eq!(effect.effect_id(), -77);
        assert_eq!(&bytes(&effect), renamed, "{name}");
    }
    assert!(wrapped > 0);
    for row in rows("stems.txt") {
        assert_eq!(DlseEffect::file_stem(row[0].parse().unwrap()), row[1]);
    }
}
