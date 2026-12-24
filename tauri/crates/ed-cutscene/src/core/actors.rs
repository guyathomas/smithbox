//! Adding, moving and removing the actors of a cut.
//!
//! An actor is a model resource under an animation resource, shown by an event under the animation's timeline. Its skeleton and
//! clip have its name in the Havok file. That skeleton is the character's own with other names: the first bone has the name
//! of the actor, and the others begin with it. The first bone also says where the actor is in the cut.

use std::collections::HashSet;
use std::f32::consts::PI;
use std::sync::Arc;

use sb_anim::edit::{add_skeleton_binding, container_bindings, set_track_names, NewBone, NewSkeleton};
use sb_anim::spline::ClipShape;
use sb_anim::{replace_clip, ClipOptions, QsTransform, WrittenClip};
use sb_contract::{AppError, Result};
use sb_io::{Matrix4x4, Vector3};
use sb_resources::animation_data::{AnimationReader, Clip, RootMotionScale, SkeletonData};
use sb_scripts::mqb::{self, ParameterValue, Transform};

use super::content::{Content, Cut, HavokFile, Link, NewId, Timeline};
use super::cuts::{keep_parents, remove_resources};
use super::events::{add_event, gone, NewEvent, NewResource};
use super::placement::{facing_of, normalize_degrees, Stand};
use super::resource_types::MODEL;
use super::starter::is_player;

const EQUIP_DISP_TYPE: &str = "equipDispType";

/// A character with one of its clips, for a new actor.
#[derive(Debug, Clone)]
pub struct NewActor {
    /// `c2130_9000`
    pub name: String,
    pub skeleton: Arc<SkeletonData>,
    pub clip: Arc<Clip>,
    /// Plays the clip again and again to the end of the cut. Otherwise it keeps its last pose.
    pub loops: bool,
}

impl NewActor {
    /// In seconds.
    fn length(&self) -> f32 {
        self.clip.frame_count.saturating_sub(1) as f32 * self.clip.frame_duration
    }

    /// The frame of the clip at a time in the cut.
    fn clip_frame(&self, time: f32) -> f32 {
        let length = self.length();
        if !(length > 0.0 && self.clip.frame_duration > 0.0) {
            return 0.0;
        }
        (if self.loops { time % length } else { time.min(length) }) / self.clip.frame_duration
    }

    fn bone(&self, bone: usize, time: f32) -> QsTransform {
        match self.clip.track_of(bone) {
            Some(track) => {
                let sampled = self.clip.sample(track, self.clip_frame(time));
                QsTransform { rotation: sampled.rotation.normalize(), ..sampled }
            }
            None => self.skeleton.bones[bone].reference_pose,
        }
    }

    /// The first bone at a time in the cut, moved by the root motion of the clip but not placed yet.
    pub fn root(&self, time: f32) -> Matrix4x4 {
        let master = matrix(&self.bone(0, time));
        let Some(motion) = &self.clip.root_motion else { return master };
        let sample = |time: f32| motion.sample(time, RootMotionScale::ONE);
        let length = self.length();
        if length <= 0.0 {
            return master * sample(0.0);
        }
        if !self.loops {
            return master * sample(time.min(length));
        }
        // Each time from where the last one ended
        let loops = (time / length).floor();
        let mut root = master * sample(time - loops * length);
        let whole = sample(length);
        for _ in 0..loops as usize {
            root = root * whole;
        }
        root
    }

    /// The placement in the space of the animation with which the actor stands somewhere at a time in the cut.
    pub fn place_at(&self, time: f32, stand: Stand) -> Matrix4x4 {
        let root = self.root(time);
        let turn = normalize_degrees(stand.facing - facing_of(&root)) * (PI / 180.0);
        let turn = Matrix4x4::from_rotation_y(turn);
        turn * Matrix4x4::from_translation(stand.position - (root * turn).translation())
    }
}

fn matrix(bone: &QsTransform) -> Matrix4x4 {
    let scale = if bone.scale == Vector3::ZERO { Vector3::ONE } else { bone.scale };
    Matrix4x4::from_scale(scale) * bone.matrix()
}

