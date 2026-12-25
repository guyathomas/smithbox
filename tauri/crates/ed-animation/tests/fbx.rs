//! `tests/fixtures/fbx` is made by `parity-app/Generators/HavokAnimFbx.cs`: made-up clips and models as C# writes them to FBX files, and
//! what it makes of them when it reads them again.

use std::collections::HashMap;
use std::path::PathBuf;

use ed_animation::fbx::interchange::{clip, imported, own_skeleton, retargeted, skeleton, ImportReport};
use ed_animation::fbx::mesh::{meshes, MeshReport};
use sb_anim::QsTransform;
use sb_assets::flver::flver2::Flver2;
use sb_clip::editable::*;
use sb_fbx::interchange::{InterchangeHandedness, InterchangeTransform};
use sb_fbx::{export, FbxDocument, FbxExportSettings, FbxImportSettings, FbxImportedTake, FbxScene, ROOT_MOTION_NODE};
use sb_io::{Quaternion, SoulsFile, Vector3, Vector4};
use sb_resources::animation_data::{BlendMode, Bone, FloatSlot, SkeletonData};

fn fixture(name: &str) -> Vec<u8> {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests/fixtures/fbx", name].iter().collect();
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

struct World {
    numbers: Vec<f32>,
    at: usize,
    line: String,
    skeletons: Vec<SkeletonData>,
    /// Each with its skeleton.
    clips: Vec<(EditableClip, usize)>,
}

impl World {
    fn next<const N: usize>(&mut self) -> [f32; N] {
        self.at += N;
        self.numbers[self.at - N..self.at].try_into().unwrap()
    }

    fn vector(&mut self) -> Vector3 {
        let [x, y, z] = self.next();
        Vector3::new(x, y, z)
    }

    fn vector4(&mut self) -> Vector4 {
        let [x, y, z, w] = self.next();
        Vector4::new(x, y, z, w)
    }

    fn transform(&mut self) -> QsTransform {
        QsTransform { translation: self.vector(), rotation: self.vector4().into(), scale: self.vector() }
    }

    /// The C runtimes of Windows and Linux round sines differently, and the fixtures are from Linux.
    fn check(&mut self, own: impl IntoIterator<Item = f32>) {
        for own in own {
            let [expected] = self.next();
            let tolerance = if cfg!(target_os = "linux") { 0.0 } else { 1e-3 * expected.abs().max(1.0) };
            let is_same = own == expected || (own.is_nan() && expected.is_nan()) || (own - expected).abs() <= tolerance;
            assert!(is_same, "{own} is not {expected}, number {}: {}", self.at, self.line);
        }
    }

    fn check_pose(&mut self, translation: Vector3, rotation: Quaternion, scale: Vector3) {
        let (t, r, s) = (translation, Vector4::from(rotation), scale);
        self.check([t.x, t.y, t.z, r.x, r.y, r.z, r.w, s.x, s.y, s.z]);
    }

    fn check_transform(&mut self, own: &InterchangeTransform) {
        self.check_pose(own.translation, own.rotation, own.scale);
    }

    fn check_clip(&mut self, clip: &EditableClip) -> String {
        let frames = 0..clip.frame_count();
        for own in frames.clone().flat_map(|frame| clip.frames.pose(frame)) {
            self.check_pose(own.translation, own.rotation, own.scale);
        }
        frames.for_each(|frame| self.check(clip.frames.floats(frame).iter().copied()));
        for own in clip.frames.root_motion().into_iter().flatten() {
            self.check([own.x, own.y, own.z, own.w]);
        }
        self.check([clip.frame_duration]);
        [clip.up, clip.forward].into_iter().for_each(|own| self.check([own.x, own.y, own.z, own.w]));
        let join = |numbers: &[i16]| numbers.iter().map(i16::to_string).collect::<Vec<_>>().join(",");
        format!(
            "{}/{}/{}/{}/{:?}/{}/{}",
            clip.frame_count(),
            clip.track_count(),
            clip.frames.float_track_count(),
            if clip.frames.root_motion().is_some() { "moves" } else { "still" },
            clip.blend_mode,
            join(&clip.track_to_bone),
            join(&clip.float_track_to_slot)
        )
    }

    fn check_skeleton(&mut self, own: &SkeletonData) -> String {
        for bone in &own.bones {
            let pose = &bone.reference_pose;
            self.check_pose(pose.translation, pose.rotation, pose.scale);
        }
        self.check(own.float_slots.iter().map(|slot| slot.reference));
        let slots = own.float_slots.iter().map(|slot| &*slot.name).collect::<Vec<_>>().join(",");
        let bones = own.bones.iter().map(|bone| format!("{}/{}", bone.name, bone.parent.map_or(-1, |at| at as i32)));
        format!("{slots}\t{}", bones.collect::<Vec<_>>().join("\t"))
    }

    fn read_skeleton(&mut self, text: &str) -> SkeletonData {
        let mut parts = text.split('\t');
        let slots: Vec<_> = parts.next().unwrap().split(',').collect();
        let bones = parts.map(|bone| {
            let (name, parent) = bone.split_once('/').unwrap();
            Bone { name: name.into(), parent: parent.parse().ok(), reference_pose: self.transform() }
        });
        let bones = bones.collect();
        let references = self.next::<2>();
        let slot = |(name, reference): (&&str, f32)| FloatSlot { name: (*name).into(), reference };
        SkeletonData { name: "body".into(), bones, float_slots: slots.iter().zip(references).map(slot).collect() }
    }

    fn read_clip(&mut self, text: &str) -> EditableClip {
        let parts: Vec<_> = text.split('/').collect();
        let [count, tracks, float_tracks] = [0, 1, 2].map(|part| parts[part].parse::<usize>().unwrap());
        let maps =
            [5, 6].map(|part| parts[part].split(',').filter_map(|index| index.parse().ok()).collect::<Vec<i16>>());
        let transforms = (0..count * tracks).map(|_| self.transform()).collect();
        let floats = (0..count * float_tracks).map(|_| self.next::<1>()[0]).collect();
        let root_motion = (parts[3] == "moves").then(|| (0..count).map(|_| self.vector4()).collect());
        let mut data =
            ClipData::new(ClipFrames::new(count, [tracks, float_tracks], transforms, floats, root_motion).unwrap());
        [data.frame_duration] = self.next();
        (data.up, data.forward) = (self.vector4(), self.vector4());
        data.blend_mode = match parts[4] {
            "Normal" => BlendMode::Normal,
            "AdditiveChildSpace" => BlendMode::AdditiveChildSpace,
            _ => BlendMode::AdditiveParentSpace,
        };
        let [bones, slots] = maps;
        (data.track_to_bone, data.float_track_to_slot) = (bones.into(), slots.into());
        data.into()
    }

    /// A clip written to a file and read from it again.
    fn take(
        &self,
        source: usize,
        handedness: InterchangeHandedness,
        node: [&str; 2],
        duration: f32,
    ) -> FbxImportedTake {
        let (own, of) = &self.clips[source];
        let of = &self.skeletons[*of];
        let own = clip(own, of, &format!("clip{source}"), &mut Vec::new());
        let [writes, reads] = node;
        let settings =
            FbxExportSettings { handedness, root_motion_node: writes == "node", ..FbxExportSettings::default() };
        let data = export(&skeleton(of), &[own], &settings).unwrap().0.to_bytes().unwrap();
        let scene = FbxScene::read(&FbxDocument::from_bytes(&data).unwrap()).unwrap();
        let settings = FbxImportSettings {
            handedness,
            take: None,
            frame_rate: 1.0 / f64::from(duration),
            root_motion_node: Some(reads.into()),
        };
        FbxImportedTake::sample(&scene, &settings).unwrap()
    }

    fn import(&mut self, arguments: &[&str]) -> String {
        let [source, template] = [1, 2].map(|at| arguments[at].parse::<usize>().unwrap());
        let handedness = handedness(arguments[3]);
        let root_motion = match arguments[5] {
            "FromNode" => ImportRootMotion::FromNode,
            "FromBone" => ImportRootMotion::FromBone,
            "Keep" => ImportRootMotion::Keep,
            _ => ImportRootMotion::None,
        };
        let is_retarget = arguments[0] == "retarget";
        let how = ClipImportSource {
            path: "a.fbx".into(),
            take: String::new(),
            handedness,
            root_motion,
            missing_bones: match arguments[6] {
                "KeepClip" => ImportMissingBones::KeepClip,
                _ => ImportMissingBones::RestPose,
            },
            retarget: is_retarget,
            root_node: None,
            root_bone: Some(arguments[7].to_owned()).filter(|bone| bone != "-"),
        };
        let node = if root_motion == ImportRootMotion::FromBone { "" } else { ROOT_MOTION_NODE };
        let (template, target) = self.clips[template].clone();
        let take = self.take(source, handedness, [arguments[4], node], template.frame_duration);
        let target = &self.skeletons[target];
        let mut report = ImportReport::default();
        let made = if is_retarget {
            let (own, own_clip) = own_skeleton(&take).unwrap().unwrap();
            let map = auto_map(&own, target, &HashMap::new());
            let settings = RetargetSettings {
                scale: auto_scale(&own, target, &map),
                master_offset: Vector3::new(0.0, 0.25, 0.0),
                level_first_frame: arguments[6] == "True",
                ..RetargetSettings::default()
            };
            retargeted(&template, target, &own, &own_clip, &map, &settings, &how, &mut report)
        } else {
            imported(&template, target, &take, &how, &mut report)
        };
        let Ok(made) = made else { return "fails".into() };
        let r = &report;
        let made = self.check_clip(&made);
        format!(
            "{} {} {} {} {} {} {} [{}]\t{}\t{}\t{made}",
            r.tracks,
            r.matched,
            r.still,
            r.unused_joints,
            r.frames,
            flag(r.has_root_motion),
            r.floats,
            r.root_bone.as_deref().unwrap_or_default(),
            r.unmatched.join(","),
            r.notes.join("; ")
        )
    }

    fn mesh(&mut self, version: &str) -> String {
        let model = Flver2::from_bytes(&fixture(&format!("model_{version}.flver"))).unwrap();
        let mut report = MeshReport::default();
        let made = meshes(&model, "c0000", &self.skeletons[0], &mut report).unwrap();
        let mut texts = vec![report.strange_nodes.join(",")];
        for mesh in &made {
            for (at, position) in mesh.positions.iter().enumerate() {
                let normal = mesh.normals[at];
                self.check([position.x, position.y, position.z, normal.x, normal.y, normal.z]);
                self.check(mesh.weights[at]);
                if let Some(uvs) = &mesh.uvs {
                    self.check([uvs[at].x, uvs[at].y]);
                }
            }
            for b in mesh.joint_bind.iter().flatten() {
                self.check([b.m11, b.m12, b.m13, b.m14, b.m21, b.m22, b.m23, b.m24]);
                self.check([b.m31, b.m32, b.m33, b.m34, b.m41, b.m42, b.m43, b.m44]);
            }
            let join = |numbers: Vec<i64>| numbers.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            let triangles = join(mesh.triangles.iter().flatten().map(|&at| i64::from(at)).collect());
            let joints = join(mesh.joints.iter().flatten().map(|&at| i64::from(at)).collect());
            let bound = join(mesh.joint_bind.iter().map(|bind| i64::from(bind.is_some())).collect());
            let (count, has_uvs) = (mesh.positions.len(), flag(mesh.uvs.is_some()));
            texts.push(format!("{}/{}/{count}/{has_uvs}/{triangles}/{joints}/{bound}", mesh.name, mesh.material));
        }
        self.check([report.worst_gap]);
        texts.join("\t")
    }

    fn export(&mut self, index: usize) -> String {
        let (own, of) = self.clips[index].clone();
        let mut notes = Vec::new();
        let made = clip(&own, &self.skeletons[of], &format!("clip{index}"), &mut notes);
        for track in made.tracks.iter().flatten().chain(&made.root_motion) {
            track.iter().for_each(|own| self.check_transform(own));
        }
        made.floats.values().for_each(|values| self.check(values.iter().copied()));
        self.check([made.frame_rate as f32]);
        let tracks = made.tracks.iter().map(|track| if track.is_some() { "x" } else { "-" }).collect::<Vec<_>>();
        let floats = made.floats.keys().cloned().collect::<Vec<_>>();
        let moves = flag(made.root_motion.is_some());
        let (tracks, floats, notes) = (tracks.join(","), floats.join(","), notes.join("; "));
        format!("{}\t{}\t{tracks}\t{moves}\t{floats}\t{}\t{notes}", made.name, made.frame_count, made.comment)
    }
}

fn flag(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

fn handedness(text: &str) -> InterchangeHandedness {
    match text {
        "FlipX" => InterchangeHandedness::FlipX,
        _ => InterchangeHandedness::FlipZ,
    }
}

#[test]
fn clips_and_models_become_what_they_become_in_c_sharp() {
    let numbers = fixture("numbers.bin").as_chunks().0.iter().map(|&bytes| f32::from_le_bytes(bytes)).collect();
    let mut world = World { numbers, at: 0, line: String::new(), skeletons: Vec::new(), clips: Vec::new() };
    for line in String::from_utf8(fixture("steps.txt")).unwrap().lines() {
        world.line = line.chars().take(300).collect();
        let (head, expected) = line.split_once('\t').unwrap();
        let arguments: Vec<_> = head.split(' ').collect();
        let index = || arguments[1].parse::<usize>().unwrap();
        let own = match arguments[0] {
            "skeleton" => {
                let skeleton = world.read_skeleton(expected);
                world.skeletons.push(skeleton);
                continue;
            }
            "clip" => {
                let clip = world.read_clip(expected);
                world.clips.push((clip, index()));
                continue;
            }
            "joints" => {
                let made = skeleton(&world.skeletons[index()]);
                let joints = made.joints.iter().map(|joint| {
                    world.check_transform(&joint.rest);
                    format!("{}/{}", joint.name, joint.parent.map_or(-1, |parent| parent as i32))
                });
                let joints = joints.collect::<Vec<_>>();
                format!("{}\t{}", made.name, joints.join("\t"))
            }
            "export" => world.export(index()),
            "own" => {
                let take = world.take(index(), handedness(arguments[2]), ["node", ROOT_MOTION_NODE], 1.0 / 30.0);
                let (skeleton, clip) = own_skeleton(&take).unwrap().unwrap();
                format!("{}\t{}", world.check_skeleton(&skeleton), world.check_clip(&clip))
            }
            "mesh" => world.mesh(arguments[1]),
            _ => world.import(&arguments),
        };
        assert_eq!(own, expected, "{line}");
    }
    assert_eq!(world.at, world.numbers.len());
}
