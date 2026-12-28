//! The commands of the finders. The results stay here, and the page sees them through a list.

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, DocId, ListRow, ListSource, Part, Project, Registry, Result, TaskContext};
use sb_project::project_model::names::culture_order;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::search::{Finder, Hit, Prepared, Search};
use super::{parsed, show};
use crate::assets::{ParamAnnotation, ParamAssets};
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{ParamField, ParamViews};
use crate::search_engine::FieldSearch;
use crate::ui_fields::fields::paths;

pub fn register(r: &mut Registry) {
    r.task("param/find/run", |cx, args: Find| find(&cx, args.search, args.targets));
    r.task("param/find/value", |cx, args: FindValue| {
        let words = cx.shared().get::<Localization>();
        let wrong = |_| AppError::invalid(words.format("PARAM_Find_Error_Not_A_Value", &[&args.value]));
        find_value(&cx, sb_params::parse_integer(&args.value).map_err(wrong)?, args.first_only, args.targets)
    });
    r.query("param/find/state", |project, args: OfFinder| {
        let Some(found) = found(project, args.finder) else { return Ok(None) };
        let gone = found.hits.len() - found.there(project.parts.get()?).rows.len();
        Ok(Some(FindState { gone, ..found.state.clone() }))
    });
    r.query("param/find/params", |project, (): ()| {
        Ok(in_order(project.parts.get()?).into_iter().map(|doc| doc.name.clone()).collect::<Vec<_>>())
    });
    r.edit("param/find/clear", |project, args: OfFinder| {
        project.parts.get_or_default::<Finds>().last.remove(&args.finder);
        Ok(())
    });
    r.edit("param/find/go", |project, args: GoToHit| go(project, args.finder, args.run, args.hit));
    r.list("param/find", Arc::new(FindList));
}

/// So many results are listed. More are only counted.
const LISTED: usize = 100_000;

