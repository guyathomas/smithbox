//! What the menus and dialogs of the Behavior Editor do to a behavior (`HavokBehaviorActionsView*.cs`). Package
//! `havok-behavior-actions-ui`.
//!
//! The operations are in `behavior_ops`. Here is what each is asked for, and what the view shows after it. A dialog is made in Rust: see
//! [`forms`].

mod clipboard;
mod direct;
mod forms;
mod generators;
mod registration;
mod states;
mod variables;

use sb_contract::{AppError, Description, HistoryId, Project, Registry, Result, TaskContext};
use sb_edit::Edit;

pub(crate) use registration::ask as ask_registration;
pub(super) use registration::registration;
pub(crate) use registration::Registration;

use super::objects::members;
use super::state::{navigate, show_in, show_modifier, show_name};
use super::{BehaviorContents, Shown};
use crate::bank::BEHAVIOR;
use crate::behavior_core::is_modifier;
use crate::behavior_ops::{open_character_file, BehaviorEdit};
use crate::doc_model::Place;

pub(super) fn register(r: &mut Registry) {
    clipboard::register(r);
    direct::register(r);
    forms::register(r);
    registration::register(r);
}

/// What an edit made, which the view shows then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Made {
    Nothing,
    Object(Place),
    Event(i32),
    Variable(i32),
}

/// Makes a step of operations and shows what it made. `title` is the key of the step's name.
pub(crate) fn act(
    cx: &TaskContext,
    view: u32,
    title: &str,
    make: impl FnOnce(&Shown, &mut BehaviorEdit) -> Result<Made>,
) -> Result<()> {
    let doc = cx.read(|project| Ok(Shown::need(project, view)?.doc.id))?;
    let character = open_character_file(cx, doc)?;
    cx.edit(|project| {
        let (action, made) = {
            let shown = Shown::need(project, view)?;
            if shown.doc.id != doc {
                return Err(AppError::conflict("The view shows another file now"));
            }
            let mut edit = BehaviorEdit::new(project, doc, character)?;
            let made = make(&shown, &mut edit)?;
            (edit.finish(Description::new(shown.title(title)))?, made)
        };
        let Some(action) = action else { return Ok(()) };
        project.execute(HistoryId { editor: BEHAVIOR, view }, Box::new(action))?;
        show(project, view, made)
    })
}

fn show(project: &mut Project, view: u32, made: Made) -> Result<()> {
    match made {
        Made::Nothing => Ok(()),
        Made::Event(index) => show_name(project, view, BehaviorContents::Events, index),
        Made::Variable(index) => show_name(project, view, BehaviorContents::Variables, index),
        Made::Object(object) => {
            let shown = Shown::need(project, view)?;
            let contents = shown.state.contents;
            // The table of animations may leave it out, and says less of it
            let is_listed = contents != BehaviorContents::Animations && members(&shown, contents).contains(&object);
            if is_listed {
                show_in(project, view, contents, object)
            } else if shown.behavior().record(&object).is_some_and(is_modifier) {
                show_modifier(project, view, &object)
            } else {
                navigate(project, view, &object)
            }
        }
    }
}

impl Shown<'_> {
    /// The words of a menu item as those of a title.
    fn title(&self, key: &str) -> String {
        super::text(self.project, key, &[]).trim_end_matches('.').to_owned()
    }
}
