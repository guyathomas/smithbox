//! Showing what a tool found (`HavokBehaviorView.JumpTo`).

use sb_contract::{AppError, Project, Result};
use sb_project::vfs::VfsPath;

use super::history;
use crate::bank::{file_name, Category, HavokBank};
use crate::behavior_core::{is_modifier, KeptTarget, Target};
use crate::behavior_ui::{navigate, show_modifier, show_name, BehaviorContents, Shown};
use crate::doc_model::Place;
use crate::editor_ui::{ask, text, HavokEditorId, HavokLinkTo, ShowHavok};

/// Shows something in a file, which the page has to read first when the view shows another one.
pub(super) fn go(
    project: &mut Project,
    view: u32,
    binder: &VfsPath,
    file: HavokLinkTo,
    target: Option<KeptTarget>,
) -> Result<()> {
    if is_shown(project, view, binder, &file)? {
        if let Some(target) = target {
            show_target(project, view, &target);
        }
        return Ok(());
    }
    let asked = ShowHavok {
        editor: HavokEditorId::Behavior,
        view,
        category: Category::Behavior,
        binder: binder.to_string(),
        file: Some(file),
    };
    ask(project, history(view), asked.clone())?;
    let state = project.parts.get_mut::<crate::editor_ui::HavokViews>()?.get_mut(history(view))?;
    state.tools.target = target.map(|target| (asked, target));
    Ok(())
}

fn is_shown(project: &Project, view: u32, binder: &VfsPath, wanted: &HavokLinkTo) -> Result<bool> {
    let Some(shown) = Shown::of(project, view)? else { return Ok(false) };
    let (of, file) = project.parts.get::<HavokBank>()?.file(shown.file)?;
    let is_file = match wanted {
        HavokLinkTo::Path { path } => *file.name == **path,
        HavokLinkTo::Name { name } => file_name(&file.name).to_uppercase() == name.to_uppercase(),
        HavokLinkTo::File { .. } | HavokLinkTo::Graph { .. } => false,
    };
    Ok(of.path == *binder && is_file)
}

/// Shows something in the file that a view shows. When it isn't there any more, that is in the log.
pub(crate) fn show_target(project: &mut Project, view: u32, target: &KeptTarget) {
    if let Err(error) = find_and_show(project, view, target) {
        tracing::warn!("{}", error.message);
    }
}

fn find_and_show(project: &mut Project, view: u32, target: &KeptTarget) -> Result<()> {
    match target.find(Shown::need(project, view)?.doc) {
        Some(Target::Event(index)) => show_name(project, view, BehaviorContents::Events, index),
        Some(Target::Variable(index)) => show_name(project, view, BehaviorContents::Variables, index),
        Some(Target::Object(object)) => show_object(project, view, &object),
        None => {
            let name = match target {
                KeptTarget::Object { locator, .. } if locator.name.is_empty() => locator.class.clone(),
                KeptTarget::Object { locator, .. } => locator.name.clone(),
                KeptTarget::Event(index) | KeptTarget::Variable(index) => index.to_string(),
            };
            Err(AppError::not_found(text(project, "HAVOK_Scan_Target_Not_Found", &[&name])))
        }
    }
}

/// In the outline.
pub(super) fn show_object(project: &mut Project, view: u32, object: &Place) -> Result<()> {
    let is_modifier = Shown::need(project, view)?.behavior().record(object).is_some_and(is_modifier);
    // One that nothing has is found by the node above it, as other objects are
    if is_modifier && show_modifier(project, view, object).is_ok() {
        return Ok(());
    }
    navigate(project, view, object)
}
