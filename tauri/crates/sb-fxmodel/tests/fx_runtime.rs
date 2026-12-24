//! Compares with running effects of the C# app (tauri/parity-app). The FXRs are made up.

#[path = "fx_runtime/definition.rs"]
mod definition;
#[path = "fx_runtime/limits.rs"]
mod limits;
#[path = "fx_runtime/older.rs"]
mod older;
#[path = "fx_runtime/play.rs"]
mod play;
#[path = "fx_runtime/snapshot.rs"]
mod snapshot;
#[path = "fx_runtime/values.rs"]
mod values;

use play::Player;
use sb_fx::fxr3::{Fxr, FxrAction, FxrConfig, FxrGame, FxrNode, FxrProperty, FxrSchema, FxrState};
use sb_fxmodel::fx_model::{ItemId, ItemIds, NodeIds};
use sb_fxmodel::fx_runtime::*;
use sb_io::SoulsFile;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock};

static SCHEMA: LazyLock<FxrSchema> = LazyLock::new(|| {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/FXR/fxr_schema.json");
    FxrSchema::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
});

static EFFECTS: LazyLock<HashMap<String, Arc<Effect>>> = LazyLock::new(|| {
    let read = |value: Value| {
        let (name, game) = (value["name"].as_str().unwrap().to_owned(), value["game"].as_str().unwrap());
        let games = [FxrGame::Ds3, FxrGame::Sdt, FxrGame::Er, FxrGame::Ac6, FxrGame::Nr];
        let game = games.into_iter().find(|g| format!("{g:?}").eq_ignore_ascii_case(game)).unwrap();
        let file = match value["actions"].as_array() {
            Some(nodes) => without_values(value["id"].as_i64().unwrap() as i32, nodes),
            None => Fxr::from_bytes(&fixture(&format!("{name}.fxr"))).unwrap(),
        };
        (name, Arc::new(Effect::new(game, file)))
    };
    lines("effects.json").into_iter().map(read).collect()
});

/// An effect with a node for each list of action types. The actions have no values.
fn without_values(id: i32, nodes: &[Value]) -> Fxr {
    let action = |r#type: &Value| FxrAction { r#type: r#type.as_i64().unwrap() as i16, ..FxrAction::default() };
    let node = |types: &Value| FxrNode {
        r#type: 2200,
        configs: vec![FxrConfig {
            actions: types.as_array().unwrap().iter().map(action).collect(),
            ..FxrConfig::default()
        }],
        ..FxrNode::default()
    };
    let mut file = Fxr { id, states: vec![FxrState::default()], ..Fxr::default() };
    file.root.children = nodes.iter().map(node).collect();
    file
}

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fx_runtime").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn lines(name: &str) -> Vec<Value> {
    serde_json::from_slice(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The same for each NaN, and for 0 and -0.
fn bits_of(value: f32) -> u32 {
    if value == 0.0 {
        0
    } else if value.is_nan() {
        1
    } else {
        value.to_bits()
    }
}

/// FNV-1a over whole numbers.
fn hash(values: impl IntoIterator<Item = u32>) -> String {
    let hash = values.into_iter().fold(2166136261, |hash: u32, value| (hash ^ value).wrapping_mul(16777619));
    format!("#{hash:08X}")
}

/// A file with its definition.
struct Effect {
    game: FxrGame,
    file: Fxr,
    def: Arc<FxEffectDef>,
    /// The ids of the nodes, in the order of the file.
    nodes: Vec<ItemId>,
}

impl Effect {
    fn new(game: FxrGame, file: Fxr) -> Self {
        let ids = NodeIds::new(&file.root, &mut ItemIds::default());
        let mut nodes = Vec::new();
        let mut open = vec![&ids];
        while let Some(node) = open.pop() {
            nodes.push(node.id);
            open.extend(node.children.iter().rev());
        }
        let def = Arc::new(FxEffectDef::from_fxr(&SCHEMA, game, &file, &ids));
        Self { game, file, def, nodes }
    }

    /// The same with other numbers in its actions, by their place among all.
    fn edited(&self, edits: &[Value]) -> Self {
        let mut file = self.file.clone();
        let mut words = words(&mut file);
        for edit in edits {
            *words[edit[0].as_u64().unwrap() as usize] = edit[1].as_u64().unwrap() as u32;
        }
        Self::new(self.game, file)
    }
}

fn words(file: &mut Fxr) -> Vec<&mut u32> {
    fn property<'a>(p: &'a mut FxrProperty, words: &mut Vec<&'a mut u32>) {
        words.extend(&mut p.fields);
        for modifier in &mut p.modifiers {
            let modifier = Arc::make_mut(modifier);
            words.extend(&mut modifier.fields);
            modifier.properties.iter_mut().for_each(|p| property(p, words));
        }
    }
    fn action<'a>(action: &'a mut FxrAction, words: &mut Vec<&'a mut u32>) {
        words.extend(&mut action.fields1);
        words.extend(&mut action.fields2);
        action.properties1.iter_mut().chain(&mut action.properties2).for_each(|p| property(p, words));
    }
    fn node<'a>(n: &'a mut FxrNode, words: &mut Vec<&'a mut u32>) {
        n.actions.iter_mut().for_each(|a| action(a, words));
        n.configs.iter_mut().flat_map(|c| &mut c.actions).for_each(|a| action(a, words));
        n.children.iter_mut().for_each(|child| node(child, words));
    }
    let mut words = Vec::new();
    node(&mut file.root, &mut words);
    words
}

fn play_all(name: &str) {
    let runs = lines(name);
    assert!(!runs.is_empty());
    let mut failures = Vec::new();
    for (i, run) in runs.iter().enumerate() {
        let effect = &EFFECTS[run["effect"].as_str().unwrap()];
        let edited = run["edits"].as_array().map(|edits| Arc::new(effect.edited(edits)));
        let mut player = Player::new(edited.as_ref().unwrap_or(effect), run["seed"].as_u64().unwrap() as u32);
        let differences = player.play(&run["operations"]);
        if !differences.is_empty() {
            let edits = &run["edits"];
            failures.push(format!("run {i} of {}, edits {edits}:\n  {}", run["effect"], differences.join("\n  ")));
        }
    }
    let count = failures.len();
    failures.truncate(12);
    assert!(count == 0, "{count} of {} runs differ\n{}", runs.len(), failures.join("\n"));
}

#[test]
fn effects_run_the_same() {
    play_all("runs.json");
}

#[test]
fn effects_with_strange_values_run_the_same() {
    play_all("strange.json");
}
