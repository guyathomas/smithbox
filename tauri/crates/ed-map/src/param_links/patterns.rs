//! The map patterns of Nightreign: the rows of several params that have one pattern ID (`MapPatternTool`).

use std::collections::BTreeMap;

use ed_param::assets::ParamAssets;
use ed_param::bank::ParamDoc;
use ed_param::edit_core::{IfTaken, InsertRows, NewNames, Place, HISTORY};
use sb_contract::{AppError, Description, DocId, Project, Result};
use sb_edit::Edit;
use sb_params::Param;
use sb_settings::{Localization, Settings};
use serde::Serialize;
use ts_rs::TS;

use super::placement::{AttachRow, PlacedBaseRow};
use super::slots::NamedRow;
use crate::placement_rules::{doc, Table, ATTACH_POINTS, SITES, SMALL_BASES};

const PLAY_AREAS: &str = "LotResultPlayAreaParam";
const FLAGS: &str = "LotResultMapPatternFlag";
const MANUAL: &str = "ManualMapPattern";
/// Those whose rows a pattern has, in the order in which they are copied.
const PARAMS: [&str; 4] = [PLAY_AREAS, FLAGS, SITES, MANUAL];

const PATTERN: &str = "patternId";
const SHIFTING_EARTH: &str = "PATTERN_MODIFIER";
const NIGHTLORD: &str = "NIGHTLORD";

/// Every pattern by its ID, with the first name that a row of it has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct MapPatterns {
    pub docs: Vec<DocId>,
    pub patterns: Vec<NamedRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MapPattern {
    pub docs: Vec<DocId>,
    /// With its number.
    pub shifting_earth: Option<String>,
    pub nightlord: Option<String>,
    pub play_areas: Vec<PatternRow>,
    pub flags: Vec<PatternRow>,
    pub sites: Vec<SiteRow>,
    /// How many rows of `ManualMapPattern` it has.
    pub manual: u32,
}

/// A row with what it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct PatternRow {
    pub param: String,
    pub id: i32,
    pub text: String,
}

/// A row of `LotResultSmallBaseAndSpot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SiteRow {
    pub param: String,
    pub id: i32,
    pub attach_id: i32,
    /// Null when there is no such row.
    pub attach: Option<AttachRow>,
    pub base_id: i32,
    pub base: Option<PlacedBaseRow>,
    pub variation: i32,
}

/// The indices of the rows with a pattern ID.
fn rows_of(param: &Param, pattern: i32) -> Vec<usize> {
    let table = Table::new(param, [PATTERN]);
    let has = |index: &usize| table.is_some_and(|table| table.numbers(*index)[0] == pattern);
    (0..param.rows().len()).filter(has).collect()
}

fn docs(project: &Project, names: &[&str]) -> Vec<DocId> {
    names.iter().filter_map(|name| Some(doc(project, name)?.id)).collect()
}

/// `None` when the game has none.
pub(super) fn patterns(project: &Project) -> Result<Option<MapPatterns>> {
    let lots = doc(project, SITES).or_else(|| doc(project, PLAY_AREAS));
    if lots.and_then(|doc| Table::new(doc.param(), [PATTERN])).is_none() {
        return Ok(None);
    }
    let mut found = BTreeMap::<i32, String>::new();
    for doc in [PLAY_AREAS, FLAGS, SITES].iter().filter_map(|name| doc(project, name)) {
        let Some(table) = Table::new(doc.param(), [PATTERN]) else { continue };
        for (row, (_, [pattern])) in doc.param().rows().iter().zip(table.rows()) {
            let name = found.entry(pattern).or_default();
            if name.trim().is_empty() {
                *name = row.name.clone().unwrap_or_default();
            }
        }
    }
    let patterns = found.into_iter().map(|(id, name)| NamedRow { id, name }).collect();
    Ok(Some(MapPatterns { docs: docs(project, &PARAMS), patterns }))
}

/// `EnumLabel`: a number with the name that the project has for it.
fn label(project: &Project, key: &str, value: i32) -> String {
    let settings = project.shared.get::<Settings>();
    let assets = project.parts.get::<ParamAssets>().ok();
    let option = assets.and_then(|assets| assets.enums.get(key)?.option(&value.to_string()));
    let name = option.map(|option| option.name(&settings.param_editor.ParamEditor_Annotation_Language));
    match name.filter(|name| !name.is_empty()) {
        Some(name) => format!("{value} ({name})"),
        None => value.to_string(),
    }
}

