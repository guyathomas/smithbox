//! What the Behavior Editor shows of a behavior file: its generators and states as a tree, lists of its state machines, selectors,
//! clips, modifiers, variables and events, and what uses the one that is selected (`GUI/Behavior View` in C#). Package
//! `havok-behavior-views-ui`.
//!
//! What a view shows and has selected is in [`BehaviorState`], a part of the view of `editor_ui`. The Properties window gets it from
//! [`target`].

mod actions;
mod graph;
mod info;
mod names;
mod objects;
mod outline;
mod properties;
mod state;
mod uses;

use std::sync::Arc;

use sb_contract::{AppError, DocId, HistoryId, Project, Registry, Result, Target};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub(crate) use actions::{act, Made};
pub(crate) use actions::{ask_registration, Registration};
use graph::InGraph;
pub use info::{BehaviorSelected, BehaviorViewInfo};
pub(crate) use names::NameRow;
pub(crate) use objects::animations;
pub use state::BehaviorState;
pub(crate) use state::{navigate, reveal, show_modifier, show_name};

use crate::bank::BEHAVIOR;
use crate::behavior_core::{Behavior, FileChanges, Symbols};
use crate::doc_model::{HavokDoc, HavokDocs, IndexRole, Place, Step};
use crate::editor_ui::{text, HavokViews};
use crate::properties_ui::OBJECTS;

pub fn register(r: &mut Registry) {
    state::register(r);
    outline::register(r);
    objects::register(r);
    names::register(r);
    uses::register(r);
    info::register(r);
    properties::register(r);
    graph::register(r);
    actions::register(r);
}

/// What the Contents window lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub enum BehaviorContents {
    #[default]
    Outline,
    /// One row for each selector, with what the character has for it.
    Animations,
    StateMachines,
    Selectors,
    Clips,
    Variables,
    Events,
    Modifiers,
    /// All objects of the file, as for the other Havok files. C# doesn't have it.
    Objects,
}

