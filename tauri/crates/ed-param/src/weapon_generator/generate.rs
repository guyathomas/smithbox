//! Which rows are to be made of the selected ones, and making them.

use std::collections::HashSet;

use ed_text::text_core::{AddEntries, SetTexts};
use indexmap::IndexMap;
use sb_contract::{AppError, Description, Project, Result};
use sb_edit::Edit;
use sb_params::Param;
use sb_settings::Localization;

use super::rules::{apply_rules, format_name, index_by_id, source_rows, Failure};
use super::store::{ExistingRows, Infusion, Settings};
use super::texts::{self, NewTitle};
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{IfTaken, InsertRows, NewNames, ParamViews, Place, HISTORY};

/// A row to make.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Planned<'a> {
    /// The index of the row to copy.
    pub source: usize,
    pub infusion: &'a Infusion,
    pub id: i32,
    /// There is a row with this ID.
    pub is_taken: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan<'a> {
    pub rows: Vec<Planned<'a>>,
    /// How many of the selected rows are weapons, and how many aren't by their ID.
    pub bases: usize,
    pub ignored: usize,
}

impl<'a> Plan<'a> {
    /// `selected` are indexes of rows.
    pub fn new(param: &Param, settings: &'a Settings, mut selected: Vec<usize>) -> Self {
        let mut plan = Self::default();
        if selected.is_empty() {
            return plan;
        }
        let id = |index: &usize| param.rows()[*index].id;
        selected.sort_by_key(id);
        let by_id = index_by_id(param);
        let mut claimed = HashSet::new();
        for base in selected {
            if id(&base) % settings.id_block.max(1) != 0 {
                plan.ignored += 1;
                continue;
            }
            plan.bases += 1;
            let sources = source_rows(param, &by_id, base, settings.upgrades);
            for infusion in settings.infusions.iter().filter(|infusion| infusion.enabled) {
                for &source in &sources {
                    let target = id(&source).checked_add(infusion.offset).filter(|id| *id >= 0);
                    // The first of two infusions with the same offset
                    let Some(id) = target.filter(|id| claimed.insert(*id)) else { continue };
                    plan.rows.push(Planned { source, infusion, id, is_taken: by_id.contains_key(&id) });
                }
            }
        }
        plan
    }

    pub fn taken(&self) -> usize {
        self.rows.iter().filter(|row| row.is_taken).count()
    }

    /// Those that are made, by ID.
    pub fn wanted(&self, existing: ExistingRows) -> Vec<Planned<'a>> {
        let is_wanted = |row: &&Planned| !row.is_taken || existing == ExistingRows::Overwrite;
        let mut rows: Vec<_> = self.rows.iter().filter(is_wanted).copied().collect();
        rows.sort_by_key(|row| row.id);
        rows
    }
}

/// The param that rows are added to, and the rows that are selected in it if the view shows it.
pub(super) fn selected<'a>(
    project: &'a Project,
    settings: &Settings,
    view: u32,
) -> Result<(Option<&'a ParamDoc>, Option<Vec<usize>>)> {
    let view = project.parts.get::<ParamViews>()?.get(view)?;
    let doc = project.parts.get::<ParamBanks>()?.primary.get(&settings.param);
    let shown = doc.filter(|doc| view.param() == Some(doc.id) && view.stay().is_none());
    let rows = shown.map(|doc| view.rows().iter().filter_map(|row| doc.index(*row)).collect());
    Ok((doc, rows))
}

/// What was made.
#[derive(Debug, Default)]
pub(super) struct Generated {
    pub added: usize,
    pub overwritten: usize,
    pub bases: usize,
    /// How many texts were added and how many changed. `None` when the param has no titles.
    pub texts: Option<(usize, usize)>,
    /// The rules that couldn't be applied, by the name of the infusion, with the number of rows.
    pub failures: IndexMap<(String, Failure), usize>,
}

/// Adds the rows and their texts, in one step.
pub(super) fn generate<'a>(project: &mut Project, settings: &'a Settings, view: u32) -> Result<Generated> {
    let words = project.shared.get::<Localization>();
    let missing = || AppError::not_found(words.format("PARAM_WeaponGenerator_Param_Missing", &[&settings.param]));
    let (doc, selected) = selected(project, settings, view)?;
    let doc = doc.ok_or_else(missing)?;
    let param = doc.param();
    let plan = Plan::new(param, settings, selected.unwrap_or_default());
    let planned = plan.wanted(settings.existing);
    if planned.is_empty() {
        return Err(AppError::invalid(words.get("PARAM_WeaponGenerator_Result_Nothing")));
    }
    let mut made = Generated { bases: plan.bases, ..Generated::default() };
    let mut rows = Vec::with_capacity(planned.len());
    for Planned { source, infusion, id, is_taken } in &planned {
        let old = param.copy_row(*source)?;
        let mut row = old.clone();
        let name = old.name.as_deref().unwrap_or_default();
        row.id = *id;
        row.name = Some(format_name(&infusion.row_name, name, &infusion.name));
        for failure in apply_rules(param, &mut row.data, &old.data, infusion) {
            *made.failures.entry((infusion.name.clone(), failure)).or_default() += 1;
        }
        made.overwritten += usize::from(*is_taken);
        rows.push(row);
    }
    made.added = rows.len() - made.overwritten;
    let title = |Planned { source, infusion, id, .. }: &Planned<'a>| NewTitle {
        source: param.rows()[*source].id,
        target: *id,
        title: &infusion.title,
        infusion: &infusion.name,
    };
    let titles: Vec<_> = planned.iter().map(title).collect();
    let texts = if settings.texts { texts::edits(project, settings, &titles) } else { None };
    made.texts = texts.as_ref().map(|texts| (texts.new.len(), texts.changed.len()));
    let texts = texts.unwrap_or_default();
    let add = InsertRows::new(doc.id, rows, Place::ById(IfTaken::Replace), NewNames::Keep).selected_in(view);
    let name = Description::new(words.get("PARAM_WeaponGenerator_Action"));
    project.group(HISTORY, name.clone(), |project| {
        project.execute(HISTORY, Box::new(add.described(name)))?;
        // Without the Text Editor there are none, and these would ask for its texts
        if !texts.new.is_empty() {
            if let Some(add) = AddEntries::new(project, texts.new)? {
                project.execute(HISTORY, Box::new(add))?;
            }
        }
        if !texts.changed.is_empty() {
            if let Some(set) = SetTexts::new(project, texts.changed)? {
                project.execute(HISTORY, Box::new(set))?;
            }
        }
        Ok(())
    })?;
    Ok(made)
}
