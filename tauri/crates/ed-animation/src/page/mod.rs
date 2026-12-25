//! What the page of the Animation Editor needs beside the open character: its lists, the operations on a whole clip, what they
//! mean for the time act, and the check before an export (`Editors/Animation Editor/GUI`).

mod export_check;
mod links;
mod lists;
mod operations;
mod retime;

use std::collections::BTreeSet;

use sb_contract::event::ViewChange;
use sb_contract::{DocId, Part, Project, Registry, Result};

use crate::bank::{emit, opened, OpenCharacter};
use retime::EventRetime;

pub(crate) use operations::{append_problem, rounded};
pub use retime::RetimeOffer;

pub fn register(r: &mut Registry) {
    lists::register(r);
    operations::register(r);
    retime::register(r);
    links::register(r);
    export_check::register(r);
}

/// All of it is about one character, and dropped with that.
#[derive(Debug, Default)]
pub struct AnimationPage {
    doc: Option<DocId>,
    /// The clips that the Batch tool works on: none, or at least two.
    batch: Vec<u32>,
    /// The categories that are closed in the list, such as `a010`.
    closed: BTreeSet<i64>,
    /// The last change of a clip's timing that its time act doesn't know of.
    retime: Option<EventRetime>,
}

impl Part for AnimationPage {}

impl AnimationPage {
    /// `None` without anything to say about the open character.
    fn of<'a>(project: &'a Project, open: &OpenCharacter) -> Option<&'a Self> {
        project.parts.get::<Self>().ok().filter(|page| page.doc == Some(open.doc))
    }

    fn of_mut(project: &mut Project) -> Result<&mut Self> {
        let doc = opened(project)?.doc;
        let page = project.parts.get_or_default::<Self>();
        if page.doc != Some(doc) {
            *page = Self { doc: Some(doc), ..Self::default() };
        }
        Ok(page)
    }
}

/// The clips that were picked together, by animation ID. None when there is only the selected one.
pub fn batch(project: &Project) -> Vec<u32> {
    let Ok(open) = opened(project) else { return Vec::new() };
    let Some(page) = AnimationPage::of(project, open) else { return Vec::new() };
    let batch: Vec<_> = open.clips().iter().map(|clip| clip.id).filter(|clip| page.batch.contains(clip)).collect();
    // An undo can take clips away
    if batch.len() < 2 {
        return Vec::new();
    }
    batch
}

/// Shows the row of the selected clip, whose category may be closed.
pub(crate) fn show_selected(project: &mut Project) {
    let Some(category) = opened(project).ok().and_then(|open| Some(lists::category(open.selected()?))) else { return };
    if AnimationPage::of_mut(project).is_ok_and(|page| page.closed.remove(&category)) {
        emit(project, ViewChange::Filter);
    }
}