#[derive(Debug, Clone, Deserialize, TS)]
pub struct Find {
    pub search: Search,
    /// The names of the params to look in. Empty for all.
    #[serde(default)]
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FindValue {
    /// A whole number. A text, because it can be larger than the page's numbers.
    pub value: String,
    /// Only the first field of each row.
    #[serde(default)]
    pub first_only: bool,
    #[serde(default)]
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfFinder {
    pub finder: Finder,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct GoToHit {
    pub finder: Finder,
    /// The search the result is from. The answer is null when there was another since.
    pub run: u32,
    /// The id that the result has in the list.
    pub hit: u32,
}

/// Where a result is, now that the active view shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct HitPlace {
    pub view: u32,
    /// The path of the field in the fields panel. Null when the result is a row or a param, or the version of the params
    /// doesn't have the field.
    pub field: Option<String>,
}

/// The last search of a finder.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct FindState {
    /// For the list `param/find`. Each search has another.
    pub run: u32,
    pub search: Search,
    /// What was asked for, without the empty ones.
    pub targets: Vec<String>,
    /// Those of `targets` that there is no param for.
    pub unknown: Vec<String>,
    /// How many params were searched.
    pub params: usize,
    pub total: usize,
    /// How many of `total` were listed. The first ones.
    pub listed: usize,
    /// How many of those aren't in the list now, because their rows were deleted. It changes with the project's params.
    pub gone: usize,
}

struct Found {
    state: FindState,
    /// To tell that the params were loaded again since.
    searched: Option<DocId>,
    hits: Vec<Hit>,
    /// The result that was gone to last.
    chosen: Option<u32>,
}

impl Found {
    /// The results whose rows are there, by their places, and the params that they are in.
    fn there(&self, banks: &ParamBanks) -> ListContent {
        let mut content = ListContent::default();
        // Those of a param are one after the other
        let mut next = 0;
        for hits in self.hits.chunk_by(|a, b| a.doc == b.doc) {
            let first = next;
            next += hits.len() as u32;
            let Some(doc) = banks.doc(hits[0].doc) else { continue };
            let is_there = |hit: &Hit| hit.row.is_none_or(|row| doc.index(row).is_some());
            content.rows.extend((first..).zip(hits).filter(|(_, hit)| is_there(hit)).map(|(id, _)| id));
            content.docs.push(doc.id);
        }
        content
    }
}

/// What each finder found last.
#[derive(Default)]
pub(super) struct Finds {
    last: HashMap<Finder, Found>,
    runs: u32,
}

impl Part for Finds {}

fn found(project: &Project, finder: Finder) -> Option<&Found> {
    let found = project.parts.get::<Finds>().ok()?.last.get(&finder)?;
    let banks = project.parts.get::<ParamBanks>().ok()?;
    let is_current = found.searched.is_none_or(|doc| banks.doc(doc).is_some());
    is_current.then_some(found)
}

/// The project's params as lists show them.
pub(super) fn in_order(banks: &ParamBanks) -> Vec<&ParamDoc> {
    let mut docs: Vec<_> = banks.primary.docs().collect();
    docs.sort_by(|a, b| culture_order(&a.name, &b.name));
    docs
}

/// Chosen params by name.
pub(super) struct Targets {
    pub docs: Vec<DocId>,
    pub given: Vec<String>,
    pub unknown: Vec<String>,
}

impl Targets {
    /// Those of the project, in the order of their names. Blank names are left out, and without any it is every param.
    pub fn new(banks: &ParamBanks, names: &[String]) -> Self {
        let given: Vec<_> = names.iter().map(|name| name.trim().to_owned()).filter(|name| !name.is_empty()).collect();
        let unknown = given.iter().filter(|name| banks.primary.get(name).is_none()).cloned().collect();
        let wanted: Vec<_> = given.iter().filter_map(|name| Some(banks.primary.get(name)?.id)).collect();
        let is_wanted = |doc: &&ParamDoc| given.is_empty() || wanted.contains(&doc.id);
        let docs = in_order(banks).into_iter().filter(is_wanted).map(|doc| doc.id).collect();
        Self { docs, given, unknown }
    }
}

/// Searches the project's params. The result takes the place of the finder's last one, unless another search was started
/// after this one.
pub fn find(cx: &TaskContext, search: Search, targets: Vec<String>) -> Result<FindState> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("PARAM_Tools_Header_Data_Finders"));
    let language = cx.shared().get::<Settings>().param_editor.ParamEditor_Annotation_Language.clone();
    let (finder, prepared) = (search.finder(), Prepared::new(&search, &words)?);
    let (run, targets) = cx.edit(|project| {
        let targets = Targets::new(project.parts.get()?, &targets);
        let finds = project.parts.get_or_default::<Finds>();
        finds.runs += 1;
        Ok((finds.runs, targets))
    })?;

    let (mut hits, mut total) = (Vec::new(), 0);
    let mut add = |hit| {
        total += 1;
        if hits.len() < LISTED {
            hits.push(hit);
        }
    };
    for (done, doc) in targets.docs.iter().enumerate() {
        // Only looked up under the lock, so that the user can go on meanwhile
        let (doc, names) = cx.read(|project| param(project, *doc, &language, finder))?;
        cx.message(&doc.name);
        prepared.run(&doc, names.as_ref(), &mut add);
        cx.progress(done + 1, targets.docs.len())?;
    }

    let state = FindState {
        run,
        search,
        targets: targets.given,
        unknown: targets.unknown,
        params: targets.docs.len(),
        total,
        listed: hits.len(),
        gone: 0,
    };
    let found = Found { state: state.clone(), searched: targets.docs.first().copied(), hits, chosen: None };
    cx.edit(|project| {
        let finds = project.parts.get_or_default::<Finds>();
        if finds.last.get(&finder).is_none_or(|last| last.state.run < run) {
            finds.last.insert(finder, found);
        }
        Ok(())
    })?;
    Ok(state)
}

/// Finds a value, such as an ID or an event flag, in the fields of the project's params, for "Search for References" and
/// the like. The result is that of the finder of field values.
pub fn find_value(cx: &TaskContext, value: i64, first_only: bool, targets: Vec<String>) -> Result<FindState> {
    let search = Search::FieldValues {
        text: value.to_string(),
        range: false,
        start: String::new(),
        end: String::new(),
        first_only,
    };
    find(cx, search, targets)
}

/// The names of the fields come along when a search is for them.
fn param(project: &Project, doc: DocId, language: &str, of: Finder) -> Result<(ParamDoc, Option<ParamAnnotation>)> {
    let doc = project.parts.get::<ParamBanks>()?.doc(doc);
    let words = project.shared.get::<Localization>();
    let doc = doc.ok_or_else(|| AppError::conflict(words.get("PARAM_Find_Error_Loaded_Again")))?;
    let names = match of {
        Finder::FieldNames => annotation(project.parts.get()?, doc, language).cloned(),
        _ => None,
    };
    Ok((doc.clone(), names))
}

fn annotation<'a>(assets: &'a ParamAssets, doc: &ParamDoc, language: &str) -> Option<&'a ParamAnnotation> {
    assets.param_annotation(&doc.param().applied_paramdef()?.param_type, language)
}

