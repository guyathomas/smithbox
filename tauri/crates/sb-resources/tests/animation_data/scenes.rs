//! Havok files that differ from the fixtures in one thing, made by changing the objects of those.

use crate::{file, reader, unpacked, OPTIONS};
use sb_contract::ProjectType;
use sb_havok::{HavokDocument, HavokProfile, ObjectId, Record, Value};
use sb_resources::animation_data::{Clip, GameBinder, ReadError, SceneTrack, COMPENDIUM_ID};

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

/// No clip of so many tracks can be decoded, so that it isn't too large but none at all, as in the C#.
#[test]
fn quantized_clip_of_too_many_tracks() {
    let mut scene = Scene::new("clips/ds3_quantized.hkx.dcx", "hkaQuantizedAnimation");
    scene.object(scene.animation).set("numberOfTransformTracks", Value::Int(i32::MAX.into())).unwrap();
    assert_eq!(scene.read().unwrap()[0].clip, None);
}

/// What a file names twice or not at all.
#[test]
fn names_of_a_scene() {
    let mut scene = Scene::new("clips/ds3_interleaved.hkx.dcx", "hkaInterleavedUncompressedAnimation");
    let duration = scene.read().unwrap()[0].clip.as_ref().unwrap().duration;

    // Of two clips for a skeleton the first one counts
    let animation = scene.copy(scene.animation, "animations");
    scene.object(animation).set("duration", Value::Float(9.0)).unwrap();
    let binding = scene.copy(scene.binding, "bindings");
    scene.object(binding).set("animation", Value::Pointer(Some(animation))).unwrap();
    assert_eq!(scene.read().unwrap()[0].clip.as_ref().unwrap().duration, duration);

    // The second one is for a skeleton without a name if it has none itself
    let nameless = scene.copy(scene.skeleton, "skeletons");
    scene.object(nameless).set("name", Value::String(None)).unwrap();
    scene.object(binding).set("originalSkeletonName", Value::String(None)).unwrap();
    let bones = scene.object(nameless).list_mut::<Record>("bones").unwrap();
    bones[1].set("name", Value::String(None)).unwrap();
    let tracks = scene.read().unwrap();
    assert_eq!(tracks[1].clip.as_ref().unwrap().duration, 9.0);
    assert_eq!((&*tracks[1].skeleton.name, &*tracks[1].skeleton.bones[1].name), ("", ""));
}

/// The bones and the float slots of a spline clip have blocks of their own. The C# can't sample a bone without any.
#[test]
fn spline_clips_with_fewer_blocks() {
    let read = |blocks: Option<i64>| {
        let mut scene = Scene::new("clips/ds3_scene.hkx.dcx", "hkaSplineCompressedAnimation");
        if let Some(blocks) = blocks {
            scene.object(scene.animation).set("numBlocks", Value::Int(blocks)).unwrap();
        }
        let track = scene.read().unwrap().swap_remove(0);
        (track.skeleton, track.clip.unwrap())
    };
    let (skeleton, whole) = read(None);
    assert!(whole.bone_tracks().flatten().count() > 0 && whole.float_slot_tracks().flatten().count() > 0);
    for blocks in [0, 1] {
        let (_, clip) = read(Some(blocks));
        for frame in 0..whole.frame_count {
            let slot = |clip: &Clip| clip.sample_slot(&skeleton, 0, frame as f32);
            assert_eq!(slot(&clip), slot(&whole), "Frame {frame} with {blocks} blocks");
        }
        assert_eq!(clip.bone_tracks().flatten().count() > 0, blocks > 0);
    }
}

/// Tagfiles of no known version, in a game that has no tagfiles. Compendiums never give theirs.
#[test]
fn tagfiles_of_no_known_format() {
    let reader = reader(ProjectType::DS3);
    let mut clip = unpacked("clips/ds1r_spline.hkx.dcx");
    let version = clip.windows(8).position(|bytes| bytes == b"20150100").unwrap();
    clip[version..][..4].copy_from_slice(b"2099");
    let error = reader.skeleton(&clip, None).unwrap_err();
    assert!(matches!(&error, ReadError::UnsupportedVersion(message) if message == "Hk2014 has no tagfile format."));

    let anibnd = GameBinder::open(ProjectType::ER, file("anibnds/er/chr/c2000.anibnd.dcx"), &OPTIONS).unwrap();
    let compendium = anibnd.read_file(anibnd.file(COMPENDIUM_ID).unwrap()).unwrap();
    let error = reader.compendium(&compendium).unwrap_err();
    assert!(matches!(error, ReadError::UnsupportedVersion(_)), "{error}");
}
