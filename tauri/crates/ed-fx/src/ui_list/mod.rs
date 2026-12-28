//! The effect list of the FX Editor, what is done with whole effects, and the tools beside it. Package `visual-fx-ui-list`.
//!
//! What a view has selected is in [`FxViews`], also the part of the effect that the tree and the inspector show.

mod effects;
mod file_checks;
mod files;
mod list;
mod resources;
mod search;
mod views;

use ed_project::metadata_ui::save_alias;
use sb_contract::{AppError, Project, Registry, Result, SaveReport, TaskContext, VanillaStatus};
use sb_edit::Edit;
use sb_project::project_model::{AliasType, FileEntry, FileKind, ProjectModel};
use serde::Deserialize;
use ts_rs::TS;

use crate::core::binders::read_order;
use crate::core::{self, reload, FxBank, FxEntry};
use crate::edits::FxFavorites;

pub use effects::{change_id, delete, duplicate, revert, set_binders, ChangeId, Duplicate, InBinder, SetBinders};
pub use files::{export, import, read_import, Export, Import, ImportInfo};
pub(crate) use list::RowIds;
pub(crate) use resources::uses_in;
pub use resources::{resources_of, Resource};
pub use search::{search, FoundActions, Search};
pub(crate) use views::emit;
pub use views::{FxView, FxViews, PlaceInEffect};

pub fn register(r: &mut Registry) {
    list::register(r);
    views::register(r);
    effects::register(r);
    file_checks::register(r);
    files::register(r);
    resources::register(r);
    search::register(r);

    r.task("fx/index", |cx, (): ()| index(&cx));
    r.task("fx/effects/set-alias", |cx, args: SetFxAlias| set_alias(&cx, &args));
    r.edit("fx/effects/reload", |project, args: OfEffectDoc| {
        reload(project, args.doc)?;
        FxViews::forget_items(project, args.doc);
        Ok(())
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfFxEffect")]
struct OfEffectDoc {
    doc: sb_contract::DocId,
}

/// Finds the effects, and shows the one that a link asked for before they were there.
pub fn index(cx: &TaskContext) -> Result<()> {
    core::index(cx)?;
    cx.edit(|project| {
        // The list can only read what is there
        FxFavorites::ids(project)?;
        FxViews::show_wanted(project);
        FxViews::announce(project);
        Ok(())
    })
}

/// The name that people gave an effect. Empty for none.
pub(crate) fn alias_of(project: &Project, effect: i32) -> String {
    let aliases = project.parts.get::<ProjectModel>().ok().map(|model| &model.aliases);
    aliases.and_then(|aliases| aliases.name(AliasType::Particles, &effect.to_string())).unwrap_or_default().to_owned()
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SetFxAlias {
    pub doc: sb_contract::DocId,
    /// Empty to take it away.
    pub name: String,
}

/// Names an effect in the project's aliases, which are saved at once.
fn set_alias(cx: &TaskContext, args: &SetFxAlias) -> Result<SaveReport> {
    let id = cx.read(|project| Ok(project.parts.get::<FxBank>()?.entry(args.doc)?.effect_id()))?;
    let report = save_alias(cx, AliasType::Particles, &id.to_string(), &args.name, &[])?;
    cx.edit(|project| {
        let alias = alias_of(project, id);
        project.parts.get_mut::<FxBank>()?.set_alias(args.doc, alias).map(drop)
    })?;
    Ok(report)
}

/// The binders that an effect can be put in, by their names. Of one that the game has both compressed and not, only the
/// compressed one: a save writes the other with it.
fn binders(project: &Project) -> Result<Vec<FileEntry>> {
    let is_ffx = project.parts.get::<FxBank>()?.format().is_ffx();
    let mut binders = read_order(project.parts.get::<ProjectModel>()?.locator.list(FileKind::Effects), is_ffx);
    binders.sort_by_key(|binder| binder.name.to_uppercase());
    Ok(binders)
}

fn is_unsaved(project: &Project, entry: &FxEntry) -> bool {
    project.documents().is_unsaved(entry.id())
}

/// Whether an effect is another than the game's and can become that again.
fn can_revert(project: &Project, entry: &FxEntry) -> bool {
    match entry.vanilla() {
        VanillaStatus::Modified => {
            project.parts.get::<FxBank>().is_ok_and(|bank| bank.vanilla_source(entry.id()).is_ok_and(|v| v.is_some()))
        }
        VanillaStatus::Unchanged => entry.effect().is_some() && is_unsaved(project, entry),
        _ => false,
    }
}

fn is_taken(text: &sb_project::vfs::Text) -> AppError {
    AppError::refused(text("FX_EffectTree_Extract_Taken", &[]))
}
