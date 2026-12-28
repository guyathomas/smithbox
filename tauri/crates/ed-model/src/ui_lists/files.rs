//! The lists of the files with models and of the models in one (`ModelSourceList.cs`, `ModelFileList.cs`).

use std::collections::HashSet;
use std::sync::Arc;

use ed_project::metadata_ui::{alias_doc, save_alias};
use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{AppError, ListRow, ListSource, Project, Registry, Result, SaveReport, TaskContext};
use sb_core::filter::Candidate;
use sb_edit::Edit;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::choose::{ask, Wanted};
use super::{args, flag, shown, Search};
use crate::model_core::{is_same, text, ModelBank, ModelContainer, ModelList, ModelViews, SidecarIndex, SidecarKind};
use crate::model_edits::OfList;

pub(super) fn register(r: &mut Registry) {
    r.list("model/files", Arc::new(Files));
    r.list("model/file-models", Arc::new(Models));
    r.query("model/files/index", index);
    r.task("model/files/set-alias", |cx, args: SetModelAlias| set_alias(&cx, &args));
}

/// `model/files` with `{ view, list, text, exact }`: the files of a list in their order. The text can begin with `edge:` or `grass:`
/// for the files with one. Cells: the name, the alias if the settings show it, whether a model in it isn't saved, the path, and
/// the alias in any case.
struct Files;

#[derive(Deserialize)]
struct OfFiles {
    view: u32,
    list: ModelList,
    /// A file picked by a browser, including literal search operators in its name.
    name: Option<String>,
    #[serde(flatten)]
    search: Search,
}

pub(crate) fn alias_type(list: ModelList) -> Option<AliasType> {
    Some(match list {
        ModelList::MapPieces => AliasType::MapPieces,
        ModelList::Characters => AliasType::Characters,
        ModelList::Assets => AliasType::Assets,
        ModelList::Parts => AliasType::Parts,
        ModelList::Collisions => return None,
    })
}

/// `edge:` and `grass:`, and what comes after them.
fn command(text: &str) -> Option<(SidecarKind, &str)> {
    let text = text.trim_start();
    let after = |start: &str| {
        let is_it = text.get(..start.len()).is_some_and(|begin| begin.eq_ignore_ascii_case(start));
        is_it.then(|| text[start.len()..].trim())
    };
    let edge = after("edge:").map(|rest| (SidecarKind::Edge, rest));
    edge.or_else(|| after("grass:").map(|rest| (SidecarKind::Grass, rest)))
}

