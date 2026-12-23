//! Samples a take of a scene at whole frames, in game space.

use crate::dotnet::rounded_text;
use crate::interchange::InterchangeHandedness;
use crate::numerics::Matrix4x4;
use crate::scene::{Channel, FbxAnimationStack, FbxModel, FbxScene};
use crate::{frame_ticks, inverse, FLOATS_NODE, ROOT_MOTION_NODE};
use indexmap::{IndexMap, IndexSet};
use sb_io::{Error, Result, Vector3};
use std::collections::{HashMap, HashSet};

/// The most matrices of a take, 1 GB of them: half an hour of 300 joints. A damaged file can ask for any number.
const MAX_MATRICES: usize = 1 << 24;

#[derive(Debug, Clone, PartialEq)]
pub struct FbxImportSettings {
    pub handedness: InterchangeHandedness,
    /// The name of the take to read. Without one, or if there is none of the name, it is the file's first.
    pub take: Option<String>,
    /// The frame rate to sample the take at.
    pub frame_rate: f64,
    /// The model to read as root motion, by its normalised name. The others are then relative to it. Nothing happens
    /// if there is none of the name.
    pub root_motion_node: Option<String>,
}

impl Default for FbxImportSettings {
    fn default() -> Self {
        Self {
            handedness: InterchangeHandedness::default(),
            take: None,
            frame_rate: 30.0,
            root_motion_node: Some(ROOT_MOTION_NODE.to_owned()),
        }
    }
}

/// A take sampled at whole frames. Matrices are for row vectors, in game space, and models go by their normalised
/// names, see [`normalise_name`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FbxImportedTake {
    pub take: String,
    pub source_frame_rate: f64,
    pub frame_rate: f64,
    pub frame_count: usize,
    pub comment: String,
    /// What the user should know about how the file was read.
    pub notes: Vec<String>,
    /// The world matrix of every model in every frame, relative to the root motion if there is any.
    pub world: IndexMap<String, Vec<Matrix4x4>>,
    /// The models that the take moves. The others only have the file's pose.
    pub animated: HashSet<String>,
    /// The file's skeleton, parents first, without the bones that Blender adds at the ends of chains.
    pub joints: Vec<FbxImportedJoint>,
    /// The joints' rest pose is the file's bind pose, not where the models are without a take.
    pub rest_from_bind_pose: bool,
    pub root_motion: Option<FbxImportedRootMotion>,
    /// Float tracks by the name of their slot, a value for every frame.
    pub floats: IndexMap<String, Vec<f32>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FbxImportedJoint {
    pub name: String,
    /// The index of the nearest joint above.
    pub parent: Option<usize>,
    /// The world matrix of the rest pose, relative to the root motion's.
    pub rest: Matrix4x4,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FbxImportedRootMotion {
    pub node: String,
    /// The take moves the node. With several takes in a file, not all may.
    pub is_animated: bool,
    /// The node's world matrix in every frame.
    pub world: Vec<Matrix4x4>,
}

impl FbxImportedTake {
    /// A joint's world matrices by its name, which is normalised.
    pub fn world_of(&self, name: &str) -> Option<&[Matrix4x4]> {
        self.world.get(normalise_name(name)).map(Vec::as_slice)
    }

    /// Whether the take moves a joint, by its name, which is normalised.
    pub fn is_animated(&self, name: &str) -> bool {
        self.animated.contains(normalise_name(name))
    }

    /// The root motion if this take has any of its own.
    pub fn animated_root_motion(&self) -> Option<&[Matrix4x4]> {
        self.root_motion.as_ref().filter(|r| r.is_animated).map(|r| &*r.world)
    }

    /// Reads a take of a scene. A scene without one gives its pose as a single frame.
    pub fn sample(scene: &FbxScene, settings: &FbxImportSettings) -> Result<Self> {
        let stack = scene.stacks.iter().find(|s| Some(&s.name) == settings.take.as_ref()).or(scene.stacks.first());
        let sampler = Sampler::new(scene, stack, settings)?;

        let mut take = Self {
            take: stack.map(|s| s.name.clone()).unwrap_or_default(),
            source_frame_rate: scene.frame_rate,
            frame_rate: settings.frame_rate,
            frame_count: sampler.frame_count,
            comment: scene.comment.clone(),
            notes: sampler.notes(settings),
            animated: sampler.animated(),
            floats: sampler.floats(),
            ..Self::default()
        };
        sampler.read_skeleton(&mut take);
        sampler.read_frames(&mut take);
        Ok(take)
    }
}

/// The name of a model as it is compared: without a namespace (`mixamorig:`, `Armature|`) and without the `.001` that
/// Blender puts after names it has twice.
pub fn normalise_name(name: &str) -> &str {
    let name = match name.rfind([':', '|']) {
        Some(end) if end + 1 < name.len() => &name[end + 1..],
        _ => name,
    };
    match name.len().checked_sub(4).and_then(|start| name.split_at_checked(start)) {
        Some((start, end)) if end.starts_with('.') && end[1..].bytes().all(|b| b.is_ascii_digit()) => start,
        _ => name,
    }
}

/// The models that can be read as root motion, by normalised name: the one that Smithbox writes first, then the nodes
/// above joints, such as Blender's armature, and joints that have "root" in their name.
pub fn root_motion_candidates(scene: &FbxScene) -> Vec<String> {
    let mut names = IndexSet::new();
    if scene.models.values().any(|m| normalise_name(&m.name) == ROOT_MOTION_NODE) {
        names.insert(ROOT_MOTION_NODE);
    }
    let has_joint_or_children =
        |&child: &usize| scene.models[child].is_joint() || !scene.models[child].children.is_empty();
    for model in scene.models.values() {
        let name = normalise_name(&model.name);
        let is_candidate = if model.is_joint() {
            name.to_ascii_lowercase().contains("root")
        } else {
            model.children.iter().any(has_joint_or_children)
        };
        if is_candidate && name != FLOATS_NODE {
            names.insert(name);
        }
    }
    names.into_iter().map(str::to_owned).collect()
}

/// Whether a joint, by its name, is one of those that Blender adds at the ends of chains on export.
pub fn is_leaf_bone(name: &str) -> bool {
    name.as_bytes().last_chunk::<4>().is_some_and(|end| end.eq_ignore_ascii_case(b"_end"))
}

struct Sampler<'a> {
    scene: &'a FbxScene,
    stack: Option<&'a FbxAnimationStack>,
    /// The model that is read as root motion.
    root: Option<usize>,
    /// The model with the float tracks.
    floats: Option<usize>,
    /// The other models by normalised name. The first counts if several have the same.
    models: IndexMap<&'a str, usize>,
    duplicates: usize,
    frame_count: usize,
    frame_ticks: i64,
    /// From the file's space to the game's.
    basis: Matrix4x4,
    basis_inverse: Matrix4x4,
}

