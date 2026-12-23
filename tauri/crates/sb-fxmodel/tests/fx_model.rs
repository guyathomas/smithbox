//! The model over FXR3, against what C# has for the same effects and the same edits (`parity-app/Generators/VisualFxModel.cs`).

#[path = "fx_model/curves.rs"]
mod curves;
#[path = "fx_model/damaged.rs"]
mod damaged;
#[path = "fx_model/differences.rs"]
mod differences;
#[path = "fx_model/sharing.rs"]
mod sharing;
#[path = "fx_model/states.rs"]
mod states;
#[path = "fx_model/structure.rs"]
mod structure;
#[path = "fx_model/support.rs"]
mod support;
#[path = "fx_model/text.rs"]
mod text;
#[path = "fx_model/undo.rs"]
mod undo;
#[path = "fx_model/values.rs"]
mod values;

use sb_fx::fxr3::{
    Fxr, FxrAction, FxrConfig, FxrCurve, FxrGame, FxrNode, FxrProperty, FxrPropertyFunction as Function,
};
use sb_fxmodel::fx_model::{self, usage, FxEffect, FxNodeKind, FxrEffect, ItemId};
use sb_io::SoulsFile;
use std::path::Path;
use support::{check, edit, fixture, fxr_schema, hash, random_curve, rows, value_type, Rng};

const GAMES: [FxrGame; 5] = [FxrGame::Ds3, FxrGame::Sdt, FxrGame::Er, FxrGame::Ac6, FxrGame::Nr];

fn game(name: &str) -> FxrGame {
    GAMES.into_iter().find(|game| game.name() == name).unwrap()
}

/// The game a file was made for, or ER.
fn game_of(file: &str) -> FxrGame {
    GAMES.into_iter().find(|game| file.split('_').any(|part| part == game.name())).unwrap_or(FxrGame::Er)
}

/// A file of sb-fx.
fn file(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-fx/tests/fixtures/fxr3").join(format!("{name}.fxr"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn open(name: &str, game: FxrGame) -> FxrEffect {
    FxrEffect::from_bytes(&file(name), fxr_schema(), game).unwrap()
}

/// The ids of all actions, in the order of [`Fxr::all_actions`].
fn action_ids(effect: &FxrEffect) -> Vec<ItemId> {
    let mut ids = Vec::new();
    let mut stack = vec![effect.node_ids()];
    while let Some(node) = stack.pop() {
        ids.extend(node.actions.iter().chain(node.configs.iter().flat_map(|config| &config.actions)));
        stack.extend(node.children.iter().rev());
    }
    ids
}

#[test]
fn reads_every_file_as_every_game() {
    let rows = rows("effects.txt");
    assert!(rows.len() > 300);
    for row in rows {
        let [name, game_name, model, flat, uses] = &row[..] else { panic!("{row:?}") };
        let effect = FxEffect::from(open(name, game(game_name)));
        let label = format!("effects-{name}-{game_name}");
        check(&label, model, &text::effect(&effect));
        check(&format!("{label}-flat"), flat, &text::flat(&effect));
        let types: Vec<i32> = usage::actions(&effect).iter().map(|action| action.type_id).collect();
        let resources: Vec<String> = usage::resources(&effect).into_iter().collect();
        let targets = text::joined(&usage::targets(&effect), " ");
        check(&format!("{label}-uses"), uses, &[text::joined(&types, " "), targets, resources.join(" ")]);
    }
}

#[test]
fn reads_these_files() {
    for name in ["small_DS3", "small_NR", "operands_3FFF"] {
        let effect = FxEffect::from(open(name, if name.starts_with("small") { game_of(name) } else { FxrGame::Er }));
        assert_eq!(text::effect(&effect).join("\n") + "\n", fixture(&format!("{name}.model.txt")));
        assert_eq!(text::flat(&effect).join("\n") + "\n", fixture(&format!("{name}.compare.txt")));
    }
}

/// An effect with one action, and the action's id.
fn one(game: FxrGame, action: FxrAction) -> (FxEffect, ItemId) {
    let mut fxr = Fxr::new(game, 1);
    fxr.root.configs.push(FxrConfig { actions: vec![action], ..FxrConfig::default() });
    let effect = FxrEffect::new(fxr, fxr_schema(), game);
    let id = effect.node_ids().configs[0].actions[0];
    (effect.into(), id)
}

/// Makes the changes of an action that the generator does, and compares the results.
fn check_edits(effect: &mut FxEffect, action: ItemId, game: FxrGame, rng: &mut Rng, label: &str, expected: &[String]) {
    let [first_text, expected @ ..] = expected else { panic!("{label} has no results") };
    check(label, first_text, &text::action(effect, action));
    let first = effect.to_bytes().unwrap();
    let count = support::count(effect, action);
    let mut each: Vec<usize> = (0..count).collect();
    if rng.below(2) != 0 {
        each.reverse();
    }
    for (step, results) in ["each", "some"].iter().zip(expected.chunks(2)) {
        let values = if *step == "each" {
            each.clone()
        } else {
            (0..if count == 0 { 0 } else { 8 }).map(|_| rng.below(count)).collect()
        };
        let label = format!("{label}-{step}");
        let before = effect.snapshot(action).unwrap();
        let done: String = values.into_iter().map(|index| edit(rng, effect, action, index, game)).collect();
        let mut lines = vec![done];
        lines.extend(text::action(effect, action));
        check(&label, &results[0], &lines);
        let changed = effect.to_bytes().unwrap();
        assert_eq!(hash(&changed), results[1], "{label}");
        // It can be read again as what it was
        assert_eq!(Fxr::from_bytes(&changed).unwrap().to_bytes().unwrap(), changed, "{label}");

        effect.restore(&before).unwrap();
        assert_eq!(effect.to_bytes().unwrap(), first, "{label}");
        check(&label, first_text, &text::action(effect, action));
    }
}

