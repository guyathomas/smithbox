//! What the Havok files of a cut and the maps say of its actors and cameras (`CutsceneScene.cs`, `CutsceneModelResolver.cs`).
//! Reading them takes a while, so it is kept here by the file it is from: an undo that brings back a file has it at once.

use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;
use std::sync::Arc;

use sb_contract::event::ViewChange;
use sb_contract::{Project, Registry, Result, TaskContext};
use sb_resources::animation_data::SceneTrack;
use sb_scripts::mqb::ParameterValue;

use super::views::{CutsceneViews, Shown};
use super::words;
use crate::core::actors::equip_disp_type;
use crate::core::bank::{animation_reader, CutsceneBank};
use crate::core::camera::{Axes, BaseCamera, CameraKeys, CameraPose};
use crate::core::cast::{self, CastEntry};
use crate::core::placement::{placements, root_of, Placement};
use crate::core::resource_types::{CAMERA, MODEL};
use crate::core::starter::is_player;
use crate::core::{paths, Content, Cut, Event, Resource};

/// The camera that a cut has in the game when nothing says otherwise.
const NEAR: f32 = 0.1;
const FAR: f32 = 10000.0;

pub(super) fn register(r: &mut Registry) {
    r.edit("cutscene/view/log", |project, args: super::views::OfView| {
        let text = describe(project, args.view)?;
        tracing::info!("{text}");
        Ok(())
    });
}

type Tracks = Result<Arc<Vec<Arc<SceneTrack>>>, String>;
type Cast = Result<HashMap<String, Option<CastEntry>>, String>;

#[derive(Debug, Default)]
pub(super) struct Scenes {
    /// The skeletons and clips of a Havok file.
    files: Vec<(Arc<[u8]>, Tracks)>,
    /// The parts of maps that the actors of a cutscene are, by its name and the map shown behind it. The actors are in lower
    /// case.
    casts: HashMap<(String, Option<String>), Cast>,
}

impl Scenes {
    fn tracks(&self, file: &Arc<[u8]>) -> Option<&Tracks> {
        self.files.iter().find(|(data, _)| Arc::ptr_eq(data, file)).map(|(_, tracks)| tracks)
    }

    fn track(&self, file: &Arc<[u8]>, name: &str) -> Option<&Arc<SceneTrack>> {
        let tracks = self.tracks(file)?.as_ref().ok()?;
        tracks.iter().find(|track| track.skeleton.name.eq_ignore_ascii_case(name))
    }
}

/// What the name of an actor says its model is: `c4750_0000` is c4750 and `AEG210_025_8500` is aeg210_025. Others, such as the
/// places `d0010_0000`, have none.
pub(super) fn model_of(actor: &str) -> Option<String> {
    let (model, number) = actor.rsplit_once('_')?;
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|digit| digit.is_ascii_digit());
    if !is_number(number) {
        return None;
    }
    let model = model.to_ascii_lowercase();
    let is_object =
        || model.strip_prefix('o').is_some_and(|digits| (4..=6).contains(&digits.len()) && is_number(digits));
    let is_known = is_character(&model) || paths::has_shape(&model, "aeg000_000") || is_object();
    is_known.then_some(model)
}

pub(super) fn is_character(model: &str) -> bool {
    paths::has_shape(model, "c0000")
}

/// The human characters, which wear armor.
pub(super) fn is_human(model: &str) -> bool {
    model.eq_ignore_ascii_case("c0000")
}

pub(super) struct Actor<'a> {
    pub resource: &'a Arc<Resource>,
    pub model: Option<String>,
    pub track: Option<&'a Arc<SceneTrack>>,
    /// What it wears, in the games whose files say it.
    pub equip: Option<i32>,
    pub cast: Option<&'a CastEntry>,
}

impl Actor<'_> {
    pub fn is_human(&self) -> bool {
        self.model.as_deref().is_some_and(is_human)
    }

    pub fn is_player(&self) -> bool {
        self.is_human() && self.cast.is_none() && is_player(self.resource)
    }
}

