//! ProjectileListView.cs
use std::collections::HashSet;
use std::sync::Arc;

use ed_param::bank::{ParamBanks, ParamDoc};
use ed_param::edit_core::{Clipboard, DeleteRows, PastePlace, HISTORY};
use ed_param::ui_shell_lists::{rows_text, RowText};
use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{AppError, ChangedIds, Changes, DocId, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use crate::projectile_sim::{ProjectileParams, Simulator};

pub(super) fn register(r: &mut Registry) {
    r.list("projectile/rows", Arc::new(Rows));
    r.query("projectile/rows/selection", selection);
    r.edit("projectile/rows/list", |project, Listed { param }| {
        let _ = get(project, param)?;
        project.parts.get::<Simulator>()?.set_rows(project, HashSet::new());
        Ok(())
    });
    r.edit("projectile/rows/select-all", |project, args: Shown| {
        let doc = get(project, args.param)?;
        let rows = found(project, doc, &args)?;
        if let Some(&first) = rows.first() {
            let simulator = project.parts.get::<Simulator>()?;
            let (active, mut selected) = simulator.rows(project, doc)?;
            if !active.is_some_and(|row| rows.contains(&row)) {
                simulator.select(project, first)?;
                selected.clear();
            }
            selected.extend(rows);
            simulator.set_rows(project, selected);
        }
        Ok(())
    });
    r.edit("projectile/rows/delete", delete);
    r.edit("projectile/rows/paste", paste);
    r.query("projectile/rows/text", |project, args: AsText| {
        let doc = get(project, args.param)?;
        let rows = selected(project, doc)?.0;
        Ok(rows_text(doc, &rows, args.text))
    });
}

struct Rows;

#[derive(Deserialize, TS)]
pub struct Listed {
    pub param: DocId,
}

#[derive(Deserialize, TS)]
pub struct Shown {
    pub param: DocId,
    pub text: String,
    pub exact: bool,
}

#[derive(Deserialize, TS)]
pub struct AsText {
    pub param: DocId,
    pub text: RowText,
}

#[derive(Deserialize, TS)]
pub struct Paste {
    pub param: DocId,
    pub place: PastePlace,
    pub select: bool,
}

#[derive(Serialize, TS)]
pub struct Selection {
    pub total: usize,
    pub rows: Vec<u32>,
    pub active: Option<u32>,
    pub id: Option<i32>,
    pub name: String,
    pub version: u32,
    pub docs: Vec<DocId>,
}

fn parsed(args: &Json) -> Result<Shown> {
    Shown::deserialize(args).map_err(|error| AppError::invalid(format!("The projectile list is invalid: {error}")))
}

fn get(project: &Project, param: DocId) -> Result<&ParamDoc> {
    ProjectileParams::of(project)?
        .shown()
        .into_iter()
        .find(|doc| doc.id == param)
        .ok_or_else(|| AppError::not_found("The bullet or spell param is no longer loaded"))
}

fn found(project: &Project, doc: &ParamDoc, args: &Shown) -> Result<Vec<u32>> {
    let banks = project.parts.get::<ParamBanks>()?;
    let filter = Filter::parse(args.text.trim(), args.exact);
    let mut rows = Vec::new();
    for (index, row) in doc.param().rows().iter().enumerate() {
        let uid = doc.row_uid(index);
        let id = row.id.to_string();
        let status = || banks.status(uid);
        let candidate = Candidate::new(&id).alias(row.name.as_deref().unwrap_or_default()).status(&status);
        if filter.matches(&candidate) {
            rows.push(uid);
        }
    }
    Ok(rows)
}

/// Selection in displayed param order. A deselected active row is the
/// fallback for commands when Ctrl+click removed the last selected row.
fn selected(project: &Project, doc: &ParamDoc) -> Result<(Vec<u32>, Option<u32>)> {
    let (active, selected) = project.parts.get::<Simulator>()?.rows(project, doc)?;
    let rows = if selected.is_empty() {
        active.into_iter().collect()
    } else {
        let mut rows: Vec<_> = selected.into_iter().collect();
        rows.sort_unstable_by_key(|uid| doc.index(*uid));
        rows
    };
    Ok((rows, active))
}

fn selection(project: &Project, Listed { param }: Listed) -> Result<Selection> {
    let doc = get(project, param)?;
    let (rows, active) = selected(project, doc)?;
    let source = active.filter(|row| rows.contains(row)).or_else(|| rows.first().copied());
    let row = source.and_then(|uid| doc.index(uid)).map(|i| &doc.param().rows()[i]);
    Ok(Selection {
        total: doc.param().rows().len(),
        rows,
        active,
        id: row.map(|row| row.id),
        name: row.and_then(|row| row.name.clone()).unwrap_or_default(),
        docs: vec![doc.id],
        version: project.version(),
    })
}

impl ListSource for Rows {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = parsed(args)?;
        let doc = get(project, args.param)?;
        Ok(ListContent { rows: found(project, doc, &args)?, docs: vec![doc.id] })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let doc = get(project, parsed(args)?.param)?;
        let banks = project.parts.get::<ParamBanks>()?;
        let (active, selected) = project.parts.get::<Simulator>()?.rows(project, doc)?;
        Ok(ids
            .iter()
            .map(|&uid| {
                let Some(index) = doc.index(uid) else { return ListRow::gone(uid) };
                let row = &doc.param().rows()[index];
                ListRow {
                    selected: selected.contains(&uid),
                    active: active == Some(uid),
                    vanilla: banks.status(uid),
                    ..ListRow::new(uid, vec![row.id.to_string(), row.name.clone().unwrap_or_default()])
                }
            })
            .collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let doc = get(project, parsed(args)?.param)?;
        let simulator = project.parts.get::<Simulator>()?;
        let (active, mut selected) = simulator.rows(project, doc)?;
        let ids: Vec<_> = selection.ids.into_iter().filter(|uid| doc.index(*uid).is_some()).collect();
        if ids.is_empty() {
            if selection.mode == SelectMode::Replace && selection.active.is_none() {
                simulator.clear(project);
            }
            return Ok(());
        }
        if selection.mode == SelectMode::Replace && selection.active.is_none() {
            // VirtualList's Select All keeps selected rows outside the filter
            // when the anchor still belongs to the visible list.
            if !active.is_some_and(|uid| ids.contains(&uid)) {
                simulator.select(project, ids[0])?;
                selected.clear();
            }
            selected.extend(ids);
            simulator.set_rows(project, selected);
            return Ok(());
        }
        if active.is_none()
            || (selection.mode == SelectMode::Toggle && selected.is_empty())
            || selection.mode == SelectMode::Replace
        {
            let row = active
                .filter(|uid| ids.contains(uid))
                .or(selection.active.filter(|uid| ids.contains(uid)))
                .unwrap_or(ids[0]);
            simulator.select(project, row)?;
            selected.clear();
        }
        for uid in ids {
            if selection.mode != SelectMode::Toggle || !selected.remove(&uid) {
                selected.insert(uid);
            }
        }
        simulator.set_rows(project, selected);
        Ok(())
    }
}

fn delete(project: &mut Project, args: Shown) -> Result<Option<Changes>> {
    project.take_back()?;
    let doc = get(project, args.param)?;
    let rows = selected(project, doc)?.0;
    if rows.is_empty() {
        return Ok(None);
    }
    let listed = found(project, doc, &args)?;
    let gone: HashSet<_> = rows.iter().copied().collect();
    let first = listed.iter().position(|row| gone.contains(row));
    let last = listed.iter().rposition(|row| gone.contains(row));
    let next =
        first.zip(last).and_then(|(first, last)| listed.get(last + 1).or_else(|| listed[..first].last())).copied();
    let action = DeleteRows::new(project, doc.id, rows, None);
    let changes = project.execute(HISTORY, Box::new(action))?;
    let simulator = project.parts.get::<Simulator>()?;
    if let Some(uid) = next {
        simulator.select(project, uid)?;
    } else {
        simulator.set_rows(project, HashSet::new());
        // If the active row survived outside this filter, keep simulating it.
        let _ = simulator.rows(project, get(project, args.param)?)?;
    }
    Ok(Some(changes))
}

fn paste(project: &mut Project, args: Paste) -> Result<Changes> {
    project.take_back()?;
    let doc = get(project, args.param)?;
    let rows = selected(project, doc)?.0;
    let action = Clipboard::paste_into(project, Some(doc.id), &rows, &args.place)?;
    let changes = project.execute(HISTORY, Box::new(action))?;
    if let (true, ChangedIds::These(uids)) = (args.select, &changes.ids) {
        if let Some(&first) = uids.first() {
            let simulator = project.parts.get::<Simulator>()?;
            simulator.select(project, first)?;
            simulator.set_rows(project, uids.iter().copied().collect());
        }
    }
    Ok(changes)
}
