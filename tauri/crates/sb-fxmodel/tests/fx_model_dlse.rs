//! The model over DLSE, against what C# has for the same effects and the same edits
//! (`parity-app/Generators/VisualFxModelDlse.cs`).

#[path = "fx_model_dlse/damaged.rs"]
mod damaged;
#[path = "fx_model_dlse/exact.rs"]
mod exact;
#[path = "fx_model_dlse/make.rs"]
mod make;
#[path = "fx_model_older/mod.rs"]
mod older;
#[path = "fx_model/text.rs"]
mod shared_text;
#[path = "fx_model_dlse/structure.rs"]
mod structure;
#[path = "fx_model/support.rs"]
mod support;
#[path = "fx_model_dlse/text.rs"]
mod text;

use older::text as texts;
use older::{assert_is_fixture, bytes, edit, fields, game, rows, sb_fx_file, schema};
use sb_fx::ffxdlse::{Action, FfxDlse, FfxGame, ParamList, State, StreamFormat};
use sb_fxmodel::fx_model::{DlseEffect, FxEffect};
use sb_io::SoulsFile;
use support::{check, hash, Rng};

/// Where the fixtures are.
const FOLDER: &str = "fx_model_dlse";

const GAMES: [FfxGame; 3] = [FfxGame::DES, FfxGame::DS2, FfxGame::DS2S];

/// A file of sb-fx by folder and name, or a random one by its number.
fn file(name: &str) -> FfxDlse {
    let (folder, name) = name.split_once('-').unwrap();
    if folder == "random" {
        return make::random(name.parse().unwrap());
    }
    FfxDlse::from_bytes_with(&sb_fx_file(folder, name), folder == "ffxdlse_lenient").unwrap()
}

fn open(file: FfxDlse, game: FfxGame) -> DlseEffect {
    DlseEffect::new(file, schema(), game)
}

/// As the game it was made for.
fn open_own(file: FfxDlse) -> DlseEffect {
    let game = if file.format == StreamFormat::DES { FfxGame::DES } else { FfxGame::DS2 };
    open(file, game)
}

fn dlse(effect: &FxEffect) -> &DlseEffect {
    let FxEffect::Dlse(effect) = effect else { panic!() };
    effect
}

fn dlse_mut(effect: &mut FxEffect) -> &mut DlseEffect {
    let FxEffect::Dlse(effect) = effect else { panic!() };
    effect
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
        check(&format!("{label}-flat"), flat, &texts::flat(&effect));
        check(&format!("{label}-uses"), uses, &texts::uses(&effect));
    }
}

#[test]
fn reads_these_files() {
    for (seed, game) in [(3, FfxGame::DS2S), (4, FfxGame::DES), (6, FfxGame::DES)] {
        let effect = FxEffect::from(open(make::random(seed), game));
        assert_is_fixture(&text::effect(&effect), &format!("random_{seed}.model.txt"));
        assert_is_fixture(&texts::flat(&effect), &format!("random_{seed}.compare.txt"));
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
    check(&label, &row[3], &texts::action(&effect, action));
    assert_eq!(hash(&first), row[4], "{label}");

    let before = effect.snapshot(action).unwrap();
    let count = effect.values(action).unwrap().len();
    for (step, expected) in [("each", [&row[5][..], &row[6]]), ("some", [&row[7], &row[8]])] {
        let values = if step == "each" { (0..count).collect() } else { edit::some_values(rng, count) };
        edit::check_values(rng, &mut effect, action, values, &format!("{label}-{step}"), expected);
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
        let whole = text::whole(&effect);
        let actions = text::all_actions(&effect);
        let (done, undo) = edit::all(&mut Rng(i as u64), &mut effect, &actions, &text::exits(&whole));
        letters += &done;
        let label = format!("dlse-edits-{name}");
        let lines: Vec<String> = [done].into_iter().chain(text::effect(&effect)).collect();
        check(&label, model, &lines);
        assert_eq!(&bytes(&effect), written, "{name}");
        check(&format!("{label}-diff"), diff, &texts::diff(&first, &effect));
        if name == "random-4" {
            assert_is_fixture(&texts::diff(&first, &effect), "random_4.diff.txt");
        }

        // All items are still there, with what they had first
        assert_eq!(text::all_actions(&effect), actions);
        undo.iter().rev().for_each(|snapshot| effect.restore(snapshot).unwrap());
        assert_eq!(effect.to_bytes().unwrap(), first.to_bytes().unwrap(), "{name}");
        assert_eq!(text::whole(&effect), whole);
        assert!(actions.into_iter().all(|id| effect.action(id) == first.action(id)));
    }
    edit::assert_has_all_kinds(&letters);
}

#[test]
fn compares_different_effects() {
    for row in rows("diffs.txt") {
        let seed: u64 = row[0].parse().unwrap();
        let [a, b] = [seed, seed + 1].map(|seed| FxEffect::from(open_own(make::random(seed))));
        check(&format!("dlse-diff-{seed}"), &row[1], &texts::diff(&a, &b));
    }
}

/// Everything that is changed in a file shows in the comparison, but for the ids and versions, and for the numbers of states
/// that end the effect like -1.
#[test]
fn compares_every_field() {
    let names = ["ffxdlse-ds2_all_types", "ffxdlse-des_random3"].into_iter().map(String::from);
    let mut total = 0;
    for name in names.chain([3, 4, 5, 6, 7, 12, 13].map(|seed| format!("random-{seed}"))) {
        let (count, unseen) = fields::unseen(&file(&name), |file| open_own(file).into());
        total += count;
        let is_known = |place: &String| {
            ["effect/id", "/class_version", "/triggers/state_index"].iter().any(|end| place.ends_with(end))
        };
        assert!(unseen.iter().all(is_known), "{name}: {unseen:?}");
    }
    assert!(total > 800, "{total}");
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
