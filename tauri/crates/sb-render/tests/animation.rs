//! Plays clips on models step by step, as the C# did (`parity-app/Generators/RendererAnimation.cs`), and looks at what the
//! graphics card gets of it. The models and clips are those of the tests of `sb-resources`.

mod common;

use std::path::PathBuf;
use std::sync::Arc;

use common::gpu;
use sb_containers::ReadOptions;
use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_render::animation::*;
use sb_render::gpu_core::{read_buffer, ShaderFiles};
use sb_render::scene_core::{SceneResources, SceneSizes};
use sb_render::textures::TableSizes;
use sb_render::{basic_shaders, scene_pipeline};
use sb_resources::animation_data::{
    AnimationReader, Clip, MeshSkin, ModelRig, PoseLayer, RootMotion, RootMotionScale, SceneTrack,
};
use serde_json::Value;

const OPTIONS: ReadOptions = ReadOptions { ignore_asserts: false, dcx_fallback: None };
const SHADERS: &[ShaderFiles] = &[scene_pipeline::SHADERS, basic_shaders::SHADERS];
const MODELS: [(&str, ProjectType, &str); 4] = [
    ("0_2000D", ProjectType::ER, "C2000D"),
    ("0_10", ProjectType::DES, "c1000"),
    ("0_2001A", ProjectType::ER, "C2001A"),
    ("0_15", ProjectType::DES, "c1000"),
];

fn file(name: &str) -> Vec<u8> {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests/fixtures/animation", name].iter().collect();
    std::fs::read(path).unwrap()
}

fn rig(number: usize) -> Arc<ModelRig> {
    let (name, game, model) = MODELS[number % MODELS.len()];
    let data = file(&format!("../../../../sb-resources/tests/fixtures/animation_data/models/{name}.dcx"));
    Arc::new(ModelRig::read(game, data, model, &OPTIONS).unwrap().unwrap())
}

fn scene() -> Vec<SceneTrack> {
    let data = file("../../../../sb-resources/tests/fixtures/animation_data/poses.hkx.dcx");
    AnimationReader::new(ProjectType::DS3, OPTIONS).unwrap().scene(&data, None).unwrap()
}

fn numbers(value: &Value) -> Vec<f32> {
    value.as_str().unwrap().split_whitespace().map(|number| number.parse().unwrap()).collect()
}

fn clips(scene: &[SceneTrack], roots: &Value) -> Vec<Arc<Clip>> {
    let mut clips: Vec<Clip> = scene.iter().filter_map(|track| track.clip.clone()).collect();
    for (clip, samples) in clips.iter_mut().zip(roots.as_array().unwrap()) {
        let sample = |v: Vec<f32>| Vector4::new(v[0], v[1], v[2], v[3]);
        let samples = samples.as_array().unwrap().iter().map(numbers).map(sample).collect();
        clip.root_motion = Some(RootMotion::new(samples, clip.duration, Vector3::UNIT_Y));
    }
    clips.into_iter().map(Arc::new).collect()
}

/// Sines are rounded differently on Windows, and the fixtures are from Linux
fn same(a: f32, b: f32) -> bool {
    let tolerance = if cfg!(target_os = "linux") { 0.0 } else { 1e-3 * b.abs().max(1.0) };
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()) || (a - b).abs() <= tolerance
}

/// Some bones have no inverse, so there are NaNs
fn are_same(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(*a, *b))
}

