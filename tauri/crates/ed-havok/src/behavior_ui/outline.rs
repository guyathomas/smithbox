//! `behavior/outline`: the generators and states of a behavior as a tree, without the objects between them
//! (`HavokOutlineView.cs`).

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{ListRow, ListSource, Project, Registry, Result, VanillaStatus};
use sb_core::filter::{Candidate, Filter};
use sb_settings::Settings;
use serde::Deserialize;
use serde_json::Value as Json;
use ts_rs::TS;

use super::state::{change, select_node};
use super::Shown;
use crate::behavior_core::{is_modifier, Behavior};
use crate::doc_model::{gone, Place};
use crate::editor_ui::{above, args, flag, text, Node, Search};

pub(super) fn register(r: &mut Registry) {
    r.list("behavior/outline", Arc::new(Tree));
    r.edit("behavior/outline/open", |project, args: OpenBehaviorNode| {
        change(project, args.view, |state| _ = state.folds.insert(args.row, args.open))
    });
}

/// Opens or closes a row of the outline.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct OpenBehaviorNode {
    view: u32,
    row: u32,
    open: bool,
}

/// As deep as C# goes.
const DEEPEST: usize = 128;
/// A search opens everything, and nodes can be shared any number of times.
const MOST: usize = 50_000;

/// `{ view, text, exact }`. Cells: the label, a word for what it is, from how many places it is referred to when these are several,
/// `1` for a node that is also above itself, `1` for a modifier, `1` for one that is turned off, and the id of the object.
struct Tree;

#[derive(Deserialize)]
struct Args {
    view: u32,
    #[serde(flatten)]
    search: Search,
}

/// The nodes below each that was asked for.
#[derive(Default)]
struct Known(Mutex<HashMap<Place, Arc<[Place]>>>);

/// The rows of a tree, for one answer.
struct Lines<'a> {
    shown: &'a Shown<'a>,
    behavior: Behavior<'a>,
    known: Arc<Known>,
    has_modifiers: bool,
    filter: Filter,
    /// Whether a node or one below it matches.
    found: HashMap<Place, bool>,
    rows: Vec<u32>,
}

impl<'a> Lines<'a> {
    fn new(shown: &'a Shown<'a>, search: &Search) -> Self {
        let settings = shown.project.shared.get::<Settings>();
        Self {
            shown,
            behavior: shown.behavior(),
            known: shown.doc.by_structure(|_| Known::default()),
            has_modifiers: settings.behavior_editor.BehaviorEditor_Outline_Show_Modifiers,
            filter: search.filter(),
            found: HashMap::new(),
            rows: Vec::new(),
        }
    }

    fn is_modifier(&self, node: &Place) -> bool {
        self.behavior.record(node).is_some_and(is_modifier)
    }

    /// The nodes below one. A modifier has those of its list, and a modifier generator its modifier.
    fn children(&self, node: &Place) -> Vec<Place> {
        let document = self.behavior.document;
        if self.is_modifier(node) {
            return node.targets_in(document, "modifiers").into_iter().flatten().collect();
        }
        let known = self.known.0.lock().get(node).cloned();
        let children = known.unwrap_or_else(|| {
            let children: Arc<[Place]> = self.behavior.outline_children(node).into();
            self.known.0.lock().insert(node.clone(), children.clone());
            children
        });
        let modifier = match self.has_modifiers && self.behavior.class_name(node) == "hkbModifierGenerator" {
            true => node.target_in(document, "modifier"),
            false => None,
        };
        children.iter().cloned().chain(modifier).collect()
    }

    fn label(&self, node: &Place) -> String {
        match self.is_modifier(node) {
            true => {
                let name = self.behavior.text(node, "name");
                if name.is_empty() { self.behavior.class_name(node) } else { name }.to_owned()
            }
            false => self.behavior.outline_label(node),
        }
    }

    fn status(&self, node: &Place) -> VanillaStatus {
        self.shown.changes().map_or(VanillaStatus::None, |changes| changes.object(node))
    }

