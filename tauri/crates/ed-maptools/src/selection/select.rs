//! Selects the objects of the shown map that are like the selected ones, or that conditions find (`SelectAllAction`), and
//! what stands on a collision (`SelectCollisionRefAction`).

use std::collections::HashSet;

use ed_map::check_search::MapSearch;
use ed_map::entities::{Places, References, Role};
use ed_map::session::{select, MapSession, MapViews, OpenMap};
use sb_contract::list::SelectMode;
use sb_contract::{Project, Registry, Result};
use sb_fields::Value;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::refused;
use crate::query::scope::{shown_map, OfView};

pub(super) fn register(r: &mut Registry) {
    r.query("map/selection/about", |project, args: OfView| about(project, args.view));
    r.query("map/selection/names", |project, args: OfView| names(project, args.view));
    r.edit("map/selection/like", |project, args: SelectLike| {
        let objects = like(project, args.view, args.like)?;
        replace(project, args.view, &objects)
    });
    r.query("map/selection/problems", |project, args: Matching| {
        let Some(map) = shown_map(project, args.view)? else { return Ok(Vec::new()) };
        Ok(args.searches().flat_map(|search| search.problems(project, map)).collect::<Vec<_>>())
    });
    r.edit("map/selection/matching", |project, args: Matching| {
        let objects = matching(project, &args)?;
        replace(project, args.view, &objects)
    });
    r.edit("map/selection/add-partners", |project, args: OfView| add_partners(project, args.view));
}

/// What the selected objects have in common with those to select.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "SelectMapObjectsLike")]
pub enum Like {
    Type,
    ModelName,
    /// Called ceremony in Dark Souls III.
    Layer,
}

/// What a collision and the parts on it are to each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapCollisionPartner")]
pub enum Partner {
    /// A collision is selected, and parts refer to it.
    Parts,
    /// A part is selected, which can refer to a collision.
    Collision,
}

/// What can be done with the selection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapSelectionAbout")]
pub struct About {
    pub count: usize,
    pub has_model: bool,
    pub has_layer: bool,
    pub partner: Option<Partner>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct SelectLike {
    pub view: u32,
    pub like: Like,
}

/// Each input is one condition, as the search of Map Contents takes it.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MatchingMapObjects")]
pub struct Matching {
    pub view: u32,
    pub inputs: Vec<String>,
    /// Whether one that fits is enough.
    pub any: bool,
}

impl Matching {
    fn searches(&self) -> impl Iterator<Item = MapSearch> + '_ {
        self.inputs.iter().filter(|input| !input.trim().is_empty()).map(|input| MapSearch::new(input, false))
    }
}

/// The selected objects with their maps. A map itself can be selected too, and isn't one.
pub(super) fn selected(project: &Project, view: u32) -> Result<Vec<(&OpenMap, u32)>> {
    let session = project.parts.get::<MapSession>()?;
    let objects = project.parts.get::<MapViews>()?.get(view)?.objects().iter();
    let with_map = |object: &u32| {
        let map = session.map_of(*object).ok()?;
        (*object != map.root()).then_some((map, *object))
    };
    Ok(objects.filter_map(with_map).collect())
}

fn replace(project: &mut Project, view: u32, objects: &[u32]) -> Result<usize> {
    select(project, view, objects, SelectMode::Replace)?;
    Ok(objects.len())
}

fn model_name(places: &Places, object: u32) -> Option<String> {
    match places.property(object, "ModelName") {
        Some(Value::String(name)) if !name.is_empty() => Some(name),
        _ => None,
    }
}

fn layer(places: &Places, object: u32) -> Option<Value> {
    places.property(object, "MapStudioLayer")
}

fn partner(map: &OpenMap, object: u32) -> Option<Partner> {
    let entity = map.entity(object).ok()?;
    match entity.role() {
        Some(Role::Collision) => Some(Partner::Parts),
        Some(Role::ConnectCollision) => None,
        _ => (entity.kind() == ed_map::session::EntityKind::Part).then_some(Partner::Collision),
    }
}

