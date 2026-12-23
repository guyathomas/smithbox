//! The conflicts of the last check, as a tree by param.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, ListRow, ListSource, Project, Result};
use sb_settings::Localization;
use serde::Deserialize;
use serde_json::Value as Json;

use super::commands::Upgrades;
use super::diff::RowKey;
use super::merge::{Conflict, FieldConflict};
use super::shown;
use crate::bank::ParamBanks;
use crate::edit_core::{navigate, ParamViews};

/// In the order they are shown: each param with its conflicts behind it.
pub struct ConflictTree {
    entries: Vec<Entry>,
    /// The id of the first one. The others follow.
    first: u32,
    count: usize,
    selected: Option<u32>,
}

enum Entry {
    Param { name: String, count: usize },
    Row { row: RowKey, version: u64, field: Option<FieldConflict> },
}

impl ConflictTree {
    pub fn new(conflicts: Vec<Conflict>, ids: impl FnOnce(u32) -> Range<u32>) -> Self {
        let count = conflicts.len();
        let mut params: BTreeMap<(String, String), Vec<Conflict>> = BTreeMap::new();
        for conflict in conflicts {
            params.entry((conflict.param.to_lowercase(), conflict.param.clone())).or_default().push(conflict);
        }
        let mut entries = Vec::new();
        for ((_, name), conflicts) in params {
            entries.push(Entry::Param { name, count: conflicts.len() });
            for Conflict { version, row, fields, .. } in conflicts {
                match fields.is_empty() {
                    true => entries.push(Entry::Row { row, version, field: None }),
                    false => {
                        entries.extend(fields.into_iter().map(|field| Entry::Row { row, version, field: Some(field) }));
                    }
                }
            }
        }
        Self { first: ids(entries.len() as u32).start, entries, count, selected: None }
    }

    /// How many rows, also when several fields of one are in the tree.
    pub fn count(&self) -> usize {
        self.count
    }

    fn index(&self, id: u32) -> Option<usize> {
        id.checked_sub(self.first).map(|index| index as usize).filter(|index| *index < self.entries.len())
    }

    /// The params, and what is in those that are open.
    fn ids(&self, open: &HashSet<u32>) -> Vec<u32> {
        let mut is_shown = false;
        let shown = (self.first..).zip(&self.entries).filter(|(id, entry)| match entry {
            Entry::Param { .. } => {
                is_shown = open.contains(id);
                true
            }
            Entry::Row { .. } => is_shown,
        });
        shown.map(|(id, _)| id).collect()
    }

    fn row(&self, id: u32, open: &HashSet<u32>, words: &Localization) -> ListRow {
        match self.index(id).map(|index| &self.entries[index]) {
            None => ListRow::gone(id),
            Some(Entry::Param { name, count }) => ListRow {
                heading: true,
                open: Some(open.contains(&id)),
                ..ListRow::new(id, vec![format!("{name} ({count})")])
            },
            Some(Entry::Row { row, version, field }) => {
                let version = shown(*version);
                let text = match field {
                    None => words.format("PARAM_Upgrader_Conflict_Row", &[&row.id, &version]),
                    Some(FieldConflict { field, ours, old, new }) => {
                        words.format("PARAM_Upgrader_Conflict_Field", &[&row.id, field, &version, ours, old, new])
                    }
                };
                let is_selected = self.selected == Some(id);
                ListRow { depth: 1, selected: is_selected, active: is_selected, ..ListRow::new(id, vec![text]) }
            }
        }
    }

    /// The param and the row that a conflict is about.
    fn place(&self, id: u32) -> Option<(&str, RowKey)> {
        let index = self.index(id)?;
        let Entry::Row { row, .. } = self.entries[index] else { return None };
        let param = self.entries[..index].iter().rev().find_map(|entry| match entry {
            Entry::Param { name, .. } => Some(name.as_str()),
            Entry::Row { .. } => None,
        });
        Some((param?, row))
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ListArgs {
    /// Where a conflict that is selected shows its row.
    view: u32,
    /// The params whose conflicts are shown.
    open: HashSet<u32>,
}

/// The list `param/upgrade/conflicts`.
pub struct ConflictList;

fn parsed(args: &Json) -> Result<ListArgs> {
    ListArgs::deserialize(args).map_err(|error| AppError::invalid(format!("The list was opened wrongly: {error}")))
}

fn tree(project: &Project) -> Option<&ConflictTree> {
    Some(&Upgrades::get(project)?.check.as_ref()?.conflicts)
}

impl ListSource for ConflictList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let open = parsed(args)?.open;
        Ok(ListContent { rows: tree(project).map(|tree| tree.ids(&open)).unwrap_or_default(), docs: Vec::new() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let open = parsed(args)?.open;
        let words = project.shared.get::<Localization>();
        let row = |id: &u32| tree(project).map_or_else(|| ListRow::gone(*id), |tree| tree.row(*id, &open, &words));
        Ok(ids.iter().map(row).collect())
    }

    /// Shows the row in the view.
    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let view = parsed(args)?.view.to_string();
        let place = selection.active.and_then(|id| Some((id, tree(project)?.place(id)?)));
        let Some((id, (param, row))) = place else { return Ok(()) };
        let param = param.to_owned();
        let check = Upgrades::get_mut(project).check.as_mut();
        check.into_iter().for_each(|check| check.conflicts.selected = Some(id));

        navigate(project, &["select", &view, &param])?;
        // A link would lead to the first row with the ID
        let doc = project.parts.get::<ParamBanks>()?.primary.get(&param);
        let row = doc.and_then(|doc| Some(doc.row_uid(doc.rows_with_id(row.id).nth(row.index as usize)?)));
        let view = project.parts.get::<ParamViews>()?.active();
        ParamViews::update(project, view, |view| view.select_row(row))
    }
}
