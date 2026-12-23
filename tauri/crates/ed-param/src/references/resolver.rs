//! What other editors ask about params: where the ID of a row leads, which rows a search finds, and the project enums.

use sb_contract::services::used_by::{Subject, Use, UsedBy};
use sb_contract::{Project, Result, TaskContext};
use sb_core::reference_helpers::{
    EnumOption, Found, Link, ParamLink, PickChoice, ProjectEnum, ProjectEnums, Resolved, Resolver,
};
use sb_settings::{Localization, Settings};

use super::resolve::Rows;
use super::used_by;
use crate::assets::ParamAssets;
use crate::bank::ParamBanks;
use crate::edit_core::ParamViews;
use crate::search_engine::{RowRef, RowSearch, SearchContext};

/// So many rows are offered for one reference, in equal parts for each param it can be of.
const CHOICES: usize = 15;

pub struct ParamRows;

impl Resolver for ParamRows {
    fn resolve(&self, project: &Project, link: &Link, id: i64) -> Option<Resolved> {
        let Link::Param { params } = link else { return None };
        // A project without the Param Editor shows plain numbers
        let words = project.shared.get::<Localization>();
        let rows = Rows { banks: project.parts.get().ok()?, assets: project.parts.get().ok()?, words: &words };
        let id = i32::try_from(id).ok()?;
        // Not every game has every param
        if !params.iter().any(|link| rows.banks.primary.get(&link.param).is_some()) {
            return None;
        }
        let found = params.iter().filter(|link| link.active).filter_map(|link| rows.find(&link.param, link.offset, id));
        let found = found.map(|found| Found {
            command: found.command(),
            new_view: Some(found.new_view()),
            text: found.text,
            play: None,
        });
        Some(Resolved::Found(found.collect()))
    }

    fn choices(&self, project: &Project, link: &Link, search: &str) -> Option<Result<Vec<PickChoice>>> {
        match link {
            Link::Param { params } => Some(choices(project, params, search)),
            _ => None,
        }
    }
}

/// `ParamReferenceHelper`, the quick edit. Rows of params that the reference isn't for now are offered too.
fn choices(project: &Project, params: &[ParamLink], search: &str) -> Result<Vec<PickChoice>> {
    let Ok(banks) = project.parts.get::<ParamBanks>() else { return Ok(Vec::new()) };
    let words = project.shared.get::<Localization>();
    let assets = project.parts.get::<ParamAssets>()?;
    let rows = Rows { banks, assets, words: &words };
    let cx = SearchContext::new(project, project.parts.get::<ParamViews>()?.active())?;
    let search = RowSearch::parse(search, true);
    let each = CHOICES / params.len().max(1);
    let mut choices = Vec::new();
    for link in params {
        let Some(doc) = banks.primary.get(&link.param) else { continue };
        let added = rows.meta(doc).map_or(0, |meta| meta.fixed_offset).wrapping_add(link.offset);
        let found = search.run_on(&cx, doc, RowRef::all(doc))?;
        choices.extend(found.into_iter().take(each).map(|row| PickChoice {
            value: row.id.wrapping_sub(added).to_string(),
            label: format!("{}: {}", row.id, row.name.unwrap_or_default()),
            help: words.format("PARAM_FieldDecorator_ParamRef_EntrySearch_Selectable_TT", &[&link.param]),
        }));
    }
    Ok(choices)
}

pub struct ParamEnums;

impl ProjectEnums for ParamEnums {
    fn find(&self, project: &Project, key: &str) -> Option<ProjectEnum> {
        let found = project.parts.get::<ParamAssets>().ok()?.enums.get(key)?;
        let settings = project.shared.get::<Settings>();
        let language = &settings.param_editor.ParamEditor_Annotation_Language;
        let option = |option: &crate::assets::EnumOption| EnumOption {
            key: option.key.clone(),
            name: option.name(language).to_owned(),
            description: option.description(language).to_owned(),
        };
        Some(ProjectEnum { name: found.name(language).to_owned(), options: found.options.iter().map(option).collect() })
    }
}

pub struct ParamUses;

impl UsedBy for ParamUses {
    fn uses(&self, cx: &TaskContext, subject: &Subject) -> Result<Vec<Use>> {
        match subject {
            Subject::ParamRow { param, id } => cx.read(|project| used_by::uses(project, param, *id)),
            _ => Ok(Vec::new()),
        }
    }
}
