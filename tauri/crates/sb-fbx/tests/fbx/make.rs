//! Skeletons, clips and meshes by a seed, the same as the generator's `Make`.

use crate::common::Rng;
use sb_fbx::interchange::{
    InterchangeClip, InterchangeHandedness, InterchangeJoint, InterchangeMesh, InterchangeSkeleton,
    InterchangeTransform,
};
use sb_fbx::Matrix4x4;
use sb_io::{Quaternion, Vector2, Vector3};

/// No turn, and half a turn about each axis.
const HALF_TURNS: [[f32; 4]; 4] =
    [[0.0, 0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];

/// What an export is given.
pub struct Input {
    pub skeleton: InterchangeSkeleton,
    pub clips: Vec<InterchangeClip>,
    pub meshes: Vec<InterchangeMesh>,
    pub handedness: InterchangeHandedness,
    pub root_motion_node: bool,
    pub creator: &'static str,
}

fn vector(rng: &mut Rng, range: f32) -> Vector3 {
    Vector3::new(rng.float(range), rng.float(range), rng.float(range))
}

fn rotation(rng: &mut Rng) -> Quaternion {
    let [x, y, z, w] = [(); 4].map(|()| rng.float(1.0));
    let length = (x * x + y * y + z * z + w * w).sqrt();
    Quaternion::new(x / length, y / length, z / length, w / length)
}

fn transform(rng: &mut Rng, scaled: bool) -> InterchangeTransform {
    let (translation, rotation) = (vector(rng, 2.0), rotation(rng));
    let mut scale = Vector3::new(1.0, 1.0, 1.0);
    if scaled {
        let more = vector(rng, 0.5);
        scale = Vector3::new(1.0 + more.x, 1.0 + more.y, 1.0 + more.z);
    }
    InterchangeTransform { translation, rotation, scale }
}

fn track(rng: &mut Rng, frames: usize, scaled: bool) -> Vec<InterchangeTransform> {
    let (still, turns) = (rng.one_in(3), !rng.one_in(3));
    let mut current = transform(rng, scaled);
    let step = transform(rng, false);
    let mut track = Vec::new();
    for _ in 0..frames {
        track.push(current);
        if !still {
            current.translation.x += step.translation.x / 16.0;
            current.translation.y += step.translation.y / 16.0;
            current.translation.z += step.translation.z / 16.0;
        }
        if turns {
            let (q, r) = (current.rotation, step.rotation);
            let [x, y, z, w] = [q.x + r.x / 4.0, q.y + r.y / 4.0, q.z - r.z / 4.0, q.w - r.w / 4.0];
            let length = (x * x + y * y + z * z + w * w).sqrt();
            current.rotation = if length < 0.01 {
                InterchangeTransform::IDENTITY.rotation
            } else {
                Quaternion::new(x / length, y / length, z / length, w / length)
            };
        }
    }
    track
}

pub fn input(seed: u64) -> Input {
    let mut rng = Rng(seed);
    let count = rng.below(7);
    let mut joints = Vec::new();
    for j in 0..count {
        let parent = if rng.one_in(5) || j == 0 { None } else { Some(rng.below(j)) };
        let scaled = rng.one_in(4);
        joints.push(InterchangeJoint { name: format!("Joint {j}"), parent, rest: transform(&mut rng, scaled) });
    }
    if seed % 4 == 1 {
        joints.reverse();
        joints.iter_mut().for_each(|joint| joint.parent = joint.parent.map(|p| count - 1 - p));
    }

    let skeleton = InterchangeSkeleton { name: "Skeleton".to_owned(), joints };
    let clips = (0..1 + rng.below(3)).map(|_| clip(&mut rng, &skeleton)).collect();
    let handedness = if rng.one_in(2) { InterchangeHandedness::FlipX } else { InterchangeHandedness::FlipZ };
    let root_motion_node = !rng.one_in(4);
    let creator = if rng.one_in(3) { "Someone else" } else { "Smithbox" };
    let meshes = (0..rng.below(3)).map(|_| mesh(&mut rng, count)).collect();
    let mut input = Input { skeleton, clips, meshes, handedness, root_motion_node, creator };
    if seed >= 60 {
        make_unusual(&mut rng, &mut input);
    }
    input
}

/// What a clip or a mesh of the game wouldn't have, but the export has a case for.
fn make_unusual(rng: &mut Rng, input: &mut Input) {
    let joints = &input.skeleton.joints;
    for clip in &mut input.clips {
        clip.frame_rate = rng.pick(&[120.0, 100.0, 50.0, 48.0, 30.0004, 30.004, 23.976, 1000.0]);
        if clip.tracks.len() == joints.len() && rng.one_in(2) {
            clip.tracks.push(Some(track(rng, clip.frame_count, false)));
        }
        for (joint, track) in clip.tracks.iter_mut().enumerate() {
            let is_scaled = joints.get(joint).is_some_and(|joint| joint.rest.scale != Vector3::new(1.0, 1.0, 1.0));
            let kind = rng.below(4);
            let scale = 1.0 + rng.pick(&[1.0, 8.0, 16.0]) / 8388608.0;
            for (frame, pose) in track.iter_mut().flatten().enumerate() {
                match kind {
                    0 => {
                        let [x, y, z, w] = rng.pick(&HALF_TURNS);
                        pose.rotation = Quaternion::new(x, y, z, w);
                    }
                    1 => pose.translation.y = if frame % 2 == 0 { 0.0 } else { -0.0 },
                    2 if !is_scaled => pose.scale = Vector3::new(scale, 1.0, 1.0),
                    _ => {}
                }
            }
        }
    }
    for mesh in &mut input.meshes {
        for weight in mesh.weights.iter_mut().flatten() {
            if rng.one_in(16) {
                // C#'s NaN has another sign than Rust's
                *weight = -f32::NAN;
            }
        }
        // A matrix of zeros has no inverse
        for bind in &mut mesh.joint_bind {
            if rng.one_in(3) {
                *bind = Some(Matrix4x4 { rows: [[0.0; 4]; 4] });
            }
        }
    }
}

fn clip(rng: &mut Rng, skeleton: &InterchangeSkeleton) -> InterchangeClip {
    let frames = if rng.one_in(4) { 1 } else { 2 + rng.below(20) };
    let mut clip = InterchangeClip {
        name: rng.pick(&["", "a000_003000", "a000_003000", "Läuft"]).to_owned(),
        frame_rate: rng.pick(&[30.0, 60.0, 24.0, 29.97, 1.0 / f64::from(1.0f32 / 30.0)]),
        frame_count: frames,
        comment: rng.pick(&["", "Smithbox clip=a; fps=30"]).to_owned(),
        ..InterchangeClip::default()
    };
    for joint in skeleton.joints.iter().take(skeleton.joints.len().saturating_sub(rng.below(2))) {
        let scaled = rng.one_in(4) || joint.rest.scale != Vector3::new(1.0, 1.0, 1.0);
        clip.tracks.push(if rng.one_in(4) { None } else { Some(track(rng, frames, scaled)) });
    }
    if rng.one_in(2) {
        clip.root_motion = Some(track(rng, frames, false));
    } else if rng.one_in(3) {
        clip.root_motion = Some(Vec::new());
    }
    for slot in ["Blink", "Jaw", "7"] {
        if rng.one_in(2) {
            let count = if rng.one_in(5) { 0 } else { frames };
            clip.floats.insert(slot.to_owned(), (0..count).map(|_| rng.float(1.0)).collect());
        }
    }
    clip
}

fn mesh(rng: &mut Rng, joints: usize) -> InterchangeMesh {
    let count = 3 + rng.below(20);
    let mut mesh = InterchangeMesh {
        name: format!("mesh {}", rng.below(100)),
        material: rng.pick(&["", "Skin", "Cloth"]).to_owned(),
        uvs: if rng.one_in(3) { None } else { Some(Vec::new()) },
        ..InterchangeMesh::default()
    };
    let (triangles, binds) = (rng.below(30), rng.below(joints + 1));
    for _ in 0..count {
        mesh.positions.push(vector(rng, 2.0));
        mesh.normals.push(vector(rng, 1.0));
        if let Some(uvs) = &mut mesh.uvs {
            uvs.push(Vector2::new(rng.float(1.0), rng.float(1.0)));
        }
        let influences = [(); 4].map(|()| {
            let joint = rng.below(joints + 2) as i32 - 1;
            (joint, if rng.one_in(2) { 0.0 } else { rng.float(1.0) })
        });
        mesh.joints.push(influences.map(|(joint, _)| joint));
        mesh.weights.push(influences.map(|(_, weight)| weight));
    }
    mesh.triangles = (0..triangles).map(|_| [(); 3].map(|()| rng.below(count) as u32)).collect();
    for _ in 0..binds {
        let bind = if rng.one_in(2) {
            None
        } else {
            let scaled = rng.one_in(3);
            Some(transform(rng, scaled).to_matrix())
        };
        mesh.joint_bind.push(bind);
    }
    mesh
}
