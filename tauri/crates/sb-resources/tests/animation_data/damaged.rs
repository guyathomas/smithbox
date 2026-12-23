//! Files with random damage: reading them can fail, but it ends, and what was read can be used.

use crate::packages::{Files, Log};
use crate::{file, game, json, list, path, reader, text, OPTIONS};
use sb_contract::ProjectType;
use sb_havok::{HavokDocument, HavokProfile, ObjectId, Record, Value};
use sb_project::vfs::{FileSystem, VfsPath};
use sb_resources::animation_data::{
    AnimatedModel, AnimationPackage, Clip, ModelKind, ModelPose, ModelRig, PoseLayer, ReadError, RootMotionScale,
    SceneTrack, Sibcam, SkeletonData,
};
use std::sync::Arc;

struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        // SplitMix64
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % end as u64) as usize
    }

    /// A copy with some numbers replaced, or its end missing.
    fn damage(&mut self, data: &[u8]) -> Vec<u8> {
        let mut data = data.to_vec();
        if self.below(8) == 0 {
            data.truncate(self.below(data.len()));
            return data;
        }
        for _ in 0..=self.below(4) {
            let at = self.below(data.len() - 4) & !3;
            let value: i32 = [0, 1, -1, 2, 0x7F, 0xFFFF, i32::MAX, i32::MIN, 0x7FC0_0000, 0x0100_0000][self.below(10)];
            match self.below(3) {
                0 => data[at + self.below(4)] = value as u8,
                1 => data[at..at + 4].copy_from_slice(&value.to_le_bytes()),
                _ => data[at..at + 4].copy_from_slice(&value.to_be_bytes()),
            }
        }
        data
    }
}

fn unpacked(name: &str) -> Vec<u8> {
    sb_containers::unwrap_dcx(&file(name), &OPTIONS).unwrap().0.into_owned()
}

fn play(clip: &Clip, skeleton: &SkeletonData) {
    for frame in [0.0, 0.5, clip.frame_count as f32, -3.0, f32::NAN, f32::INFINITY] {
        for track in clip.bone_tracks().flatten() {
            clip.sample(track, frame);
        }
        for slot in 0..skeleton.float_slots.len() {
            clip.sample_slot(skeleton, slot, frame);
        }
        if let Some(motion) = &clip.root_motion {
            motion.sample(frame, RootMotionScale::ONE);
        }
    }
}

#[test]
fn havok_files() {
    let mut random = Random(1);
    let mut read = 0;
    for expected in list(&json("clips.json")) {
        let data = unpacked(&format!("clips/{}.hkx.dcx", text(&expected["File"])));
        let reader = reader(game(&expected["Game"]));
        let skeleton = reader.skeleton(&data, None).unwrap().unwrap();
        for _ in 0..60 {
            let data = random.damage(&data);
            if let Ok(Some(clip)) = reader.clip(&data, None, &skeleton) {
                play(&clip, &skeleton);
                read += 1;
            }
            for track in reader.scene(&data, None).unwrap_or_default() {
                track.skeleton.order();
                if let Some(clip) = &track.clip {
                    play(clip, &track.skeleton);
                }
            }
            let _ = reader.finest_skeleton(&data);
        }
    }
    assert!(read > 100, "{read}");
}

#[test]
fn models() {
    let scene = reader(ProjectType::DS3).scene(&file("poses.hkx.dcx"), None).unwrap();
    let clip = Arc::new(scene[0].clip.clone().unwrap());
    let layer = PoseLayer {
        clip: Arc::clone(&clip),
        frame: 2.5,
        weight: 0.5,
        additive: true,
        bone_weights: None,
        underlay: false,
    };
    let mut random = Random(2);
    let mut read = 0;
    for expected in list(&json("models.json")) {
        let data = unpacked(&format!("models/{}.dcx", text(&expected["File"])));
        for _ in 0..60 {
            let data = random.damage(&data);
            let rig = ModelRig::read(game(&expected["Game"]), data, text(&expected["Name"]), &OPTIONS);
            if let Ok(Some(rig)) = rig {
                let mut pose = ModelPose::new(Arc::new(rig), &scene[0].skeleton, None);
                pose.apply(Some(&clip), 1.5, std::slice::from_ref(&layer));
                read += 1;
            }
        }
    }
    assert!(read > 100, "{read}");
}

#[test]
fn anibnds() {
    let mut random = Random(3);
    let mut read = 0;
    for (folder, game, name) in [
        ("des", ProjectType::DES, "c2040"),
        ("ds1r", ProjectType::DS1R, "c3290"),
        ("ds3", ProjectType::DS3, "c2050"),
        ("er", ProjectType::ER, "c2000"),
    ] {
        let container = VfsPath::new(&format!("/chr/{name}.chrbnd.dcx")).unwrap();
        let anibnd = VfsPath::new(&format!("/chr/{name}.anibnd.dcx")).unwrap();
        let mut files = Files::of(folder);
        let whole = files.read(&anibnd).unwrap();
        let whole = sb_containers::unwrap_dcx(&whole, &OPTIONS).unwrap().0.into_owned();
        let model = AnimatedModel { kind: ModelKind::Character, name, container: &container, animation_source: None };
        for _ in 0..150 {
            files.add(anibnd.as_str(), random.damage(&whole));
            let ((), _) = Log::of(|| {
                if let Ok(Some(package)) = AnimationPackage::load(&files, game, &OPTIONS, &model) {
                    for clip in (0..package.animations().len()).filter_map(|index| package.clip(index)) {
                        play(&clip, package.skeleton());
                    }
                    read += 1;
                }
            });
        }
    }
    assert!(read > 100, "{read}");
}

