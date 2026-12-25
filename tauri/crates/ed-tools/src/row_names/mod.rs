//! Names for rows without one, from what they are linked to (`Tools/Row Name Generator`). Package `param-row-name-generator`.
//!
//! `param/names/generate` finds names. They are applied at once, or stay here as a preview that the list
//! `param/names/generated` shows, until it is applied or cleared. The first time that rows of BehaviorParam are named the time
//! acts and behavior files of their characters are read, which takes a while.
//!
//! `docs/packages/param-row-name-generator.md` has what differs from the C# program.

mod animations;
mod generator;
mod links;
mod rules;
mod text;

use std::collections::HashSet;
use std::sync::Arc;

use ed_param::bank::ParamBanks;
use ed_param::edit_core::{FieldEdit, ParamField, ParamViews, SetFields, HISTORY};
use sb_contract::list::ListContent;
use sb_contract::{AppError, Description, ListRow, ListSource, Part, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_params::Value;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use animations::Characters;
use generator::Generator;
pub use generator::{Generated, Options, Source};

pub fn register(r: &mut Registry) {
    r.task("param/names/generate", |cx, args: Generate| generate(&cx, args));
    r.query("param/names/generated", |project, (): ()| Ok(preview(project).map(Preview::summary)));
    r.edit("param/names/apply-generated", |project, (): ()| apply_preview(project));
    r.edit("param/names/clear-generated", |project, (): ()| {
        drop(project.parts.remove::<Preview>());
        Ok(())
    });
    r.edit("param/names/reread-animations", |project, (): ()| {
        project.parts.get_or_default::<Characters>().clear();
        Ok(())
    });
    r.list("param/names/generated", Arc::new(PreviewList));
}

/// The rows to name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "RowNameScope")]
pub enum Scope {
    /// The rows that are selected in the view.
    SelectedRows,
    /// All rows of the param that the view shows.
    SelectedParam,
    AllParams,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "GenerateNames")]
pub struct Generate {
    pub view: u32,
    pub scope: Scope,
    pub options: Options,
    /// Otherwise the names are only shown.
    pub apply: bool,
}

/// How many names were found, or given.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
pub struct GeneratedNames {
    pub names: usize,
    /// In how many params.
    pub params: usize,
}

/// The names that were found last, before they are applied.
struct Preview(Vec<Generated>);

impl Part for Preview {}

impl Preview {
    fn summary(&self) -> GeneratedNames {
        summary(&self.0)
    }
}

fn summary(names: &[Generated]) -> GeneratedNames {
    let params: HashSet<_> = names.iter().map(|name| name.doc).collect();
    GeneratedNames { names: names.len(), params: params.len() }
}

/// `None` when there is none, or when its params were closed since.
fn preview(project: &Project) -> Option<&Preview> {
    let preview = project.parts.get::<Preview>().ok()?;
    let banks = project.parts.get::<ParamBanks>().ok()?;
    preview.0.first().is_none_or(|name| banks.doc(name.doc).is_some()).then_some(preview)
}

/// The rows that a view and a scope are for, by the index of their param.
fn rows_of(project: &Project, view: u32, scope: Scope) -> Result<Vec<(usize, Vec<usize>)>> {
    let docs: Vec<_> = project.parts.get::<ParamBanks>()?.primary.docs().collect();
    let all = |param: usize| (param, (0..docs[param].rows().len()).collect());
    if scope == Scope::AllParams {
        return Ok((0..docs.len()).map(all).collect());
    }
    let view = project.parts.get::<ParamViews>()?.get(view)?;
    let shown = view.param().and_then(|param| docs.iter().position(|doc| doc.id == param));
    let rows = shown.map(|param| match scope {
        Scope::SelectedRows => {
            let mut rows: Vec<_> = view.rows().iter().filter_map(|row| docs[param].index(*row)).collect();
            rows.sort_unstable();
            (param, rows)
        }
        _ => all(param),
    });
    Ok(rows.into_iter().collect())
}

