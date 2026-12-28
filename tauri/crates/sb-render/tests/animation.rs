//! The animator including its clock, model space offsets and the ranges read by the vertex shader.
mod common;
use std::sync::Arc;

use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_render::animation::{Follower, Layer, ModelAnimator, Movement, Skin};
use sb_render::gpu_core::{read_buffer, BufferPool};
use sb_render::mesh_proxies::MeshPose;
use sb_resources::animation_data::*;
use wgpu::BufferUsages;

fn file(name: &str) -> Vec<u8> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-resources/tests/fixtures/animation_data");
    std::fs::read(root.join(name)).unwrap()
}

fn rig() -> ModelRig {
    ModelRig::read(ProjectType::ER, file("models/0_2000D.dcx"), "C2000D", &Default::default()).unwrap().unwrap()
}

fn motion() -> (ModelAnimator, Arc<Clip>) {
    let skeleton = SkeletonData {
        bones: vec![Bone { name: "Master".to_owned(), parent: None, reference_pose: QsTransform::IDENTITY }],
        ..Default::default()
    };
    let last = QsTransform { translation: Vector3::UNIT_Y, ..QsTransform::IDENTITY };
    let frames = Frames { transforms: vec![QsTransform::IDENTITY, last], track_count: 1, ..Default::default() };
    let mut clip = Clip::from_frames(frames, 1.0, &TrackBinding::default(), &skeleton).unwrap();
    let samples = vec![Vector4::ZERO, Vector4::new(4.0, 2.0, 0.0, 0.0)];
    clip.root_motion = Some(RootMotion::new(samples, 1.0, Vector3::UNIT_Y));
    (ModelAnimator::new(Arc::new(rig()), &skeleton, None), Arc::new(clip))
}

#[test]
fn clock_wraps_backwards_and_stops_at_end() {
    let (mut player, clip) = motion();
    player.set_playing(true);
    assert!(!player.is_playing());
    player.show(Some(clip));
    assert!(player.update(1.0));
    assert!(!player.update(1.0));
    assert_eq!(player.time(), 0.0);
    player.set_playing(true);
    player.speed = -2.0;
    assert!(player.update(1.125));
    assert_eq!(player.time(), 0.75);
    assert_eq!(player.nodes()[0].translation(), Vector3::UNIT_Y * 0.75);
    player.looping = false;
    player.update(1.0);
    assert!(!player.is_playing());
    assert_eq!(player.time(), 0.0);
    player.speed = 1.0;
    player.set_playing(true);
    player.update(1.5);
    assert_eq!(player.time(), player.duration());
    assert!(!player.is_playing());
    player.seek(-100.0);
    assert_eq!(player.time(), 0.0);
    assert!(!player.play(1234));
    assert!(player.clip().is_some());
}

#[test]
fn scaled_motion_turns_on_the_spot_and_carries_attachments() {
    let (mut player, clip) = motion();
    player.show(Some(clip.clone()));
    player.seek(0.5);
    let movement = Movement {
        apply_root: true,
        scale: RootMotionScale { ground: 0.5, up: 3.0, turn: 1.0 },
        turn: std::f32::consts::FRAC_PI_2,
        offset: Matrix4x4::from_translation(Vector3::UNIT_Z),
    };
    player.set_movement(movement);
    player.update(0.0);
    assert!((player.root_motion().translation() - Vector3::new(1.0, 3.0, 1.0)).length() < 1e-6);
    assert!((player.nodes()[0].translation() - Vector3::new(1.0, 3.5, 1.0)).length() < 1e-6);
    assert!(player.dummy(10000).is_some());
    player.set_movement(movement);
    assert!(!player.update(0.0));
    player.set_movement(Movement::default());
    let layer = Layer { clip, time: 1.5, weight: 0.5, additive: false, bone_weights: None, underlay: false };
    player.set_layers(std::slice::from_ref(&layer));
    assert!(player.update(0.0));
    assert_eq!(player.nodes()[0].translation(), Vector3::UNIT_Y * 0.75);
    player.set_layers(&[layer]);
    assert!(!player.update(0.0));
    let mut follower = Follower::new(Arc::new(rig()), &player);
    assert_eq!(follower.deltas()[0], player.node_delta(0).unwrap());
    assert!(!follower.follow(&motion().0));
    assert!(follower.follow(&player));
}

