//! Compares the definitions of effects of the older games with those of the C# app (tauri/parity-app). The effects are
//! made up from the schema: every template, emitter, movement and appearance of each game, with random values.

#[path = "fx_runtime_older/damaged.rs"]
mod damaged;
#[path = "fx_runtime_older/text.rs"]
mod text;

use flate2::read::GzDecoder;
use sb_fx::ffxdlse::{FfxGame, FfxSchema};
use sb_fxmodel::fx_model::{DlseEffect, FxEffect, Fxr1Effect};
use sb_fxmodel::fx_runtime::*;
use sb_io::Vector3;
use serde_json::Value;
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, LazyLock};

static SCHEMA: LazyLock<Arc<FfxSchema>> = LazyLock::new(|| {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/FXR/ffx_schema.json");
    Arc::new(FfxSchema::parse(&std::fs::read_to_string(path).unwrap()).unwrap())
});

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fx_runtime_older").join(format!("{name}.gz"));
    let file = std::fs::File::open(path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut bytes = Vec::new();
    GzDecoder::new(file).read_to_end(&mut bytes).unwrap();
    bytes
}

/// What C# made of each effect.
fn expected() -> Vec<Value> {
    serde_json::from_slice(&fixture("expected.json")).unwrap()
}

fn open(expected: &Value) -> FxEffect {
    let bytes = fixture(&format!("{}.bin", expected["name"].as_str().unwrap()));
    let game = FfxGame::from_name(expected["game"].as_str().unwrap()).unwrap();
    open_bytes(&bytes, game).unwrap()
}

fn open_bytes(bytes: &[u8], game: FfxGame) -> sb_io::Result<FxEffect> {
    Ok(match game {
        FfxGame::DES | FfxGame::DS2 | FfxGame::DS2S => DlseEffect::from_bytes(bytes, SCHEMA.clone(), game)?.into(),
        _ => Fxr1Effect::from_bytes(bytes, SCHEMA.clone(), game)?.into(),
    })
}

struct External;

impl FxHost for External {
    fn external(&self, id: i32) -> f32 {
        (id % 5) as f32
    }
}

/// The state, the nodes and the particles after each tenth of a second, with how often they stay so.
fn run(def: FxEffectDef) -> String {
    let mut context = FxRuntimeContext::default();
    context.camera_position = Vector3::new(3.0, 4.0, 0.0);
    let mut effect = FxEffectInstance::new(Arc::new(def), 7, &mut context);
    let mut steps: Vec<(u32, String)> = Vec::new();
    for _ in 0..300 {
        if effect.is_finished() {
            break;
        }
        effect.update(0.1, &mut context, &mut External);
        let text = format!("{} {} {}", effect.state(), context.counts.nodes, context.counts.particles);
        match steps.last_mut() {
            Some((count, last)) if *last == text => *count += 1,
            _ => steps.push((1, text)),
        }
    }
    let steps: Vec<_> = steps.iter().map(|(count, text)| format!("{count}x {text}")).collect();
    steps.join(", ") + if effect.is_finished() { " end" } else { "" }
}

#[test]
fn definitions_are_the_same() {
    let mut failures = Vec::new();
    for expected in expected() {
        let name = expected["name"].as_str().unwrap();
        let effect = open(&expected);
        let def = FxEffectDef::from_effect(&effect);
        assert_eq!(expected["id"], def.id, "{name}");
        let nodes = text::nodes(&def);
        let expected_nodes: Vec<_> =
            expected["nodes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
        assert_eq!(expected_nodes.len(), nodes.len(), "{name}");
        for (i, (expected, node)) in expected_nodes.iter().zip(&nodes).enumerate() {
            if expected != node {
                failures.push(format!("{name}, node {i}\n  {expected} expected, but\n  {node}"));
            }
        }
        let unmapped: Vec<_> = def.unmapped.iter().map(|(reason, count)| format!("{count} {reason}")).collect();
        assert_eq!(expected["unmapped"], serde_json::json!(unmapped), "{name}");
    }
    let count = failures.len();
    failures.truncate(12);
    assert!(count == 0, "{count} nodes differ\n{}", failures.join("\n"));
}

#[test]
fn effects_run_the_same() {
    let mut count = 0;
    for expected in expected() {
        if let Some(steps) = expected["run"].as_str() {
            assert_eq!(steps, run(FxEffectDef::from_effect(&open(&expected))), "{}", expected["name"]);
            count += 1;
        }
    }
    assert!(count >= 10, "{count}");
}

/// What is hidden or highlighted in the tree is found by these.
#[test]
fn sources_are_items_of_the_effect() {
    for expected in expected() {
        let effect = open(&expected);
        let def = FxEffectDef::from_effect(&effect);
        assert_eq!(def.root.source, effect.root());
        let mut open = vec![def.root.clone()];
        while let Some(node) = open.pop() {
            let source = node.source.unwrap();
            let is_node = node.kind == FxNodeKind::Root || matches!(node.proxy, Some(FxProxyTarget::Inline(_)));
            assert_eq!(effect.node(source).is_some(), is_node);
            assert_eq!(effect.action(source).is_some(), !is_node);
            let appearances = node.configs.iter().flat_map(|config| &config.appearances);
            assert!(appearances.into_iter().all(|look| effect.action(look.source.unwrap()).is_some()));
            open.extend(node.children.iter().cloned());
            if let Some(FxProxyTarget::Inline(part)) = &node.proxy {
                open.push(part.root.clone());
            }
        }
    }
}
