//! What the windows of the editor show and do, except for the viewport. Package `script-cutscene-ui`
//! (tauri/docs/packages/script-cutscene-ui.md).
//!
//! [`CutsceneViews`] is a part of the project, there as long as the editor is loaded. Each view has its own history,
//! `HistoryId { editor: "cutscene", view }`, as in C#. Something that a view has selected can be gone, by an edit in another
//! view or an undo. Then it counts as not selected, and is again when it comes back.

mod actors;
mod camera;
mod gparam;
mod length;
mod links;
mod lists;
mod names;
mod new_actor;
mod overview;
mod placement;
mod props;
mod scene;
mod talk;
mod timeline;
mod views;

use sb_contract::{AppError, Project, Registry};
use sb_settings::localization::Argument;
use sb_settings::Localization;

pub use views::{CutsceneView, CutsceneViews};

pub(crate) const EDITOR: &str = "cutscene";

pub fn register(r: &mut Registry) {
    views::register(r);
    lists::register(r);
    names::register(r);
    timeline::register(r);
    length::register(r);
    scene::register(r);
    overview::register(r);
    props::register(r);
    camera::register(r);
    placement::register(r);
    actors::register(r);
    new_actor::register(r);
}

/// A text in the user's language.
fn words(project: &Project, key: &str, arguments: &[&dyn Argument]) -> String {
    project.shared.get::<Localization>().format(key, arguments)
}

fn no_cut() -> AppError {
    AppError::not_found("The view shows no cut")
}
