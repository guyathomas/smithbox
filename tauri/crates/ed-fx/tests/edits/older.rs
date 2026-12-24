//! The effects of the older games, whose operations are compared with C# in `sb-fxmodel`. Here it is that each is a step
//! that can be undone, and that what isn't possible changes nothing.

use super::*;
use ed_fx::core::open_effect;
use ed_fx::edits::copy;
use sb_fxmodel::fx_model::FxState;

fn all_states(effect: &FxEffect) -> Vec<FxState> {
    let variants = effect.variants().into_iter().flat_map(|variant| variant.states);
    let mut states: Vec<_> = effect.states().into_iter().chain(variants).collect();
    states.dedup_by_key(|state| state.id);
    states
}

/// Does an edit and its undo and redo. Gives whether it was possible.
fn try_out(world: &World, doc: DocId, step: &TreeEdit) -> bool {
    // An unopened effect is as the game wrote it
    world.edit(|project| open_effect(project, doc));
    let (before, old) = (bytes(world, doc), effect(world, doc));
    let result = edit(world, doc, step);
    let Ok(select) = result else {
        assert_eq!(bytes(world, doc), before, "{step:?} {result:?}");
        return false;
    };
    let after = bytes(world, doc);
    assert!(select.is_none_or(|item| effect(world, doc).kind_of(item).is_some()), "{step:?}");
    world.undo();
    assert_eq!(bytes(world, doc), before, "{step:?}");
    assert_eq!(effect(world, doc).states(), old.states(), "{step:?}");
    redo(world);
    assert_eq!(bytes(world, doc), after, "{step:?}");
    world.undo();
    true
}

#[test]
fn the_edits_of_older_effects_can_be_undone() {
    for name in ["des_files", "ds1", "ds1r", "ds2_files", "bb"] {
        let world = World::of(name);
        // Nothing to make an action of before the scan
        let docs: Vec<DocId> = world.read(|bank| bank.all().map(|entry| entry.id()).collect());
        let first = |doc| all_states(&effect(&world, doc)).first().map(|state| state.id);
        let state = docs.iter().find_map(|doc| Some((*doc, first(*doc)?)));
        let (doc, state) = state.unwrap();
        assert_eq!(edit(&world, doc, &TreeEdit::AddExit { state }).unwrap_err().code, ErrorCode::NotLoaded);
        scan(&world.cx()).unwrap();
        let choices = call::<Value>(&world, "fx/tree/action-choices", json!(null)).unwrap();
        let types: Vec<_> =
            choices.as_array().unwrap().iter().map(|choice| choice["actionType"].as_i64().unwrap()).collect();
        assert!(!types.is_empty(), "{name}");

        let mut done = [0; 8];
        for doc in docs {
            let effect = effect(&world, doc);
            for state in all_states(&effect).iter().take(4) {
                let near = state.id;
                let items = std::iter::once(near)
                    .chain(state.transitions.iter().take(3).map(|exit| exit.id))
                    .chain(state.actions.iter().take(4).copied());
                for item in items {
                    let moves = [-1, 1].map(|step| TreeEdit::Move { item, step });
                    done[0] += usize::from(try_out(&world, doc, &TreeEdit::Duplicate { item }));
                    done[1] += usize::from(try_out(&world, doc, &TreeEdit::Delete { item }));
                    done[2] += moves.iter().filter(|step| try_out(&world, doc, step)).count();
                }
                done[3] += usize::from(try_out(&world, doc, &TreeEdit::AddState { near: Some(near) }));
                done[4] += usize::from(try_out(&world, doc, &TreeEdit::AddExit { state: near }));
                let action_type = types[done[5] % types.len()] as i32;
                done[5] += usize::from(try_out(&world, doc, &TreeEdit::AddAction { state: near, action_type }));
                if let Some(action) = state.actions.first() {
                    world.edit(|project| copy(project, doc, *action));
                    done[6] += usize::from(try_out(&world, doc, &TreeEdit::PasteAfter { item: near }));
                    done[7] += usize::from(try_out(&world, doc, &TreeEdit::PasteAfter { item: *action }));
                }
                // Only the newer games have nodes
                assert!(!try_out(&world, doc, &TreeEdit::Extract { node: near, id: 77 }));
                assert!(!try_out(&world, doc, &TreeEdit::Reparent { node: near, parent: near }));
            }
        }
        assert!(done.iter().all(|count| *count > 0), "{name}: {done:?}");
    }
}

#[test]
fn what_the_older_games_lack_is_empty() {
    let world = World::of("ds1");
    let doc = world.read(|bank| bank.all().next().unwrap().id());
    let of_doc = json!({ "doc": doc });
    assert_eq!(call::<Value>(&world, "fx/templates/list", json!(null)).unwrap(), json!([]));
    assert_eq!(call::<Value>(&world, "fx/notes/list", of_doc).unwrap(), json!([]));
    assert_eq!(call::<Value>(&world, "fx/tree/nodes", json!({ "doc": doc, "state": 0 })).unwrap(), json!([]));
}