/// What the rows of a pattern say.
pub(super) fn pattern(project: &Project, pattern: i32) -> Result<MapPattern> {
    let words = project.shared.get::<Localization>();
    let rows = |name: &str| {
        let doc = doc(project, name);
        doc.into_iter().flat_map(move |doc| rows_of(doc.param(), pattern).into_iter().map(move |index| (doc, index)))
    };
    let number = |(doc, index): (&ParamDoc, usize), field: &str| {
        Table::new(doc.param(), [field]).map(|table| table.numbers(index)[0])
    };
    let row = |(doc, index): (&ParamDoc, usize), text: String| PatternRow {
        param: doc.name.clone(),
        id: doc.param().rows()[index].id,
        text,
    };

    let play_areas = rows(PLAY_AREAS).map(|at| {
        let fields = ["playArea1", "playArea2", "bossId1", "bossId2", "extraBossId1", "extraBossId2"];
        let values = fields.iter().filter_map(|field| Some((field, number(at, field)?)));
        let texts: Vec<_> =
            values.filter(|(_, value)| *value > 0).map(|(field, value)| format!("{field} {value}")).collect();
        row(at, texts.join(", "))
    });
    let flags = rows(FLAGS).map(|at| {
        let mut text = label(project, SHIFTING_EARTH, number(at, "modifier").unwrap_or_default());
        let flag = number(at, "eventFlag").unwrap_or_default() as u32;
        if flag != 0 {
            text = format!("{text}, {}", words.format("PARAM_MapPattern_Event_Flag", &[&flag]));
        }
        row(at, text)
    });
    // From 10, which is Limveld, to 15: the tens of the number of its tiles
    let shifting = rows(FLAGS).filter_map(|at| number(at, "modifier")).find(|modifier| (10..=15).contains(modifier));
    let boss = rows(FLAGS).filter_map(|at| number(at, "targetBoss")).find(|boss| *boss >= 0);

    let points = doc(project, ATTACH_POINTS);
    let site = |at: (&ParamDoc, usize)| -> Result<SiteRow> {
        let of = |field| number(at, field).unwrap_or_default();
        let (attach_id, base_id, variation) = (of("attachId"), of("smallBaseMapId"), of("variationId"));
        let attach = points.and_then(|doc| Some((doc, doc.param().index_of_id(attach_id)?)));
        let PatternRow { param, id, .. } = row(at, String::new());
        Ok(SiteRow {
            param,
            id,
            attach_id,
            attach: attach.map(|(doc, index)| AttachRow::new(project, doc, index)).transpose()?.flatten(),
            base_id,
            base: PlacedBaseRow::new(project, base_id, variation)?,
            variation,
        })
    };
    let read = [PLAY_AREAS, FLAGS, SITES, MANUAL, ATTACH_POINTS, SMALL_BASES];
    Ok(MapPattern {
        docs: docs(project, &read),
        shifting_earth: shifting.map(|modifier| label(project, SHIFTING_EARTH, modifier)),
        nightlord: boss.map(|boss| label(project, NIGHTLORD, boss)),
        play_areas: play_areas.collect(),
        flags: flags.collect(),
        sites: rows(SITES).map(site).collect::<Result<_>>()?,
        manual: rows(MANUAL).count() as u32,
    })
}

/// Copies every row of a pattern to another pattern ID, in one step. The copies get the IDs behind the last one of their param.
pub(super) fn clone(project: &mut Project, pattern: i32, target: i32) -> Result<()> {
    project.take_back()?;
    let words = project.shared.get::<Localization>();
    let known = patterns(project)?.map(|found| found.patterns).unwrap_or_default();
    if target < 0 || known.iter().any(|known| known.id == target) {
        return Err(AppError::refused(words.format("PARAM_MapPattern_Clone_Taken", &[&target])));
    }
    let mut steps = Vec::new();
    for doc in PARAMS.iter().filter_map(|name| doc(project, name)) {
        let param = doc.param();
        let Some(column) = Table::new(param, [PATTERN]).map(|table| table.column(0)) else { continue };
        let last = param.rows().iter().map(|row| row.id).max().unwrap_or_default();
        let mut rows = Vec::new();
        for (step, index) in (1..).zip(rows_of(param, pattern)) {
            let mut row = param.copy_row(index)?;
            let too_far = || AppError::refused(words.get("PARAM_PasteMenu_ID_Out_Of_Range"));
            row.id = last.checked_add(step).ok_or_else(too_far)?;
            column.write(&mut row.data, param.big_endian, &column.parse_value(&target.to_string())?)?;
            rows.push(row);
        }
        if !rows.is_empty() {
            steps.push(InsertRows::new(doc.id, rows, Place::ById(IfTaken::Next(1)), NewNames::Keep));
        }
    }
    let name = Description::new(words.format("PARAM_MapPattern_Clone_History", &[&pattern, &target]));
    project.group(HISTORY, name, |project| {
        steps.into_iter().try_for_each(|step| project.execute(HISTORY, Box::new(step)).map(drop))
    })?;
    Ok(())
}