impl BehaviorContents {
    /// Of the two whose entries are names in lists of the graph, and no objects.
    fn role(self) -> Option<IndexRole> {
        match self {
            Self::Variables => Some(IndexRole::Variable),
            Self::Events => Some(IndexRole::Event),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfBehaviorView {
    pub view: u32,
}

/// The behavior that a view shows.
pub(crate) struct Shown<'a> {
    pub project: &'a Project,
    pub views: &'a HavokViews,
    pub state: &'a BehaviorState,
    pub view: u32,
    pub file: u32,
    pub doc: &'a HavokDoc,
    symbols: Arc<Symbols>,
}

impl<'a> Shown<'a> {
    /// `None` without a file, as long as it isn't read, and for one that is no behavior graph, such as that of a character.
    pub fn of(project: &'a Project, view: u32) -> Result<Option<Self>> {
        let history = HistoryId { editor: BEHAVIOR, view };
        let views = project.parts.get::<HavokViews>()?;
        let found = views.get(history)?;
        let Some((file, doc)) = found.file().zip(HavokViews::doc(project, history)) else { return Ok(None) };
        let doc = project.parts.get::<HavokDocs>()?.get(doc)?;
        let symbols = Symbols::of(doc).filter(|symbols| !symbols.graphs.is_empty());
        Ok(symbols.map(|symbols| Self { project, views, state: &found.behavior, view, file, doc, symbols }))
    }

    fn names(&self, role: IndexRole) -> Vec<String> {
        self.behavior().names(role).unwrap_or_default().iter().map(str::to_owned).collect()
    }

    /// For commands that only make sense while there is one.
    pub fn need(project: &'a Project, view: u32) -> Result<Self> {
        Self::of(project, view)?.ok_or_else(|| AppError::not_loaded("The view shows no behavior"))
    }

    pub fn behavior(&self) -> Behavior<'_> {
        Behavior::new(self.doc.document(), &self.symbols)
    }

    fn id(&self, place: &Place) -> u32 {
        self.views.parts.id(self.project, self.doc, place)
    }

    /// The object with an id, or the name of an event or a variable.
    pub fn place(&self, id: u32) -> Option<Place> {
        let docs = self.project.parts.get::<HavokDocs>().ok()?;
        let (doc, place) = match docs.find(id) {
            Some((doc, object)) => (doc, Place::from(object)),
            None => self.views.parts.find(docs, id)?,
        };
        (doc.id == self.doc.id && self.is_there(&place)).then_some(place)
    }

    pub fn is_there(&self, place: &Place) -> bool {
        // What was taken out of the graph is kept in the document for undo
        place.exists(self.doc.document()) && (self.is_name(place) || self.symbols.contains(place))
    }

    fn is_name(&self, place: &Place) -> bool {
        place.object == self.symbols.string_data.object && !place.steps().is_empty()
    }

    pub fn changes(&self) -> Result<FileChanges> {
        FileChanges::of(self.project, self.file)
    }

    /// Where the names of the events or variables are.
    fn names_of(&self, role: IndexRole) -> Option<Place> {
        let field = if role == IndexRole::Event { "eventNames" } else { "variableNames" };
        self.symbols.string_data.field(self.doc.document(), field)
    }
}

/// The names of the events of a view's behavior, and that of the one that is selected.
pub(crate) fn event_names(project: &Project, view: u32) -> Result<(Vec<String>, Option<String>)> {
    let Some(shown) = Shown::of(project, view)? else { return Ok(Default::default()) };
    let names = shown.names(IndexRole::Event);
    let chosen = shown.chosen().filter(|_| shown.state.contents == BehaviorContents::Events);
    let index = chosen.and_then(|name| usize::try_from(index_of(&name)?).ok());
    let chosen = index.and_then(|index| names.get(index).cloned());
    Ok((names, chosen))
}

pub(crate) fn variable_names(project: &Project, view: u32) -> Result<Vec<String>> {
    Ok(Shown::of(project, view)?.map(|shown| shown.names(IndexRole::Variable)).unwrap_or_default())
}

/// Which event or variable a name is.
fn index_of(name: &Place) -> Option<i32> {
    match name.steps().last() {
        Some(Step::Item(index)) => i32::try_from(*index).ok(),
        _ => None,
    }
}

/// What the Properties window edits of a behavior.
pub(crate) enum Chosen {
    /// The view shows no behavior, or all objects of the file: ask the tree of those.
    Elsewhere,
    Nothing(DocId),
    Entry(DocId, Place, Target),
}

pub(crate) fn target(project: &Project, view: HistoryId) -> Result<Chosen> {
    if view.editor != BEHAVIOR {
        return Ok(Chosen::Elsewhere);
    }
    let Some(shown) = Shown::of(project, view.view)? else { return Ok(Chosen::Elsewhere) };
    if shown.state.contents == BehaviorContents::Objects {
        return Ok(Chosen::Elsewhere);
    }
    let target = |source: &str, places: &[Place]| Target {
        source: source.to_owned(),
        objects: places.iter().map(|place| shown.id(place)).collect(),
        view: Some(view.view),
    };
    let place = match shown.in_graph() {
        Some(InGraph::Transitions(places)) => {
            let target = target(graph::LINK, &places);
            return Ok(places
                .into_iter()
                .next()
                .map_or(Chosen::Nothing(shown.doc.id), |place| Chosen::Entry(shown.doc.id, place, target)));
        }
        Some(InGraph::State(place)) => Some(place),
        None => shown.chosen(),
    };
    let Some(place) = place else { return Ok(Chosen::Nothing(shown.doc.id)) };
    let source = if shown.is_name(&place) { properties::NAMES } else { OBJECTS };
    let target = target(source, std::slice::from_ref(&place));
    Ok(Chosen::Entry(shown.doc.id, place, target))
}
