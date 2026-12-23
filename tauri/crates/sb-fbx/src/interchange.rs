//! Skeletons, clips and skinned meshes as they are exchanged with other programs. They are in game space (left-handed,
//! Y up, metres); the writer of a file mirrors them into its own.

use crate::numerics::Matrix4x4;
use indexmap::IndexMap;
use sb_io::{Error, Quaternion, Result, Vector2, Vector3};
use serde::{Deserialize, Serialize};

/// A transform relative to a parent: scale, then rotate, then translate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InterchangeTransform {
    pub translation: Vector3,
    pub rotation: Quaternion,
    pub scale: Vector3,
}

impl InterchangeTransform {
    pub const IDENTITY: Self = Self {
        translation: Vector3::new(0.0, 0.0, 0.0),
        rotation: Quaternion::new(0.0, 0.0, 0.0, 1.0),
        scale: Vector3::new(1.0, 1.0, 1.0),
    };

    pub fn to_matrix(&self) -> Matrix4x4 {
        Matrix4x4::from_scale(self.scale)
            * Matrix4x4::from_quaternion(self.rotation)
            * Matrix4x4::from_translation(self.translation)
    }
}

/// A joint (bone) of a skeleton.
#[derive(Debug, Clone, PartialEq)]
pub struct InterchangeJoint {
    pub name: String,
    /// The index of the joint it hangs on. Parents don't have to come first.
    pub parent: Option<usize>,
    /// The rest pose, relative to the parent.
    pub rest: InterchangeTransform,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct InterchangeSkeleton {
    pub name: String,
    pub joints: Vec<InterchangeJoint>,
}

impl InterchangeSkeleton {
    /// The rest pose of every joint in model space. Fails if a joint is its own ancestor or has a parent that doesn't
    /// exist.
    pub fn rest_world(&self) -> Result<Vec<Matrix4x4>> {
        let mut world: Vec<Option<Matrix4x4>> = vec![None; self.joints.len()];
        let mut chain = Vec::new();
        for start in 0..self.joints.len() {
            // Up to a joint that is known or a root, then down again
            let mut next = Some(start);
            let mut parent_world = None;
            while let Some(index) = next {
                let joint = self.joints.get(index).filter(|_| chain.len() < self.joints.len()).ok_or_else(|| {
                    let name = &self.joints[start].name;
                    Error::invalid_data(format!("The parents of the joint {name} don't lead to a root."))
                })?;
                parent_world = world[index];
                if parent_world.is_some() {
                    break;
                }
                chain.push(index);
                next = joint.parent;
            }
            while let Some(index) = chain.pop() {
                let local = self.joints[index].rest.to_matrix();
                parent_world = Some(parent_world.map_or(local, |parent| local * parent));
                world[index] = parent_world;
            }
        }
        Ok(world.into_iter().flatten().collect())
    }
}

/// An animation with a pose for each frame.
#[derive(Debug, Clone, PartialEq)]
pub struct InterchangeClip {
    pub name: String,
    pub frame_rate: f64,
    pub frame_count: usize,
    /// For each joint of the skeleton its transform in every frame, or None if it keeps its rest pose. Joints beyond
    /// the end keep it, too.
    pub tracks: Vec<Option<Vec<InterchangeTransform>>>,
    /// Where the root motion has taken the character in every frame. None or empty without root motion.
    pub root_motion: Option<Vec<InterchangeTransform>>,
    /// Kept in the file and read back with it.
    pub comment: String,
    /// Tracks of a single number by the name of their slot. Empty ones are left out of files.
    pub floats: IndexMap<String, Vec<f32>>,
}

impl Default for InterchangeClip {
    fn default() -> Self {
        Self {
            name: String::new(),
            frame_rate: 30.0,
            frame_count: 0,
            tracks: Vec::new(),
            root_motion: None,
            comment: String::new(),
            floats: IndexMap::new(),
        }
    }
}

/// A skinned triangle mesh in the pose it is bound in.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InterchangeMesh {
    pub name: String,
    pub material: String,
    pub positions: Vec<Vector3>,
    /// One for each vertex.
    pub normals: Vec<Vector3>,
    /// One for each vertex, with V from the bottom.
    pub uvs: Option<Vec<Vector2>>,
    /// Vertex indices, in the game's order: clockwise seen from the front.
    pub triangles: Vec<[u32; 3]>,
    /// For each vertex up to four joints of the skeleton. A negative one is none.
    pub joints: Vec<[i32; 4]>,
    /// The share of each of those joints; together 1.
    pub weights: Vec<[f32; 4]>,
    /// The world matrix that a joint had when the mesh was bound. Joints without one were in the skeleton's rest pose.
    pub joint_bind: Vec<Option<Matrix4x4>>,
}

/// How the game's left-handed space becomes a right-handed one: one axis is negated. The same mirror leads back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum InterchangeHandedness {
    /// Z is negated. Blender then has models where the community's FLVER importers put them.
    #[default]
    FlipZ,
    /// X is negated, as DSAnimStudio's FBX importer expects.
    FlipX,
}

impl InterchangeHandedness {
    pub fn mirror_vector(self, v: Vector3) -> Vector3 {
        match self {
            Self::FlipX => Vector3::new(-v.x, v.y, v.z),
            Self::FlipZ => Vector3::new(v.x, v.y, -v.z),
        }
    }

    pub fn mirror_rotation(self, q: Quaternion) -> Quaternion {
        match self {
            Self::FlipX => Quaternion::new(q.x, -q.y, -q.z, q.w),
            Self::FlipZ => Quaternion::new(-q.x, -q.y, q.z, q.w),
        }
    }

    pub fn mirror(self, t: InterchangeTransform) -> InterchangeTransform {
        InterchangeTransform {
            translation: self.mirror_vector(t.translation),
            rotation: self.mirror_rotation(t.rotation),
            scale: t.scale,
        }
    }

    /// The mirror as a matrix. A world matrix `m` is `mirror * m * mirror` on the other side.
    pub fn matrix(self) -> Matrix4x4 {
        Matrix4x4::from_scale(self.mirror_vector(Vector3::new(1.0, 1.0, 1.0)))
    }
}
