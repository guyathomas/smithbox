//! Sections below or above the property grid. The property target for
//! these actions is the selected object in one incarnation of a map view.
mod connections;
mod edit;
mod sites;
use crate::{
    entities::{EntityInfo, References, Role},
    placement_rules::connects,
    session::{EntityKind, MapSession, MapViews, OpenMap},
};
use connections::{CollisionInfo, ConnectionInfo};
use sb_contract::{AppError, DocId, Project, ProjectType, Registry, Result};
use sb_edit::Edit;
use sb_fields::Value;
use sb_maps::read::{find_map, map_alias};
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use sites::Base;
use ts_rs::TS;

pub(super) fn register(r: &mut Registry) {
    r.query("map/properties/related", details);
    r.query("map/properties/connection-target", edit::target);
    r.edit("map/properties/connection", edit::change);
    r.edit("map/properties/base", sites::change);
    r.query("map/properties/frame", frame);
}

#[derive(Deserialize, TS)]
struct OfObject {
    view: u32,
    object: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, TS, PartialEq, Eq)]
struct Stamp {
    view: u32,
    instance: u32,
    object: u32,
    source: (DocId, u32),
    target: Option<(DocId, u32)>,
}

#[derive(Serialize, TS)]
struct Jump {
    param: String,
    row: i32,
    name: String,
    alias: Option<String>,
}

#[derive(Serialize, TS)]
struct Details {
    stamp: Stamp,
    jump: Option<Jump>,
    destination: Option<Destination>,
    collision: Option<CollisionInfo>,
    connection: Option<ConnectionInfo>,
    bases: Vec<Base>,
}

#[derive(Serialize, TS)]
struct Destination {
    name: String,
    alias: String,
    exists: bool,
    loaded: Option<u32>,
}

fn stale() -> AppError {
    AppError::conflict("The selected object or connected map changed. Refresh its properties.")
}

fn state(project: &Project, map: &OpenMap) -> Result<(DocId, u32)> {
    let id = map.id();
    Ok((id, project.documents().version(id).ok_or_else(stale)?))
}

impl Stamp {
    fn of(project: &Project, view: u32, object: u32) -> Result<Self> {
        let selected = project.parts.get::<MapViews>()?.get(view)?;
        let maps = project.parts.get::<MapSession>()?;
        let map = maps.map_of(object)?;
        if selected.objects() != [object] || map.view() != view {
            return Err(stale());
        }
        let target = destination_name(project, map, object)?
            .and_then(|name| maps.find(&name))
            .map(|target| state(project, target))
            .transpose()?;
        Ok(Self { view, instance: selected.instance(), object, source: state(project, map)?, target })
    }
    fn check(self, project: &Project) -> Result<&OpenMap> {
        if Self::of(project, self.view, self.object)? != self {
            return Err(stale());
        }
        project.parts.get::<MapSession>()?.map(self.source.0)
    }
}

impl Destination {
    fn of(project: &Project, name: String) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?;
        let loaded = project.parts.get::<MapSession>()?.find(&name).map(|m| m.view());
        Ok(Self {
            alias: map_alias(model, &name).into(),
            exists: loaded.is_some() || find_map(model, &name).is_some(),
            name,
            loaded,
        })
    }
}

/// The unset component (-1) means zero, in signed region and unsigned collision IDs alike.
fn destination(map: &OpenMap, id: u32, field: &str) -> Option<String> {
    let values = map.value(id, field).ok()?;
    let mut numbers = [0; 4];
    for (i, n) in numbers.iter_mut().enumerate() {
        let number = values.item(i)?.as_integer()?;
        *n = if matches!(number, 255 | -1) { 0 } else { u8::try_from(number).ok()? };
    }
    Some(crate::placement_rules::map_name(numbers))
}

/// The stamp, destination summary and Load action must all resolve the same target.
fn destination_name(project: &Project, map: &OpenMap, object: u32) -> Result<Option<String>> {
    let entity = map.entity(object)?;
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    Ok(match (game, entity.role()) {
        (ProjectType::ER, Some(Role::ConnectCollision)) => connections::target(map, object),
        (_, Some(Role::ConnectCollision)) => destination(map, object, "MapID"),
        (_, Some(Role::Connection)) if entity.kind() == EntityKind::Region => {
            destination(map, object, "TargetMapID").or_else(|| destination(map, object, "ConnectionMapID"))
        }
        _ => None,
    })
}

fn jump(map: &OpenMap, info: &EntityInfo) -> Option<Jump> {
    let name = match map.value(info.id, "ModelName").ok()? {
        Value::String(name) => name.to_ascii_lowercase(),
        _ => return None,
    };
    let (param, id) = match info.role? {
        Role::Asset => ("AssetEnvironmentGeometryParam", name.strip_prefix("aeg")?.replace('_', "")),
        Role::Enemy | Role::DummyEnemy => ("ChrModelParam", name.strip_prefix('c')?.to_owned()),
        _ => return None,
    };
    let row = id.parse().ok()?;
    if References::of(map).from(info.id).is_empty() {
        return None;
    }
    Some(Jump { param: param.into(), row, name: info.name.clone(), alias: info.alias.clone() })
}

fn details(project: &Project, args: OfObject) -> Result<Option<Details>> {
    let view = project.parts.get::<MapViews>()?.get(args.view)?;
    if view.objects() != [args.object] {
        return Ok(None);
    }
    let stamp = Stamp::of(project, args.view, args.object)?;
    let map = project.parts.get::<MapSession>()?.map(stamp.source.0)?;
    let object = stamp.object;
    let entity = map.entity(object)?;
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let mut result =
        Details { stamp, jump: None, destination: None, collision: None, connection: None, bases: Vec::new() };
    if matches!(game, ProjectType::ER | ProjectType::AC6)
        && matches!(entity.role(), Some(Role::Asset | Role::Enemy | Role::DummyEnemy))
    {
        result.jump = jump(map, &EntityInfo::new(project, map, object)?);
    }
    match (game, entity.role()) {
        (ProjectType::ER, Some(Role::Collision)) => {
            result.collision = Some(connections::collision(project, map, object)?)
        }
        (ProjectType::ER, Some(Role::ConnectCollision)) => {
            result.connection = Some(connections::connection(project, map, stamp)?)
        }
        _ => {
            result.destination =
                destination_name(project, map, object)?.map(|name| Destination::of(project, name)).transpose()?;
            if game == ProjectType::NR && entity.kind() == EntityKind::Region {
                result.bases = sites::at(project, map, object)?;
            }
        }
    }
    Ok(Some(result))
}

/// A property row can frame a referenced object without changing the selection.
fn frame(project: &Project, args: OfObject) -> Result<()> {
    let map = project.parts.get::<MapSession>()?.map_of(args.object)?;
    if map.view() != args.view {
        return Err(stale());
    }
    if crate::scene::stage(project, args.view).is_ok() {
        crate::scene::frame(project, args.view, map.id(), &[args.object])?;
    }
    Ok(())
}
