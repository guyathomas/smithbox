//! Dark Souls II: the generators, events and object instances of a map. Package `map-ds2-generators`.
//!
//! They are rows of six params that each map has. The objects of a map show them ([`EntityData::Rows`]), and the rows
//! themselves stay in the params of the project, where the Param Editor has them too. The edits in
//! [`actions`](crate::actions) change both in one step, and a save of the map writes these params with the MSB.
//!
//! [`EntityData::Rows`]: crate::session::EntityData::Rows

mod bank;
mod create;
mod loading;

use std::collections::HashSet;
use std::sync::Arc;

use ed_param::bank::{MapParam, ParamBanks};
use sb_contract::{AppError, DocId, Part, Project, Registry, Result};
use sb_params::Value;
use sb_settings::Localization;

use crate::session::{EntityData, MapBank, MapSession, OpenMap};

pub use create::create_rows;

pub fn register(r: &mut Registry) {
    r.service::<dyn MapBank>(Arc::new(bank::GeneratorBank));
}

/// The open maps that have their rows. Those of the others aren't saved (`DS2GeneratorsLoaded`).
#[derive(Debug, Default)]
pub struct LoadedGenerators(HashSet<DocId>);

impl Part for LoadedGenerators {}

impl LoadedGenerators {
    /// Whether a map shows its rows, so that others can be added.
    pub fn has(project: &Project, map: DocId) -> bool {
        project.parts.get::<Self>().is_ok_and(|loaded| loaded.0.contains(&map))
    }

    pub(crate) fn check(project: &Project, map: &OpenMap) -> Result<()> {
        if Self::has(project, map.id()) {
            return Ok(());
        }
        let missing = missing_params(project, map.name());
        Err(AppError::refused(not_loaded(&project.shared.get::<Localization>(), map.name(), missing.as_deref())))
    }
}

/// The names of the params that a map lacks. `None` without any params.
fn missing_params(project: &Project, map: &str) -> Option<Vec<String>> {
    let bank = &project.parts.get::<ParamBanks>().ok()?.primary;
    let missing = loading::ORDER.into_iter().filter(|param| bank.map_param(*param, map).is_none());
    Some(missing.map(|param| param.name(map)).collect())
}

fn not_loaded(words: &Localization, map: &str, missing: Option<&[String]>) -> String {
    match missing {
        Some(missing) => words.format("MAP_Universe_DS2_Generator_Params_Missing", &[&map, &missing.join(", ")]),
        None => words.format("MAP_Universe_DS2_Generator_No_Param_Data", &[&map]),
    }
}

/// Rows read by the scene for models and transforms. Enemy definitions come from the bank's
/// separate, load-time EnemyParam, as in GetChrIDForEnemy.
pub(crate) fn scene_versions(project: &Project, map: &OpenMap) -> Vec<(DocId, u64)> {
    if !LoadedGenerators::has(project, map.id()) {
        return vec![];
    }
    let Ok(banks) = project.parts.get::<ParamBanks>() else { return vec![] };
    [MapParam::Generator, MapParam::GeneratorRegist, MapParam::GeneratorLocation, MapParam::EventLocation]
        .into_iter()
        .filter_map(|param| banks.primary.map_param(param, map.name()))
        .map(|doc| (doc.id, doc.changes()))
        .collect()
}

/// The model of the character that a generator makes, such as `c1000`. `None` when its rows name none, and for the
/// second of two generators with the same ID.
pub fn generator_model(project: &Project, object: u32) -> Option<String> {
    let map = project.parts.get::<MapSession>().ok()?.map_of(object).ok()?;
    let EntityData::Rows { row, .. } = map.entity(object).ok()?.data() else { return None };
    let bank = &project.parts.get::<ParamBanks>().ok()?.primary;
    let generators = bank.map_param(MapParam::Generator, map.name())?;
    let index = generators.index(*row)?;
    if generators.occurrence(index) > 0 {
        return None;
    }
    let number = |doc: &ed_param::bank::ParamDoc, index: usize, column: &str| -> Option<i32> {
        match doc.param().value(index, doc.param().column(column)?).ok()? {
            Value::Text(_) | Value::Bytes(_) => None,
            value => value.to_i32().ok(),
        }
    };
    let regist = number(generators, index, "GeneratorRegistParam")?;
    let regists = bank.map_param(MapParam::GeneratorRegist, map.name())?;
    let enemy = number(regists, regists.rows_with_id(regist).next()?, "EnemyId")?;
    Some(format!("c{}", bank.enemy_model(enemy)?))
}
