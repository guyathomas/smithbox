//! Files that no game has.

use crate::{expected, fixture, open_bytes};
use sb_fx::ffxdlse::FfxGame;
use sb_fx::fxr1::{Fxr1, Node};
use sb_fxmodel::fx_model::Fxr1Effect;
use sb_fxmodel::fx_runtime::*;
use sb_io::SoulsFile;

/// A call that has itself in its values stops at a depth, however often it does.
#[test]
fn calls_in_themselves_end() {
    let mut file = Fxr1::from_bytes(&fixture("DS1R-states0.bin")).unwrap();
    let calls: Vec<_> = file
        .nodes
        .iter()
        .filter_map(|(id, node)| match node {
            Node::EffectCallNode { container: Some(container), .. } => Some((id, *container)),
            _ => None,
        })
        .collect();
    assert!(!calls.is_empty());
    for (id, container) in calls {
        file.containers.get_mut(container).unwrap().nodes.extend([Some(id); 2]);
    }
    let effect = Fxr1Effect::new(file, crate::SCHEMA.clone(), FfxGame::DS1R).into();
    let def = FxEffectDef::from_effect(&effect);
    assert!(def.unmapped["node limit"] > 0);
}

/// Files with some bytes changed are refused, or give a definition.
#[test]
fn changed_files_have_definitions() {
    let mut opened = 0;
    for (n, expected) in expected().iter().enumerate() {
        let name = expected["name"].as_str().unwrap();
        if !name.contains("states") {
            continue;
        }
        let game = FfxGame::from_name(expected["game"].as_str().unwrap()).unwrap();
        let bytes = fixture(&format!("{name}.bin"));
        let mut seed = n as u32;
        let mut next = |below: usize| {
            seed = hash(seed.wrapping_add(1));
            seed as usize % below
        };
        for _ in 0..100 {
            let mut bytes = bytes.clone();
            for _ in 0..=next(3) {
                let at = next(bytes.len());
                bytes[at] = [0, 1, 0x7f, 0x80, 0xff][next(5)];
            }
            if let Ok(effect) = open_bytes(&bytes, game) {
                FxEffectDef::from_effect(&effect);
                opened += 1;
            }
        }
    }
    assert!(opened > 400, "{opened}");
}