#[test]
fn changes_every_value_of_every_action() {
    let rows = rows("typed.txt");
    assert!(rows.len() > 300);
    for row in rows {
        let game = game(&row[0]);
        let r#type: i16 = row[1].parse().unwrap();
        let mut rng = Rng(r#type as u64 * 8 + game as u64);
        let (mut effect, action) = one(game, FxrAction { r#type, ..FxrAction::default() });
        assert!(effect.action(action).unwrap().is_typed);
        check_edits(&mut effect, action, game, &mut rng, &format!("typed-{}-{}", row[0], row[1]), &row[2..]);
    }
}

fn raw_action(rng: &mut Rng, game: FxrGame, r#type: i16) -> FxrAction {
    let mut action = FxrAction { r#type, ..FxrAction::default() };
    let words = if r#type == 600 { 200 } else { 6 };
    for _ in 0..rng.below(3) + words {
        let word = if rng.below(2) == 0 { rng.next() as u32 } else { rng.below(100) as u32 };
        action.fields1.push(word);
    }
    action.fields2.extend((0..rng.below(4)).map(|_| rng.below(1000) as u32));
    for i in 0..6 {
        let functions = fx_model::curves::functions(game);
        let mut property = FxrProperty::default();
        let function = functions[rng.below(functions.len())];
        let value_type = value_type(rng.below(4));
        random_curve(rng, function, value_type).encode_into(&mut property, true).unwrap();
        property.type_enum_b = if rng.below(2) == 0 { property.pack_type_enum_b() } else { 0 };
        if i < 4 { &mut action.properties1 } else { &mut action.properties2 }.push(property);
    }
    action.properties2.push(FxrProperty {
        function: Function::Linear,
        value_type: value_type(2),
        fields: vec![5, 1],
        ..FxrProperty::default()
    });
    action.section10s = (0..=rng.below(3) as i32).rev().map(|count| (0..count).collect()).collect();
    action
}

#[test]
fn changes_actions_without_a_layout() {
    for row in rows("raw.txt") {
        let game = game(&row[0]);
        let seed: u64 = row[1].parse().unwrap();
        let mut rng = Rng(1000 + seed * 8 + game as u64);
        let action = raw_action(&mut rng, game, if seed.is_multiple_of(2) { 9999 } else { 600 });
        let (mut effect, action) = one(game, action);
        assert!(!effect.action(action).unwrap().is_typed);
        check_edits(&mut effect, action, game, &mut rng, &format!("raw-{}-{seed}", row[0]), &row[2..]);
    }
}

#[test]
fn changes_values_in_files() {
    for row in rows("files.txt") {
        let [name, seed, model, bytes] = &row[..] else { panic!("{row:?}") };
        let game = game_of(name);
        let effect = open(name, game);
        let actions = action_ids(&effect);
        let mut effect = FxEffect::from(effect);
        let first = effect.to_bytes().unwrap();
        let mut rng = Rng(seed.parse().unwrap());
        let mut done = String::new();
        let mut undos = Vec::new();
        for _ in 0..12 {
            let action = actions[rng.below(actions.len())];
            let count = support::count(&effect, action);
            if count > 0 {
                let index = rng.below(count);
                undos.push(effect.snapshot(action).unwrap());
                done.push(edit(&mut rng, &mut effect, action, index, game));
            }
        }
        let lists = effect.clone();
        effect.update_lists();
        let label = format!("file-{name}-{seed}");
        let mut lines = vec![done];
        lines.extend(text::effect(&effect));
        check(&label, model, &lines);
        assert_eq!(hash(&effect.to_bytes().unwrap()), *bytes, "{label}");

        effect = lists;
        undos.iter().rev().for_each(|undo| effect.restore(undo).unwrap());
        assert_eq!(effect.to_bytes().unwrap(), first, "{label}");
    }
}

#[test]
fn finds_the_same_differences() {
    for row in rows("diff.txt") {
        let game = game(&row[0]);
        let name = &row[0];
        let a = FxEffect::from(open(&format!("rich_{name}"), game));
        let b = open(&format!("rich_{name}"), game);
        let actions = action_ids(&b);
        let mut b = FxEffect::from(b);
        let mut rng = Rng(7);
        for _ in 0..10 {
            let action = actions[rng.below(actions.len())];
            let count = support::count(&b, action);
            if count > 0 {
                let index = rng.below(count);
                edit(&mut rng, &mut b, action, index, game);
            }
        }
        let other = FxEffect::from(open(&format!("small_{name}"), game));
        check(&format!("diff-{name}"), &row[1], &text::diff(&a, &b));
        check(&format!("diff-{name}-other"), &row[2], &text::diff(&a, &other));
        check(&format!("diff-{name}-back"), &row[3], &text::diff(&other, &a));
        assert!(fx_model::diff(&a, &a.clone()).is_empty());
        if game == FxrGame::Er {
            assert_eq!(text::diff(&a, &b).join("\n") + "\n", fixture("rich_ER.diff.txt"));
        }
    }
}

#[test]
fn compares_what_csharp_does_not() {
    let action = |change: &dyn Fn(&mut FxrAction)| {
        let mut action = raw_action(&mut Rng(3), FxrGame::Ac6, 9999);
        action.fields1[0] = 1_065_353_216;
        action.properties1[0] = property(Function::ComponentHermite);
        change(&mut action);
        one(FxrGame::Ac6, action).0
    };
    fn property(function: Function) -> FxrProperty {
        let mut property = FxrProperty::default();
        random_curve(&mut Rng(1), function, value_type(1)).encode_into(&mut property, true).unwrap();
        property
    }
    let same = action(&|_| ());
    let differences = |change: &dyn Fn(&mut FxrAction)| fx_model::diff(&same, &action(change));

    // C# rounds raw words to nine digits
    let found = differences(&|action| action.fields1[0] += 1);
    assert_eq!(found[0].key, "Root/Config 0 (1004)/Action 9999/0 fields1[0]");
    assert_eq!((found[0].a.as_deref(), found[0].b.as_deref()), (Some("1065353216"), Some("1065353217")));

    let path = "Root/Config 0 (1004)/Action 9999";
    let curve = same.find_value(action_of(&same), "properties1[0]").unwrap().index;
    let found = differences(&|action| {
        let mut curve = FxrCurve::decode(&action.properties1[0]).unwrap();
        curve.component_keyframes.as_mut().unwrap()[1][0].value[0] += 1.0;
        curve.encode_into(&mut action.properties1[0], true).unwrap();
    });
    assert_eq!(found.iter().map(|d| &d.key).collect::<Vec<_>>(), [&format!("{path}/{curve} properties1[0]")]);
    let text = found[0].a.as_deref().unwrap();
    assert!(text.starts_with("ComponentHermite [0] to ") && text.contains(" out "), "{text}");

    let found = differences(&|action| action.unk04 = 7);
    assert_eq!(found[0].key, format!("{path}/Header"));
    assert_eq!(found[0].b.as_deref(), Some("0 1 7"));

    let modifier = |id: i32| {
        let mut modifier = fx_model::modifiers::create_modifier(
            FxrGame::Ac6,
            fx_model::modifiers::EXTERNAL_VALUE1,
            value_type(1),
            || unreachable!(),
        );
        fx_model::modifiers::set_external_id(modifier.as_mut().unwrap(), id);
        modifier.unwrap().into()
    };
    let found = differences(&|action| action.properties1[0].modifiers.push(modifier(5)));
    assert_eq!(found[0].key, format!("{path}/{curve} properties1[0]/Modifiers"));
    assert_eq!(found[0].a, None);
    assert!(found[0].b.as_deref().unwrap().starts_with("ExternalValue1 2:5 (Linear 2:"), "{found:?}");
}

fn action_of(effect: &FxEffect) -> ItemId {
    effect.node(effect.root().unwrap()).unwrap().configs.unwrap()[0].actions[0]
}

#[test]
fn tells_what_an_effect_plays() {
    let effect = open("rich_ER", FxrGame::Er);
    let expected: Vec<i32> = effect.fxr().root.walk().filter(|node| node.r#type == 2001).map(proxied).collect();
    assert!(!expected.is_empty());
    let effect = FxEffect::from(effect);
    assert_eq!(usage::targets(&effect), expected);

    let root = effect.node(effect.root().unwrap()).unwrap();
    assert_eq!(root.kind, FxNodeKind::Root);
    assert_eq!(root.target_effect, None);
}

#[test]
fn a_proxy_can_play_nothing() {
    let play = |actions| FxrNode { r#type: 2001, actions, ..FxrNode::default() };
    let effect = |id: i32| FxrAction { r#type: 132, fields1: vec![id as u32], ..FxrAction::default() };
    let mut fxr = Fxr::new(FxrGame::Er, 1);
    fxr.root.children = [5, 0, -7, 3, 5].map(|id| play(vec![effect(id)])).to_vec();
    fxr.root.children.extend([play(Vec::new()), play(vec![FxrAction { fields1: Vec::new(), ..effect(1) }])]);
    // Only proxies play what this action says
    fxr.root.children.push(FxrNode { r#type: 2200, ..play(vec![effect(9)]) });
    let effect = FxrEffect::new(fxr, fxr_schema(), FxrGame::Er);
    assert_eq!(usage::targets(&effect.into()), [5, 3]);
}

fn proxied(node: &sb_fx::fxr3::FxrNode) -> i32 {
    node.actions[0].fields1[0] as i32
}
