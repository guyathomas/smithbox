//! The projectile field grid uses the Param Editor's metadata, decorators,
//! validation and edit history. The search and visible tab belong to this editor.
use std::sync::Arc;

use ed_param::ui_fields::{flat_fields, ROW};
use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::props::Choice;
use sb_contract::{
    Action, AppError, DocId, Event, Part, Project, PropertyEdit, PropertyProvider, PropertyRow, Registry, Result,
    Target,
};
use sb_core::filter::{Candidate, Filter};
use sb_settings::{ParamFieldNameMode, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::projectile_sim::ProjectileParams;

#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Search {
    pub text: String,
    pub exact: bool,
}

impl Part for Search {}

pub(super) fn register(r: &mut Registry) {
    r.provider("projectile/fields", Arc::new(Fields));
    r.query("projectile/search", |project, (): ()| Ok(project.parts.get::<Search>()?.clone()));
    r.edit("projectile/search-fields", |project, search: Search| {
        if project.parts.get::<Search>()? != &search {
            project.parts.insert(search);
            project.emit(Event::ViewChanged(ViewChanged {
                project: project.id,
                editor: "projectile".into(),
                view: 0,
                change: ViewChange::Filter,
            }));
        }
        Ok(())
    });
}

struct Fields;

fn one(project: &Project, target: &Target) -> Result<u32> {
    let [uid] = target.objects.as_slice() else {
        return Err(AppError::invalid("Select one projectile, spell or attack row"));
    };
    let params = ProjectileParams::of(project)?;
    if params.shown().into_iter().chain(params.attacks()).any(|doc| doc.index(*uid).is_some()) {
        return Ok(*uid);
    }
    Err(AppError::not_found("The row is no longer in a projectile, spell or attack param"))
}

fn param(project: &Project, target: &Target) -> Result<Target> {
    Ok(Target { source: ROW.into(), view: None, objects: vec![one(project, target)?] })
}

impl PropertyProvider for Fields {
    fn rows(&self, project: &Project, target: &Target, _open: &[String]) -> Result<Vec<PropertyRow>> {
        let settings = project.shared.get::<Settings>();
        let mode = match settings.param_editor.ParamEditor_FieldNameMode {
            _ if !settings.projectile_editor.ProjectileEditor_Show_Community_Names => ParamFieldNameMode::Source,
            mode @ (ParamFieldNameMode::Source_Community | ParamFieldNameMode::Community_Source) => mode,
            _ => ParamFieldNameMode::Community,
        };
        let mut rows = flat_fields(project, one(project, target)?, mode)?;
        let search = project.parts.get::<Search>()?;
        let filter = Filter::parse(search.text.trim(), search.exact);
        rows.retain(|row| filter.matches(&Candidate::new(&row.name).alias(&row.label)));
        Ok(rows)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        project.shared.provider(ROW)?.action(project, &param(project, target)?, edit)
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        project.shared.provider(ROW)?.docs(project, &param(project, target)?)
    }

    fn options(&self, project: &Project, name: &str) -> Result<Vec<Choice>> {
        project.shared.provider(ROW)?.options(project, name)
    }
}