impl<'a> Sampler<'a> {
    fn new(scene: &'a FbxScene, stack: Option<&'a FbxAnimationStack>, settings: &FbxImportSettings) -> Result<Self> {
        let find = |name: &str| scene.models.values().position(|m| normalise_name(&m.name) == name);
        let root = settings.root_motion_node.as_deref().filter(|name| !name.is_empty()).and_then(find);
        let floats = find(FLOATS_NODE);

        let mut models = IndexMap::new();
        let mut duplicates = 0;
        for (index, model) in scene.models.values().enumerate() {
            if Some(index) == root || Some(index) == floats {
                continue;
            }
            match models.entry(normalise_name(&model.name)) {
                indexmap::map::Entry::Vacant(entry) => _ = entry.insert(index),
                indexmap::map::Entry::Occupied(_) => duplicates += 1,
            }
        }

        let frame_ticks = frame_ticks(settings.frame_rate);
        let ticks = stack.map_or(0, |s| s.stop.wrapping_sub(s.start));
        // As in C#, a length that no i32 can hold ends up as one frame
        let last_frame = (ticks as f64 / frame_ticks as f64).round_ties_even() as i32;
        let frame_count = last_frame.wrapping_add(1).max(1) as usize;
        // Each track counts, those of single numbers, too
        let float_tracks = floats.map_or(0, |model| scene.models[model].properties.iter().count());
        let tracks = scene.models.len() + float_tracks;
        if frame_count > MAX_MATRICES / tracks.max(1) {
            return Err(Error::invalid_data(format!("The take is too long: {frame_count} frames of {tracks} tracks.")));
        }

        let basis = scene.to_canonical() * settings.handedness.matrix();
        Ok(Self {
            scene,
            stack,
            root,
            floats,
            models,
            duplicates,
            frame_count,
            frame_ticks,
            basis,
            basis_inverse: inverse(&basis),
        })
    }

    fn notes(&self, settings: &FbxImportSettings) -> Vec<String> {
        let mut notes = Vec::new();
        match self.stack.map(|s| s.curve_nodes_on_other_layers) {
            None => notes.push("the file has no animation: its pose is read as one frame".to_owned()),
            Some(0) => {}
            Some(count) => notes.push(format!("{count} curve nodes on layers above the base layer ignored")),
        }
        if self.scene.other_inherit_types > 0 {
            let count = self.scene.other_inherit_types;
            notes.push(format!("{count} models with an inherit type other than RSrs read as RSrs"));
        }
        let (from, to) = (self.scene.frame_rate, settings.frame_rate);
        if (from - to).abs() > 0.01 {
            notes.push(format!("resampled from {} to {} fps", rounded_text(from, 2), rounded_text(to, 2)));
        }
        if self.duplicates > 0 {
            notes.push(format!("{} models share a name with another; the first is used", self.duplicates));
        }
        notes
    }