fn to_bone(matrix: &Matrix4x4) -> QsTransform {
    let parts = matrix.decompose();
    let rotation = parts.rotation.unwrap_or(sb_io::Quaternion::IDENTITY).normalize();
    QsTransform { translation: parts.translation, rotation, scale: parts.scale }
}

/// A cut's Havok file with a new actor, placed by [`NewActor::place_at`]. The clip gets `frame_count` frames.
pub fn add_to_havok(
    reader: &AnimationReader,
    data: &[u8],
    actor: &NewActor,
    place: &Matrix4x4,
    frame_count: usize,
    frame_duration: f32,
) -> Result<(Vec<u8>, WrittenClip)> {
    let mut document = reader.document(data, None)?;
    let is_same = |name: Option<&str>| name.is_some_and(|name| name.eq_ignore_ascii_case(&actor.name));
    if container_bindings(&document)?.iter().any(|binding| is_same(binding.original_skeleton_name)) {
        return Err(AppError::refused(format!("The cut's Havok file already has {}.", actor.name)));
    }
    let transform = |bone: usize, frame: f32| {
        let time = frame.round_ties_even() * frame_duration;
        match bone {
            0 => to_bone(&(actor.root(time) * *place)),
            _ => actor.bone(bone, time),
        }
    };
    let name: Arc<str> = actor.name.as_str().into();
    let mut names = Vec::with_capacity(actor.skeleton.bones.len());
    let mut bones = Vec::with_capacity(actor.skeleton.bones.len());
    for (index, bone) in actor.skeleton.bones.iter().enumerate() {
        let is_first = index == 0;
        let bone_name = if is_first { name.clone() } else { format!("{name}_{}", bone.name).into() };
        let mut reference_pose = if is_first { transform(0, 0.0) } else { bone.reference_pose };
        if reference_pose.scale == Vector3::ZERO {
            reference_pose.scale = Vector3::ONE;
        }
        names.push(bone_name.clone());
        bones.push(NewBone { name: bone_name, parent: bone.parent.map_or(-1, |parent| parent as i16), reference_pose });
    }
    let binding = add_skeleton_binding(&mut document, NewSkeleton { name: name.clone(), bones })?;
    let shape = ClipShape { frame_count: frame_count.max(2), track_count: names.len(), float_count: 0, frame_duration };
    let written = replace_clip(&mut document, Some(&name), shape, transform, |_, _| 0.0, ClipOptions::default())?;
    set_track_names(&mut document, binding, &names)?;
    Ok((document.write()?, written))
}

/// A cut's Havok file with an actor moved by a matrix in the space of the animation, at every frame.
pub fn move_in_havok(
    reader: &AnimationReader,
    data: &[u8],
    actor: &str,
    by: &Matrix4x4,
) -> Result<(Vec<u8>, WrittenClip)> {
    let scene = reader.scene(data, None)?;
    let track = scene.iter().find(|track| track.skeleton.name.eq_ignore_ascii_case(actor));
    let track = track.ok_or_else(|| AppError::refused(format!("The cut's Havok file has no {actor}.")))?;
    let no_clip = || AppError::refused(format!("{actor} has no clip in the cut's Havok file."));
    let clip = track.clip.as_ref().ok_or_else(no_clip)?;
    let no_track = || AppError::refused(format!("{actor}'s root has no track to move."));
    let root = clip.track_of(0).ok_or_else(no_track)?;
    let transform = |track: usize, frame: f32| {
        let sampled = clip.sample(track, frame);
        let bone = QsTransform { rotation: sampled.rotation.normalize(), ..sampled };
        if track == root {
            to_bone(&(matrix(&bone) * *by))
        } else {
            bone
        }
    };
    let float = |track: usize, frame: f32| clip.sample_float(track, frame).unwrap_or(0.0);
    let mut document = reader.document(data, None)?;
    let (name, shape) = (Some(&*track.skeleton.name), super::camera::shape(clip));
    let written = replace_clip(&mut document, name, shape, transform, float, ClipOptions::default())?;
    Ok((document.write()?, written))
}