    fn has_match(&mut self, node: &Place, depth: usize) -> bool {
        if let Some(found) = self.found.get(node) {
            return *found;
        }
        // First, so that a cycle counts as no match
        self.found.insert(node.clone(), false);
        let label = self.label(node);
        let found = self.filter.matches(&Candidate::new(&label).status(&|| self.status(node)))
            || depth < DEEPEST && self.children(node).iter().any(|child| self.has_match(child, depth + 1));
        self.found.insert(node.clone(), found);
        found
    }

    fn is_open(&self, row: u32, parent: Option<u32>) -> bool {
        self.shown.state.folds.get(&row).copied().unwrap_or(parent.is_none())
    }

    fn add(&mut self, parent: Option<u32>, node: &Place, above: &mut Vec<Place>) {
        let is_searched = !self.filter.is_empty();
        if self.rows.len() >= MOST || is_searched && !self.has_match(node, above.len()) {
            return;
        }
        let row = self.shown.row(parent, node);
        self.rows.push(row);
        if (is_searched || self.is_open(row, parent)) && above.len() < DEEPEST && !above.contains(node) {
            above.push(node.clone());
            for child in self.children(node) {
                self.add(Some(row), &child, above);
            }
            above.pop();
        }
    }
}

impl ListSource for Tree {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let Args { view, search } = args(of)?;
        let Some(shown) = Shown::of(project, view)? else { return Ok(ListContent::default()) };
        let mut lines = Lines::new(&shown, &search);
        for graph in &shown.symbols.graphs {
            lines.add(None, graph, &mut Vec::new());
        }
        Ok(ListContent { rows: lines.rows, docs: vec![shown.doc.id] })
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let Args { view, search } = args(of)?;
        let Some(shown) = Shown::of(project, view)? else {
            return Ok(rows.iter().copied().map(ListRow::gone).collect());
        };
        let mut lines = Lines::new(&shown, &search);
        let (changes, selected) = (shown.changes()?, shown.node());
        let mut row = |row: u32| {
            let node = shown.views.outline_rows.of(row).filter(|node| node.doc == shown.doc.id);
            let Some(node) = node.filter(|node| shown.is_there(&node.place)) else { return ListRow::gone(row) };
            let above = above(shown.views, &node);
            let Node { parent, place, .. } = node;
            let (label, is_modifier, is_cycle) =
                (lines.label(&place), lines.is_modifier(&place), above.contains(&place));
            let children = if is_cycle || above.len() >= DEEPEST { Vec::new() } else { lines.children(&place) };
            let open = match lines.filter.is_empty() {
                true => (!children.is_empty()).then(|| lines.is_open(row, parent)),
                // Rows that lead to nothing are as if there were none below them
                false => children.iter().any(|child| lines.has_match(child, above.len() + 1)).then_some(true),
            };
            let shared = shown.symbols.parents(&place).len();
            let is_off = is_modifier && lines.behavior.is_modifier_enabled(&place) == Some(false);
            let cells = vec![
                if is_cycle { text(project, "HAVOK_OutlineView_Cycle", &[&label]) } else { label },
                lines.behavior.outline_tag(&place).to_owned(),
                if shared > 1 && !is_modifier { shared.to_string() } else { String::new() },
                flag(is_cycle),
                flag(is_modifier),
                flag(is_off),
                shown.id(&place).to_string(),
            ];
            let is_selected = selected.as_ref().is_some_and(|(selected, _)| *selected == row);
            ListRow {
                depth: above.len().min(usize::from(u8::MAX)) as u8,
                open,
                vanilla: changes.object(&place),
                selected: is_selected,
                active: is_selected,
                ..ListRow::new(row, cells)
            }
        };
        Ok(rows.iter().map(|id| row(*id)).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let Args { view, .. } = args(of)?;
        let Some(row) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
        if selection.mode != SelectMode::Replace {
            return Ok(());
        }
        let shown = Shown::need(project, view)?;
        let node = shown.views.outline_rows.of(row).filter(|node| node.doc == shown.doc.id).ok_or_else(gone)?;
        if above(shown.views, &node).contains(&node.place) {
            return Ok(());
        }
        select_node(project, view, row, node.place)
    }
}
