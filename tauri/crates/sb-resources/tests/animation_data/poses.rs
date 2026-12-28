//! Models posed by clips and layers.

#[path = "../inputs/animation_matrices.rs"]
mod animation_matrices;

use crate::models::rig;
use crate::{file, floats, game, integer, json, list, reader, text};
use animation_matrices::AnimationMatrices;
use sb_contract::ProjectType;
use sb_io::Vector3;
use sb_resources::animation_data::{Bone, Clip, ModelPose, PoseLayer, QsTransform, SceneTrack, SkeletonData};
use std::sync::Arc;

fn scene() -> Vec<SceneTrack> {
    reader(ProjectType::DS3).scene(&file("poses.hkx.dcx"), None).unwrap()
}

fn clips(scene: &[SceneTrack]) -> Vec<Arc<Clip>> {
    scene.iter().filter_map(|track| track.clip.clone()).map(Arc::new).collect()
}

#[test]
#[should_panic(expected = "second pose at byte 64")]
fn a_sequence_cannot_take_poses_from_different_recordings() {
    let mut first = vec![0; 128];
    let mut second = first.clone();
    first[64..68].copy_from_slice(&1f32.to_le_bytes());
    second[..4].copy_from_slice(&1f32.to_le_bytes());
    let mut values = AnimationMatrices::new(first, second, 1e-4);
    values.check(&sb_io::Matrix4x4::ZERO, || "first pose".into());
    values.check(&sb_io::Matrix4x4::ZERO, || "second pose".into());
}

#[test]
fn poses_with_layers() {
    let scene = scene();
    let clips = clips(&scene);
    let mut values = AnimationMatrices::new(file("poses.bin"), file("poses.glibc241.bin"), 1e-4);
    for model in list(&json("poses.json")) {
        let name = text(&model["Model"]);
        let rig = Arc::new(rig(name, game(&model["Game"]), text(&model["Name"])).unwrap());
        let retarget = model["Retarget"].as_bool().unwrap().then(|| &scene.last().unwrap().skeleton);
        let mut pose = ModelPose::new(Arc::clone(&rig), &scene[0].skeleton, retarget);
        assert_eq!(pose.mapped_node_count() as i64, integer(&model["MappedNodeCount"]));
        for (index, world) in pose.node_world().iter().enumerate() {
            values.check(world, || format!("{name}: reference pose of node {index}"));
        }

        for (number, expected) in list(&model["Poses"]).iter().enumerate() {
            let clip = usize::try_from(integer(&expected["Clip"])).ok().map(|index| &*clips[index]);
            let layers: Vec<_> = list(&expected["Layers"])
                .iter()
                .map(|layer| PoseLayer {
                    clip: Arc::clone(&clips[integer(&layer["Clip"]) as usize]),
                    frame: floats(&layer["Frame"])[0],
                    weight: floats(&layer["Weight"])[0],
                    additive: layer["Additive"].as_bool().unwrap(),
                    bone_weights: layer["BoneWeights"].as_str().map(|_| floats(&layer["BoneWeights"]).into()),
                    underlay: layer["Underlay"].as_bool().unwrap(),
                })
                .collect();
            pose.apply(clip, floats(&expected["Frame"])[0], &layers);
            for (index, world) in pose.node_world().iter().enumerate() {
                values.check(world, || format!("{name}: node {index} of pose {number}, {expected}"));
            }
        }
    }
    values.finish();
}

#[test]
fn layers_compare_by_their_clips_and_masks() {
    let clips = clips(&scene());
    let mask: Arc<[f32]> = [1.0, 0.5].into();
    let layer = PoseLayer {
        clip: Arc::clone(&clips[0]),
        frame: 1.0,
        weight: 0.5,
        additive: false,
        bone_weights: Some(Arc::clone(&mask)),
        underlay: false,
    };
    assert_eq!(layer, layer.clone());
    assert_ne!(layer, PoseLayer { clip: Arc::new((*clips[0]).clone()), ..layer.clone() });
    assert_ne!(layer, PoseLayer { bone_weights: Some([1.0, 0.5].into()), ..layer.clone() });
    assert_ne!(layer, PoseLayer { bone_weights: None, ..layer.clone() });
    assert_ne!(layer, PoseLayer { frame: 1.5, ..layer.clone() });
    assert_ne!(layer, PoseLayer { weight: 1.5, ..layer.clone() });
    assert_ne!(layer, PoseLayer { additive: true, ..layer.clone() });
    assert_ne!(layer, PoseLayer { underlay: true, ..layer.clone() });
    assert_eq!([0, 1, 2].map(|bone| layer.weight_of(bone)), [0.5, 0.25, 0.0]);
    assert_eq!(PoseLayer { bone_weights: None, ..layer }.weight_of(9), 0.5);
}

fn chain(names: &[&str], parents: &[Option<usize>]) -> SkeletonData {
    let bone = |(name, &parent): (&&str, &Option<usize>)| Bone {
        name: name.to_string(),
        parent,
        reference_pose: QsTransform { translation: Vector3::UNIT_X, ..QsTransform::IDENTITY },
    };
    SkeletonData { bones: names.iter().zip(parents).map(bone).collect(), ..SkeletonData::default() }
}

/// The C# poses the bones of a loop from what they were in the last pose. Here one of them is a root, so the pose
/// doesn't depend on what was before.
#[test]
fn bones_in_a_loop() {
    let rig = Arc::new(rig("0_20014", ProjectType::ER, "c20014").unwrap());
    let node = |name| rig.find_node(name).unwrap();
    let nodes = [node("Master"), node("Spine"), node("Weapon")];
    // The bones outside of the loop have a parent that doesn't exist, and themselves
    let skeleton = chain(&["Master", "Spine", "Weapon", "L_Hand"], &[Some(1), Some(0), Some(77), Some(3)]);
    let mut pose = ModelPose::new(Arc::clone(&rig), &skeleton, None);
    for _ in 0..3 {
        pose.apply(None, 0.0, &[]);
        assert_eq!(nodes.map(|node| pose.node_world()[node].m41), [2.0, 1.0, 1.0]);
        assert_eq!(pose.node_world()[node("L_Hand")].m41, 1.0);
    }
}

#[test]
fn a_moved_node_stays_until_the_next_pose() {
    let scene = scene();
    let rig = Arc::new(rig("0_20014", ProjectType::ER, "c20014").unwrap());
    let mut pose = ModelPose::new(rig, &scene[0].skeleton, None);
    pose.apply(None, 0.0, &[]);
    let before = pose.node_world().to_vec();
    pose.node_world_mut()[3].m41 += 1.0;
    assert_ne!(pose.node_world(), before);
    pose.apply(None, 0.0, &[]);
    assert_eq!(pose.node_world(), before);
}
