//! What an object is connected with (`PropInfo_Region_Connection`, `PropInfo_Part_ConnectCollision`,
//! `PropInfo_Region_SmallBaseAttach`, `PropInfo_ParamJumps`).

use std::collections::HashSet;

use indexmap::IndexMap;
use sb_contract::{Project, ProjectType, Registry, Result};
use sb_fields::Value;
use sb_maps::read::{entity_id_u32, map_alias, maps};
use sb_msb::er::parts::{ConnectCollision, Part, PartData};
use sb_project::project_model::{AliasType, ProjectModel};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::entities::Role;
use crate::placement_rules::connects::{
    connects, connects_of, fits, group_count, is_open_world, load_level, target_name, Targets, LOAD_LEVELS,
    MAX_FOREIGN_AREAS, MAX_TARGETS,
};
use crate::placement_rules::{placed_bases, related_maps, sites_of, PlacedBase, SitesOf};
use crate::session::{EntityKind, MapSession, OpenMap};

pub(super) fn register(r: &mut Registry) {
    r.query("map/properties/connections", |project, args: OfObject| connections(project, args.object));
    r.query("map/connect/suggestions", |project, args: OfObject| suggestions(project, args.object));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfConnectedObject")]
pub struct OfObject {
    pub object: u32,
}

/// What there is depends on the object. Most have nothing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct Connections {
    /// The map that a region, or a connect of another game than Elden Ring, leads to.
    pub target: Option<OtherMap>,
    pub connect: Option<Connect>,
    pub collision: Option<ConnectsOfCollision>,
    /// Nightreign: the small bases that the patterns put at a region.
    pub bases: Vec<BaseHere>,
    /// The rows of params that the model of a part has.
    pub params: Vec<ParamOfModel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct OtherMap {
    pub name: String,
    pub alias: String,
    pub state: OtherMapState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum OtherMapState {
    Open,
    Closed,
    /// Neither the game nor the project has it.
    Missing,
}

/// A connect collision of Elden Ring.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Connect {
    pub target: Option<OtherMap>,
    /// The name of its collision. Null when it names none.
    pub collision: Option<String>,
    /// Null when the map doesn't have it.
    pub collision_object: Option<u32>,
    /// Whether it has the model and the place of its collision.
    pub fits: bool,
    /// What it does, in sentences.
    pub texts: Vec<Told>,
    pub usage: Told,
    /// The connects of the target that lead here, if it is open.
    pub back: Option<Vec<NamedObject>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Told {
    pub text: String,
    pub is_warning: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct NamedObject {
    pub object: u32,
    pub name: String,
}

/// The connects of a collision of Elden Ring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ConnectsOfCollision {
    pub connects: Vec<ConnectOfCollision>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ConnectOfCollision {
    pub object: u32,
    pub name: String,
    pub target: Option<String>,
    pub fits: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BaseHere {
    pub base: String,
    pub variation: i32,
    pub text: String,
    /// It is shown at this region now.
    pub is_placed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ParamOfModel {
    pub text: String,
    /// A link to the row.
    pub command: String,
}

fn connections(project: &Project, object: u32) -> Result<Connections> {
    let session = project.parts.get::<MapSession>()?;
    let map = session.map_of(object)?;
    let entity = map.entity(object)?;
    let mut found = Connections::default();
    match entity.data().downcast_ref::<Part>().map(|part| (part, &part.data)) {
        Some((part, PartData::ConnectCollision(connect))) => {
            found.connect = Some(connect_info(project, map, part, connect)?);
        }
        Some((part, PartData::Collision(_))) => {
            let connect = |(id, own, connect): (u32, &Part, &ConnectCollision)| ConnectOfCollision {
                object: id,
                name: own.name.clone(),
                target: target_name(connect.map_id),
                fits: fits(own, part),
            };
            found.collision =
                Some(ConnectsOfCollision { connects: connects_of(map, &part.name).map(connect).collect() });
        }
        _ => {
            let field = match entity.role() {
                Some(Role::Connection) => Some("TargetMapID"),
                Some(Role::ConnectCollision) => Some("MapID"),
                _ => None,
            };
            let target = field.and_then(|field| named_by(&map.value(object, field).ok()?));
            found.target = target.map(|name| other_map(project, name)).transpose()?;
        }
    }
    if entity.kind() == EntityKind::Region {
        found.bases = bases(project, map, object)?;
    }
    found.params = params(project, map, object);
    Ok(found)
}

/// The name of a map by its four numbers. One that is -1 counts as 0.
fn named_by(numbers: &Value) -> Option<String> {
    let numbers: Vec<_> = match numbers {
        Value::Bytes(bytes) => bytes.iter().map(|byte| i128::from(*byte)).collect(),
        list => (0..list.len()?).map(|at| list.item(at)?.as_integer()).collect::<Option<_>>()?,
    };
    let text = |number: &i128| format!("{:02}", if matches!(number, 255 | -1) { 0 } else { *number });
    Some(format!("m{}", numbers.iter().map(text).collect::<Vec<_>>().join("_")))
}

fn other_map(project: &Project, name: String) -> Result<OtherMap> {
    let model = project.parts.get::<ProjectModel>()?;
    let is_known = || maps(model).iter().any(|map| map.name.eq_ignore_ascii_case(&name));
    let state = match project.parts.get::<MapSession>()?.find(&name) {
        Some(_) => OtherMapState::Open,
        None if is_known() => OtherMapState::Closed,
        None => OtherMapState::Missing,
    };
    Ok(OtherMap { alias: map_alias(model, &name).to_owned(), name, state })
}

/// `DisplayConnect`
fn connect_info(project: &Project, map: &OpenMap, part: &Part, connect: &ConnectCollision) -> Result<Connect> {
    let words = project.shared.get::<Localization>();
    let target = target_name(connect.map_id);
    let name = connect.collision_name.as_deref().filter(|name| !name.is_empty());
    let collision = name.and_then(|name| {
        map.of_kind(EntityKind::Part).find_map(|(id, entity)| {
            let part = entity.data().downcast_ref::<Part>()?;
            (matches!(part.data, PartData::Collision(_)) && part.name == name).then_some((id, part))
        })
    });
    let told = |text: String| Told { text, is_warning: false };
    let warning = |text: String| Told { text, is_warning: true };

    let mut texts = Vec::new();
    if let Some(target) = &target {
        let its = || words.get("MAP_ConnectCollision_Its_Collision");
        let stand_on = name.unwrap_or_else(its);
        texts.push(told(match group_count(connect) {
            0 => words.format("MAP_ConnectCollision_Groups_None", &[target, &stand_on]),
            groups => words.format("MAP_ConnectCollision_Groups", &[&groups, target, &stand_on]),
        }));
        let level = connect.unk_t08;
        if is_open_world(connect.map_id[0]) {
            texts.push(match LOAD_LEVELS.contains(&level) {
                true => told(words.format("MAP_ConnectCollision_Load_Level", &[&load_level(connect)])),
                false => warning(words.format("MAP_ConnectCollision_Load_Level_Bad", &[&level])),
            });
        }
    }
    texts.push(told(gate(&words, connect)));

    let used = Targets::of(map, None);
    let is_over = used.maps.len() > MAX_TARGETS || used.areas.len() > MAX_FOREIGN_AREAS;
    let usage = words
        .format("MAP_ConnectCollision_Usage", &[&used.maps.len(), &MAX_TARGETS, &used.areas.len(), &MAX_FOREIGN_AREAS]);
    let back = target.as_ref().and_then(|target| project.parts.get::<MapSession>().ok()?.find(target)).map(|other| {
        let leads_here = |connect: &ConnectCollision| {
            target_name(connect.map_id).is_some_and(|name| name.eq_ignore_ascii_case(map.name()))
        };
        connects(other)
            .filter(|(.., connect)| leads_here(connect))
            .map(|(object, part, _)| NamedObject { object, name: part.name.clone() })
            .collect()
    });
    Ok(Connect {
        target: target.map(|target| other_map(project, target)).transpose()?,
        collision: name.map(str::to_owned),
        collision_object: collision.map(|(id, _)| id),
        fits: collision.is_none_or(|(_, collision)| fits(part, collision)),
        texts,
        usage: Told { text: usage, is_warning: is_over },
        back,
    })
}

/// When the connect is active (`DescribeGate`).
fn gate(words: &Localization, connect: &ConnectCollision) -> String {
    let is_off = connect.unk_t0b;
    match connect.unk_t0a {
        state @ (0 | 10 | 30) => {
            let key = if is_off { "MAP_ConnectCollision_Gate_Off" } else { "MAP_ConnectCollision_Gate_On" };
            words.format(key, &[&(300 + i32::from(state))])
        }
        11 | 12 if !is_off => words.get("MAP_ConnectCollision_Gate_Never").to_owned(),
        _ => words.get("MAP_ConnectCollision_Gate_Always").to_owned(),
    }
}

/// `PropInfo_Region_SmallBaseAttach`: those of most patterns first.
fn bases(project: &Project, map: &OpenMap, region: u32) -> Result<Vec<BaseHere>> {
    let id = map.fields(region).map_or(0, entity_id_u32);
    if id == 0 {
        return Ok(Vec::new());
    }
    let sites = sites_of(project, &SitesOf::Region(id))?.unwrap_or_default();
    let mut groups: IndexMap<_, (&str, HashSet<i32>)> = IndexMap::new();
    for site in &sites {
        let Some(base) = &site.base else { continue };
        let (_, patterns) = groups.entry((base, site.variation)).or_insert((&site.base_name, HashSet::new()));
        patterns.insert(site.pattern);
    }
    groups.sort_by(|_, (_, a), _, (_, b)| b.len().cmp(&a.len()));
    let words = project.shared.get::<Localization>();
    let name = map.name_of(region);
    let placed = placed_bases(project).unwrap_or_default();
    let base = |((base, variation), (base_name, patterns)): ((&String, i32), (&str, HashSet<i32>))| {
        let called = if base_name.trim().is_empty() { String::new() } else { format!(" {base_name}") };
        let is_here = |placed: &PlacedBase| placed.base == *base && placed.map == map.name() && placed.region == name;
        BaseHere {
            text: words.format("MAP_SmallBase_Entry", &[base, &called, &variation, &patterns.len()]),
            is_placed: placed.iter().any(is_here),
            variation,
            base: base.clone(),
        }
    };
    Ok(groups.into_iter().map(base).collect())
}

/// `PropInfo_ParamJumps`
fn params(project: &Project, map: &OpenMap, object: u32) -> Vec<ParamOfModel> {
    let Ok(model) = project.parts.get::<ProjectModel>() else { return Vec::new() };
    if !matches!(model.descriptor.project_type, ProjectType::ER | ProjectType::AC6) {
        return Vec::new();
    }
    let (param, aliases) = match map.entity(object).ok().and_then(|entity| entity.role()) {
        Some(Role::Asset) => ("AssetEnvironmentGeometryParam", AliasType::Assets),
        Some(Role::Enemy | Role::DummyEnemy) => ("ChrModelParam", AliasType::Characters),
        _ => return Vec::new(),
    };
    let Ok(Value::String(name)) = map.value(object, "ModelName") else { return Vec::new() };
    let digits: String = name.chars().filter(char::is_ascii_digit).collect();
    let Ok(row) = digits.parse::<i32>() else { return Vec::new() };
    let alias = model.aliases.name(aliases, &name.to_ascii_lowercase()).filter(|alias| !alias.is_empty());
    let text = match alias {
        Some(alias) => format!("{param} {row} - {alias}"),
        None => format!("{param} {row}"),
    };
    vec![ParamOfModel { text, command: format!("param/select/-1/{param}/{row}") }]
}

/// The maps to connect a collision to: the open ones, then those beside this one.
fn suggestions(project: &Project, collision: u32) -> Result<Vec<OtherMap>> {
    let session = project.parts.get::<MapSession>()?;
    let own = session.map_of(collision)?.name();
    let mut names: Vec<_> = session.maps().iter().map(|map| map.name().to_owned()).collect();
    names.extend(related_maps(project, own)?.into_iter().map(|related| related.map));
    let mut seen = HashSet::from([own.to_owned()]);
    names.retain(|name| seen.insert(name.clone()));
    let model = project.parts.get::<ProjectModel>()?;
    let map = |name: String| OtherMap {
        alias: map_alias(model, &name).to_owned(),
        state: if session.find(&name).is_some() { OtherMapState::Open } else { OtherMapState::Closed },
        name,
    };
    Ok(names.into_iter().map(map).collect())
}
