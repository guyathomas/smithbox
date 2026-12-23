//! The search through all materials and the edit of everything it found (`MatSearchTool.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{AppError, DocId, Part, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::names::culture_order;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::{gone, MaterialBank};
use crate::edit::{history, EditMaterials, FileChange, MaterialViews};
use crate::material::{
    is_blank, replace_in_path, short_name, Change, EntryField, EntryList, EntryRef, Field, FieldValue, MaterialQuery,
    ValueOperation,
};

/// More results than this aren't given to the page, but an edit of the results is for all of them.
const MOST: usize = 20000;

pub fn register(r: &mut Registry) {
    r.task("material/search", |cx, args| search(&cx, args));
    r.edit("material/search/edit-values", edit_values);
    r.edit("material/search/edit-paths", edit_paths);
}

/// What the last search of each view found, for the edits of that.
#[derive(Debug, Default)]
pub(crate) struct LastSearches(Mutex<HashMap<u32, Arc<Vec<Found>>>>);

impl Part for LastSearches {}

impl LastSearches {
    /// For a view that is closed: the next one that is opened can get its number.
    pub(crate) fn forget(&self, view: u32) {
        self.0.lock().remove(&view);
    }
}

/// A param, sampler or texture that was found. Its index can have changed since, so its name is kept too.
#[derive(Debug, Clone)]
struct Found {
    file: u32,
    list: EntryList,
    index: usize,
    name: Box<str>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SearchMaterials {
    /// Its kind of binders is searched, and `edit-values` and `edit-paths` in this view are for the results.
    pub view: u32,
    /// Null searches all of them.
    pub binder: Option<DocId>,
    pub query: MaterialQuery,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct SearchResults {
    /// How many there are in all. Of more than 20000 only the first ones are in `hits`.
    pub total: usize,
    /// In how many materials they are.
    pub materials: usize,
    /// How many of them are params, whose values can be edited together.
    pub params: usize,
    /// How many are samplers or textures, whose paths can be edited together.
    pub paths: usize,
    pub hits: Vec<SearchHit>,
}

/// A material, or an entry in one when the search was for entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct SearchHit {
    pub file: u32,
    /// The name of the entry, for the search above the properties. Null for a material.
    pub entry: Option<String>,
    pub label: String,
}

fn search(cx: &TaskContext, args: SearchMaterials) -> Result<SearchResults> {
    let SearchMaterials { view, binder, query } = args;
    if !query.has_any() {
        return Err(AppError::invalid("There is nothing to search for"));
    }
    cx.read(|project| {
        let bank = project.parts.get::<MaterialBank>()?;
        let source = project.parts.get::<MaterialViews>()?.get(view)?.source();
        let binders: Vec<_> = match binder {
            Some(binder) => vec![bank.binder(binder).ok_or_else(gone)?],
            None => {
                let mut binders: Vec<_> = bank.binders().iter().filter(|binder| binder.source == source).collect();
                binders.sort_by(|a, b| culture_order(a.path.as_str(), b.path.as_str()));
                binders
            }
        };
        let mut results = SearchResults { total: 0, materials: 0, params: 0, paths: 0, hits: Vec::new() };
        let mut found = Vec::new();
        for file in binders.iter().flat_map(|binder| binder.files()) {
            let name = short_name(&file.key);
            let Some(material) = file.material().filter(|material| query.matches_material(name, material)) else {
                continue;
            };
            let before = results.total;
            let mut add = |entry: Option<EntryRef>| {
                results.total += 1;
                if results.hits.len() < MOST {
                    let label = entry.map_or_else(|| name.to_owned(), |entry| format!("{name} · {}", describe(entry)));
                    let entry = entry.map(|entry| entry.name().to_owned());
                    results.hits.push(SearchHit { file: file.id, entry, label });
                }
            };
            if !query.matches_entries() {
                add(None);
            } else {
                for (list, index, entry) in material.entries().filter(|(_, _, entry)| query.matches_entry(*entry)) {
                    add(Some(entry));
                    found.push(Found { file: file.id, list, index, name: entry.name().into() });
                }
            }
            results.materials += usize::from(results.total > before);
        }
        results.params = found.iter().filter(|found| found.list == EntryList::Params).count();
        results.paths = found.len() - results.params;
        project.parts.get::<LastSearches>()?.0.lock().insert(view, Arc::new(found));
        Ok(results)
    })
}

fn describe(entry: EntryRef) -> String {
    match (entry.value(), entry.path()) {
        (Some(value), _) => format!("{} = {}", entry.name(), value.text()),
        (None, path) => format!("{} = {}", entry.name(), path.unwrap_or_default()),
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ReplaceValues {
    pub view: u32,
    pub operation: ValueOperation,
    /// One number for all components of a value, or one for each.
    pub input: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ReplacePaths {
    pub view: u32,
    /// In any case.
    pub find: String,
    pub replace: String,
}

/// What an edit of the results of a search did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub struct MassEdit {
    pub changed: usize,
    /// Those that the input doesn't fit, or that aren't there any more.
    pub skipped: usize,
}

/// Sets, adds to or multiplies the value of every param that the last search of the view found, in one step.
fn edit_values(project: &mut Project, args: ReplaceValues) -> Result<MassEdit> {
    if is_blank(&args.input) {
        return Err(AppError::invalid("There is no value to use"));
    }
    edit(project, args.view, EntryField::Value, "MAT_Action_Edit_Values", |entry| {
        Some(FieldValue::Value(entry.value()?.apply(args.operation, &args.input)?))
    })
}

/// Replaces a text in the path of every sampler or texture that the last search of the view found, in one step.
fn edit_paths(project: &mut Project, args: ReplacePaths) -> Result<MassEdit> {
    if args.find.is_empty() {
        return Err(AppError::invalid("There is no text to look for"));
    }
    edit(project, args.view, EntryField::Path, "MAT_Action_Edit_Paths", |entry| {
        Some(FieldValue::Text(replace_in_path(entry.path()?, &args.find, &args.replace)?))
    })
}

fn edit(
    project: &mut Project,
    view: u32,
    field: EntryField,
    step: &str,
    new_value: impl Fn(EntryRef) -> Option<FieldValue>,
) -> Result<MassEdit> {
    project.take_back()?;
    project.parts.get::<MaterialViews>()?.get(view)?;
    let found = project.parts.get::<LastSearches>()?.0.lock().get(&view).cloned().unwrap_or_default();
    let bank = project.parts.get::<MaterialBank>()?;
    let wanted = |found: &&Found| (found.list == EntryList::Params) == (field == EntryField::Value);
    let (mut changes, mut skipped, mut files) = (Vec::new(), 0, HashSet::new());
    // Of several entries with one name, each is changed once
    let mut places = HashSet::new();
    for found in found.iter().filter(wanted) {
        let mut change = || {
            let (.., material) = bank.material(found.file).ok()?;
            let is_it = |index: &usize| {
                let entry = material.entry(found.list, *index);
                entry.is_some_and(|entry| entry.name() == &*found.name)
                    && !places.contains(&(found.file, found.list, *index))
            };
            let index = match is_it(&found.index) {
                true => found.index,
                false => (0..material.len(found.list)?).find(is_it)?,
            };
            let value = new_value(material.entry(found.list, index)?)?;
            places.insert((found.file, found.list, index));
            Some(FileChange::Content(found.file, Change::Set(Field::Entry(found.list, index, field), value)))
        };
        match change() {
            Some(change) => {
                files.insert(found.file);
                changes.push(change);
            }
            None => skipped += 1,
        }
    }
    let result = MassEdit { changed: changes.len(), skipped };
    if result.changed > 0 {
        let step = project.shared.get::<Localization>().format(step, &[&files.len()]);
        project.execute(history(view), Box::new(EditMaterials::new(step, changes)))?;
    }
    Ok(result)
}