fn about(project: &Project, view: u32) -> Result<About> {
    let selected = selected(project, view)?;
    let Some((map, first)) = selected.first().copied() else { return Ok(About::default()) };
    Ok(About {
        count: selected.len(),
        has_model: selected.iter().any(|(map, object)| model_name(&Places::of(project, map), *object).is_some()),
        has_layer: layer(&Places::of(project, map), first).is_some(),
        partner: partner(map, first),
    })
}

/// For the clipboard (`EntityInfoAction`).
fn names(project: &Project, view: u32) -> Result<String> {
    let names = selected(project, view)?.into_iter().map(|(map, object)| map.name_of(object));
    Ok(names.filter(|name| !name.is_empty()).collect::<Vec<_>>().join(", "))
}

fn like(project: &Project, view: u32, like: Like) -> Result<Vec<u32>> {
    let selected = selected(project, view)?;
    let Some((first_map, first)) = selected.first().copied() else {
        return Err(refused(project, "MAPSEL_No_Selection"));
    };
    let map = shown_map(project, view)?.ok_or_else(|| refused(project, "MAPSEL_No_Map"))?;
    let places = Places::of(project, map);
    let objects = map.objects().iter().copied();
    Ok(match like {
        Like::Type => {
            // Parts, regions and events can have types of one name
            let ty = |map: &OpenMap, object: u32| Some((map.entity(object).ok()?.kind(), map.type_name(object).ok()?));
            let types: HashSet<_> = selected.iter().filter_map(|(map, object)| ty(map, *object)).collect();
            objects.filter(|object| ty(map, *object).is_some_and(|ty| types.contains(&ty))).collect()
        }
        Like::ModelName => {
            let name = |(map, object): &(&OpenMap, u32)| model_name(&Places::of(project, map), *object);
            let names: HashSet<_> = selected.iter().filter_map(name).collect();
            if names.is_empty() {
                return Err(refused(project, "MAPSEL_No_Model"));
            }
            objects.filter(|object| model_name(&places, *object).is_some_and(|name| names.contains(&name))).collect()
        }
        Like::Layer => {
            let of_first = layer(&Places::of(project, first_map), first);
            let of_first = of_first.ok_or_else(|| refused(project, "MAPSEL_No_Layer"))?;
            objects.filter(|object| layer(&places, *object).as_ref() == Some(&of_first)).collect()
        }
    })
}

/// Without a condition everything fits.
fn matching(project: &Project, args: &Matching) -> Result<Vec<u32>> {
    let map = shown_map(project, args.view)?.ok_or_else(|| refused(project, "MAPSEL_No_Map"))?;
    let found = args.searches().map(|search| search.find(project, map).into_iter().collect::<HashSet<u32>>());
    let found: Vec<_> = found.collect();
    let is_match = |object: &u32| match args.any && !found.is_empty() {
        true => found.iter().any(|found| found.contains(object)),
        false => found.iter().all(|found| found.contains(object)),
    };
    Ok(map.objects().iter().copied().filter(is_match).collect())
}

/// Adds the parts that refer to the selected collision, or the collision of the selected part. Gives how many.
fn add_partners(project: &mut Project, view: u32) -> Result<usize> {
    let selected = selected(project, view)?;
    let first = selected.first().and_then(|(map, object)| Some((*map, *object, partner(map, *object)?)));
    let Some((map, object, partner)) = first else { return Ok(0) };
    let references = References::of(map);
    let partners: Vec<u32> = match partner {
        Partner::Parts => references.to(object).to_vec(),
        Partner::Collision => {
            let targets = references.from(object).iter().flat_map(|reference| &reference.targets).copied();
            let is_collision = |id: &u32| map.entity(*id).is_ok_and(|entity| entity.role() == Some(Role::Collision));
            targets.filter(is_collision).collect()
        }
    };
    let partners: Vec<u32> = partners.into_iter().collect::<HashSet<_>>().into_iter().collect();
    if !partners.is_empty() {
        select(project, view, &partners, SelectMode::Add)?;
    }
    Ok(partners.len())
}