pub(super) struct Camera<'a> {
    pub resource: &'a Arc<Resource>,
    /// The events of the camera in the cut.
    pub events: Vec<&'a Arc<Event>>,
    pub track: Option<&'a Arc<SceneTrack>>,
    /// As it is without keys.
    pub base: Option<&'a Arc<SceneTrack>>,
    /// What its keys are kept under. `None` when its animation has no path.
    pub key_id: Option<String>,
    pub keys: Option<&'a Arc<CameraKeys>>,
    pub near: f32,
    pub far: f32,
}

/// The field of view that a camera without one has in a file, in radians.
const NO_FOV: f32 = 0.0;

impl Camera<'_> {
    pub fn plays_keys(&self) -> bool {
        self.keys.is_some_and(|keys| keys.applies()) && self.base.is_some()
    }

    /// Where it is in the space of its animation. `None` without a skeleton.
    pub fn pose(&self, frame: f32, axes: &Axes) -> Option<CameraPose> {
        match self.keys.filter(|_| self.plays_keys()) {
            Some(keys) => Some(keys.evaluate(frame, self.base_pose(frame)?, axes)),
            None => Some(BaseCamera::new(self.track?, NO_FOV).pose(frame)),
        }
    }

    /// Where the game has it, for keys to change.
    pub fn base_pose(&self, frame: f32) -> Option<CameraPose> {
        Some(BaseCamera::new(self.base?, NO_FOV).pose(frame))
    }

    /// In radians. `None` when the file has none, or one that can't be.
    pub fn fov(&self, frame: f32, axes: &Axes) -> Option<f32> {
        self.pose(frame, axes).map(|pose| pose.fov).filter(|fov| *fov > 0.001 && *fov < PI)
    }
}

/// A cut with what its files say.
pub(super) struct Scene<'a> {
    pub content: &'a Content,
    pub cut: &'a Cut,
    pub placements: Vec<Placement>,
    /// By name.
    pub actors: Vec<Actor<'a>>,
    /// By their first frame.
    pub cameras: Vec<Camera<'a>>,
    pub problems: Vec<String>,
}

fn parent<'a>(content: &'a Content, resource: &Resource) -> Option<&'a Arc<Resource>> {
    content.resource(resource.parent.id()?)
}

impl<'a> Scene<'a> {
    /// The cut that a view shows. `None` when it shows none.
    pub fn of_view(project: &'a Project, view: u32) -> Result<Option<(Shown<'a>, Self)>> {
        let shown = project.parts.get::<CutsceneViews>()?.get(view)?.shown(project.parts.get::<CutsceneBank>()?);
        shown.map(|shown| Ok((shown, Self::new(project, &shown)?))).transpose()
    }

