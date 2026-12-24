use sb_contract::{DocId, Part, Project, Result, TaskContext, VanillaStatus};
use sb_edit::Edit;
use sb_fxmodel::fx_model::{usage, FxEffect};
use serde::Serialize;
use std::collections::HashSet;
use ts_rs::TS;

use super::{nodes, text_of};
use crate::core::{FxBank, FxEntry, ResourceKind};

/// Something wrong with an effect that the project changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FxProblem")]
pub struct Problem {
    pub doc: DocId,
    pub effect: i32,
    /// The path of the node: `0/2/1`. Empty for the root, or the effect itself.
    pub place: String,
    pub text: String,
}

/// What the last project check found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FxProjectCheck")]
pub struct ProjectCheck {
    /// The number of effects that were looked at.
    pub checked: usize,
    pub problems: Vec<Problem>,
}

impl Part for ProjectCheck {}

/// Whether the project changes an effect: it isn't as in the game, has unsaved changes, or goes to other binders.
pub fn is_changed(project: &Project, entry: &FxEntry) -> bool {
    entry.vanilla() != VanillaStatus::Unchanged
        || entry.is_new()
        || entry.is_moved()
        || project.documents().is_unsaved(entry.id())
}

/// Checks every effect that the project changed (`FxProjectCheck.cs`). Only the newer games' have these checks. The
/// result stays with the project.
pub fn check_project(cx: &TaskContext) -> Result<ProjectCheck> {
    let (changed, ids, text) = cx.read(|project| {
        let bank = project.parts.get::<FxBank>()?;
        bank.check_indexed()?;
        let changed = bank.all().filter(|entry| !bank.format().is_ffx() && is_changed(project, entry));
        let changed = changed.map(|entry| Ok((entry.id(), entry.effect_id(), bank.source(entry.id())?)));
        let ids: HashSet<i32> = bank.effects().map(FxEntry::effect_id).collect();
        Ok((changed.collect::<Result<Vec<_>>>()?, ids, text_of(project)))
    })?;

    let mut problems = Vec::new();
    for (done, (doc, id, source)) in changed.iter().enumerate() {
        cx.progress(done, changed.len())?;
        let mut add = |place: &str, text| {
            problems.push(Problem { doc: *doc, effect: *id, place: place.to_owned(), text });
        };
        let Ok(effect) = source.read() else {
            add("", text("FX_ProjectCheck_Unreadable", &[]));
            continue;
        };
        if let FxEffect::Fxr(effect) = &*effect {
            for (path, node) in nodes::paths(&effect.fxr().root) {
                let states = effect.fxr().states.len();
                let found = nodes::structure_problems(states, *id, &|id| ids.contains(&id), node, &text);
                let in_slots = nodes::slot_problems(effect.schema(), effect.game(), node, &text);
                found.into_iter().chain(in_slots).for_each(|text| add(&path, text));
            }
        }
        let names = usage::resources(&effect);
        let (missing, has_binder) = cx.read(|project| {
            let bank = project.parts.get::<FxBank>()?;
            let missing: Vec<_> = names.iter().filter(|name| !has_resource(bank, name)).collect();
            Ok((missing, !bank.entry(*doc)?.binders().is_empty()))
        })?;
        for name in missing {
            add("", text("FX_ProjectCheck_Resource_Missing", &[name]));
        }
        if !has_binder {
            add("", text("FX_ProjectCheck_No_Binder", &[]));
        }
    }
    let check = ProjectCheck { checked: changed.len(), problems };
    cx.edit(|project| {
        project.parts.insert(check.clone());
        Ok(check)
    })
}

/// Whether any binder has a texture (`s88610` or `s88610_x`) or model. It doesn't have to be one that has the effect, as
/// the game has loaded others too.
fn has_resource(bank: &FxBank, name: &str) -> bool {
    let textures = bank.resources(ResourceKind::Texture);
    let start = format!("{name}_");
    let is_typed = |texture: &str| texture.get(..start.len()).is_some_and(|s| s.eq_ignore_ascii_case(&start));
    textures.get(name).is_some()
        || bank.resources(ResourceKind::Model).get(name).is_some()
        || textures.iter().any(|texture| is_typed(&texture.name))
}
