//! The categories of entries, and which types each has (`MsbCategories.cs`, `MsbCategoryView.cs`).

use std::collections::HashMap;

use sb_contract::{DocId, Project, ProjectType, Result};
use sb_core::filter::{Candidate, Filter};
use sb_fields::Object;
use sb_msb::MsbEntry;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::super::contents;
use crate::session::{EntityKind, MapView, MapViews, OpenMap};

/// Game, category, type below it and C# name of the type, as `MsbCategories.cs` has them. The test compares it with
/// what that gives.
const TABLE: &str = include_str!("categories.tsv");

/// One type of entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Row {
    pub category: &'static str,
    /// Empty when the category has only this type, and doesn't list it.
    pub name: &'static str,
    /// Such as `SoulsFormats.MSBE+Part+Enemy`. An entry belongs here if its type has this name.
    pub type_name: &'static str,
}

/// Types that maps have but `MsbCategories.cs` leaves out, so that the C# program can't show their entries.
const LEFT_OUT: [(ProjectType, Row); 3] = [
    (
        ProjectType::DES,
        Row { category: "Model", name: "DummyObject", type_name: "SoulsFormats.MSBD+Model+DummyObject" },
    ),
    (ProjectType::DES, Row { category: "Model", name: "DummyEnemy", type_name: "SoulsFormats.MSBD+Model+DummyEnemy" }),
    (ProjectType::ER, Row { category: "Region", name: "Other", type_name: "SoulsFormats.MSBE+Region+Other" }),
];

/// The files beside the map have one type each.
const BESIDE: [(EntityKind, &str, &str); 9] = [
    (EntityKind::Light, "Light", "SoulsFormats.BTL+Light"),
    (EntityKind::LightAtlas, "Light Atlas", "SoulsFormats.BTAB+Entry"),
    (EntityKind::LightProbeVolume, "Light Probe", "SoulsFormats.BTPB+Group"),
    (EntityKind::AutoInvadePoint, "Auto Invade Point", "SoulsFormats.AIP+AutoInvadePointInstance"),
    (EntityKind::MultiPlayerWall, "Multiplayer Wall", "SoulsFormats.MPW+Panel"),
    (EntityKind::FogVolume, "Fog Volume", "SoulsFormats.FVB+Volume"),
    (EntityKind::MapLimitArea, "Mission Area Limit", "SoulsFormats.MSLD+Area"),
    (EntityKind::MapLimitArea, "Mission Area Limit Edge", "SoulsFormats.MSLD+Edge"),
    (EntityKind::AssetConfiguration, "Asset Configuration", "SoulsFormats.ACB+Asset"),
];

/// Routes and layers are no objects: they are listed, and that is all.
fn is_listed_only(category: &str) -> bool {
    matches!(category, "Route" | "Layer")
}

pub(super) fn rows(model: &ProjectModel) -> Vec<Row> {
    let game = match model.descriptor.project_type {
        // C# has no categories for it. Its maps are like those of Elden Ring, but its types are its own
        ProjectType::DB | ProjectType::DB_NT | ProjectType::Undefined => None,
        game => Some(format!("{game:?}")),
    };
    let of_msb = TABLE.lines().filter_map(|line| {
        let mut parts = line.split('\t');
        let is_game = parts.next() == game.as_deref();
        let mut next = || parts.next().filter(|_| is_game);
        Some(Row { category: next()?, name: next()?, type_name: next()? })
    });
    let kinds = contents::categories(model);
    let beside = BESIDE.iter().filter(|(kind, ..)| kinds.contains(kind));
    let mut rows: Vec<Row> = of_msb.collect();
    for (_, row) in LEFT_OUT.iter().filter(|(game, _)| *game == model.descriptor.project_type) {
        // The rows of a category are together
        let end = rows.iter().rposition(|other| other.category == row.category).map_or(rows.len(), |last| last + 1);
        rows.insert(end, *row);
    }
    rows.extend(beside.map(|(_, category, type_name)| Row { category, name: "", type_name }));
    rows
}

/// What the user chose: a category, and a type below it unless it has only one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MapDataChoice")]
pub struct Choice {
    pub category: String,
    pub name: Option<String>,
}

fn below<'a>(rows: &'a [Row], category: &'a str) -> impl Iterator<Item = &'a Row> + Clone + 'a {
    rows.iter().filter(move |row| row.category == category)
}

/// The type of a category that has only that one, which then isn't chosen by itself.
fn direct(rows: &[Row], category: &str) -> Option<Row> {
    let mut below = below(rows, category);
    let first = below.next()?;
    let is_only = below.next().is_none() && (first.name.is_empty() || first.name == category);
    is_only.then_some(*first)
}

impl Choice {
    /// `None` until a type is chosen.
    pub(super) fn row(&self, rows: &[Row]) -> Option<Row> {
        direct(rows, &self.category).or_else(|| {
            let name = self.name.as_deref()?;
            below(rows, &self.category).find(|row| row.name == name).copied()
        })
    }
}

impl Row {
    pub fn is_objects(&self) -> bool {
        !is_listed_only(self.category)
    }

    /// For what the map itself holds.
    pub fn kind(&self) -> Option<EntityKind> {
        match self.category {
            "Part" => Some(EntityKind::Part),
            "Region" => Some(EntityKind::Region),
            "Event" => Some(EntityKind::Event),
            _ => None,
        }
    }