#[test]
fn sampled_matrices_match_the_csharp_scene() {
    // Poses two and three of the ER model in RendererAnimationData.cs. The first uses a negative frame, outside the playback clock.
    let reader = AnimationReader::new(ProjectType::DS3, Default::default()).unwrap();
    let tracks = reader.scene(&file("poses.hkx.dcx"), None).unwrap();
    let clips: Vec<_> = tracks.iter().filter_map(|t| t.clip.clone()).map(Arc::new).collect();
    let mut player = ModelAnimator::new(Arc::new(rig()), &tracks[0].skeleton, None);
    let expected = file("poses.bin");
    let mut at = player.nodes().len() * 128;
    for (index, frame) in [(0, 2.6030803), (1, 8.7484455)] {
        let clip = &clips[index];
        player.show(Some(clip.clone()));
        player.seek(clip.frame_duration * frame);
        player.update(0.0);
        for value in player.nodes().iter().flat_map(Matrix4x4::rows).flat_map(|r| [r.x, r.y, r.z, r.w]) {
            let reference = f32::from_le_bytes(expected[at..at + 4].try_into().unwrap());
            assert!((value - reference).abs() <= 1e-4 * reference.abs().max(1.0), "at {at}: {value} vs {reference}");
            at += 4;
        }
    }
}

#[test]
fn animated_instances_have_their_own_ranges_with_skinning_then_model_space() {
    let Some(gpu) = common::gpu() else { return };
    let pool = BufferPool::new(&gpu, "bones", 65_536, BufferUsages::STORAGE).unwrap();
    let mut rig = rig();
    let vertex = SkinVertex { indices01: 0x00040005, indices23: 0, weights: 0x00003fc0, padding: 0 };
    rig.meshes = vec![
        MeshRig { skin: MeshSkin::Skinned(vec![vertex; 3]), node: -1 },
        MeshRig { skin: MeshSkin::RigidNormalW, node: -1 },
        MeshRig { skin: MeshSkin::RigidMesh, node: 1 },
        MeshRig { skin: MeshSkin::Skinned(vec![vertex]), node: -1 },
    ];
    let rig = Arc::new(rig);
    let skin = Skin::new(&pool, rig.clone()).unwrap();
    let second = Skin::new(&pool, rig.clone()).unwrap();
    let n = rig.nodes().len();
    let base = skin.mesh(0, 10_000).unwrap();
    let other = second.mesh(0, 10_000).unwrap();
    assert_ne!(base.first_bone, other.first_bone);
    assert_ne!(base.skin, other.skin);
    assert_eq!(skin.mesh(3, 10_000).unwrap().skin, base.skin + 3);
    assert_eq!(skin.mesh(1, 0).unwrap().first_bone, base.first_bone + n as u32);
    assert_eq!(skin.mesh(1, 0).unwrap().skin, 1);
    assert_eq!(skin.mesh(4, 0), None);
    assert!(skin.has_rigid_meshes());
    let world = Matrix4x4::from_translation(Vector3::new(1., 2., 3.));
    assert!(skin.update_nodes(&vec![world; n]));
    assert!(!skin.update_nodes(&[]));
    assert_eq!(skin.mesh(2, 0).unwrap().transform, Some(world));
    let mut encoder = gpu.encoder();
    pool.update(&mut encoder);
    gpu.submit(encoder);
    let start = u64::from(base.skin.wrapping_add(10_000) & 0x7fff_ffff) * 16;
    let data = read_buffer(&gpu, &pool.buffer(), start..start + 16).unwrap();
    let words = data.as_chunks::<4>().0.iter().map(|&b| u32::from_le_bytes(b)).collect::<Vec<_>>();
    assert_eq!(words, [vertex.indices01, vertex.indices23, vertex.weights, 0]);
    let start = u64::from(base.first_bone) * 64;
    let data = read_buffer(&gpu, &pool.buffer(), start..start + 128 * n as u64).unwrap();
    let bytes = |matrix: Matrix4x4| {
        matrix.rows().into_iter().flat_map(|r| [r.x, r.y, r.z, r.w]).flat_map(f32::to_le_bytes).collect::<Vec<_>>()
    };
    assert_eq!(&data[..64], bytes(rig.nodes()[0].inverse_reference_world * world));
    assert_eq!(&data[n * 64..n * 64 + 64], bytes(world));
}