/// Changes a Havok file both as it is and as what camera keys apply to, so that a save keeps the change.
pub fn change_havok(content: &mut Content, animation: u32, change: impl Fn(&[u8]) -> Result<Vec<u8>>) -> Result<()> {
    let animation = content.resource(animation).ok_or_else(gone)?;
    let no_file = || {
        let path = animation.data.path.as_deref().unwrap_or_default();
        AppError::refused(format!("The binder has no Havok file for {path}."))
    };
    let (key, file) = content.havok_of(animation).ok_or_else(no_file)?;
    let working: Arc<[u8]> = change(&file.working)?.into();
    let base = if file.base == file.working { working.clone() } else { change(&file.base)?.into() };
    let new = HavokFile { working, base, has_own_base: true, compression: file.compression };
    let key = key.to_owned();
    Arc::make_mut(&mut content.havok).insert(key, new);
    Ok(())
}

/// A free name for an actor of a character: `c2130_9000` or the next one.
pub fn suggest_name<'a>(content: &Content, skeletons: impl IntoIterator<Item = &'a str>, character: &str) -> String {
    let resources = content.resources.iter().map(|resource| resource.data.name.to_ascii_lowercase());
    let used: HashSet<_> = resources.chain(skeletons.into_iter().map(str::to_ascii_lowercase)).collect();
    let mut names = (9000..10000).map(|number| format!("{character}_{number}"));
    names.find(|name| !used.contains(&name.to_ascii_lowercase())).unwrap_or_else(|| format!("{character}_0000"))
}

/// An event of an actor, for the settings of a new one.
#[derive(Debug, Clone, PartialEq)]
pub struct ActorTemplate {
    pub resource: mqb::Resource,
    pub event: mqb::Event,
    pub parameters: Vec<mqb::Parameter>,
}

impl ActorTemplate {
    /// From this cut if it has an actor, else from any cut. The player's is only taken when there is no other.
    pub fn find(content: &Content, cut: Option<&Cut>) -> Option<Self> {
        let of_cut = cut.and_then(|cut| Self::find_in(content, std::iter::once(cut)));
        of_cut.or_else(|| Self::find_in(content, content.cuts.iter().map(|cut| &**cut)))
    }

    fn find_in<'a>(content: &Content, cuts: impl Iterator<Item = &'a Cut>) -> Option<Self> {
        let mut player = None;
        for timeline in cuts.flat_map(|cut| &cut.timelines) {
            for event in &timeline.events {
                let Some(resource) = content.resource_of(event).filter(|resource| resource.kind() == MODEL) else {
                    continue;
                };
                let template = || Self {
                    resource: resource.data.clone(),
                    event: event.data.clone(),
                    parameters: timeline.parameters.clone(),
                };
                if !is_player(resource) {
                    return Some(template());
                }
                player.get_or_insert_with(template);
            }
        }
        player
    }
}

/// Shows a new actor for as long as an animation. The answer is the id of its event. Its skeleton and clip are for
/// [`change_havok`] to add.
///
/// `animation` is the event of the animation it is in, and `equip_disp_type` what a c0000 wears.
pub fn add_actor(
    content: &mut Content,
    animation: u32,
    name: &str,
    template: ActorTemplate,
    equip_disp_type: Option<i32>,
    new_id: NewId,
) -> Result<u32> {
    let cut = content.cut_of(animation).ok_or_else(gone)?;
    let event = cut.event(animation).ok_or_else(gone)?;
    let timeline = cut.timeline_of(animation).ok_or_else(gone)?;
    let (start_frame, duration) = (event.data.start_frame, event.data.duration);
    let mut parameters = template.parameters;
    if let Some(value) = equip_disp_type {
        if let Some(parameter) = parameters.iter_mut().find(|parameter| is_equip_disp_type(parameter)) {
            parameter.value = with_number(&parameter.value, value);
        }
    }
    let key = Transform { frame: start_frame as f32, scale: Vector3::ONE, ..Default::default() };
    let new = NewEvent {
        data: mqb::Event {
            start_frame,
            duration,
            unk18: duration,
            unk1c: duration,
            transforms: vec![key],
            ..template.event
        },
        resource: NewResource::New {
            data: mqb::Resource {
                name: name.to_owned(),
                parent_index: -1,
                path: Some(String::new()),
                ..template.resource
            },
            parent: event.resource,
        },
        parent: Link::To(timeline.id),
        parameters,
    };
    let cut = cut.id;
    add_event(content, cut, new, new_id)
}

