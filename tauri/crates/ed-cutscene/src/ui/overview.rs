//! What a cut has, for the properties panel while nothing is selected (`CutscenePropertiesView.DisplayScene`).

use sb_contract::{DocId, Project, Registry, Result};
use sb_core::filter::Candidate;
use sb_io::Vector3;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::scene::Scene;
use super::timeline::span;
use crate::core::camera::Axes;
use crate::core::events::unplaced_animations;

pub(super) fn register(r: &mut Registry) {
    r.query("cutscene/overview", overview);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "CutsceneAtFrame")]
pub struct AtFrame {
    pub view: u32,
    /// Where the playhead is.
    pub frame: f32,
}

/// The lists have what the search of the view finds, and the counts all.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CutsceneOverview {
    pub problems: Vec<String>,
    pub cameras: Vec<CameraInfo>,
    pub camera_count: usize,
    pub actors: Vec<ActorInfo>,
    pub actor_count: usize,
    pub placements: Vec<PlacementInfo>,
    pub placement_count: usize,
    pub docs: Vec<DocId>,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "CutsceneCameraInfo")]
pub struct CameraInfo {
    pub name: String,
    /// The first of its events.
    pub event: Option<u32>,
    /// From the start of the first event to the end of the last.
    pub frames: Option<(i32, i32)>,
    /// In degrees, at the playhead.
    pub fov: Option<f32>,
    pub near: f32,
    pub far: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "CutsceneActorInfo")]
pub struct ActorInfo {
    pub name: String,
    pub event: Option<u32>,
    pub model: Option<String>,
    pub bones: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "CutscenePlacementInfo")]
pub struct PlacementInfo {
    /// The id of its animation, for `cutscene/view/select-placement`.
    pub animation: u32,
    pub name: String,
    /// At the playhead.
    pub position: (f32, f32, f32),
    pub can_move: bool,
    /// Without an `offset.sib`, which `cutscene/placement/add-offsets` adds.
    pub is_unplaced: bool,
    /// There is nothing that moves it.
    pub at_origin: bool,
}

pub(super) fn parts(vector: Vector3) -> (f32, f32, f32) {
    (vector.x, vector.y, vector.z)
}

fn overview(project: &Project, args: AtFrame) -> Result<CutsceneOverview> {
    let mut overview = CutsceneOverview { version: project.version(), ..CutsceneOverview::default() };
    let Some((shown, scene)) = Scene::of_view(project, args.view)? else { return Ok(overview) };
    let filter = shown.view.property_search.filter();
    let axes = Axes::from_settings(&project.shared.get());
    let is_shown = |name: &str, other: &str| filter.matches(&Candidate::new(name).alias(other));
    overview.docs = vec![shown.cutscene.doc];
    overview.problems.clone_from(&scene.problems);
    overview.camera_count = scene.cameras.len();
    overview.actor_count = scene.actors.len();
    overview.placement_count = scene.placements.len();
    for camera in scene.cameras.iter().filter(|camera| is_shown(&camera.resource.data.name, "")) {
        let spans: Vec<_> = camera.events.iter().map(|event| span(event)).collect();
        let start = spans.iter().map(|(start, _)| *start).min();
        overview.cameras.push(CameraInfo {
            name: camera.resource.data.name.clone(),
            event: camera.events.first().map(|event| event.id),
            frames: start.zip(spans.iter().map(|(_, end)| *end).max()),
            fov: camera.fov(args.frame, &axes).map(f32::to_degrees),
            near: camera.near,
            far: camera.far,
        });
    }
    for actor in &scene.actors {
        let name = &actor.resource.data.name;
        if !is_shown(name, actor.model.as_deref().unwrap_or_default()) {
            continue;
        }
        let is_its = |event: &&std::sync::Arc<crate::core::Event>| event.resource.id() == Some(actor.resource.id);
        overview.actors.push(ActorInfo {
            name: name.clone(),
            event: scene.cut.events().find(is_its).map(|event| event.id),
            model: actor.model.clone(),
            bones: actor.track.map(|track| track.skeleton.bones.len()),
        });
    }
    let unplaced = unplaced_animations(scene.content, scene.cut);
    for placement in &scene.placements {
        let Some(animation) = scene.content.resource(placement.animation) else { continue };
        if !is_shown(&animation.data.name, "") {
            continue;
        }
        overview.placements.push(PlacementInfo {
            animation: animation.id,
            name: animation.data.name.clone(),
            position: parts(placement.at(args.frame).translation()),
            can_move: placement.can_move(),
            is_unplaced: placement.offset.is_none() && !unplaced.is_empty(),
            at_origin: placement.keys.is_empty(),
        });
    }
    Ok(overview)
}
