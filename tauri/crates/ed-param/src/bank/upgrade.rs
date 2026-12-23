//! Brings the project's params to another version of the game, for the Param Upgrader.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_containers::DcxType;
use sb_contract::list::SelectMode;
use sb_contract::{AppError, DocId, Project, Result};
use sb_edit::{DocKey, Edit, Replaced, UnsavedRule};
use sb_io::encoding::to_lower_invariant;
use sb_params::Param;

use super::doc::Origin;
use super::files::{Kind, ParamFile};
use super::{Bank, ParamBanks, ParamDoc, Which};
use crate::edit_core::{Clipboard, ParamViews, HISTORY};

impl Bank {
    /// The params that are in its regulation, each with a copy that stays as it is. None for a game without one.
    pub fn regulation_params(&self) -> impl Iterator<Item = (&ParamDoc, Arc<Param>)> {
        let is_regulation = |file: &ParamFile| file.kind == Kind::Regulation;
        let docs = self.docs().filter(move |doc| self.files.get(doc.origin.file).is_some_and(is_regulation));
        docs.map(|doc| (doc, doc.shared().clone()))
    }
}

/// Puts these params in the place of all that are in the project's regulation, which gets this version. Params of other
/// files stay as they are, unless one of these has their name. The next save starts from the game's regulation.
///
/// Rows whose ID was there before keep their id. Everything is unsaved afterwards and can't be undone. After an error the
/// project is as it was.
pub fn replace_regulation(project: &mut Project, params: IndexMap<String, Arc<Param>>, version: u64) -> Result<()> {
    // It would be in the rows that are compared below
    project.take_back()?;
    let banks = project.parts.get::<ParamBanks>()?;
    let (old, vanilla) = (banks.primary.docs.clone(), banks.vanilla.docs.clone());
    let file = banks.primary.files.iter().position(|file| file.kind == Kind::Regulation);
    let file = file.ok_or_else(|| AppError::internal("The project has no regulation"))?;

    let is_new = |name: &&String| !old.contains_key(&to_lower_invariant(name));
    let opened = open(project, params.keys().filter(is_new))?;
    let mut docs = IndexMap::with_capacity(old.len());
    let mut new_rows = Vec::new();
    for (name, param) in params {
        let key = to_lower_invariant(&name);
        // As in the file that the next save starts from
        let file_type = vanilla.get(&key).and_then(|doc| doc.origin.file_type.clone());
        let origin = Origin { file, file_type, compression: DcxType::None };
        let mut doc = match old.get(&key) {
            Some(doc) => doc.clone(),
            None => ParamDoc::new(name.clone(), Param::default(), origin.clone()),
        };
        doc.origin = origin;
        doc.id = opened.get(&name).copied().unwrap_or(doc.id);
        let (doc, rows) = doc.with_param(param, |count| project.ids(count));
        new_rows.push((rows, doc.id));
        docs.insert(key, doc);
    }

    let ids: Vec<_> = docs.values().map(|doc| doc.id).collect();
    let (stays, gone): (Vec<_>, Vec<_>) =
        old.into_iter().filter(|(key, _)| !docs.contains_key(key)).partition(|(_, doc)| doc.origin.file != file);
    let removed_rows = removed_rows(project, &docs);
    docs.extend(stays);
    let replaced = project.replace(&ids, |project| {
        let banks = project.parts.get_mut::<ParamBanks>()?;
        banks.primary.docs = docs;
        banks.primary.version = version;
        banks.start_from_vanilla = true;
        banks.places.retain(|_, (which, _)| *which != Which::Primary);
        let places = banks.primary.docs.values().enumerate();
        banks.places.extend(places.map(|(index, doc)| (doc.id, (Which::Primary, index))));
        for (rows, doc) in new_rows {
            banks.blocks.insert(rows, doc);
        }
        let places = &banks.places;
        banks.blocks.retain(|doc| places.contains_key(doc));
        Ok(Replaced::Unsaved)
    });
    if let Err(error) = replaced {
        close(project, opened.into_values())?;
        return Err(error);
    }

    // The fields of the copied rows can be somewhere else now
    project.parts.remove::<Clipboard>();
    ParamViews::deselect(project, &removed_rows);
    if !gone.is_empty() {
        close(project, gone.into_iter().map(|(_, doc)| doc.id))?;
        forget_gone(project)?;
    }
    Ok(())
}

/// No view may lead to a param that is gone. What is selected in the others stays.
fn forget_gone(project: &mut Project) -> Result<()> {
    let Some(views) = project.parts.remove::<ParamViews>() else { return Ok(()) };
    let selected: Vec<_> =
        views.open_views().map(|(number, view)| (number, view.rows().to_vec(), view.active_row())).collect();
    let banks = project.parts.get::<ParamBanks>()?;
    let views = views.moved(banks, banks);
    project.parts.insert(views);
    for (number, rows, active) in selected {
        ParamViews::update(project, number, |view| {
            if view.param().is_some() && !rows.is_empty() {
                view.select(&rows, SelectMode::Replace, active);
            }
        })?;
    }
    ParamViews::announce(project);
    Ok(())
}

/// All of them or none.
fn open<'a>(project: &mut Project, names: impl Iterator<Item = &'a String>) -> Result<HashMap<String, DocId>> {
    let mut opened = HashMap::new();
    for name in names {
        match project.open_doc(DocKey::new(HISTORY.editor, name), UnsavedRule::Differs) {
            Ok(doc) => drop(opened.insert(name.clone(), doc)),
            Err(error) => {
                close(project, opened.into_values())?;
                return Err(error);
            }
        }
    }
    Ok(opened)
}

fn close(project: &mut Project, docs: impl IntoIterator<Item = DocId>) -> Result<()> {
    docs.into_iter().try_for_each(|doc| project.close_doc(doc).map(drop))
}

/// The rows of the project's params that the new ones don't have.
fn removed_rows(project: &Project, docs: &IndexMap<String, ParamDoc>) -> Vec<u32> {
    let Ok(banks) = project.parts.get::<ParamBanks>() else { return Vec::new() };
    let removed = docs.iter().filter_map(|(key, doc)| {
        let old = banks.primary.docs.get(key)?;
        let kept: HashSet<_> = doc.rows().iter().collect();
        Some(old.rows().iter().filter(|row| !kept.contains(row)).copied().collect::<Vec<_>>())
    });
    removed.flatten().collect()
}
