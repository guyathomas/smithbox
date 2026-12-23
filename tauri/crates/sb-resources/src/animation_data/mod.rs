//! The skeletons, clips, rigs and poses of the games' animated models.
//!
//! - [`AnimationPackage`] has the skeleton and the clips of a character, asset or object, from its anibnds.
//! - [`AnimationReader`] reads single Havok files, such as the cuts of a cutscene.
//! - [`Clip`] is a decoded clip, and [`RootMotion`] how far it moves the whole character.
//! - [`ModelRig`] has the nodes, skin and dummy polys of a FLVER, and [`ModelPose`] moves them with clips.
//! - [`Sibcam`] is a camera animation of the older games.
//!
//! ```
//! use std::sync::Arc;
//! use sb_containers::ReadOptions;
//! use sb_contract::{ProjectType, Result};
//! use sb_io::numerics::Matrix4x4;
//! use sb_project::vfs::{FileSystem, VfsPath};
//! use sb_resources::animation_data::{AnimatedModel, AnimationPackage, ModelKind, ModelPose, ModelRig};
//!
//! /// The nodes of a character a second into one of its animations.
//! fn pose(files: &dyn FileSystem, animation: i32) -> Result<Option<Vec<Matrix4x4>>> {
//!     let (game, options) = (ProjectType::ER, ReadOptions::default());
//!     let container = VfsPath::new("/chr/c2041.chrbnd.dcx")?;
//!     let model =
//!         AnimatedModel { kind: ModelKind::Character, name: "c2041", container: &container, animation_source: None };
//!     let Some(package) = AnimationPackage::load(files, game, &options, &model)? else { return Ok(None) };
//!     let Some(rig) = ModelRig::read(game, files.read(&container)?.to_vec(), model.name, &options)? else {
//!         return Ok(None);
//!     };
//!
//!     let mut pose = ModelPose::new(Arc::new(rig), package.skeleton(), package.retarget_skeleton().map(|s| &**s));
//!     if let Some(clip) = package.find_animation(animation).and_then(|index| package.clip(index)) {
//!         pose.apply(Some(&clip), 1.0 / clip.frame_duration, &[]);
//!     }
//!     Ok(Some(pose.node_world().to_vec()))
//! }
//! ```

mod anibnd;
mod clip;
mod package;
mod pose;
mod reader;
mod rig;
mod root_motion;
mod sibcam;
mod skeleton;

pub use anibnd::{
    find_nested_anibnd, is_animation_file, is_supported_game, skeleton_id, uses_legacy_binders, GameBinder,
    COMPENDIUM_ID,
};
pub use clip::{BlendMode, Clip, Frames, TrackBinding};
pub use package::{
    animation_set_names, find_character_binders, AnimatedModel, AnimationEntry, AnimationPackage, ModelKind,
};
pub use pose::{ModelPose, PoseLayer};
pub use reader::{AnimationReader, ReadError, SceneTrack};
pub use rig::{
    has_bone_indices, node_local_transform, rigid_vertex_node, MeshRig, MeshSkin, Model, ModelRig, RigDummy, RigNode,
    SkinVertex,
};
pub use root_motion::{RootMotion, RootMotionScale};
pub use sb_anim::QsTransform;
pub use sibcam::Sibcam;
pub use skeleton::{parents_first, Bone, FloatSlot, SkeletonData};
