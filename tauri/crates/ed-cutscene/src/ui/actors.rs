//! The actors of a cut and who they are (`CutsceneActorsTool.cs`). Adding one is in [`new_actor`](super::new_actor).

use ed_map::session::MapSession;
use sb_contract::{AppError, DocId, Project, Registry, Result};
use sb_io::Vector3;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::new_actor::animation_event;
use super::overview::parts;
use super::placement::{player_stand, used_parts};
use super::scene::{Actor, Scene};
use super::views::{changes, edit_cut, CutsceneViews, OfView};
use crate::core::actors::{equip_disp_type, remove_actor, set_equip_disp_type, ActorTemplate};
use crate::core::placement::{normalize_degrees, Stand};
use crate::core::Timeline;

/// How far in front of the player a new actor stands.
const DISTANCE: f32 = 2.0;

pub(super) fn register(r: &mut Registry) {
    r.query("cutscene/actors", actors);
    r.edit("cutscene/actors/remove", |project, args: OfActor| {
        let edited = edit_cut(project, args.view, "CUTSCENE_Timeline_Delete", |content, _, cut| {
            if !remove_actor(content, cut, args.actor)? {
                return Err(AppError::not_found("The cut has no such actor any more"));
            }
            Ok(())
        })?;
        CutsceneViews::select_event(project, args.view, None)?;
        Ok(changes(edited))
    });
    r.edit("cutscene/actors/equip", |project, args: EquipActor| {
        let edited = edit_cut(project, args.view, "CUTSCENE_ActorsTool_Equip_Header", |content, _, _| {
            Ok(set_equip_disp_type(content, args.actor, args.value))
        });
        edited.map(changes)
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfCutsceneActor")]
pub struct OfActor {
    pub view: u32,
    /// The id of its resource.
    pub actor: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "EquipCutsceneActor")]
pub struct EquipActor {
    pub view: u32,
    pub actor: u32,
    /// 0 is what the player wears, and 2 nothing.
    pub value: i32,
}

/// The actors of the cut that a view shows, and what a new one needs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CutActors {
    pub cut: Option<u32>,
    pub actors: Vec<ActorRow>,
    /// Whether there is an animation that an actor can be in.
    pub can_add: bool,
    /// Whether the files of this game say what a human character wears. Else its part of the map does.
    pub has_equip: bool,
    /// In front of the player, for a new actor.
    pub position: (f32, f32, f32),
    pub facing: f32,
    /// The map behind the cutscene.
    pub map: Option<String>,
    /// Whether the Map Editor has it open, so that it can get a new part.
    pub is_map_open: bool,
    /// The parts that the cutscene has as actors, in lower case.
    pub used_parts: Vec<String>,
    pub docs: Vec<DocId>,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "CutActorRow")]
pub struct ActorRow {
    /// The id of its resource.
    pub actor: u32,
    pub name: String,
    pub model: Option<String>,
    pub looks: Looks,
}

/// What gives an actor its looks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[ts(rename = "CutActorLooks")]
pub enum Looks {
    /// The number says what this human wears: 2 is nothing.
    Equip {
        value: i32,
    },
    Player,
    /// A part of a map, which for a human also says what it wears.
    Part {
        name: String,
        chara_init: Option<i32>,
    },
    /// A human that no part was found for.
    Unresolved,
    /// Its model alone.
    Own,
}

fn looks(actor: &Actor) -> Looks {
    if let Some(value) = actor.equip.filter(|_| actor.is_human()) {
        return Looks::Equip { value };
    }
    if actor.is_player() {
        return Looks::Player;
    }
    match actor.cast {
        Some(cast) => Looks::Part { name: cast.part.clone(), chara_init: actor.is_human().then_some(cast.chara_init) },
        None if actor.is_human() => Looks::Unresolved,
        None => Looks::Own,
    }
}

/// Two steps in front of the player and facing it, or where the cut is.
fn in_front(scene: &Scene) -> Stand {
    if let Some((_, player, _)) = player_stand(scene) {
        let angle = player.facing.to_radians();
        let position = player.position + Vector3::new(angle.sin(), 0.0, angle.cos()) * DISTANCE;
        return Stand { position, facing: normalize_degrees(player.facing + 180.0) };
    }
    let first = scene.placements.first().map(|placement| placement.at(0.0).translation());
    Stand { position: first.unwrap_or(Vector3::ZERO), facing: 0.0 }
}

fn actors(project: &Project, args: OfView) -> Result<CutActors> {
    let empty = CutActors { version: project.version(), ..CutActors::default() };
    let Some((shown, scene)) = Scene::of_view(project, args.view)? else { return Ok(empty) };
    let map = project.parts.get::<CutsceneViews>()?.map_of(project, shown.cutscene);
    let has_equip = || {
        let template = ActorTemplate::find(scene.content, Some(scene.cut))?;
        let timeline =
            Timeline { id: 0, parent: crate::core::Link::NONE, parameters: template.parameters, events: Vec::new() };
        equip_disp_type(&timeline)
    };
    let stand = in_front(&scene);
    let row = |actor: &Actor| ActorRow {
        actor: actor.resource.id,
        name: actor.resource.data.name.clone(),
        model: actor.model.clone(),
        looks: looks(actor),
    };
    Ok(CutActors {
        cut: Some(scene.cut.id),
        actors: scene.actors.iter().map(row).collect(),
        can_add: animation_event(&scene).is_some(),
        has_equip: match scene.actors.is_empty() {
            true => has_equip().is_some(),
            false => scene.actors.iter().any(|actor| actor.equip.is_some()),
        },
        position: parts(stand.position),
        facing: stand.facing,
        is_map_open: map
            .as_deref()
            .is_some_and(|map| project.parts.get::<MapSession>().is_ok_and(|session| session.find(map).is_some())),
        map,
        used_parts: used_parts(scene.content),
        docs: vec![shown.cutscene.doc],
        ..empty
    })
}
