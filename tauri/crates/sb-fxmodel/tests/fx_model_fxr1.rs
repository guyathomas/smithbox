//! The model over FXR1, against what C# has for the same effects and the same edits
//! (`parity-app/Generators/VisualFxModelFxr1.cs`).

#[path = "fx_model_fxr1/build.rs"]
mod build;
#[path = "fx_model_fxr1/damaged.rs"]
mod damaged;
#[path = "fx_model_fxr1/exact.rs"]
mod exact;
#[path = "fx_model_older/mod.rs"]
mod older;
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

use older::text as texts;
use older::{assert_is_fixture, bytes, edit, fields, fixture_bytes, game, rows, sb_fx_file, schema};
use sb_fx::ffxdlse::FfxGame;
use sb_fx::fxr1::{Fxr1, NodeId};
use sb_fxmodel::fx_model::{FxActionRole, FxContent, FxEffect, Fxr1Effect, ItemId};
use sb_io::SoulsFile;
use std::collections::{BTreeSet, HashMap};
use support::{check, Rng};

/// Where the fixtures are.
const FOLDER: &str = "fx_model_fxr1";

const GAMES: [FfxGame; 3] = [FfxGame::DS1, FfxGame::DS1R, FfxGame::BB];

fn stored(name: &str) -> Fxr1 {
    let bytes = fixture_bytes(&format!("{name}.bin"));
    let file = Fxr1::from_bytes(&bytes).unwrap();
    assert_eq!(file.to_bytes().unwrap(), bytes, "{name}");
    file
}

/// A file of sb-fx, or a random one, by its name in the fixtures. Without the empty nodes of its lists, which C# can't
/// show.
fn file(name: &str) -> Fxr1 {
    let mut file = match name.split_once('-').unwrap() {
        (kind @ ("random" | "records"), name) => stored(&format!("{kind}_{name}")),
        (_, name) => Fxr1::from_bytes(&sb_fx_file("fxr1", name)).unwrap(),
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
            check(&format!("{label}-flat"), flat, &texts::flat(&effect));
        }
        assert_eq!(uses == "-", has_wrapped_call, "{name}");
        if uses != "-" {
            check(&format!("{label}-uses"), uses, &texts::uses(&effect));
        }
    }
}

#[test]
fn reads_these_files() {
    for seed in [3, 4, 5] {
        let effect = FxEffect::from(open_own(random(seed)));
        assert_is_fixture(&text::effect(&effect), &format!("random_{seed}.model.txt"));
        assert_is_fixture(&texts::flat(&effect), &format!("random_{seed}.compare.txt"));
    }
    // Every type of node
    let effect = FxEffect::from(open_own(file("fxr1-bb_nodes")));
    let action = effect.states()[0].actions[0];
    assert_is_fixture(&texts::action(&effect, action), "nodes_BB.txt");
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
        assert_is_fixture(&lines, &format!("names_{game}.txt"));
    }
}

/// An effect with every action of the schema, with every number of values that it can have. The values are stored as those
/// of one action, in the order in which they are first used.
fn typed(game: FfxGame, game_number: u64) -> Fxr1 {
    let schema = schema();
    let mut file = stored(&format!("values_{game:?}"));
    let state = build::first_state(&file);
    let [only] = std::mem::take(&mut file.states.get_mut(state).unwrap().actions)[..] else { panic!() };
    let list = file.actions.get(only).unwrap().container;
    let mut values = file.containers.get(list).unwrap().nodes.clone().into_iter().flatten();

    let mut rng = Rng(game_number);
    let mut pools: HashMap<i32, Vec<NodeId>> = HashMap::new();
    let ids: BTreeSet<i32> = schema.actions.keys().copied().collect();
    let layouts = ids.into_iter().filter_map(|id| Some((id, schema.layout(id, game)?)));
    for (id, count, layout) in
        layouts.flat_map(|(id, layout)| layout.param_counts.iter().map(move |&count| (id, count as usize, layout)))
    {
        let mut nodes = Vec::new();
        for def in layout.for_count(count).iter().take(count) {
            let pool = pools.entry(def.types[rng.below(def.types.len())]).or_default();
            let is_new = rng.below(50) == 0;
            let known = pool.iter().copied().find(|node| !is_new && !nodes.contains(node));
            nodes.push(known.unwrap_or_else(|| {
                let new = values.next().unwrap();
                pool.insert(0, new);
                new
            }));
        }
        let container = build::container(&mut file, &nodes);
        let action = build::add_action(&mut file, state, container);
        file.actions.get_mut(action).unwrap().action_type = id;
    }
    assert!(values.next().is_none());
    Fxr1::from_bytes(&file.to_bytes().unwrap()).unwrap()
}

