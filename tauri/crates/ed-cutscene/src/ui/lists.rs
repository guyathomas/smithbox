//! The two lists. Their one argument is the view; what they show and search is in [`CutsceneView`](super::CutsceneView).

use std::sync::Arc;

use ed_project::metadata_ui::alias_doc;
use sb_contract::list::{ListContent, ListSelection, VanillaStatus};
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::Candidate;
use sb_edit::Edit;
use sb_project::project_model::{AliasType, Aliases, ProjectModel};
use serde::Deserialize;
use serde_json::Value as Json;

use super::views::CutsceneViews;
use crate::core::bank::{Cutscene, CutsceneBank};
use crate::core::paths::is_cutscene_name;

pub(super) fn register(r: &mut Registry) {
    r.list("cutscene/files", Arc::new(CutsceneList));
    r.list("cutscene/cuts", Arc::new(CutList));
    r.query("cutscene/files/status-version", |project, (): ()| {
        Ok(project.parts.get::<ProjectModel>()?.files.status_version())
    });
}

#[derive(Deserialize)]
struct Args {
    view: u32,
}

fn view_of(args: &Json) -> Result<u32> {
    let args: Args = serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))?;
    Ok(args.view)
}

/// One thing at a time can be selected.
fn one(selection: &ListSelection) -> Option<u32> {
    selection.active.or(selection.ids.last().copied())
}

/// The number that events call a cutscene by: 10000020 for `s10_00_0020`.
pub(super) fn event_id(name: &str) -> Option<i32> {
    is_cutscene_name(name).then(|| format!("{}{}{}", &name[1..3], &name[4..6], &name[7..]).parse().ok()).flatten()
}

pub(super) fn alias_of<'a>(aliases: &'a Aliases, name: &str) -> Option<&'a str> {
    aliases.name(AliasType::Cutscenes, &event_id(name)?.to_string())
}

/// `cutscene/files` (`CutsceneListView.cs`). The ids are those of the documents. Cells: the name, the alias, a star when a save
/// will write it, `1` when it will be the game's again, `1` when it is new.
struct CutsceneList;

fn status(model: &ProjectModel, cutscene: &Cutscene) -> VanillaStatus {
    match cutscene.is_new() {
        true => VanillaStatus::Added,
        false => model.files.status(&cutscene.path),
    }
}

impl ListSource for CutsceneList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let (bank, model) = (project.parts.get::<CutsceneBank>()?, project.parts.get::<ProjectModel>()?);
        let filter = project.parts.get::<CutsceneViews>()?.get(view_of(args)?)?.search.filter();
        let is_found = |cutscene: &&Cutscene| {
            let status = || status(model, cutscene);
            let alias = alias_of(&model.aliases, &cutscene.name).unwrap_or_default();
            filter.is_empty() || filter.matches(&Candidate::new(&cutscene.name).alias(alias).status(&status))
        };
        let rows = bank.cutscenes().filter(is_found).map(|cutscene| cutscene.doc.0).collect();
        let docs = bank.cutscenes().map(|cutscene| cutscene.doc);
        Ok(ListContent { rows, docs: docs.chain(alias_doc(project, AliasType::Cutscenes).ok()).collect() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let (bank, model) = (project.parts.get::<CutsceneBank>()?, project.parts.get::<ProjectModel>()?);
        let shown = project.parts.get::<CutsceneViews>()?.get(view_of(args)?)?.cutscene(bank).map(|shown| shown.doc);
        let flag = |is_it: bool, text: &str| if is_it { text.to_owned() } else { String::new() };
        let row = |id: &u32| {
            let Ok(cutscene) = bank.cutscene(DocId(*id)) else { return ListRow::gone(*id) };
            let is_unsaved = project.documents().is_unsaved(cutscene.doc) || cutscene.is_new() || cutscene.is_reverting;
            let cells = vec![
                cutscene.name.clone(),
                alias_of(&model.aliases, &cutscene.name).unwrap_or_default().to_owned(),
                flag(is_unsaved, "*"),
                flag(cutscene.is_reverting, "1"),
                flag(cutscene.is_new(), "1"),
            ];
            let selected = shown == Some(cutscene.doc);
            ListRow { vanilla: status(model, cutscene), selected, active: selected, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        match one(&selection) {
            Some(doc) => CutsceneViews::select_cutscene(project, view_of(args)?, DocId(doc), None),
            None => Ok(()),
        }
    }
}

/// `cutscene/cuts`: those of the cutscene that the view shows. Cells: the name, the number of frames, the seconds.
struct CutList;

impl ListSource for CutList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let bank = project.parts.get::<CutsceneBank>()?;
        let cutscene = project.parts.get::<CutsceneViews>()?.get(view_of(args)?)?.cutscene(bank);
        let cuts = cutscene.and_then(Cutscene::content).map(|content| content.cuts.iter().map(|cut| cut.id).collect());
        Ok(ListContent { rows: cuts.unwrap_or_default(), docs: cutscene.map(|of| of.doc).into_iter().collect() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let bank = project.parts.get::<CutsceneBank>()?;
        let shown = project.parts.get::<CutsceneViews>()?.get(view_of(args)?)?.shown(bank);
        let row = |id: &u32| {
            let found = shown.and_then(|shown| Some((shown, shown.content.cut(*id)?)));
            let Some((shown, cut)) = found else { return ListRow::gone(*id) };
            let seconds = cut.duration as f32 / shown.content.framerate();
            let cells = vec![cut.name.clone(), cut.frame_count().to_string(), format!("{seconds:.1}")];
            let selected = shown.cut.id == *id;
            ListRow { selected, active: selected, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        one(&selection).map_or(Ok(()), |cut| CutsceneViews::select_cut(project, view_of(args)?, cut))
    }
}

#[cfg(test)]
mod tests {
    use super::event_id;

    #[test]
    fn a_name_has_the_number_of_its_events() {
        assert_eq!(event_id("s10_00_0020"), Some(10_000_020));
        assert_eq!(event_id("s1_00_0020"), None);
    }
}
