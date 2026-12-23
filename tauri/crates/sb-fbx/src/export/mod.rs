//! Writes a skeleton with clips and skinned meshes as an FBX 7.4 document.
//!
//! Joints are `LimbNode` models with a bind pose, and each clip is a take with a curve for every channel that it
//! animates. Y is up and values are in metres. Root motion is on a node above the skeleton, float tracks are on one
//! beside it.

mod animation;
mod header;
mod mesh;

use crate::document::FbxDocument;
use crate::euler;
use crate::interchange::{
    InterchangeClip, InterchangeHandedness, InterchangeJoint, InterchangeMesh, InterchangeSkeleton,
    InterchangeTransform,
};
use crate::node::{FbxNode, FbxProperty, FbxValue};
use crate::{frame_ticks, FLOATS_NODE, ROOT_MOTION_NODE};
use indexmap::{IndexMap, IndexSet};
use sb_io::{Error, Matrix4x4, Result, Vector3};

#[derive(Debug, Clone)]
pub struct FbxExportSettings<'a> {
    pub handedness: InterchangeHandedness,
    /// Writes root motion, on a node above the skeleton with the name [`ROOT_MOTION_NODE`].
    pub root_motion_node: bool,
    pub creator: String,
    pub meshes: &'a [InterchangeMesh],
    /// The time that the file says it was made at.
    pub created: FbxTimestamp,
}

impl Default for FbxExportSettings<'_> {
    fn default() -> Self {
        Self {
            handedness: InterchangeHandedness::default(),
            root_motion_node: true,
            creator: "Smithbox".to_owned(),
            meshes: &[],
            created: FbxTimestamp::default(),
        }
    }
}

/// A local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FbxTimestamp {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
    pub millisecond: i32,
}

/// 1970-01-01, 10:00, which Blender writes into another field of every file, and Smithbox, too.
impl Default for FbxTimestamp {
    fn default() -> Self {
        Self { year: 1970, month: 1, day: 1, hour: 10, minute: 0, second: 0, millisecond: 0 }
    }
}

/// What was written, for a message to the user.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FbxExportResult {
    pub joints: usize,
    /// How many joints the first clip animates.
    pub animated_joints: usize,
    /// Of the first clip.
    pub frames: usize,
    /// Of the first clip.
    pub frame_rate: f64,
    pub curves: usize,
    pub root_motion: bool,
    pub takes: usize,
    pub float_tracks: usize,
    pub meshes: usize,
    pub mesh_vertices: usize,
    pub mesh_triangles: usize,
    /// How many pairs of a mesh and a joint that moves it there are.
    pub clusters: usize,
}

/// Writes clips of one skeleton, each as a take of its own. The first is the current one.
///
/// Fails if there is no clip, a clip has no frames or tracks of another length, or the skeleton or a mesh has indices
/// that don't exist.
pub fn export(
    skeleton: &InterchangeSkeleton,
    clips: &[InterchangeClip],
    settings: &FbxExportSettings,
) -> Result<(FbxDocument, FbxExportResult)> {
    let Some(first) = clips.first() else {
        return Err(Error::invalid_operation("An FBX export needs a clip."));
    };
    for clip in clips {
        check_clip(clip)?;
    }

    let handedness = settings.handedness;
    let mirrored = InterchangeSkeleton {
        name: skeleton.name.clone(),
        joints: skeleton
            .joints
            .iter()
            .map(|joint| InterchangeJoint { rest: handedness.mirror(joint.rest), ..joint.clone() })
            .collect(),
    };
    let rest_world = mirrored.rest_world()?;

    let mut builder = Builder::new(handedness);
    let takes = take_names(clips);
    let document_id = builder.new_id();
    let models = builder.add_models(&mirrored, &rest_world, clips, settings);
    let mut clusters = 0;
    for mesh in settings.meshes {
        clusters += builder.add_mesh(mesh, &models.joints, &rest_world)?;
    }
    builder.add_bind_pose();
    let mut curves = 0;
    for (clip, name) in clips.iter().zip(&takes) {
        curves += builder.add_take(clip, name, &mirrored, &models);
    }

    let result = FbxExportResult {
        joints: skeleton.joints.len(),
        animated_joints: first.tracks.iter().take(skeleton.joints.len()).flatten().count(),
        frames: first.frame_count,
        frame_rate: first.frame_rate,
        curves,
        root_motion: models.root_motion.is_some(),
        takes: clips.len(),
        float_tracks: models.float_tracks,
        meshes: settings.meshes.len(),
        mesh_vertices: settings.meshes.iter().map(|m| m.positions.len()).sum(),
        mesh_triangles: settings.meshes.iter().map(|m| m.triangles.len()).sum(),
        clusters,
    };
    let nodes = header::add_sections(builder, clips, &takes, document_id, settings);
    Ok((FbxDocument { nodes, ..FbxDocument::default() }, result))
}