    /// The name of the type alone, such as `Enemy`.
    pub fn class(&self) -> &'static str {
        self.type_name.rsplit(['+', '.']).next().unwrap_or_default()
    }
}

/// The objects and models of the map with their types.
pub(super) fn objects(map: &OpenMap) -> impl Iterator<Item = (u32, &dyn Object)> {
    map.objects().iter().chain(map.models()).filter_map(|id| Some((*id, map.fields(*id)?)))
}

/// The entries that are no objects, with their place in their list.
pub(super) fn listed<'a>(map: &'a OpenMap, category: &str) -> impl Iterator<Item = (usize, &'a dyn MsbEntry)> {
    let list = match category {
        "Route" => map.rest().param("Routes"),
        "Layer" => map.rest().param("Layers"),
        _ => None,
    };
    let entry = |(index, list): (usize, &'a dyn sb_msb::MsbParam)| Some((index, list.entry(index)?));
    list.into_iter().flat_map(|list| (0..list.len()).map(move |index| (index, list))).filter_map(entry)
}

/// How many entries of each type a map has.
#[derive(Debug)]
struct Counts(HashMap<String, u32>);

impl Counts {
    fn new(map: &OpenMap) -> Self {
        let mut counts = HashMap::new();
        let types = objects(map).map(|(_, object)| object.object_type());
        let listed = ["Route", "Layer"].into_iter().flat_map(|list| listed(map, list));
        for ty in types.chain(listed.map(|(_, entry)| entry.object_type())) {
            *counts.entry(ty.name.to_string()).or_default() += 1;
        }
        Self(counts)
    }

    fn of<'a>(&self, rows: impl Iterator<Item = &'a Row>) -> u32 {
        rows.filter_map(|row| self.0.get(row.type_name)).sum()
    }
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "OfMapDataCategories")]
pub(super) struct Of {
    view: u32,
    category: Option<String>,
    /// The search over the categories, and that over the types of the chosen one.
    text: String,
    exact: bool,
    type_text: String,
    type_exact: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapDataCategory")]
pub struct Category {
    pub name: String,
    pub count: u32,
}

/// The two lists of the panel Map Data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapDataCategories")]
pub struct Categories {
    pub map: DocId,
    pub name: String,
    pub categories: Vec<Category>,
    /// Null when no category is chosen, or one with a single type.
    pub types: Option<Vec<Category>>,
}

/// Null when the view shows no open map.
pub(super) fn categories(project: &Project, of: Of) -> Result<Option<Categories>> {
    let Some(map) = contents::shown(project, of.view)? else { return Ok(None) };
    let rows = rows(project.parts.get::<ProjectModel>()?);
    let counts = map.derived(Counts::new);
    let settings = project.shared.get::<Settings>();
    let (with_empty, with_empty_types) = (
        settings.map_editor.MapDataEditor_CategoryView_Display_Empty_Base_Categories,
        settings.map_editor.MapDataEditor_CategoryView_Display_Empty_Sub_Categories,
    );

    let filter = Filter::parse(&of.text, of.exact);
    let mut categories: Vec<Category> = Vec::new();
    for row in &rows {
        if categories.last().is_some_and(|last| last.name == row.category)
            || !filter.matches(&Candidate::new(row.category))
        {
            continue;
        }
        categories.push(Category { name: row.category.to_owned(), count: counts.of(below(&rows, row.category)) });
    }
    categories.retain(|category| with_empty || category.count > 0);

    let chosen = of.category.as_deref().filter(|category| direct(&rows, category).is_none());
    let filter = Filter::parse(&of.type_text, of.type_exact);
    let types = chosen.map(|category| {
        let types = below(&rows, category).filter(|row| filter.matches(&Candidate::new(row.name).alias(row.type_name)));
        let types = types.map(|row| Category { name: row.name.to_owned(), count: counts.of([row].into_iter()) });
        types.filter(|row| with_empty_types || row.count > 0).collect()
    });
    Ok(Some(Categories { map: map.id(), name: map.name().to_owned(), categories, types }))
}

/// Where an object is listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapDataPlace")]
pub struct Place {
    pub map: DocId,
    pub object: u32,
    pub choice: Choice,
}

/// Where the only object that is selected is listed, for the panel to follow the selection. Null for several, so that
/// adding to a selection doesn't change the category.
pub(super) fn place_of_selection(project: &Project, view: u32) -> Result<Option<Place>> {
    let Some(map) = contents::shown(project, view)? else { return Ok(None) };
    let view: &MapView = project.parts.get::<MapViews>()?.get(view)?;
    let &[object] = view.objects() else { return Ok(None) };
    let Some(fields) = map.entity(object).ok().and_then(|_| map.fields(object)) else { return Ok(None) };
    let rows = rows(project.parts.get::<ProjectModel>()?);
    let ty = fields.object_type();
    let Some(row) = rows.iter().find(|row| *row.type_name == *ty.name) else { return Ok(None) };
    let name = direct(&rows, row.category).is_none().then(|| row.name.to_owned());
    Ok(Some(Place { map: map.id(), object, choice: Choice { category: row.category.to_owned(), name } }))
}
