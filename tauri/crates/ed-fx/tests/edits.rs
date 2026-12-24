//! The edits of effects. `tests/fixtures/edits` is made by `parity-app/Generators/VisualFxEdits.cs`: an effect of each of
//! the newer games with every kind of node, and what C# makes of it with each edit.

#[path = "core/world.rs"]
#[allow(dead_code, reason = "the tests of the core use the rest")]
mod world;

#[path = "edits/older.rs"]
mod older;
#[path = "edits/parity.rs"]
mod parity;
#[path = "edits/references.rs"]
mod references;
#[path = "edits/stores.rs"]
mod stores;
#[path = "edits/values.rs"]
mod values;

use ed_fx::edits::{edit_tree, scan, TreeEdit};
use sb_contract::*;
use sb_edit::Edit;
use sb_fxmodel::fx_model::{FxEffect, FxrEffect, ItemId, NodeIds};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::sync::Arc;
use world::{bnd4, sample, Files, World, HISTORY};

const BINDER: &str = "sfx/sfxbnd_commoneffects.ffxbnd.dcx";

/// A project whose game has these effects in one binder. The lookups are done.
fn world_of(game: ProjectType, effects: &[(i32, &[u8])]) -> World {
    let names: Vec<_> =
        effects.iter().map(|(id, _)| format!(r"N:\GR\data\INTERROOT_win64\sfx\effect\f{id:09}.fxr")).collect();
    let files: Vec<_> = effects.iter().zip(&names).map(|((id, data), name)| (*id, name.as_str(), *data)).collect();
    let binder = match game {
        ProjectType::DS3 => "sfx/frpg_sfxbnd_commoneffects_effect.ffxbnd.dcx",
        _ => BINDER,
    };
    let world = World::new(game, &Files::from([(format!("game/{binder}"), bnd4(&files))]));
    scan(&world.cx()).unwrap();
    world
}

fn effect(world: &World, doc: DocId) -> Arc<FxEffect> {
    world.read(|bank| bank.source(doc).unwrap().read().unwrap())
}

fn fxr(effect: &FxEffect) -> &FxrEffect {
    let FxEffect::Fxr(effect) = effect else { panic!("one of the older games") };
    effect
}

fn bytes(world: &World, doc: DocId) -> Vec<u8> {
    world.read(|bank| bank.source(doc).unwrap().to_bytes().unwrap())
}

/// The ids of the parts of a node, by its path: `0/2`.
fn node_at(effect: &FxEffect, path: &str) -> NodeIds {
    let ids = fxr(effect).node_ids();
    let steps = path.split('/').filter(|step| !step.is_empty());
    steps.fold(ids, |ids, step| &ids.children[step.parse::<usize>().unwrap()]).clone()
}

/// Does an edit, and gives what to select.
fn edit(world: &World, doc: DocId, edit: &TreeEdit) -> Result<Option<ItemId>> {
    world.host.edit_project(world.id, |project| Ok(edit_tree(project, 0, doc, edit)?.select))
}

fn redo(world: &World) {
    world.edit(|project| project.redo(HISTORY)).expect("there is a step");
}

/// Runs a command as the page does.
fn call<R: DeserializeOwned>(world: &World, command: &str, args: Value) -> Result<R> {
    let call = Call { name: command.to_owned(), project: Some(world.id), args };
    Ok(serde_json::from_str(&world.host.call(call)?.into_json()?).unwrap())
}
