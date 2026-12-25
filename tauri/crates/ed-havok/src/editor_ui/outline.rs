//! `havok/outline`: the objects of the shown file as a tree (`HavokFileOutlineView.cs`).

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::event::ViewChange;
use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{AppError, DocId, HistoryId, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_havok::{HavokDocument, ObjectId};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::views::{emit, HavokEditorId, HavokViews, OfHavokView};
use super::{args, flag, text, Search};
use crate::doc_model::{class_of, HavokDoc, HavokDocs, Outline, Place};

pub(super) fn register(r: &mut Registry) {
    r.list("havok/outline", Arc::new(Tree));
    r.edit("havok/outline/open", |project, args: OpenNode| {
        let view = HistoryId { editor: args.editor.id(), view: args.view };
        let state = project.parts.get_mut::<HavokViews>()?.get_mut(view)?;
        state.outline.folds.insert(args.row, args.open);
        emit(project, view, ViewChange::Active);
        Ok(())
    });
    r.query("havok/outline/selected", |project, args: OfHavokView| {
        let Some(selected) = selected(project, args.history())? else { return Ok(None) };
        let doc = project.parts.get::<HavokDocs>()?.get(selected.doc)?;
        Ok(Some(SelectedNode {
            doc: selected.doc,
            row: selected.row,
            object: selected.place.as_object().map(|object| doc.uid(object)),
        }))
    });
}

/// Opens or closes a row of the outline.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OpenHavokNode")]
struct OpenNode {
    editor: HavokEditorId,
    view: u32,
    row: u32,
    open: bool,
}

/// The object that is selected in the outline. Null for none, which stands for the whole file, as the root does.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[ts(rename = "SelectedHavokNode")]
struct SelectedNode {
    doc: DocId,
    /// Null when the outline has no row for it yet.
    row: Option<u32>,
    /// The id of the object. Null when it is a part of another one.
    object: Option<u32>,
}

/// A row: an object below that of another row. An object has a row for each that refers to it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Node {
    pub doc: DocId,
    /// `None` for the root.
    pub parent: Option<u32>,
    pub place: Place,
}

/// What a view has open and selected in the outline of its file.
#[derive(Debug, Clone, Default)]
pub(super) struct OutlineState {
    /// Rows that the user opened or closed. Of the others the root is open.
    folds: HashMap<u32, bool>,
    selected: Option<Selected>,
}

#[derive(Debug, Clone)]
struct Selected {
    row: Option<u32>,
    place: Place,
    /// When it was there, to find it again after other steps.
    moment: usize,
}

/// The selected object of the file that a view shows.
#[derive(Debug, Clone)]
pub struct Outlined {
    pub doc: DocId,
    pub place: Place,
    row: Option<u32>,
}

/// `None` when nothing is selected, or something that isn't in the file any more.
pub(super) fn selected(project: &Project, view: HistoryId) -> Result<Option<Outlined>> {
    let state = &project.parts.get::<HavokViews>()?.get(view)?.outline;
    let Some((id, selected)) = HavokViews::doc(project, view).zip(state.selected.as_ref()) else { return Ok(None) };
    let doc = project.parts.get::<HavokDocs>()?.get(id)?;
    let place = doc.follow(&selected.place, selected.moment);
    let is_there = outline_of(doc).outline.contains(&place);
    let row = selected.row.and_then(|row| row_now(project, doc, row, selected.moment));
    Ok(is_there.then_some(Outlined { doc: id, place, row }))
}

/// The number of a row after steps that moved what it stands for, or what that is under, to other places.
pub(crate) fn row_now(project: &Project, doc: &HavokDoc, row: u32, moment: usize) -> Option<u32> {
    let rows = &project.parts.get::<HavokViews>().ok()?.outline_rows;
    let Node { doc: id, parent, place } = rows.of(row)?;
    let parent = match parent {
        Some(parent) => Some(row_now(project, doc, parent, moment)?),
        None => None,
    };
    Some(rows.id(project, &Node { doc: id, parent, place: doc.follow(&place, moment) }))
}

/// What the Properties window edits: what is selected, or the whole file. With its id, and the document it is in.
pub(crate) fn selected_object(project: &Project, view: HistoryId) -> Result<Option<(DocId, u32, Place)>> {
    let Some(id) = HavokViews::doc(project, view) else { return Ok(None) };
    let doc = project.parts.get::<HavokDocs>()?.get(id)?;
    let place = match selected(project, view)? {
        Some(selected) => selected.place,
        None => outline_of(doc).outline.root().clone(),
    };
    Ok(Some((id, project.parts.get::<HavokViews>()?.parts.id(project, doc, &place), place)))
}

