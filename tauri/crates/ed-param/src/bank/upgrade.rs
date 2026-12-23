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
use super::files::{has_extension, stem, Kind, ParamFile};
use super::{Bank, ParamBanks, ParamDoc, Which};
use crate::edit_core::{Clipboard, ParamView, ParamViews, HISTORY};

impl Bank {
    /// The params that are in its regulation, each with a copy that stays as it is. None for a game without one.
    pub fn regulation_params(&self) -> impl Iterator<Item = (&ParamDoc, Arc<Param>)> {
        let is_regulation = |file: &ParamFile| file.kind == Kind::Regulation;
        let docs = self.docs().filter(move |doc| self.files.get(doc.origin.file).is_some_and(is_regulation));
        docs.map(|doc| (doc, doc.shared().clone()))
    }
}

/// `EquipParamWeapon` for `N:\...\EquipParamWeapon.param`, the name of a file in a regulation. `None` when it is no param.
pub fn param_name(path: &str) -> Option<&str> {
    has_extension(path, ".param").then(|| stem(path))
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
    ParamViews::deselect_ids(project, &removed_rows);
    if !gone.is_empty() {
        let gone: Vec<_> = gone.into_iter().map(|(_, doc)| doc.id).collect();
        close(project, gone.iter().copied())?;
        forget(project, &gone)?;
    }
    Ok(())
}

/// No view may lead to a param that is gone. One that does forgets what is selected, but for the param it shows. The others
/// stay as they are.
fn forget(project: &mut Project, gone: &[DocId]) -> Result<()> {
    let Ok(views) = project.parts.get::<ParamViews>() else { return Ok(()) };
    let leading = views.open_views().filter(|(_, view)| leads_to(view, gone));
    let leading: Vec<_> = leading.map(|(number, _)| number).collect();
    if leading.is_empty() {
        return Ok(());
    }
    let banks = project.parts.get::<ParamBanks>()?;
    let without = views.clone().moved(banks, banks);
    for number in leading {
        let new = without.get(number)?.clone();
        ParamViews::update(project, number, |view| {
            let old = std::mem::replace(view, new);
            view.select(old.rows(), SelectMode::Replace, old.active_row());
            view.set_compare_row(old.compare_row());
        })?;
    }
    ParamViews::announce(project);
    Ok(())
}

/// Whether a view shows one of these params, or did and Back goes there.
fn leads_to(view: &ParamView, docs: &[DocId]) -> bool {
    let mut view = view.clone();
    loop {
        if view.param().is_some_and(|param| docs.contains(&param)) {
            return true;
        }
        if !view.can_go_back() {
            return false;
        }
        view.back(|_| true);
    }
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

/// The rows of the project's params that the new ones don't have, with their IDs.
fn removed_rows(project: &Project, docs: &IndexMap<String, ParamDoc>) -> HashMap<u32, i32> {
    let Ok(banks) = project.parts.get::<ParamBanks>() else { return HashMap::new() };
    let removed = docs.iter().filter_map(|(key, doc)| {
        let old = banks.primary.docs.get(key)?;
        let kept: HashSet<_> = doc.rows().iter().collect();
        let old = old.rows().iter().zip(old.param().rows()).map(|(row, data)| (*row, data.id));
        Some(old.filter(|(row, _)| !kept.contains(row)).collect::<Vec<_>>())
    });
    removed.flatten().collect()
}
