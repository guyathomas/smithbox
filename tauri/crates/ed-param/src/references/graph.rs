//! The curve that a row of a param stands for, such as how much damage a level of strength adds
//! (`CalcCorrectGraphHelper`, `ParamUtils.getCalcCorrectedData`, `ParamUtils.getSoulCostData`).

use std::fmt::Write;

use sb_contract::services::platform::{PickOptions, Platform};
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::assets::{CalcCorrectDef, ParamAssets, SoulCostDef};
use crate::bank::ParamBanks;
use crate::edit_core::{ParamField, ParamViews};
use crate::search_engine::RowRef;

/// More points than this are a mistake in the row.
const MOST: usize = 1_000_000;
/// Values beyond it are cut off.
const LIMIT: f64 = 1e12;

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "GraphOf")]
pub struct Of {
    pub view: u32,
}

/// One value for each whole number from `start` on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ParamGraph {
    pub row: i32,
    /// The titles of the axes. Empty for none.
    pub x: String,
    pub y: String,
    pub start: f64,
    pub values: Vec<f64>,
    pub min: f64,
    pub max: f64,
    /// Why there is no curve.
    pub problem: Option<String>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

/// The values of a curve and what the axis of them shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Curve {
    pub start: f64,
    pub values: Vec<f64>,
    pub min: f64,
    pub max: f64,
}

/// The FCS params of Armored Core VI: rates over five distances, straight from one to the next.
const FCS: &str = "EQUIP_PARAM_FCS_ST";

/// Their metadata names three of the five rates, so that C# takes distances for rates.
fn fcs() -> CalcCorrectDef {
    let stages = |name: &str| (0..5).map(|stage| format!("{name}{stage}")).collect();
    CalcCorrectDef {
        stage_max_val: stages("stageMaxVal"),
        stage_max_grow_val: stages("stageMaxGrowVal"),
        adj_point_max_grow_val: None,
        fcs_max_dist: None,
    }
}

/// Of the row that is active in the view. Null when its param has no curves, or the setting is off.
pub fn graph(project: &Project, args: Of) -> Result<Option<ParamGraph>> {
    if !project.shared.get::<Settings>().param_editor.ParamEditor_Field_List_Display_Graph {
        return Ok(None);
    }
    let banks = project.parts.get::<ParamBanks>()?;
    let assets = project.parts.get::<ParamAssets>()?;
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let found = view.active_row().filter(|_| view.stay().is_none()).and_then(|row| banks.find(row));
    let Some(row) = found.and_then(|(doc, index)| RowRef::new(doc, index)) else { return Ok(None) };
    let Some(def) = row.doc.param().applied_paramdef() else { return Ok(None) };
    let is_fcs = def.param_type == FCS;
    let meta = assets.meta(&def.param_type);
    let Some(meta) = meta.filter(|meta| meta.calc_correct.is_some() || meta.soul_cost.is_some()) else {
        return Ok(None);
    };
    // This FCS has the curve of another one
    if number(&row, "inheritanceFcsParamId").is_ok_and(|parent| parent != -1.0) {
        return Ok(None);
    }
    let words = project.shared.get::<Localization>();
    let titles = assets.graph_annotations.iter().find(|entry| entry.row_id == row.id.to_string());
    let mut graph =
        ParamGraph { row: row.id, version: project.version(), docs: vec![row.doc.id], ..ParamGraph::default() };
    if let Some(titles) = titles {
        (graph.x, graph.y) = (titles.x.clone(), titles.y.clone());
    }
    let get = |field: &str| number(&row, field);
    let curve = match (&meta.soul_cost, &meta.calc_correct) {
        (Some(cost), _) if cost.cost_row == row.id => soul_cost(cost, get),
        _ if is_fcs => calc_correct(&fcs(), get),
        (_, Some(def)) => calc_correct(def, get),
        _ => return Ok(None),
    };
    let problem = |key| Some(words.get(&format!("PARAM_FieldDecorator_Graph_Error_{key}")).to_owned());
    match curve {
        Err(error) => {
            graph.problem =
                Some(format!("{} {}", words.get("PARAM_FieldDecorator_Graph_Error_Unable_to_Draw"), error.message));
        }
        Ok(curve) if curve.values.len() < 2 => graph.problem = problem("Mismatched_Data"),
        Ok(curve) if !curve.start.is_finite() || !curve.min.is_finite() || !curve.max.is_finite() => {
            graph.problem = problem("Invalid_Axis_Limits");
        }
        Ok(curve) if curve.values.iter().any(|value| !value.is_finite()) => graph.problem = problem("Invalid_Values"),
        Ok(curve) => {
            graph.start = curve.start;
            graph.values = curve.values.into_iter().map(|value| value.clamp(-LIMIT, LIMIT)).collect();
            // C# has limits for positive values, but its graph can be moved
            graph.min = graph.values.iter().copied().fold(curve.min.clamp(-LIMIT, LIMIT), f64::min);
            graph.max = graph.values.iter().copied().fold(curve.max.clamp(-LIMIT, LIMIT), f64::max);
            if graph.max <= graph.min {
                graph.max = graph.min + 1.0;
            }
        }
    }
    Ok(Some(graph))
}