fn is_equip_disp_type(parameter: &mqb::Parameter) -> bool {
    parameter.name.eq_ignore_ascii_case(EQUIP_DISP_TYPE)
}

/// A number as a value of the same type.
fn with_number(like: &ParameterValue, value: i32) -> ParameterValue {
    match like {
        ParameterValue::UInt(_) => ParameterValue::UInt(value.max(0) as u32),
        ParameterValue::Byte(_) => ParameterValue::Byte(value.max(0) as u8),
        ParameterValue::SByte(_) => ParameterValue::SByte(value as i8),
        ParameterValue::Short(_) => ParameterValue::Short(value as i16),
        _ => ParameterValue::Int(value),
    }
}

/// What a c0000 of a timeline wears: 2 is nothing, others are the player's equipment. `None` in games without this.
pub fn equip_disp_type(timeline: &Timeline) -> Option<i32> {
    match timeline.parameters.iter().find(|parameter| is_equip_disp_type(parameter))?.value {
        ParameterValue::UInt(value) => Some(value as i32),
        ParameterValue::Int(value) => Some(value),
        ParameterValue::Byte(value) => Some(value.into()),
        ParameterValue::SByte(value) => Some(value.into()),
        ParameterValue::Short(value) => Some(value.into()),
        _ => None,
    }
}

/// Sets what a c0000 wears in every cut that shows it. `false` when none of them can say it.
pub fn set_equip_disp_type(content: &mut Content, actor: u32, value: i32) -> bool {
    let mut is_set = false;
    for cut in &mut content.cuts {
        let shows = |timeline: &Timeline| {
            timeline.events.iter().any(|event| event.resource == Link::To(actor))
                && timeline.parameters.iter().any(is_equip_disp_type)
        };
        if !cut.timelines.iter().any(|timeline| shows(timeline)) {
            continue;
        }
        for timeline in Arc::make_mut(cut).timelines.iter_mut().filter(|timeline| shows(timeline)) {
            let mut parameters = Arc::make_mut(timeline).parameters.iter_mut();
            if let Some(parameter) = parameters.find(|parameter| is_equip_disp_type(parameter)) {
                parameter.value = with_number(&parameter.value, value);
                is_set = true;
            }
        }
    }
    is_set
}

/// Takes an actor out of a cut, with the events of what is under it and the resources that nothing uses then. The timelines
/// stay without events, and its clip stays in the Havok file. `false` when the cut doesn't show it.
pub fn remove_actor(content: &mut Content, cut: u32, actor: u32) -> Result<bool> {
    let is_under = |content: &Content, link: Link| content.chain(link).iter().any(|resource| resource.id == actor);
    let source = content.cut(cut).ok_or_else(gone)?.clone();
    let shows = |timeline: &Timeline| timeline.events.iter().any(|event| event.resource == Link::To(actor));
    if !source.timelines.iter().any(|timeline| shows(timeline)) {
        return Ok(false);
    }
    let is_under_timeline = |timeline: &Timeline| {
        let (mut next, mut seen) = (source.timeline(timeline.id), HashSet::new());
        while let Some(timeline) = next.filter(|timeline| seen.insert(timeline.id)) {
            if shows(timeline) {
                return true;
            }
            next = source.parent_of(timeline);
        }
        false
    };

    let mut unused: HashSet<_> = content.resources.iter().map(|resource| resource.id).collect();
    unused.retain(|resource| is_under(content, Link::To(*resource)));
    let mut timelines = source.timelines.clone();
    for timeline in &mut timelines {
        let goes = is_under_timeline(timeline);
        let is_gone = |link: Link| goes || is_under(content, link);
        if timeline.events.iter().any(|event| is_gone(event.resource)) {
            Arc::make_mut(timeline).events.retain(|event| {
                let is_gone = is_gone(event.resource);
                unused.extend(event.resource.id().filter(|_| is_gone));
                !is_gone
            });
        }
    }
    content.cut_mut(cut).ok_or_else(gone)?.timelines = timelines;
    for event in content.cuts.iter().flat_map(|cut| cut.events()) {
        if let Some(resource) = event.resource.id() {
            unused.remove(&resource);
        }
    }
    keep_parents(content, &mut unused);
    remove_resources(content, &unused);
    Ok(true)
}