/// Shows a result in the active view.
fn go(project: &mut Project, finder: Finder, run: u32, id: u32) -> Result<Option<HitPlace>> {
    let found = found(project, finder).filter(|found| found.state.run == run);
    let Some(hit) = found.and_then(|found| found.hits.get(id as usize)).copied() else { return Ok(None) };
    let banks = project.parts.get::<ParamBanks>()?;
    let Some(doc) = banks.doc(hit.doc).filter(|doc| hit.row.is_none_or(|row| doc.index(row).is_some())) else {
        return Ok(None);
    };
    let field = hit.field.and_then(|field| {
        let columns = doc.param().columns();
        let column = columns.iter().position(|column| column.field_index() == field as usize)?;
        paths(doc.param().applied_paramdef()?, columns).into_iter().nth(column)
    });
    if let Some(found) = project.parts.get_or_default::<Finds>().last.get_mut(&finder) {
        found.chosen = Some(id);
    }
    let view = show(project, hit.doc, hit.row)?;
    let current = project.parts.get::<ParamViews>()?.get(view)?;
    if let (Some(row), Some(index), Some(path)) = (current.active_row(), hit.field, field.as_ref()) {
        let filter = current.field_search();
        let hidden = !filter.is_empty()
            && FieldSearch::parse(filter, true).run(project, view, row).is_ok_and(|found| {
                !found.iter().any(|f| matches!(f, ParamField::Column(c) if c.field_index() == index as usize))
            });
        let request = project.new_id();
        ParamViews::update(project, view, |current| {
            if hidden {
                current.set_field_search("");
            }
            current.field_reveal = Some((request, row, path.clone()));
        })?;
    }
    Ok(Some(HitPlace { view, field }))
}

/// The arguments of the list `param/find`. The ids are the places of the results. Without a value or a name a cell is empty.
///
/// - `FieldNames`, `ValueSets`: param, field, its community name;
/// - `FieldValues`: param, row ID, row name, field, its community name, the value it has now;
/// - `RowNames`, `RowIds`: param, row ID, row name;
/// - `IdSets`: param.
///
/// Selecting a row goes to it, as `param/find/go` does, which also says which field it is.
#[derive(Debug, Clone, Copy, Deserialize)]
struct ListArgs {
    finder: Finder,
    run: u32,
}

struct FindList;

impl FindList {
    fn found<'a>(project: &'a Project, args: &Json) -> Result<Option<(&'a Found, Finder)>> {
        let ListArgs { finder, run } = parsed(args)?;
        Ok(found(project, finder).filter(|found| found.state.run == run).map(|found| (found, finder)))
    }
}

impl ListSource for FindList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let Some((found, _)) = Self::found(project, args)? else { return Ok(ListContent::default()) };
        Ok(found.there(project.parts.get()?))
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let Some((found, finder)) = Self::found(project, args)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let (banks, assets) = (project.parts.get::<ParamBanks>()?, project.parts.get::<ParamAssets>()?);
        let settings = project.shared.get::<Settings>();
        let language = &settings.param_editor.ParamEditor_Annotation_Language;
        let row = |id: &u32| {
            let cells = found.hits.get(*id as usize).and_then(|hit| {
                let doc = banks.doc(hit.doc)?;
                cells(finder, doc, annotation(assets, doc, language), hit)
            });
            let is_chosen = found.chosen == Some(*id);
            match cells {
                Some(cells) => ListRow { selected: is_chosen, active: is_chosen, ..ListRow::new(*id, cells) },
                None => ListRow::gone(*id),
            }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let ListArgs { finder, run } = parsed(args)?;
        let Some(hit) = selection.active.or(selection.ids.last().copied()) else { return Ok(()) };
        go(project, finder, run, hit).map(|_| ())
    }
}

fn cells(finder: Finder, doc: &ParamDoc, names: Option<&ParamAnnotation>, hit: &Hit) -> Option<Vec<String>> {
    let mut cells = vec![doc.name.clone()];
    let index = match hit.row {
        Some(row) => Some(doc.index(row)?),
        None => None,
    };
    if let Some(index) = index {
        let row = &doc.param().rows()[index];
        cells.extend([row.id.to_string(), row.name.clone().unwrap_or_default()]);
    }
    let Some(field) = hit.field else { return Some(cells) };
    let name = &doc.param().applied_paramdef()?.fields.get(field as usize)?.internal_name;
    let community_name = names.and_then(|names| names.fields.get(name)).map(|names| names.name.clone());
    cells.extend([name.clone(), community_name.unwrap_or_default()]);
    if let (Some(index), Finder::FieldValues) = (index, finder) {
        let column = doc.param().columns().iter().find(|column| column.field_index() == field as usize)?;
        cells.push(doc.param().value(index, column).map(|value| value.to_string()).unwrap_or_default());
    }
    Some(cells)
}