    pub fn new(project: &'a Project, shown: &Shown<'a>) -> Result<Self> {
        let views = project.parts.get::<CutsceneViews>()?;
        let (content, cut): (&'a Content, &'a Cut) = (shown.content, shown.cut);
        let scenes = &views.scenes;
        let mut problems = Vec::new();
        let placements = placements(content, cut);
        for placement in &placements {
            let Some(animation) = content.resource(placement.animation) else { continue };
            let name = &animation.data.name;
            match content.havok_of(animation) {
                None => {
                    let path = animation.data.path.as_deref().unwrap_or_default();
                    problems.push(words(project, "CUTSCENE_Problem_No_Havok_File", &[name, &path]));
                }
                Some((_, file)) => {
                    if let Some(Err(error)) = scenes.tracks(&file.working) {
                        problems.push(words(project, "CUTSCENE_Problem_Havok_Read", &[name, error]));
                    }
                }
            }
        }

        let map = views.map_of(project, shown.cutscene);
        let cast = scenes.casts.get(&(shown.cutscene.name.to_ascii_lowercase(), map));
        if let Some(Err(error)) = cast {
            problems.push(words(project, "CUTSCENE_Problem_Cast", &[error]));
        }
        let cast = cast.and_then(|cast| cast.as_ref().ok());
        let (mut actors, mut cameras): (Vec<Actor>, Vec<Camera>) = (Vec::new(), Vec::new());
        for timeline in &cut.timelines {
            for event in &timeline.events {
                let Some(resource) = content.resource_of(event) else { continue };
                let animation = parent(content, resource);
                let file = animation.and_then(|animation| content.havok_of(animation)).map(|(_, file)| file);
                let name = &resource.data.name;
                match resource.kind() {
                    MODEL => {
                        let equip = equip_disp_type(timeline);
                        match actors.iter_mut().find(|actor| actor.resource.id == resource.id) {
                            Some(actor) => actor.equip = actor.equip.or(equip),
                            None => actors.push(Actor {
                                resource,
                                model: model_of(name),
                                track: file.and_then(|file| scenes.track(&file.working, name)),
                                equip,
                                cast: cast.and_then(|cast| cast.get(&name.to_ascii_lowercase())?.as_ref()),
                            }),
                        }
                    }
                    CAMERA => {
                        if !cameras.iter().any(|camera| camera.resource.id == resource.id) {
                            let key = animation.and_then(|animation| camera_key(animation, name));
                            cameras.push(Camera {
                                resource,
                                events: Vec::new(),
                                track: file.and_then(|file| scenes.track(&file.working, name)),
                                base: file.and_then(|file| scenes.track(&file.base, name)),
                                keys: key.as_deref().and_then(|key| content.cameras.get(key)),
                                key_id: key,
                                near: NEAR,
                                far: FAR,
                            });
                        }
                        let camera = cameras.iter_mut().find(|camera| camera.resource.id == resource.id);
                        let Some(camera) = camera else { continue };
                        camera.events.push(event);
                        for parameter in &event.data.parameters {
                            let ParameterValue::Float(value) = parameter.value else { continue };
                            if parameter.name.eq_ignore_ascii_case("nearPlane") {
                                camera.near = value;
                            } else if parameter.name.eq_ignore_ascii_case("farPlane") {
                                camera.far = value;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        let is_read = |resource: &Resource| {
            let file = parent(content, resource).and_then(|animation| content.havok_of(animation));
            file.is_none_or(|(_, file)| scenes.tracks(&file.working).is_some())
        };
        let without = actors.iter().map(|actor| (actor.resource, actor.track.is_none()));
        let without = without.chain(cameras.iter().map(|camera| (camera.resource, camera.track.is_none())));
        for (resource, _) in without.filter(|(resource, is_without)| *is_without && is_read(resource)) {
            problems.push(words(project, "CUTSCENE_Problem_No_Skeleton", &[&resource.data.name]));
        }
        if let Some(cast) = cast {
            let is_known = |actor: &&Actor| cast.contains_key(&actor.resource.data.name.to_ascii_lowercase());
            let is_bare = |actor: &&Actor| {
                actor.is_human() && actor.equip.is_none() && actor.cast.is_none() && !is_player(actor.resource)
            };
            let bare: Vec<_> = actors.iter().filter(is_bare).filter(is_known).collect();
            if !bare.is_empty() {
                let maps = candidates(project, shown);
                for actor in bare {
                    let maps = maps.iter().take(4).map(String::as_str).collect::<Vec<_>>().join(", ");
                    problems.push(words(project, "CUTSCENE_Problem_No_Map_Part", &[&actor.resource.data.name, &maps]));
                }
            }
        }
        actors.sort_by_cached_key(|actor| actor.resource.data.name.to_ascii_uppercase());
        cameras.sort_by_key(|camera| camera.events.iter().map(|event| event.data.start_frame).min().unwrap_or(0));
        Ok(Self { content, cut, placements, actors, cameras, problems })
    }

    pub fn camera(&self, resource: u32) -> Option<&Camera<'a>> {
        self.cameras.iter().find(|camera| camera.resource.id == resource)
    }
}

/// `cut0010/a0000/cam0010`
pub(super) fn camera_key(animation: &Resource, camera: &str) -> Option<String> {
    Some(format!("{}/{camera}", paths::havok_key(animation.data.path.as_deref()?)?))
}

/// The maps that can have the parts of the cutscene.
fn candidates(project: &Project, shown: &Shown) -> Vec<String> {
    let (Ok(views), Ok(model)) = (project.parts.get::<CutsceneViews>(), project.parts.get()) else {
        return Vec::new();
    };
    let names: Vec<_> = sb_maps::read::maps(model).into_iter().map(|map| map.name).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let map = views.map_of(project, shown.cutscene);
    cast::candidate_maps(&names, &shown.cutscene.name, map.as_deref())
}

/// The Havok files that the cut needs, and the actors that are characters.
fn needed(content: &Content, cut: &Cut) -> (Vec<Arc<[u8]>>, HashSet<String>) {
    let mut files: Vec<Arc<[u8]>> = Vec::new();
    for placement in placements(content, cut) {
        let animation = content.resource(placement.animation);
        let Some((_, file)) = animation.and_then(|animation| content.havok_of(animation)) else { continue };
        for data in [&file.working, &file.base] {
            if !files.iter().any(|other| Arc::ptr_eq(other, data)) {
                files.push(data.clone());
            }
        }
    }
    let models = cut.events().filter_map(|event| content.resource_of(event)).filter(|of| of.kind() == MODEL);
    let names = models.map(|model| model.data.name.to_ascii_lowercase());
    (files, names.filter(|name| model_of(name).is_some_and(|model| is_character(&model))).collect())
}

/// Whether [`read`] has something to do.
pub(super) fn needs_read(project: &Project, views: &CutsceneViews, shown: &Shown) -> bool {
    let (files, actors) = needed(shown.content, shown.cut);
    if files.iter().any(|file| views.scenes.tracks(file).is_none()) {
        return true;
    }
    let key = (shown.cutscene.name.to_ascii_lowercase(), views.map_of(project, shown.cutscene));
    !actors.is_empty()
        && match views.scenes.casts.get(&key) {
            None => true,
            Some(Ok(cast)) => actors.iter().any(|actor| !cast.contains_key(actor)),
            Some(Err(_)) => false,
        }
}

/// Reads what the cut of a view needs and isn't here yet. What can't be read is kept as that, so that it isn't tried again.
pub(super) fn read(cx: &TaskContext, view: u32) -> Result<()> {
    let wanted = cx.read(|project| {
        let views = project.parts.get::<CutsceneViews>()?;
        let Some(shown) = views.get(view)?.shown(project.parts.get::<CutsceneBank>()?) else { return Ok(None) };
        if !needs_read(project, views, &shown) {
            return Ok(None);
        }
        let (mut files, actors) = needed(shown.content, shown.cut);
        files.retain(|file| views.scenes.tracks(file).is_none());
        let name = shown.cutscene.name.clone();
        Ok(Some((files, actors, name, views.map_of(project, shown.cutscene), animation_reader(project)?)))
    })?;
    let Some((files, actors, name, map, reader)) = wanted else { return Ok(()) };
    let mut read = Vec::with_capacity(files.len());
    for file in files {
        cx.check()?;
        let tracks = reader
            .scene(&file, None)
            .map(|tracks| Arc::new(tracks.into_iter().map(Arc::new).collect()))
            .map_err(|error| error.to_string());
        read.push((file, tracks));
    }
    let key = (name.to_ascii_lowercase(), map.clone());
    let missing: Vec<_> = cx.read(|project| {
        let cast = project.parts.get::<CutsceneViews>()?.scenes.casts.get(&key);
        let known = cast.and_then(|cast| cast.as_ref().ok());
        Ok(actors.into_iter().filter(|actor| !known.is_some_and(|cast| cast.contains_key(actor))).collect())
    })?;
    let found = match missing.is_empty() {
        true => None,
        false => Some(cast::read_maps(cx, &name, map.as_deref()).map(|maps| {
            let find = |actor: String| {
                let found = cast::find(&maps, &actor);
                (actor, found)
            };
            missing.into_iter().map(find).collect::<HashMap<_, _>>()
        })),
    };
    cx.check()?;
    cx.edit(|project| {
        let views = project.parts.get_mut::<CutsceneViews>()?;
        let scenes = &mut views.scenes;
        // Those that no cutscene and no undo step has any more
        scenes.files.retain(|(data, _)| Arc::strong_count(data) > 1);
        scenes.files.extend(read);
        match found {
            Some(Ok(found)) => match scenes.casts.get_mut(&key) {
                Some(Ok(cast)) => cast.extend(found),
                _ => {
                    scenes.casts.insert(key, Ok(found));
                }
            },
            Some(Err(error)) => {
                scenes.casts.insert(key, Err(error.message));
            }
            None => {}
        }
        super::views::emit(project, view, ViewChange::Active);
        CutsceneViews::tell_all(project)
    })
}

/// What the cut that a view shows is made of, for the log.
pub(super) fn describe(project: &Project, view: u32) -> Result<String> {
    use sb_io::Vector3;
    use std::fmt::Write;
    let (shown, scene) = Scene::of_view(project, view)?.ok_or_else(super::no_cut)?;
    let axes = Axes::from_settings(&project.shared.get());
    let mut text = format!(
        "[Cutscene Editor] {} {}: {} frames at {} fps, {} actors, {} cameras",
        shown.cutscene.name,
        scene.cut.name,
        scene.cut.frame_count(),
        scene.content.framerate(),
        scene.actors.len(),
        scene.cameras.len()
    );
    // Writing to a string can't fail
    for placement in &scene.placements {
        let name = scene.content.resource(placement.animation).map_or("?", |animation| &animation.data.name);
        let at = placement.at(0.0).translation();
        let _ = write!(text, "\n  placement {name}: moves={} pos@0={at:?}", placement.can_move());
        for k in &placement.keys {
            let _ = write!(text, " [f{} pos={:?} rot={:?} scale={:?}]", k.frame, k.translation, k.rotation, k.scale);
        }
    }
    for camera in &scene.cameras {
        let (name, keys) = (&camera.resource.data.name, camera.keys.map_or(0, |keys| keys.keys().len()));
        let (fov, pose) = (camera.fov(0.0, &axes), camera.pose(0.0, &axes));
        let _ = write!(text, "\n  camera {name}: fov@0={fov:?} near={} far={} keys={keys}", camera.near, camera.far);
        if let Some(pose) = pose {
            let root = root_of(&scene.placements, camera.resource.parent.id(), 0.);
            let world = pose.bone.scale_matrix() * pose.bone.matrix() * root;
            let [x, y, z] = [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z].map(|v| v.transform_normal(&world));
            let _ = write!(text, " frame0={:?} pos={:?}", pose.bone, world.translation());
            let _ = write!(text, "\n    frame0 axes: +X={x:?} +Y={y:?} +Z={z:?}");
        }
    }
    for actor in &scene.actors {
        let model = actor.model.as_deref().unwrap_or("none");
        let bones = actor.track.map_or(0, |track| track.skeleton.bones.len());
        let has_clip = actor.track.is_some_and(|track| track.clip.is_some());
        let _ = write!(text, "\n  actor {}: model={model} bones={bones} clip={has_clip}", actor.resource.data.name);
        for event in scene.cut.events().filter(|e| e.resource.id() == Some(actor.resource.id)) {
            let _ = write!(text, " [{}+{}]", event.data.start_frame, event.data.duration);
        }
        if let Some(cast) = actor.cast {
            let _ =
                write!(text, " part={}:{} npc={} charaInit={}", cast.map, cast.part, cast.npc_param, cast.chara_init);
        }
    }
    for problem in &scene.problems {
        let _ = write!(text, "\n  problem: {problem}");
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::model_of;

    #[test]
    fn a_name_says_its_model() {
        assert_eq!(model_of("c4750_0000").as_deref(), Some("c4750"));
        assert_eq!(model_of("AEG210_025_8500").as_deref(), Some("aeg210_025"));
        assert_eq!(model_of("o118110_0000").as_deref(), Some("o118110"));
        for none in ["d0010_0000", "c4750", "c475_0000", "o118_0000", "c4750_", "aeg210_025_x"] {
            assert_eq!(model_of(none), None, "{none}");
        }
    }
}