fn number(row: &RowRef, field: &str) -> Result<f64> {
    let found = ParamField::of(row.doc.param(), field);
    let found = found.ok_or_else(|| AppError::not_found(format!("There is no field \"{field}\"")))?;
    // By its text, as in C#: 0.1 and not 0.10000000149
    let text = row.value(&found)?.to_string();
    text.parse().map_err(|_| AppError::invalid(format!("{field}: {text}")))
}

/// `getCalcCorrectedData`. With `fcs_max_dist`, which no metadata has now, C# always fails, because it takes the length for a
/// number of another type. `get` gives the value of a field.
pub fn calc_correct(def: &CalcCorrectDef, get: impl Fn(&str) -> Result<f64>) -> Result<Curve> {
    let all = |fields: &[String]| fields.iter().map(|field| get(field)).collect::<Result<Vec<_>>>();
    let inputs = all(&def.stage_max_val)?;
    let outputs = all(&def.stage_max_grow_val)?;
    let bends = def.adj_point_max_grow_val.as_deref().map(all).transpose()?;
    let furthest = def.fcs_max_dist.as_deref().map(&get).transpose()?;
    let (Some(&first), Some(&last), Some(&end)) = (inputs.first(), inputs.last(), outputs.last()) else {
        return Ok(Curve::default());
    };
    let length = (last - first + 1.0) as i32;
    if !(1..=MOST as i32).contains(&length) {
        return Ok(Curve::default());
    }
    let length = furthest.map_or(length, |furthest| furthest as i32).clamp(0, MOST as i32);
    let value = |step: i32| {
        if furthest.is_some() && f64::from(step) >= last {
            return end;
        }
        let input = f64::from(step) + first;
        let band = inputs.iter().skip(1).take_while(|next| **next < input).count();
        let (Some(next), Some(from), Some(to)) = (inputs.get(band + 1), outputs.get(band), outputs.get(band + 1))
        else {
            return end;
        };
        let way = if inputs[band] == *next { 0.0 } else { (input - inputs[band]) / (next - inputs[band]) };
        let way = match bends.as_ref().and_then(|bends| bends.get(band)) {
            None => way,
            Some(bend) if *bend >= 0.0 => way.powf(*bend),
            Some(bend) => 1.0 - (1.0 - way).powf(-bend),
        };
        way * (to - from) + from
    };
    let values = (0..length).map(value).collect();
    let least = outputs.iter().copied().fold(f64::INFINITY, f64::min);
    let greatest = outputs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let (min, max) = match furthest {
        None => (least * f64::from(-1.12_f32), greatest * f64::from(1.12_f32)),
        Some(_) => (0.0, f64::from(1.05_f32)),
    };
    Ok(Curve { start: first.trunc(), values, min, max })
}

/// `getSoulCostData`: what each level costs.
pub fn soul_cost(def: &SoulCostDef, get: impl Fn(&str) -> Result<f64>) -> Result<Curve> {
    let early = get(&def.init_inclination_soul)?;
    let added = get(&def.adjustment_value)?;
    let late = get(&def.boundary_inclination_soul)?;
    let boundary = get(&def.boundary_value)?;
    let cost = |level: i32| {
        let level = f64::from(level + 80);
        let square = level * level;
        let over = (level - boundary).max(0.0);
        (square * late * over + square * early + added).floor()
    };
    let values: Vec<_> = (0..=def.max_level.clamp(0, MOST as i32)).map(cost).collect();
    let max = values.last().copied().unwrap_or_default();
    Ok(Curve { start: 0.0, values, min: 0.0, max })
}

/// Writes the points into a file in a folder that the user picks. Null when they don't pick one.
pub fn export(cx: &TaskContext, args: Of) -> Result<Option<String>> {
    let Some(graph) = cx.read(|project| graph(project, args))?.filter(|graph| graph.problem.is_none()) else {
        return Ok(None);
    };
    let words = cx.shared().get::<Localization>();
    let platform =
        cx.shared().service::<dyn Platform>().ok_or_else(|| AppError::unsupported("There are no dialogs"))?;
    let title = words.get("PARAM_FieldDecorator_Graph_Export_Select_Folder").to_owned();
    let Some(folder) = platform.pick_folder(&PickOptions { title: Some(title), ..PickOptions::default() })? else {
        return Ok(None);
    };
    let mut text = String::from("X,Y\n");
    for (step, value) in graph.values.iter().enumerate() {
        let _ = writeln!(text, "{},{value}", graph.start + step as f64);
    }
    let path = std::path::Path::new(&folder).join(format!("graph_export_{}.csv", graph.row));
    let shown = path.display().to_string();
    std::fs::write(&path, text).map_err(|error| {
        let error = AppError::from(error);
        let what = words.format("PARAM_FieldDecorator_Graph_Export_Data_FAIL", &[&graph.row]);
        AppError { message: format!("{what} {shown}: {}", error.message), ..error }
    })?;
    tracing::info!("{} {shown}", words.format("PARAM_FieldDecorator_Graph_Export_Data_PASS", &[&graph.row]));
    Ok(Some(shown))
}
