//! Used By (`EsdCalledByTool.cs`): the commands that run the machine of a view. Calls never leave a file, so these are all.

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{ListRow, ListSource, Project, Registry, Result};
use serde::Serialize;
use serde_json::Value as Json;
use ts_rs::TS;

use super::{clicked, parsed, words};
use crate::esd_core::layout::sub_machine;
use crate::esd_core::search::{calls_to, Hit};
use crate::ui::{BlockAt, EsdViews, OfView, Roles};

pub(super) fn register(r: &mut Registry) {
    r.query("esd/callers", callers);
    r.list("esd/callers", Arc::new(Results));
}

/// There are no `docs`, as it changes with the view as well.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EsdCallers")]
pub struct Callers {
    pub version: u32,
    pub machine: String,
    pub is_sub: bool,
    pub found: usize,
}

fn callers(project: &Project, args: OfView) -> Result<Option<Callers>> {
    let Some(shown) = EsdViews::of(project, args.view)?.shown(project)? else { return Ok(None) };
    Ok(Some(Callers {
        version: project.version(),
        machine: Roles::new(project, shown.file)?.machine_title(shown.machine),
        is_sub: sub_machine(shown.machine).is_some(),
        found: calls_to(shown.model, shown.machine).len(),
    }))
}

/// `esd/callers` with `{ view }`. The id of a row is that of the command. Cell: its machine and state. A click goes there.
struct Results;

fn calls(project: &Project, view: u32) -> Result<Vec<Hit>> {
    let shown = EsdViews::of(project, view)?.shown(project)?;
    Ok(shown.map(|shown| calls_to(shown.model, shown.machine)).unwrap_or_default())
}

impl ListSource for Results {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let view = parsed::<OfView>(args)?.view;
        let docs = EsdViews::of(project, view)?.container(project)?.map(|container| container.doc);
        let rows = calls(project, view)?.iter().map(|hit| hit.block.uid()).collect();
        Ok(ListContent { docs: docs.into_iter().collect(), rows })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let view = parsed::<OfView>(args)?.view;
        let Some(shown) = EsdViews::of(project, view)?.shown(project)? else {
            return Ok(ids.iter().copied().map(ListRow::gone).collect());
        };
        let (roles, words, calls) = (Roles::new(project, shown.file)?, words(project), calls(project, view)?);
        let active = shown.selected().map(|place| place.at().block);
        let row = |id: &u32| {
            let Some(hit) = calls.iter().find(|hit| hit.block.uid() == *id) else { return ListRow::gone(*id) };
            let state = words.format("ESD_States_State_Title", &[&hit.state]);
            let cell = format!("{} · {state}", roles.machine_title(hit.machine));
            let is_active = active == Some(*id);
            ListRow { selected: is_active, active: is_active, ..ListRow::new(*id, vec![cell]) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let view = parsed::<OfView>(args)?.view;
        let row = clicked(&selection);
        let hit = calls(project, view)?.into_iter().find(|hit| Some(hit.block.uid()) == row);
        let file = EsdViews::of(project, view)?.shown(project)?.map(|shown| shown.file.id);
        let (Some(hit), Some(file)) = (hit, file) else { return Ok(()) };
        let at = BlockAt { block: hit.block.uid(), state: hit.state };
        EsdViews::go(project, view, file, hit.machine, Some(at))
    }
}