pub(super) fn select_object(project: &mut Project, view: HistoryId, object: ObjectId) {
    let moment = HavokViews::doc(project, view)
        .and_then(|doc| Some(project.parts.get::<HavokDocs>().ok()?.get(doc).ok()?.moment()));
    let state = project.parts.get_mut::<HavokViews>().and_then(|views| views.get_mut(view));
    if let (Some(moment), Ok(state)) = (moment, state) {
        state.outline.selected = Some(Selected { row: None, place: Place::from(object), moment });
    }
}

/// Rows of files that were closed are needed no more.
pub(super) fn forget_closed(project: &Project) {
    if let (Ok(docs), Ok(views)) = (project.parts.get::<HavokDocs>(), project.parts.get::<HavokViews>()) {
        views.outline_rows.retain(|node| docs.get(node.doc).is_ok());
        views.name_rows.retain(|(doc, ..)| docs.get(*doc).is_ok());
        views.parts.forget_closed(docs);
    }
}

/// The outline with the nodes below each node that was asked for. Collisions and navmeshes have long lists to look through.
struct Known {
    outline: Outline,
    children: Mutex<HashMap<Place, Arc<[Place]>>>,
}

impl Known {
    fn children(&self, document: &HavokDocument, node: &Place) -> Arc<[Place]> {
        if let Some(known) = self.children.lock().get(node) {
            return known.clone();
        }
        let children: Arc<[Place]> = self.outline.children(document, node).into();
        self.children.lock().insert(node.clone(), children.clone());
        children
    }
}

fn outline_of(doc: &HavokDoc) -> Arc<Known> {
    doc.by_structure(|document| Known { outline: Outline::new(document), children: Mutex::default() })
}

/// The class of an object, without the prefix of its SDK's modules.
fn type_of(document: &HavokDocument, node: &Place) -> String {
    node.record(document).map(|record| class_of(record.ty()).name.to_string()).unwrap_or_default()
}

/// As deep as C# goes.
const DEEPEST: usize = 128;
/// A search opens everything, and objects can be shared any number of times.
const MOST: usize = 50_000;

/// `{ editor, view, text, exact }`. Cells: the name, the class if the name isn't that already, and `1` for an object that is
/// also above itself, which has no rows below it and can't be selected.
struct Tree;

#[derive(Deserialize)]
struct Args {
    editor: HavokEditorId,
    view: u32,
    #[serde(flatten)]
    search: Search,
}

/// What a search leaves: whether an object or one below it matches.
struct Matching<'a> {
    filter: Filter,
    known: &'a Known,
    document: &'a HavokDocument,
    found: HashMap<Place, bool>,
}

impl<'a> Matching<'a> {
    fn new(filter: Filter, known: &'a Known, document: &'a HavokDocument) -> Self {
        Self { filter, known, document, found: HashMap::new() }
    }

    fn has(&mut self, node: &Place, depth: usize) -> bool {
        if let Some(found) = self.found.get(node) {
            return *found;
        }
        // First, so that a cycle counts as no match
        self.found.insert(node.clone(), false);
        let (label, class) = (self.known.outline.label(self.document, node), type_of(self.document, node));
        let is_match = |text: &str| self.filter.matches(&Candidate::new(text));
        let found = is_match(&label)
            || is_match(&class)
            || depth < DEEPEST
                && self.known.children(self.document, node).iter().any(|child| self.has(child, depth + 1));
        self.found.insert(node.clone(), found);
        found
    }
}

struct Lines<'a> {
    project: &'a Project,
    state: &'a OutlineState,
    views: &'a HavokViews,
    doc: &'a HavokDoc,
    known: &'a Known,
    matching: Option<Matching<'a>>,
    rows: Vec<u32>,
}

impl Lines<'_> {
    fn add(&mut self, parent: Option<u32>, place: &Place, above: &mut Vec<Place>) {
        if self.rows.len() >= MOST || self.matching.as_mut().is_some_and(|matching| !matching.has(place, above.len())) {
            return;
        }
        let node = Node { doc: self.doc.id, parent, place: place.clone() };
        let row = self.views.outline_rows.id(self.project, &node);
        self.rows.push(row);
        let is_open = match &self.matching {
            Some(_) => true,
            None => is_open(self.state, row, parent),
        };
        if is_open && above.len() < DEEPEST && !above.contains(place) {
            above.push(place.clone());
            for child in &*self.known.children(self.doc.document(), place) {
                self.add(Some(row), child, above);
            }
            above.pop();
        }
    }
}