fn act(animator: &mut Animator, clips: &[Arc<Clip>], what: &str, value: &Value) {
    let v = numbers(value);
    let mut root = animator.root();
    match what {
        "Play" => {
            animator.show_clip(clips[v[0] as usize].clone());
            assert!(!animator.is_playing());
            animator.set_playing(true);
        }
        "SetPlaying" => animator.set_playing(v[0] == 1.0),
        "Seek" => animator.seek(v[0]),
        "Speed" => animator.speed = v[0],
        "Loop" => animator.is_looping = v[0] == 1.0,
        "ApplyRootMotion" => root.follows_clip = v[0] == 1.0,
        "RootMotionScale" => root.scale = RootMotionScale { ground: v[0], up: v[1], turn: v[2] },
        "Turn" => root.turn = v[0],
        "RootOffset" => root.offset = Matrix4x4::from_translation(Vector3::new(v[0], v[1], v[2])),
        "SetLayers" => {
            let layer = |v: &[f32; 4]| PoseLayer {
                clip: clips[v[0] as usize].clone(),
                frame: layer_frame(&clips[v[0] as usize], v[1]),
                weight: v[2],
                additive: v[3] == 1.0,
                bone_weights: None,
                underlay: false,
            };
            animator.set_layers(v.as_chunks().0.iter().map(layer).collect());
        }
        "" => {}
        _ => panic!("{what}"),
    }
    animator.set_root(root);
}

#[test]
fn clips_are_played_as_in_the_other_program() {
    let expected: Value = serde_json::from_slice(&file("sessions.json")).unwrap();
    let data = file("sessions.bin");
    let mut values = data.as_chunks().0.iter().map(|bytes| f32::from_le_bytes(*bytes));
    let mut check = |matrix: Matrix4x4, what: &str| {
        for number in matrix.rows().iter().flat_map(|row| [row.x, row.y, row.z, row.w]) {
            let expected = values.next().unwrap();
            assert!(same(number, expected), "{what}: {number} is not {expected}");
        }
    };
    let scene = scene();
    let clips = clips(&scene, &expected["Roots"]);
    for (number, session) in expected["Sessions"].as_array().unwrap().iter().enumerate() {
        let mut animator = Animator::new(None, rig(number), &scene[0].skeleton, None).unwrap();
        let mut follower = Animator::following(None, rig(number + 1), &animator).unwrap();
        assert_eq!(session["HasBoneFollowingMeshes"], animator.has_rigid_meshes());
        assert_eq!(session["MappedNodeCount"], animator.mapped_node_count());
        for (place, step) in session["Steps"].as_array().unwrap().iter().enumerate() {
            let what = format!("step {place} of {number}, {step}");
            act(&mut animator, &clips, step["What"].as_str().unwrap(), &step["Value"]);
            assert_eq!(step["Changed"], animator.update(numbers(&step["Delta"])[0]), "{what}");
            assert_eq!(step["Playing"], animator.is_playing(), "{what}");
            assert!(same(animator.time(), numbers(&step["Time"])[0]), "{what}");
            assert!(same(animator.frame(), numbers(&step["Frame"])[0]), "{what}");
            if step["Changed"] == true {
                follower.follow(&animator);
                check(animator.root_motion(), &what);
                for one in [&animator, &follower] {
                    for node in 0..one.rig().nodes().len() {
                        check(one.node_world()[node], &what);
                        check(one.node_delta(node), &what);
                    }
                }
            }
        }
    }
    assert!(values.next().is_none());
}

#[test]
fn a_clip_of_no_length_stands_still() {
    let scene = scene();
    let mut clip = scene.iter().find_map(|track| track.clip.clone()).unwrap();
    let mut animator = Animator::new(None, rig(0), &scene[0].skeleton, None).unwrap();
    for length in [0.0, -1.0, f32::NAN] {
        (clip.duration, clip.frame_duration) = (length, length);
        animator.show_clip(Arc::new(clip.clone()));
        animator.set_playing(true);
        assert!(animator.update(1.0) && !animator.update(1.0));
        animator.seek(1.0);
        assert_eq!([animator.time().max(0.0), animator.frame(), layer_frame(&clip, 1.0)], [animator.time(), 0.0, 0.0]);
    }
    // Nothing to play
    assert!(!animator.play_animation(0));
}

