//! Compared with C#.

use super::*;
use ed_fx::edits::{copy, node_infos, proxy_info, resources, slots, starts};
use serde::Deserialize;
use world::{from_base64, hash};

const HOST: i32 = 100;
const TARGET: i32 = 200;
const NEW: i32 = 300;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    host: String,
    target: String,
    starts: [Vec<i32>; 2],
    resources: [Vec<String>; 2],
    nodes: Vec<About>,
    edits: Vec<Edit>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct About {
    path: String,
    summaries: Vec<Option<String>>,
    problems: Vec<String>,
    refusal: Option<String>,
    differences: Vec<String>,
    slots: Vec<Option<Vec<Slot>>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Slot {
    name: String,
    nullable: bool,
    types: Vec<i32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Edit {
    kind: String,
    path: Option<String>,
    index: usize,
    to: i32,
    hash: String,
    made: Option<String>,
}

const GAMES: [ProjectType; 5] =
    [ProjectType::DS3, ProjectType::SDT, ProjectType::ER, ProjectType::AC6, ProjectType::NR];

fn case(game: ProjectType) -> (Case, World) {
    let path = format!("{}/tests/fixtures/edits/{game:?}.json", env!("CARGO_MANIFEST_DIR"));
    let path = path.replace(&format!("{game:?}"), &format!("{game:?}").to_lowercase());
    let case: Case = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let world = world_of(game, &[(HOST, &from_base64(&case.host)), (TARGET, &from_base64(&case.target))]);
    (case, world)
}

#[test]
fn the_nodes_have_the_labels_problems_and_slots_of_c_sharp() {
    for game in GAMES {
        let (case, world) = case(game);
        let (host, target) = (world.main(HOST), world.main(TARGET));
        let shown = effect(&world, host);
        let project = |read: &dyn Fn(&Project)| {
            world
                .host
                .read_project(world.id, |p| {
                    read(p);
                    Ok(())
                })
                .unwrap()
        };
        project(&|project| {
            for (doc, (used, names)) in [host, target].into_iter().zip(case.starts.iter().zip(&case.resources)) {
                assert_eq!(&starts(project, doc).unwrap(), used, "{game:?}");
                assert_eq!(resources(project, doc).unwrap().into_iter().collect::<Vec<_>>(), *names, "{game:?}");
            }
            for state in 0..3 {
                let infos = node_infos(project, host, state).unwrap();
                assert_eq!(infos.len(), case.nodes.len());
                for (info, about) in infos.iter().zip(&case.nodes) {
                    let at = format!("{game:?} {} {state}", about.path);
                    assert_eq!(info.node, node_at(&shown, &about.path).id, "{at}");
                    assert_eq!(info.summary, about.summaries[state as usize], "{at}");
                    assert_eq!(info.problems, about.problems, "{at}");
                }
            }
            for about in &case.nodes {
                let (at, ids) = (format!("{game:?} {}", about.path), node_at(&shown, &about.path));
                let info = proxy_info(project, host, ids.id).unwrap();
                assert_eq!(info.refusal, about.refusal, "{at}");
                assert_eq!(info.differences, about.differences, "{at}");
                for (config, expected) in ids.configs.iter().zip(&about.slots) {
                    let found = slots(project, host, config.id).unwrap();
                    assert_eq!(found.is_some(), expected.is_some(), "{at}");
                    for (found, expected) in found.iter().flatten().zip(expected.iter().flatten()) {
                        assert_eq!((&found.name, found.can_be_empty), (&expected.name, expected.nullable), "{at}");
                        let types: Vec<_> = found.choices.iter().map(|choice| choice.action_type).collect();
                        assert_eq!(types, expected.types, "{at} {}", found.name);
                    }
                    assert_eq!(found.map(|slots| slots.len()), expected.as_ref().map(Vec::len), "{at}");
                }
            }
        });
    }
}

/// The edit of the interface that is one of C#'s.
fn tree_edit(world: &World, effect: &FxEffect, edit: &Edit) -> TreeEdit {
    let of_target = |child: &str| {
        let doc = world.main(TARGET);
        let item = node_at(&super::effect(world, doc), child).id;
        world.edit(|project| copy(project, doc, item));
    };
    let state = || effect.states()[edit.index].id;
    let ids = || node_at(effect, edit.path.as_ref().unwrap());
    let config = || ids().configs[edit.index].id;
    let step = edit.to as i8;
    match edit.kind.as_str() {
        "duplicateState" => TreeEdit::Duplicate { item: state() },
        "deleteState" => TreeEdit::Delete { item: state() },
        "moveState" => TreeEdit::Move { item: state(), step },
        "addExit" => TreeEdit::AddExit { state: state() },
        "addState" => TreeEdit::AddState { near: None },
        "duplicateNode" => TreeEdit::Duplicate { item: ids().id },
        "deleteNode" => TreeEdit::Delete { item: ids().id },
        "reparent" => TreeEdit::Reparent { node: ids().id, parent: node_at(effect, "").id },
        "pasteAfter" => {
            of_target("0");
            TreeEdit::PasteAfter { item: ids().id }
        }
        "pasteChild" => {
            of_target("1");
            TreeEdit::PasteChild { node: ids().id }
        }
        "inline" => TreeEdit::InlineProxy { node: ids().id },
        "extract" => TreeEdit::Extract { node: ids().id, id: NEW },
        "duplicateConfig" => TreeEdit::Duplicate { item: config() },
        "clearSlot" => TreeEdit::SetSlot { config: config(), slot: edit.to as usize, action_type: None },
        kind => panic!("{kind}"),
    }
}

/// A hash of the effect as a save would write it.
fn written(world: &World, doc: DocId) -> String {
    let mut effect = FxEffect::clone(&effect(world, doc));
    effect.update_lists();
    hash(&effect.to_bytes().unwrap())
}

#[test]
fn each_edit_leaves_the_effect_of_c_sharp_and_can_be_undone() {
    for game in GAMES {
        let (case, world) = case(game);
        let doc = world.main(HOST);
        let before = bytes(&world, doc);
        assert_eq!(hash(&before), hash(&from_base64(&case.host)));
        for expected in &case.edits {
            let at = format!("{game:?} {expected:?}");
            let old = effect(&world, doc);
            let step = tree_edit(&world, &old, expected);
            let select = edit(&world, doc, &step).unwrap_or_else(|error| panic!("{at}: {error}"));
            assert_eq!(written(&world, doc), expected.hash, "{at}");
            assert_eq!(select.is_none(), matches!(step, TreeEdit::Delete { .. }), "{at}");
            assert!(select.is_none_or(|item| effect(&world, doc).kind_of(item).is_some()), "{at}");
            let made = |world: &World| world.read(|bank| bank.get(NEW).map(|entry| entry.id()));
            assert_eq!(made(&world).map(|doc| written(&world, doc)), expected.made, "{at}");

            world.undo();
            assert_eq!(bytes(&world, doc), before, "{at}");
            assert_eq!(made(&world), None, "{at}");
            assert_eq!(fxr(&effect(&world, doc)).node_ids(), fxr(&old).node_ids(), "{at}");
            redo(&world);
            assert_eq!(written(&world, doc), expected.hash, "{at}");
            assert!(select.is_none_or(|item| effect(&world, doc).kind_of(item).is_some()), "{at}");
            world.undo();
        }
    }
}
