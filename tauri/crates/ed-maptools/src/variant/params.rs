use super::names::{row, Layout};
use ed_param::bank::ParamBanks;
use ed_param::edit_core::{IfTaken, InsertRows, NewNames, Place, HISTORY};
use sb_contract::{Description, DocId, Project, Result};
use sb_edit::Edit;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use ts_rs::TS;

fn keys(layout: Layout) -> impl Iterator<Item = (&'static str, bool)> {
    let extra: &[(&str, bool)] = if layout == Layout::Object {
        &[("ModelSfxParam", true), ("ObjActParam", false)]
    } else {
        &[("AssetModelSfxParam", true), ("SpeedtreeParam", false), ("AssetTranscriptionParam", false)]
    };
    std::iter::once((layout.param(), false)).chain(extra.iter().copied())
}

pub(super) fn taken(project: &Project, layout: Layout) -> HashSet<i32> {
    let mut taken = HashSet::new();
    if let Ok(banks) = project.parts.get::<ParamBanks>() {
        for (name, thousands) in keys(layout) {
            if layout != Layout::Object && name != layout.param() {
                continue;
            }
            if let Some(doc) = banks.primary.get(name) {
                taken.extend(doc.param().rows().iter().filter(|r| r.id >= 0).map(|r| {
                    if thousands {
                        r.id / 1000
                    } else {
                        r.id
                    }
                }));
            }
        }
    }
    taken
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub(super) struct Rows {
    name: String,
    doc: DocId,
    version: u32,
    count: usize,
}
pub(super) struct Copies {
    pub list: Option<Vec<Rows>>,
    steps: Vec<InsertRows>,
}
impl Copies {
    pub fn plan(project: &Project, layout: Layout, source: &str, target: &str) -> Result<Self> {
        let mut result = Self { list: None, steps: Vec::new() };
        let Ok(banks) = project.parts.get::<ParamBanks>() else { return Ok(result) };
        if banks.primary.get(layout.param()).is_none() {
            return Ok(result);
        }
        let mut list = Vec::new();
        let old = row(source);
        let new = row(target);
        let from = layout.display(source);
        let words = project.shared.get::<Localization>();
        for (name, thousands) in keys(layout) {
            let Some(doc) = banks.primary.get(name) else { continue };
            let param = doc.param();
            let mut rows = Vec::new();
            for (index, r) in param.rows().iter().enumerate() {
                let id = if thousands && r.id >= 0 && r.id / 1000 == old {
                    new * 1000 + r.id % 1000
                } else if !thousands && r.id == old {
                    new
                } else {
                    continue;
                };
                if doc.rows_with_id(id).next().is_some() {
                    continue;
                }
                let mut copy = param.copy_row(index)?;
                copy.id = id;
                let previous = copy.name.as_deref().filter(|s| !s.is_empty()).unwrap_or(&from);
                copy.name = Some(words.format("MAP_AssetVariant_Row_Name", &[&previous, &from]));
                rows.push(copy);
            }
            let version = project.documents().version(doc.id).unwrap_or(0);
            list.push(Rows { name: doc.name.clone(), doc: doc.id, version, count: rows.len() });
            if !rows.is_empty() {
                result.steps.push(InsertRows::new(doc.id, rows, Place::ById(IfTaken::Replace), NewNames::Keep));
            }
        }
        result.list = Some(list);
        Ok(result)
    }
    pub fn apply(self, project: &mut Project, target: &str) -> Result<()> {
        if self.steps.is_empty() {
            return Ok(());
        }
        project.group(HISTORY, Description::new(format!("Copy rows for {target}")), |p| {
            for step in self.steps {
                p.execute(HISTORY, Box::new(step))?;
            }
            Ok(())
        })?;
        Ok(())
    }
}