#[test]
fn cameras() {
    let mut random = Random(4);
    let mut read = 0;
    for entry in std::fs::read_dir(path("sibcam")).unwrap() {
        let data = std::fs::read(entry.unwrap().path()).unwrap();
        for _ in 0..500 {
            if let Ok(Some(camera)) = Sibcam::read(&random.damage(&data)) {
                for time in [0.0, 0.1, 1e9, -1.0, f32::NAN] {
                    camera.sample(time);
                }
                read += 1;
            }
        }
    }
    assert!(read > 100, "{read}");
}

/// A made-up cutscene: a file with one clip to which skeletons, and clips of their own for them, can be added.
struct Scene {
    document: HavokDocument,
    container: ObjectId,
    skeleton: ObjectId,
    binding: ObjectId,
    animation: ObjectId,
}

impl Scene {
    fn new(name: &str, animation: &str) -> Self {
        let profile = HavokProfile::from_game("DS3").unwrap();
        let mut document = HavokDocument::read(&unpacked(name), profile, None).unwrap();
        let find = |class| document.objects.iter().find(|(_, record)| record.ty().is_a(class)).unwrap().0;
        let (container, animation) = (find("hkaAnimationContainer"), find(animation));
        let (skeleton, binding) = (find("hkaSkeleton"), find("hkaAnimationBinding"));
        let name = document.objects.get(skeleton).unwrap().get("name").unwrap().clone();
        document.objects.get_mut(binding).unwrap().set("originalSkeletonName", name).unwrap();
        Self { document, container, skeleton, binding, animation }
    }

    fn object(&mut self, id: ObjectId) -> &mut Record {
        self.document.objects.get_mut(id).unwrap()
    }

    /// Adds a copy of an object to a list of the file's container.
    fn copy(&mut self, id: ObjectId, list: &str) -> ObjectId {
        let copy = self.object(id).clone();
        let copy = self.document.objects.add(copy);
        self.object(self.container).list_mut(list).unwrap().push(Value::Pointer(Some(copy)));
        copy
    }

    fn read(&self) -> Result<Vec<SceneTrack>, ReadError> {
        reader(ProjectType::DS3).scene(&self.document.write().unwrap(), None)
    }
}

const TOO_LARGE: &str = "The file's clips are larger than any cutscene needs.";

/// A small file can bind a large clip to thousands of skeletons, each of which would get one of its own.
#[test]
fn scenes_that_repeat_a_clip() {
    let mut scene = Scene::new("clips/ds3_interleaved.hkx.dcx", "hkaInterleavedUncompressedAnimation");
    let transforms = scene.object(scene.animation).list_mut::<Record>("transforms").unwrap();
    // Makes a clip of 0.8 MB
    transforms.extend(vec![transforms[0].clone(); 20_000]);
    let mut add = |count| {
        for _ in 0..count {
            scene.copy(scene.skeleton, "skeletons");
        }
        scene.read()
    };
    let few = add(3).unwrap();
    assert_eq!(few.len(), 4);
    assert!(few.iter().all(|track| track.clip.is_some()));
    assert_eq!(add(1400).unwrap_err().to_string(), TOO_LARGE);
}

/// What doesn't move is once in a quantized clip, so that a few bytes can hold a clip of 200 MB.
#[test]
fn scenes_of_large_clips() {
    let mut scene = Scene::new("clips/ds3_quantized.hkx.dcx", "hkaQuantizedAnimation");
    let (tracks, frames) = (85_u8, u16::MAX);
    let mut header = vec![0; 0x28];
    header[2] = tracks;
    header[6..8].copy_from_slice(&frames.to_le_bytes());
    let animation = scene.object(scene.animation);
    animation.set("numberOfTransformTracks", Value::Int(tracks.into())).unwrap();
    *animation.list_mut("data").unwrap() = header;

    for i in 0..4 {
        let name = Value::String(Some(format!("Actor {i}").into()));
        let skeleton = scene.copy(scene.skeleton, "skeletons");
        scene.object(skeleton).set("name", name.clone()).unwrap();
        let animation = scene.copy(scene.animation, "animations");
        let binding = scene.copy(scene.binding, "bindings");
        scene.object(binding).set("originalSkeletonName", name).unwrap();
        scene.object(binding).set("animation", Value::Pointer(Some(animation))).unwrap();
    }
    assert_eq!(scene.read().unwrap_err().to_string(), TOO_LARGE);
}