impl ListSource for Files {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let OfFiles { list, name, search, .. } = args(of)?;
        let (bank, aliases) = (project.parts.get::<ModelBank>()?, &project.parts.get::<ProjectModel>()?.aliases);
        if let Some(name) = name {
            let rows = bank.list(list).filter(|file| is_same(&file.name, &name)).map(|file| file.id).collect();
            return Ok(ListContent { rows, docs: Vec::new() });
        }
        let command = command(&search.text);
        let filter = match command {
            Some((_, rest)) => Search { text: rest.to_owned(), exact: search.exact }.filter(),
            None => search.filter(),
        };
        let has_alias = project.shared.get::<Settings>().model_editor.ModelEditor_Containers_IncludeAliasInSearch;
        let of_alias = alias_type(list).filter(|_| has_alias);
        let none = SidecarIndex::default();
        let index = project.parts.get::<SidecarIndex>().unwrap_or(&none);
        let is_shown = |file: &&ModelContainer| {
            if command.is_some_and(|(kind, _)| !index.has(bank, list, file.id, kind)) {
                return false;
            }
            let alias = of_alias.and_then(|of| aliases.name(of, &file.name)).unwrap_or_default();
            filter.matches(&Candidate::new(&file.name).alias(alias).split_text().split_alias())
        };
        let rows = bank.list(list).filter(is_shown).map(|file| file.id).collect();
        // A model can have an EDGE or GRASS file since
        let models = bank.docs().map(|doc| doc.id).filter(|_| command.is_some());
        let names = alias_type(list).and_then(|of| alias_doc(project, of).ok());
        Ok(ListContent { rows, docs: models.chain(names).collect() })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let OfFiles { view, list, .. } = args(of)?;
        let (bank, aliases) = (project.parts.get::<ModelBank>()?, &project.parts.get::<ProjectModel>()?.aliases);
        let is_shown = project.shared.get::<Settings>().model_editor.ModelEditor_Source_List_Display_Aliases;
        let unsaved: HashSet<_> =
            bank.docs().filter(|doc| project.documents().is_unsaved(doc.id)).map(|doc| doc.container).collect();
        let chosen = project.parts.get::<ModelViews>()?.get(view)?.page.file;
        let row = |id: &u32| {
            let Ok(file) = bank.container(*id) else { return ListRow::gone(*id) };
            let alias = alias_type(list).and_then(|of| aliases.name(of, &file.name)).unwrap_or_default().to_owned();
            let cells = vec![
                file.name.clone(),
                if is_shown { alias.clone() } else { String::new() },
                flag(unsaved.contains(id)),
                file.path.as_str().to_owned(),
                alias,
            ];
            let selected = chosen == Some(*id);
            ListRow { selected, active: selected, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    /// The page starts `model/view/choose` for it, which reads the file.
    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let Some(file) = chosen(&selection) else { return Ok(()) };
        let view = args::<OfFiles>(of)?.view;
        let load = if waits_for_double_click(project) { Wanted::None } else { Wanted::First };
        ask(project, view, file, load)
    }
}

/// These lists have one selected row.
fn chosen(selection: &ListSelection) -> Option<u32> {
    match selection.mode {
        SelectMode::Replace => selection.active.or(selection.ids.first().copied()),
        SelectMode::Add | SelectMode::Toggle => None,
    }
}

fn waits_for_double_click(project: &Project) -> bool {
    project.shared.get::<Settings>().model_editor.ModelEditor_ModelSourceList_RequireDoubleClick
}

/// `model/file-models` with `{ view, text, exact }`: the models of the file that the view has chosen. The id is the place in the
/// file. Cells: the name, whether it isn't saved, the view that shows it when it is another one, and how many steps this view
/// keeps of it.
struct Models;

#[derive(Deserialize)]
struct OfModels {
    view: u32,
    #[serde(flatten)]
    search: Search,
}

fn models(project: &Project, view: u32) -> Result<Option<(u32, &[String])>> {
    let page = &project.parts.get::<ModelViews>()?.get(view)?.page;
    let models = page.models.as_ref().and_then(|models| models.as_ref().ok());
    Ok(page.file.zip(models.map(Vec::as_slice)))
}

impl ListSource for Models {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let OfModels { view, search } = args(of)?;
        let Some((file, names)) = models(project, view)? else { return Ok(ListContent::default()) };
        let filter = search.filter();
        let is_shown = |(_, name): &(u32, &String)| filter.matches(&Candidate::new(name));
        let rows = (0..).zip(names).filter(is_shown).map(|(index, _)| index).collect();
        let docs = project.parts.get::<ModelBank>()?.docs().filter(|doc| doc.container == file).map(|doc| doc.id);
        Ok(ListContent { rows, docs: docs.collect() })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let view = args::<OfModels>(of)?.view;
        let (views, bank) = (project.parts.get::<ModelViews>()?, project.parts.get::<ModelBank>()?);
        let models = models(project, view)?;
        let this = shown(project, view)?;
        let kept = views.get(view)?.parked();
        let row = |id: &u32| {
            let found = models.and_then(|(file, names)| Some((file, names.get(*id as usize)?)));
            let Some((file, name)) = found else { return ListRow::gone(*id) };
            let doc = bank.find(file, name);
            let selected = this.is_some_and(|shown| shown.container == file && is_same(&shown.name, name));
            let other = doc.and_then(|doc| views.showing(doc.id)).filter(|other| *other != view);
            let steps = doc.and_then(|doc| kept.iter().find(|kept| kept.model == doc.id)).map(|kept| kept.steps());
            let cells = vec![
                name.clone(),
                flag(doc.is_some_and(|doc| project.documents().is_unsaved(doc.id))),
                other.map(|other| text(project, "MODEL_FileList_Open_In_View", &[&other])).unwrap_or_default(),
                steps.map(|steps| text(project, "MODEL_FileList_History_Kept", &[&steps])).unwrap_or_default(),
            ];
            ListRow { selected, active: selected, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    /// As in the list of files. The one that is shown isn't loaded again.
    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let view = args::<OfModels>(of)?.view;
        let Some(index) = chosen(&selection).filter(|_| !waits_for_double_click(project)) else { return Ok(()) };
        let Some((file, names)) = models(project, view)? else { return Ok(()) };
        let Some(name) = names.get(index as usize).cloned() else { return Ok(()) };
        if shown(project, view)?.is_some_and(|model| model.container == file && is_same(&model.name, &name)) {
            return Ok(());
        }
        ask(project, view, file, Wanted::Named { name, or_first: false })
    }
}

/// How far `model/index-sidecars` is with a list. There is no event for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub struct SidecarProgress {
    pub done: usize,
    pub total: usize,
    pub finished: bool,
    /// Another number once the list can have more rows.
    pub version: usize,
}

/// Null before it began.
fn index(project: &Project, args: OfList) -> Result<Option<SidecarProgress>> {
    let index = project.parts.get::<SidecarIndex>().ok().and_then(|index| index.list(args.list));
    Ok(index.map(|index| SidecarProgress {
        done: index.done(),
        total: index.total(),
        finished: index.is_finished(),
        version: index.version(),
    }))
}

/// Gives a file a name in the project's aliases, and saves them. An empty one takes it away.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct SetModelAlias {
    pub list: ModelList,
    pub file: u32,
    pub name: String,
}

fn set_alias(cx: &TaskContext, args: &SetModelAlias) -> Result<SaveReport> {
    let of = alias_type(args.list).ok_or_else(|| AppError::unsupported("Collisions have no aliases"))?;
    let id = cx.read(|project| Ok(project.parts.get::<ModelBank>()?.container(args.file)?.name.clone()))?;
    let report = save_alias(cx, of, &id, &args.name, &[])?;
    if !report.saved.is_empty() {
        tracing::info!("{}", cx.shared().get::<Localization>().get("MODEL_SourceList_Log_Update_Alias"));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_can_begin_with_a_command() {
        assert_eq!(command(" Edge: o002 "), Some((SidecarKind::Edge, "o002")));
        assert_eq!(command("grass:"), Some((SidecarKind::Grass, "")));
        assert_eq!(command("edge"), None);
        assert_eq!(command("ed\u{e9}ge:"), None);
    }
}