fn generate(cx: &TaskContext, args: Generate) -> Result<GeneratedNames> {
    let words = cx.shared().get::<Localization>();
    let settings = cx.shared().get::<Settings>();
    cx.title(words.get("PARAM_RowNameGen_Step"));
    let rows = cx.edit(|project| {
        // A change that isn't a step yet doesn't count
        project.take_back()?;
        // Kept by their ids, because the project can change while files are read
        let docs: Vec<_> = project.parts.get::<ParamBanks>()?.primary.docs().collect();
        let rows = rows_of(project, args.view, args.scope)?;
        let uids = |(param, rows): (usize, Vec<usize>)| {
            (docs[param].id, rows.into_iter().map(|row| docs[param].row_uid(row)).collect::<Vec<_>>())
        };
        Ok(rows.into_iter().map(uids).collect::<Vec<_>>())
    })?;
    let targets = |generator: &Generator| {
        let index = |doc| generator.docs.iter().position(|other| other.id == doc);
        let rows = rows.iter().filter_map(|(doc, rows)| {
            let param = index(*doc)?;
            Some((param, rows.iter().filter_map(|row| generator.docs[param].index(*row)).collect()))
        });
        generator.targets(rows.collect::<Vec<_>>())
    };
    let characters = cx.read(|project| {
        let generator = Generator::new(project, &words, &settings, args.options)?;
        Ok(generator.characters_for(&targets(&generator)))
    })?;
    let result = animations::load(&cx.part(0.0, 0.9), &characters);
    if result.as_ref().is_err_and(|error| error.code == sb_contract::ErrorCode::Cancelled) {
        tracing::info!("{}", words.get("PARAM_RowNameGen_Log_Cancelled"));
    }
    result?;
    cx.message(words.get("PARAM_RowNameGen_Finding"));
    cx.progress(9, 10)?;
    let names = cx.read(|project| {
        let generator = Generator::new(project, &words, &settings, args.options)?;
        let targets = targets(&generator);
        generator.generate(&targets, &|| cx.check())
    })?;
    if args.apply {
        return cx.edit(|project| apply(project, &names));
    }
    cx.edit(|project| {
        let preview = Preview(names);
        let summary = preview.summary();
        project.parts.insert(preview);
        Ok(summary)
    })
}

/// Gives the names to the rows that are still there, as one step.
fn apply(project: &mut Project, names: &[Generated]) -> Result<GeneratedNames> {
    let words = project.shared.get::<Localization>();
    project.take_back()?;
    let banks = project.parts.get::<ParamBanks>()?;
    let names: Vec<_> = names.iter().filter(|name| banks.find(name.row).is_some()).cloned().collect();
    let edit =
        |name: &Generated| FieldEdit { row: name.row, field: ParamField::Name, value: Value::Text(name.new.clone()) };
    let Some(action) = SetFields::new(project, names.iter().map(edit).collect())? else {
        tracing::info!("{}", words.get("PARAM_RowNameGen_Log_None"));
        return Ok(GeneratedNames::default());
    };
    let summary = summary(&names);
    let description = Description { name: words.get("PARAM_RowNameGen_Step").to_owned(), details: None };
    project.execute(HISTORY, Box::new(action.described(description)))?;
    tracing::info!("{}", words.format("PARAM_RowNameGen_Log_Applied", &[&summary.names, &summary.params]));
    Ok(summary)
}

fn apply_preview(project: &mut Project) -> Result<GeneratedNames> {
    if preview(project).is_none() {
        let words = project.shared.get::<Localization>();
        return Err(AppError::not_found(words.get("PARAM_RowNameGen_Preview_Gone")));
    }
    let preview = project.parts.get_mut::<Preview>()?;
    let names = std::mem::take(&mut preview.0);
    let applied = apply(project, &names);
    match &applied {
        Ok(_) => drop(project.parts.remove::<Preview>()),
        // Refused while a save is running: they can be applied later
        Err(_) => project.parts.get_mut::<Preview>()?.0 = names,
    }
    applied
}

/// The names of the preview. The cells are the param, the ID of the row, the new name, its source, how it was found and the
/// old name.
struct PreviewList;

impl ListSource for PreviewList {
    fn build(&self, project: &Project, _: &Json) -> Result<ListContent> {
        let count = preview(project).map_or(0, |preview| preview.0.len());
        Ok(ListContent { rows: (0..count as u32).collect(), docs: Vec::new() })
    }

    fn rows(&self, project: &Project, _: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let words = project.shared.get::<Localization>();
        let names = preview(project).map_or(&[][..], |preview| &preview.0);
        let row = |id: &u32| {
            let Some(name) = names.get(*id as usize) else { return ListRow::gone(*id) };
            let source = words.get(name.source.key()).to_owned();
            let cells = [&name.param, &name.id.to_string(), &name.new, &source, &name.detail, &name.old];
            ListRow::new(*id, cells.map(String::clone).to_vec())
        };
        Ok(ids.iter().map(row).collect())
    }
}