fn check_clip(clip: &InterchangeClip) -> Result<()> {
    let name = &clip.name;
    if clip.frame_count == 0 {
        return Err(Error::invalid_operation(format!("The clip {name} has no frames, but an FBX export needs one.")));
    }
    let transforms = clip.tracks.iter().flatten().map(Vec::len);
    let root_motion = clip.root_motion.iter().map(Vec::len).filter(|&length| length > 0);
    let floats = clip.floats.values().map(Vec::len).filter(|&length| length > 0);
    match transforms.chain(root_motion).chain(floats).find(|&length| length != clip.frame_count) {
        Some(length) => Err(Error::invalid_operation(format!(
            "The clip {name} has {} frames, but one of its tracks {length}.",
            clip.frame_count
        ))),
        None => Ok(()),
    }
}

/// A name for each clip that no other has.
fn take_names(clips: &[InterchangeClip]) -> Vec<String> {
    let mut names = IndexSet::new();
    for (index, clip) in clips.iter().enumerate() {
        let mut name = if clip.name.is_empty() { format!("Take {:03}", index + 1) } else { clip.name.clone() };
        while names.contains(&name) {
            name.push('_');
        }
        names.insert(name);
    }
    names.into_iter().collect()
}

fn root_motion_of(clip: &InterchangeClip) -> Option<&[InterchangeTransform]> {
    clip.root_motion.as_deref().filter(|frames| !frames.is_empty())
}

/// The time of a clip's last frame.
fn stop_of(clip: &InterchangeClip) -> i64 {
    (clip.frame_count as i64 - 1).wrapping_mul(frame_ticks(clip.frame_rate))
}

/// The ids of the models that clips animate.
struct Models {
    joints: Vec<i64>,
    root_motion: Option<i64>,
    /// 0 without float tracks.
    floats: i64,
    float_tracks: usize,
}

/// Collects the objects of a file and how they are connected.
struct Builder {
    handedness: InterchangeHandedness,
    objects: FbxNode,
    connections: FbxNode,
    /// How many objects of each type there are.
    counts: IndexMap<&'static str, i32>,
    next_id: i64,
    /// The models with their world matrices for the bind pose.
    pose: Vec<(i64, Matrix4x4)>,
    materials: IndexMap<String, i64>,
}

impl Builder {
    fn new(handedness: InterchangeHandedness) -> Self {
        Self {
            handedness,
            objects: FbxNode::new("Objects"),
            connections: FbxNode::new("Connections"),
            counts: IndexMap::new(),
            next_id: 1_000_000,
            pose: Vec::new(),
            materials: IndexMap::new(),
        }
    }

    fn new_id(&mut self) -> i64 {
        self.next_id += 1;
        self.next_id - 1
    }

    /// Adds an object with an id of its own.
    fn add_object(&mut self, kind: &'static str, name: FbxProperty, class: &str) -> (i64, &mut FbxNode) {
        let id = self.new_id();
        *self.counts.entry(kind).or_default() += 1;
        (id, self.objects.add(FbxNode::new(kind).with(id).with(name).with(class)))
    }

    fn connect(&mut self, child: i64, parent: i64) {
        self.connections.add(FbxNode::new("C").with("OO").with(child).with(parent));
    }

    fn connect_to_property(&mut self, child: i64, parent: i64, property: &str) {
        self.connections.add(FbxNode::new("C").with("OP").with(child).with(parent).with(property));
    }