fn is_open(state: &OutlineState, row: u32, parent: Option<u32>) -> bool {
    state.folds.get(&row).copied().unwrap_or(parent.is_none())
}

fn shown(project: &Project, view: HistoryId) -> Result<Option<&HavokDoc>> {
    HavokViews::doc(project, view).map(|doc| project.parts.get::<HavokDocs>()?.get(doc)).transpose()
}

impl ListSource for Tree {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let Args { editor, view, search } = args(of)?;
        let view = HistoryId { editor: editor.id(), view };
        let views = project.parts.get::<HavokViews>()?;
        let state = &views.get(view)?.outline;
        let Some(doc) = shown(project, view)? else { return Ok(ListContent::default()) };
        let known = outline_of(doc);
        let filter = search.filter();
        let matching = (!filter.is_empty()).then(|| Matching::new(filter, &known, doc.document()));
        let mut lines = Lines { project, state, views, doc, known: &known, matching, rows: Vec::new() };
        lines.add(None, known.outline.root(), &mut Vec::new());
        Ok(ListContent { rows: lines.rows, docs: vec![doc.id] })
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let Args { editor, view, search } = args(of)?;
        let view = HistoryId { editor: editor.id(), view };
        let views = project.parts.get::<HavokViews>()?;
        let state = &views.get(view)?.outline;
        let Some(doc) = shown(project, view)? else { return Ok(rows.iter().copied().map(ListRow::gone).collect()) };
        let (known, document) = (outline_of(doc), doc.document());
        let filter = search.filter();
        let mut matching = (!filter.is_empty()).then(|| Matching::new(filter, &known, document));
        let selected = selected(project, view)?;
        let mut row = |row: u32| {
            let node = views.outline_rows.of(row).filter(|node| node.doc == doc.id);
            let node = node.filter(|node| known.outline.contains(&node.place));
            let Some(node) = node else { return ListRow::gone(row) };
            let above = above(views, &node);
            let (label, class) = (known.outline.label(document, &node.place), type_of(document, &node.place));
            let is_cycle = above.contains(&node.place);
            let children = match is_cycle || above.len() >= DEEPEST {
                true => Arc::default(),
                false => known.children(document, &node.place),
            };
            let open = match &mut matching {
                // Rows that lead to nothing are as if there were none below them
                Some(matching) => children.iter().any(|child| matching.has(child, above.len() + 1)).then_some(true),
                None => (!children.is_empty()).then(|| is_open(state, row, node.parent)),
            };
            let is_selected = match &selected {
                // One that something else selected has its first row for it
                Some(Outlined { place, row: known, .. }) => known.map_or(*place == node.place, |known| known == row),
                None => false,
            };
            let cells = vec![
                if is_cycle { text(project, "HAVOK_OutlineView_Cycle", &[&label]) } else { label.clone() },
                if class == label { String::new() } else { class },
                flag(is_cycle),
            ];
            ListRow {
                depth: above.len().min(usize::from(u8::MAX)) as u8,
                open,
                selected: is_selected,
                active: is_selected,
                ..ListRow::new(row, cells)
            }
        };
        Ok(rows.iter().map(|id| row(*id)).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let Args { editor, view, .. } = args(of)?;
        let view = HistoryId { editor: editor.id(), view };
        let Some(row) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
        if selection.mode != SelectMode::Replace {
            return Ok(());
        }
        let views = project.parts.get::<HavokViews>()?;
        let gone = || AppError::not_found("The object isn't in the file any more");
        let doc = shown(project, view)?.ok_or_else(gone)?;
        let node = views.outline_rows.of(row).filter(|node| node.doc == doc.id).ok_or_else(gone)?;
        if above(views, &node).contains(&node.place) {
            return Ok(());
        }
        let moment = doc.moment();
        project.take_back()?;
        let state = project.parts.get_mut::<HavokViews>()?.get_mut(view)?;
        state.outline.selected = Some(Selected { row: Some(row), place: node.place, moment });
        emit(project, view, ViewChange::Selection);
        Ok(())
    }
}

/// The objects that a row is under.
pub(crate) fn above(views: &HavokViews, node: &Node) -> Vec<Place> {
    let mut above = Vec::new();
    let mut parent = node.parent;
    while let Some(node) = parent.and_then(|row| views.outline_rows.of(row)) {
        above.push(node.place);
        parent = node.parent;
    }
    above
}
