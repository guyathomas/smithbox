//! Replay the four C# sessions in parity-app/Generators/RendererAnimation.cs, including outfit attachments.
use std::path::PathBuf;
use std::sync::Arc;

use sb_containers::ReadOptions;
use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_render::animation::{Follower, Layer, ModelAnimator};
use sb_resources::animation_data::{
    product, AnimationReader, Clip, MeshSkin, ModelRig, RootMotion, RootMotionScale, SceneTrack,
};
use serde_json::Value;

const OPTIONS: ReadOptions = ReadOptions { ignore_asserts: false, dcx_fallback: None };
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

fn act(animator: &mut ModelAnimator, clips: &[Arc<Clip>], what: &str, value: &Value) {
    let v = numbers(value);
    let mut root = animator.movement();
    match what {
        "Play" => {
            animator.show(Some(clips[v[0] as usize].clone()));
            assert!(!animator.is_playing());
            animator.set_playing(true);
        }
        "SetPlaying" => animator.set_playing(v[0] == 1.0),
        "Seek" => animator.seek(v[0]),
        "Speed" => animator.speed = v[0],
        "Loop" => animator.looping = v[0] == 1.0,
        "ApplyRootMotion" => root.apply_root = v[0] == 1.0,
        "RootMotionScale" => root.scale = RootMotionScale { ground: v[0], up: v[1], turn: v[2] },
        "Turn" => root.turn = v[0],
        "RootOffset" => root.offset = Matrix4x4::from_translation(Vector3::new(v[0], v[1], v[2])),
        "SetLayers" => {
            let layer = |v: &[f32; 4]| Layer {
                clip: clips[v[0] as usize].clone(),
                time: v[1],
                weight: v[2],
                additive: v[3] == 1.0,
                bone_weights: None,
                underlay: false,
            };
            animator.set_layers(&v.as_chunks().0.iter().map(layer).collect::<Vec<_>>());
        }
        "" => {}
        _ => panic!("{what}"),
    }
    animator.set_movement(root);
}

#[test]
fn playback_and_attached_parts_match_the_csharp_sessions() {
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
        let mut animator = ModelAnimator::new(rig(number), &scene[0].skeleton, None);
        let mut follower = Follower::new(rig(number + 1), &animator);
        let rigid = animator.rig().meshes.iter().any(|mesh| mesh.skin == MeshSkin::RigidMesh);
        assert_eq!(session["HasBoneFollowingMeshes"], rigid);
        assert_eq!(session["MappedNodeCount"], animator.mapped_node_count());
        for (place, step) in session["Steps"].as_array().unwrap().iter().enumerate() {
            let what = format!("step {place} of {number}, {step}");
            act(&mut animator, &clips, step["What"].as_str().unwrap(), &step["Value"]);
            assert_eq!(step["Changed"], animator.update(numbers(&step["Delta"])[0]), "{what}");
            assert_eq!(step["Playing"], animator.is_playing(), "{what}");
            assert!(same(animator.time(), numbers(&step["Time"])[0]), "{what}");
            assert!(same(animator.frame(), numbers(&step["Frame"])[0]), "{what}");
            if step["Changed"] == true {
                assert!(follower.follow(&animator));
                check(animator.root_motion(), &what);
                for (index, &world) in animator.nodes().iter().enumerate() {
                    check(world, &what);
                    check(animator.node_delta(index).unwrap(), &what);
                }
                for (node, world) in follower.rig().nodes().iter().zip(follower.nodes()) {
                    check(*world, &what);
                    check(product(&node.inverse_reference_world, world), &what);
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
    let mut animator = ModelAnimator::new(rig(0), &scene[0].skeleton, None);
    for length in [0.0, -1.0, f32::NAN] {
        (clip.duration, clip.frame_duration) = (length, length);
        animator.show(Some(Arc::new(clip.clone())));
        animator.set_playing(true);
        assert!(animator.update(1.0) && !animator.update(1.0));
        animator.seek(1.0);
        let layer = Layer {
            clip: Arc::new(clip.clone()),
            time: 1.0,
            weight: 1.0,
            additive: false,
            bone_weights: None,
            underlay: false,
        };
        assert_eq!([animator.time(), animator.frame(), layer.pose().frame], [0.0; 3]);
    }
    // Nothing to play
    assert!(!animator.play(0));
}