#[test]
fn edits_every_action_and_record() {
    let mut count = 0;
    // With the numbers of the games in C#
    for (game_number, game) in (3..).zip(GAMES) {
        let typed = [("typed", typed(game, game_number))];
        let records = (game != FfxGame::BB).then(|| ("records", stored(&format!("records_{game:?}"))));
        for (kind, file) in typed.into_iter().chain(records) {
            let name = format!("{kind}_{game:?}");
            let rows = rows(&format!("{name}.txt"));
            let mut effect = FxEffect::from(open(file, game));
            assert_eq!(bytes(&effect), rows[0][0], "{name}");
            let first = build::fxr1(&effect).file().clone();
            let actions = text::actions(&effect);
            assert_eq!(rows.len() - 1, actions.len());
            count += actions.len();
            for (number, (row, action)) in rows[1..].iter().zip(actions).enumerate() {
                assert_eq!(row[0], number.to_string());
                let mut rng = Rng(number as u64 * 8 + game_number);
                edits_one_action(&mut effect, action, &mut rng, &format!("fxr1-{name}-{number}"), &row[1..]);
                assert_eq!(build::fxr1(&effect).file(), &first, "{name} {number}");
            }
        }
    }
    assert!(count > 400, "{count}");
}

fn edits_one_action(effect: &mut FxEffect, action: ItemId, rng: &mut Rng, label: &str, expected: &[String]) {
    check(label, &expected[0], &texts::action(effect, action));
    let before = effect.snapshot(action).unwrap();
    let count = effect.values(action).unwrap().len();
    // The generator chooses all of them before the first change
    let some = edit::some_values(rng, count);
    let steps = [
        ("each", (0..count).collect(), [&expected[1][..], &expected[2]]),
        ("some", some, [&expected[3], &expected[4]]),
    ];
    for (step, values, expected) in steps {
        edit::check_values(rng, effect, action, values, &format!("{label}-{step}"), expected);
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
        let (actions, exits) = (text::actions(&effect), text::exits(&effect));
        let (done, undo) = edit::all(&mut Rng(seed as u64), &mut effect, &actions, &exits);
        letters += &done;
        let label = format!("fxr1-edits-{seed}");
        let lines: Vec<String> = [done].into_iter().chain(text::effect(&effect)).collect();
        check(&label, model, &lines);
        assert_eq!(&bytes(&effect), written, "{name}");
        if diff != "-" {
            check(&format!("{label}-diff"), diff, &texts::diff(&first, &effect));
        }
        if seed == 4 {
            assert_is_fixture(&texts::diff(&first, &effect), "random_4.diff.txt");
        }

        // All items are still there, with what they had first
        assert_eq!((text::actions(&effect), text::exits(&effect)), (actions.clone(), exits));
        undo.iter().rev().for_each(|snapshot| effect.restore(snapshot).unwrap());
        assert_eq!(effect.to_bytes().unwrap(), first.to_bytes().unwrap(), "{name}");
        assert_eq!(text::nodes(&effect), text::nodes(&first));
        assert!(actions.into_iter().all(|id| effect.action(id) == first.action(id)));
    }
    edit::assert_has_all_kinds(&letters);
}

#[test]
fn compares_different_effects() {
    for row in rows("diffs.txt") {
        let seed: usize = row[0].parse().unwrap();
        let [a, b] = [seed, seed + 1].map(|seed| FxEffect::from(open_own(random(seed))));
        check(&format!("fxr1-diff-{seed}"), &row[1], &texts::diff(&a, &b));
    }
}

/// Everything that is changed in a file shows in the comparison, but for these.
fn assert_compares_every_field(names: &[&str], exceptions: &[&str]) {
    let mut unseen = BTreeSet::new();
    for name in names {
        let (count, places) = fields::unseen(&file(name), |file| open_own(file).into());
        assert!(count > 50, "{name} {count}");
        unseen.extend(places);
    }
    assert_eq!(unseen, exceptions.iter().map(|place| place.to_string()).collect());
}

#[test]
fn compares_every_field_of_nodes() {
    let names = ["fxr1-bb_nodes", "fxr1-ds1_graph1", "random-3", "random-4", "random-5", "random-30"];
    let exceptions = [
        "/big_endian",
        "/containers/v2_packed_read",
        "/nodes/EffectCreateNode133/effect_id",
        "/nodes/EffectCreateNode134/effect_id",
        "/wide",
    ];
    assert_compares_every_field(&names, &exceptions);
}

#[test]
fn compares_every_field_of_records() {
    let exceptions = ["/big_endian", "/nodes/EffectCreateNode133/effect_id"];
    assert_compares_every_field(&["records-DS1", "records-DS1R"], &exceptions);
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