#[test]
fn the_graphics_card_gets_bones_and_skin() {
    let Some(gpu) = gpu() else { return };
    let textures = TableSizes { textures: 16, cubes: 4, volumes: 4, fill_up: false };
    let sizes = SceneSizes { instances: 1 << 16, grass: 1 << 16, materials: 1 << 16, bones: 1 << 16, textures };
    let resources = SceneResources::new(&gpu, sizes, SHADERS).unwrap();
    let read = |start: u32, size: usize, count: usize| {
        resources.update();
        let start = u64::from(start) * size as u64;
        read_buffer(&gpu, &resources.bones.buffer(), start..start + (size * count) as u64).unwrap()
    };
    let matrices =
        |bytes: Vec<u8>| -> Vec<f32> { bytes.as_chunks().0.iter().map(|bytes| f32::from_le_bytes(*bytes)).collect() };
    let flat = |matrices: &[Matrix4x4]| -> Vec<f32> {
        matrices.iter().flat_map(|m| m.rows()).flat_map(|row| [row.x, row.y, row.z, row.w]).collect()
    };
    let scene = scene();
    let clip = scene.iter().find_map(|track| track.clip.clone()).unwrap();
    let mut seen = [false; 3];
    for number in 0..MODELS.len() {
        let mut leader = Animator::new(Some(&resources), rig(number), &scene[0].skeleton, None).unwrap();
        let mut follower = Animator::following(Some(&resources), rig(number + 1), &leader).unwrap();
        for step in 0..3 {
            // First as it is before anything was played
            if step > 0 {
                leader.show_clip(Arc::new(clip.clone()));
                leader.seek(step as f32 * 0.1);
                assert!(leader.update(0.0));
                follower.follow(&leader);
            }
            for one in [&leader, &follower] {
                let (rig, pose) = (one.rig(), one.pose());
                let count = rig.nodes().len();
                for (mesh, rig) in rig.meshes.iter().enumerate() {
                    let posed = pose.mesh(mesh, 1000).unwrap();
                    match &rig.skin {
                        MeshSkin::Skinned(vertices) => {
                            seen[0] = true;
                            let bones = matrices(read(posed.first_bone, 64, count * 2));
                            assert!(are_same(&bones[count * 16..], &flat(one.node_world())));
                            // Those of a follower are its leader's, and working them out again would round them
                            if step > 0 && std::ptr::eq(one, &leader) {
                                let deltas: Vec<_> = (0..count).map(|node| one.node_delta(node)).collect();
                                assert!(are_same(&bones[..count * 16], &flat(&deltas)));
                            }
                            // As the shader finds the first vertex
                            assert!(posed.skin >> 31 == 1 && posed.transform.is_none());
                            let start = (posed.skin & 0x7FFF_FFFF).wrapping_add(1000) & 0x7FFF_FFFF;
                            let skin = vertices.iter().flat_map(|v| [v.indices01, v.indices23, v.weights, v.padding]);
                            let skin: Vec<u8> = skin.flat_map(u32::to_le_bytes).collect();
                            assert_eq!(read(start, 16, vertices.len()), skin);
                        }
                        MeshSkin::RigidNormalW => {
                            seen[1] = true;
                            assert_eq!(posed.skin, 1);
                            assert!(are_same(&matrices(read(posed.first_bone, 64, count)), &flat(one.node_world())));
                        }
                        MeshSkin::RigidMesh => {
                            seen[2] = true;
                            assert_eq!([posed.first_bone, posed.skin], [0; 2]);
                            let node = usize::try_from(rig.node).ok();
                            let node = node.and_then(|node| one.node_world().get(node)).copied();
                            assert_eq!(posed.transform.is_some(), node.is_some());
                            assert!(are_same(&flat(posed.transform.as_slice()), &flat(node.as_slice())));
                        }
                    }
                }
                assert!(pose.mesh(rig.meshes.len(), 0).is_none());
            }
        }
    }
    assert_eq!(seen, [true; 3]);
    // Nobody draws them any more
    assert_eq!(resources.bones.stats().slots, 0);
}