    /// Adds the models of the root motion, the joints and the float tracks.
    fn add_models(
        &mut self,
        skeleton: &InterchangeSkeleton,
        rest_world: &[Matrix4x4],
        clips: &[InterchangeClip],
        settings: &FbxExportSettings,
    ) -> Models {
        let has_root_motion = settings.root_motion_node && clips.iter().any(|clip| root_motion_of(clip).is_some());
        let root_motion = has_root_motion.then(|| {
            let id = self.add_model(ROOT_MOTION_NODE, "Null", InterchangeTransform::IDENTITY, Vec::new());
            self.pose.push((id, Matrix4x4::IDENTITY));
            self.connect(id, 0);
            id
        });

        let mut joints = Vec::with_capacity(skeleton.joints.len());
        for (joint, &world) in skeleton.joints.iter().zip(rest_world) {
            let id = self.add_model(&joint.name, "LimbNode", joint.rest, Vec::new());
            self.pose.push((id, world));
            joints.push(id);
        }
        for (joint, &id) in skeleton.joints.iter().zip(&joints) {
            self.connect(id, joint.parent.map_or(root_motion.unwrap_or(0), |parent| joints[parent]));
        }

        // Each float track is a property, which starts with the first value that a clip has for it
        let slots: IndexSet<&String> = clips.iter().flat_map(|clip| clip.floats.keys()).collect();
        let mut floats = 0;
        if !slots.is_empty() {
            let first_value = |&slot| clips.iter().find_map(|clip| clip.floats.get(slot)?.first());
            let value = |slot| f64::from(first_value(slot).copied().unwrap_or(0.0));
            let slots = slots.iter().map(|slot| property(slot, "Number", "", "A+U").with(value(slot))).collect();
            floats = self.add_model(FLOATS_NODE, "Null", InterchangeTransform::IDENTITY, slots);
            self.connect(floats, 0);
        }
        Models { joints, root_motion, floats, float_tracks: slots.len() }
    }

    /// Adds a model and, for all but meshes, the attribute that says what it is.
    fn add_model(&mut self, name: &str, kind: &str, rest: InterchangeTransform, extra: Vec<FbxNode>) -> i64 {
        let attribute = (kind != "Mesh").then(|| {
            let object_name = FbxProperty::object_name(name, "NodeAttribute");
            let (id, attribute) = self.add_object("NodeAttribute", object_name, kind);
            attribute.add_value("TypeFlags", if kind == "LimbNode" { "Skeleton" } else { "Null" });
            id
        });

        let (id, model) = self.add_object("Model", FbxProperty::object_name(name, "Model"), kind);
        model.add_value("Version", 232);
        let properties = model.add(FbxNode::new("Properties70"));
        properties.children = vec![
            property("InheritType", "enum", "", "").with(1),
            property("DefaultAttributeIndex", "int", "Integer", "").with(0),
            with_vector(property("Lcl Translation", "Lcl Translation", "", "A"), rest.translation),
            with_vector(property("Lcl Rotation", "Lcl Rotation", "", "A"), euler::to_degrees(rest.rotation)),
            with_vector(property("Lcl Scaling", "Lcl Scaling", "", "A"), rest.scale),
        ];
        properties.children.extend(extra);
        model.add_value("Shading", FbxValue::Bool(b'T'));
        model.add_value("Culling", "CullingOff");

        if let Some(attribute) = attribute {
            self.connect(attribute, id);
        }
        id
    }

    fn add_bind_pose(&mut self) {
        let pose = std::mem::take(&mut self.pose);
        let (_, node) = self.add_object("Pose", FbxProperty::object_name("BIND_POSES", "Pose"), "BindPose");
        node.add_value("Type", "BindPose");
        node.add_value("Version", 100);
        node.add_value("NbPoseNodes", pose.len() as i32);
        for (id, world) in pose {
            let pose_node = node.add(FbxNode::new("PoseNode"));
            pose_node.add_value("Node", id);
            pose_node.add_value("Matrix", numbers(world));
        }
    }
}

/// The numbers of a matrix, row by row.
fn numbers(matrix: Matrix4x4) -> Vec<f64> {
    matrix.rows().into_iter().flat_map(|row| [row.x, row.y, row.z, row.w]).map(f64::from).collect()
}

/// The start of a property, which its values follow.
fn property(name: &str, kind: &str, label: &str, flags: &str) -> FbxNode {
    FbxNode::new("P").with(name).with(kind).with(label).with(flags)
}

fn with_vector(node: FbxNode, v: Vector3) -> FbxNode {
    node.with(f64::from(v.x)).with(f64::from(v.y)).with(f64::from(v.z))
}