    fn to_game(&self, matrix: Matrix4x4) -> Matrix4x4 {
        self.basis_inverse * matrix * self.basis
    }

    fn time_of(&self, frame: usize) -> i64 {
        let start = self.stack.map_or(0, |s| s.start);
        start.wrapping_add((frame as i64).wrapping_mul(self.frame_ticks))
    }

    fn animated(&self) -> HashSet<String> {
        let models = self.scene.models.values().enumerate();
        let is_animated =
            |model| Some(model) != self.root && self.stack.is_some_and(|s| s.animates_transform_of(model));
        models.filter(|&(index, _)| is_animated(index)).map(|(_, m)| normalise_name(&m.name).to_owned()).collect()
    }

    fn read_skeleton(&self, take: &mut FbxImportedTake) {
        let is_joint = |model: &FbxModel| model.is_joint() && !is_leaf_bone(&model.name);
        let joints: Vec<(&str, usize)> = self
            .models
            .iter()
            .map(|(&name, &index)| (name, index))
            .filter(|&(_, m)| is_joint(&self.scene.models[m]))
            .collect();
        let joint_names: HashMap<usize, &str> = joints.iter().map(|&(name, model)| (model, name)).collect();

        let bind_pose_of = |model: usize| {
            let (id, _) = self.scene.models.get_index(model)?;
            self.scene.bind_pose.get(id).copied()
        };
        let from_bind_pose = !joints.is_empty() && joints.iter().all(|&(_, m)| bind_pose_of(m).is_some());
        let pose = self.scene.world_at(None, 0);
        let rest = |model: usize| bind_pose_of(model).filter(|_| from_bind_pose).unwrap_or(pose[model]);
        let root_inverse = inverse(&self.root.map_or(Matrix4x4::IDENTITY, rest));

        take.rest_from_bind_pose = from_bind_pose;

        // The nearest joint above each model
        let mut above: Vec<Option<usize>> = vec![None; self.scene.models.len()];
        for &model in &self.scene.parents_first {
            above[model] = self.scene.models[model].parent.and_then(|parent| {
                if joint_names.contains_key(&parent) {
                    Some(parent)
                } else {
                    above[parent]
                }
            });
        }

        // Each joint after those above it that haven't come yet
        let mut positions: HashMap<usize, usize> = HashMap::new();
        for &(_, joint) in &joints {
            let chain = std::iter::successors(Some(joint), |&model| above[model]);
            let missing: Vec<usize> = chain.take_while(|model| !positions.contains_key(model)).collect();
            for model in missing.into_iter().rev() {
                positions.insert(model, take.joints.len());
                take.joints.push(FbxImportedJoint {
                    name: joint_names[&model].to_owned(),
                    parent: above[model].map(|parent| positions[&parent]),
                    rest: self.to_game(rest(model) * root_inverse),
                });
            }
        }
    }

    fn read_frames(&self, take: &mut FbxImportedTake) {
        let transforms = self.scene.transforms(self.stack);
        let mut tracks: Vec<Vec<Matrix4x4>> =
            self.models.iter().map(|_| Vec::with_capacity(self.frame_count)).collect();
        let mut root_motion = Vec::new();
        for frame in 0..self.frame_count {
            let world = transforms.world_at(self.time_of(frame));
            let root_inverse = self.root.map(|root| inverse(&world[root]));
            for (track, &model) in tracks.iter_mut().zip(self.models.values()) {
                track.push(self.to_game(root_inverse.map_or(world[model], |inverse| world[model] * inverse)));
            }
            root_motion.extend(self.root.map(|root| self.to_game(world[root])));
        }

        take.world = self.models.keys().map(|&name| name.to_owned()).zip(tracks).collect();
        take.root_motion = self.root.map(|root| FbxImportedRootMotion {
            node: normalise_name(&self.scene.models[root].name).to_owned(),
            is_animated: self.stack.is_some_and(|s| s.animates_transform_of(root)),
            world: root_motion,
        });
    }

    /// The properties that the take animates, and other numbers, which stay as they are.
    fn floats(&self) -> IndexMap<String, Vec<f32>> {
        let Some(model) = self.floats else {
            return IndexMap::new();
        };
        let mut floats = IndexMap::new();
        for (name, value) in self.scene.models[model].properties.iter() {
            if value.kind != "Number" && !self.stack.is_some_and(|s| s.animates(model, name)) {
                continue;
            }
            let number = value.numbers.first().map_or(0.0, |&v| v as f32);
            let channel: Channel = self.scene.channel(model, name, Vector3::new(number, number, number), self.stack);
            let samples = (0..self.frame_count).map(|frame| channel.at(self.time_of(frame)).x).collect();
            floats.insert(name.to_owned(), samples);
        }
        floats
    }
}
