//! `tests/fixtures/editable` is made by `parity-app/Generators/HavokAnimClip.cs`: random edits of made-up clips, each with what C# makes of
//! it, and the clips of the files that `sb-resources` is tested with.

use std::collections::HashMap;
use std::fmt::Write;
use std::path::PathBuf;

use sb_anim::{ClipFormat, QsTransform};
use sb_clip::editable::*;
use sb_containers::ReadOptions;
use sb_contract::ProjectType;
use sb_io::{Quaternion, Result, Vector3, Vector4};
use sb_params::format_f32;
use sb_resources::animation_data::{AnimationReader, BlendMode, Bone, FloatSlot, SkeletonData};

fn fixture(name: &str) -> Vec<u8> {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests/fixtures/editable", name].iter().collect();
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The numbers of C#, in the order of the lines.
struct Numbers {
    all: Vec<f32>,
    at: usize,
    /// What to say when they differ.
    line: String,
}

impl Numbers {
    fn new(name: &str) -> Self {
        let all = fixture(name).as_chunks().0.iter().map(|&bytes| f32::from_le_bytes(bytes)).collect();
        Self { all, at: 0, line: String::new() }
    }

    fn next<const N: usize>(&mut self) -> [f32; N] {
        self.at += N;
        self.all[self.at - N..self.at].try_into().unwrap()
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

    /// The C runtimes of Windows and Linux round sines differently, in Rust as in C#, and the fixtures are from Linux.
    /// Edits build on others, so there the differences add up.
    fn check(&mut self, own: &[f32]) {
        for &own in own {
            let [expected] = self.next();
            let tolerance = if cfg!(target_os = "linux") { 0.0 } else { 5e-3 * expected.abs().max(1.0) };
            let is_same = own == expected || (own.is_nan() && expected.is_nan()) || (own - expected).abs() <= tolerance;
            assert!(is_same, "{own} is not {expected}, number {}: {}", self.at, self.line);
        }
    }

    fn check_vector(&mut self, own: Vector3) {
        self.check(&[own.x, own.y, own.z]);
    }

    fn check_vector4(&mut self, own: Vector4) {
        self.check(&[own.x, own.y, own.z, own.w]);
    }

    fn check_transform(&mut self, own: &QsTransform) {
        self.check_vector(own.translation);
        self.check_vector4(own.rotation.into());
        self.check_vector(own.scale);
    }

    fn check_offset(&mut self, own: &BoneOffset) {
        self.check_vector4(own.rotation.into());
        self.check_vector(own.translation);
    }

    /// Compares the numbers of a clip and gives the text for the rest of it.
    fn check_clip(&mut self, clip: &EditableClip) -> String {
        let frames = 0..clip.frame_count();
        frames.clone().flat_map(|frame| clip.frames.pose(frame)).for_each(|own| self.check_transform(own));
        frames.for_each(|frame| self.check(clip.frames.floats(frame)));
        clip.frames.root_motion().into_iter().flatten().for_each(|own| self.check_vector4(*own));
        self.check(&[clip.frame_duration]);
        self.check_vector4(clip.up);
        self.check_vector4(clip.forward);

        let join = |numbers: &[i16]| numbers.iter().map(i16::to_string).collect::<Vec<_>>().join(",");
        let moves = if clip.frames.root_motion().is_some() { "moves" } else { "still" };
        let shape = [clip.frame_count(), clip.track_count(), clip.frames.float_track_count()];
        let mut text = shape.map(|count| count.to_string()).join("/");
        let (bones, slots) = (join(&clip.track_to_bone), join(&clip.float_track_to_slot));
        let active = clip.active_layer;
        write!(text, "/{moves}/{:?}/{:?}/{active}/{bones}/{slots}/", clip.blend_mode, clip.ease).unwrap();
        let layers = clip.layers.iter().map(|layer| {
            self.check(&[layer.weight]);
            let keys = layer.keys.iter().map(|(track, keys)| {
                let keys = keys.iter().map(|key| {
                    self.check_offset(&key.offset);
                    let ease = key.ease.map_or(String::new(), |ease| format!("{ease:?}")[..1].to_owned());
                    format!("{}{ease}", key.frame)
                });
                format!("{}:{}", index(*track), keys.collect::<Vec<_>>().join(","))
            });
            let keys = keys.collect::<Vec<_>>().join(";");
            let mask = layer.mask.as_ref().map(|mask| mask.iter().map(|track| index(*track).to_string()));
            let mask = mask.map_or("all".into(), |mask| mask.collect::<Vec<_>>().join(","));
            let (mute, solo) = (if layer.mute { "!" } else { "" }, if layer.solo { "+" } else { "" });
            format!("{}{mute}{solo}[{mask}]{keys}", layer.name)
        });
        text + &layers.collect::<Vec<_>>().join("|")
    }
}

/// -1 is the root motion in C#.
fn index(track: KeyTrack) -> i64 {
    match track {
        KeyTrack::Root => -1,
        KeyTrack::Bone(track) => track as i64,
    }
}

/// The arguments of an edit. `-` stands for none.
struct Arguments<'a>(std::str::Split<'a, char>);

impl<'a> Arguments<'a> {
    fn text(&mut self) -> Option<&'a str> {
        self.0.next().filter(|text| *text != "-")
    }

    fn get<T: std::str::FromStr>(&mut self) -> T {
        let text = self.text().unwrap();
        text.parse().unwrap_or_else(|_| panic!("{text}"))
    }

    fn flag(&mut self) -> bool {
        self.text() == Some("1")
    }

    fn list<T: std::str::FromStr>(&mut self) -> Option<Vec<T>> {
        Some(self.text()?.split(',').map(|text| text.parse().unwrap_or_else(|_| panic!("{text}"))).collect())
    }

    fn vector(&mut self) -> Option<Vector3> {
        let [x, y, z] = self.list()?.try_into().unwrap();
        Some(Vector3::new(x, y, z))
    }

    fn rotation(&mut self) -> Option<Quaternion> {
        let [x, y, z, w] = self.list()?.try_into().unwrap();
        Some(Vector4::new(x, y, z, w).into())
    }

    fn ease(&mut self) -> Option<KeyEase> {
        self.text().map(ease)
    }

    fn track(&mut self) -> Option<KeyTrack> {
        self.text().map(|text| text.parse().map_or(KeyTrack::Root, KeyTrack::Bone))
    }

    fn span(&mut self) -> Span {
        Span { first: self.get(), last: self.get(), blend: self.get() }
    }
}

fn ease(text: &str) -> KeyEase {
    match text {
        "Linear" => KeyEase::Linear,
        "Smooth" => KeyEase::Smooth,
        _ => KeyEase::Hold,
    }
}

struct World {
    numbers: Numbers,
    skeletons: Vec<SkeletonData>,
    /// Each with its skeleton.
    clips: Vec<(EditableClip, usize)>,
}

fn skeleton(line: &str, numbers: &mut Numbers) -> SkeletonData {
    let mut bones: Vec<_> = line
        .split('\t')
        .skip(1)
        .map(|bone| {
            let (name, parent) = bone.split_once('/').unwrap();
            Bone { name: name.into(), parent: parent.parse().ok(), reference_pose: QsTransform::IDENTITY }
        })
        .collect();
    bones.iter_mut().for_each(|bone| bone.reference_pose = numbers.transform());
    let slots = numbers.next::<2>().map(|reference| FloatSlot { name: "slot".into(), reference });
    SkeletonData { name: "body".into(), bones, float_slots: slots.into() }
}

/// One without keys.
fn clip(text: &str, numbers: &mut Numbers) -> EditableClip {
    let parts: Vec<_> = text.split('/').collect();
    let [count, tracks, float_tracks] = [0, 1, 2].map(|part| parts[part].parse::<usize>().unwrap());
    let maps = [7, 8].map(|part| parts[part].split(',').filter_map(|index| index.parse().ok()).collect::<Vec<i16>>());
    let transforms = (0..count * tracks).map(|_| numbers.transform()).collect();
    let floats = (0..count * float_tracks).map(|_| numbers.next::<1>()[0]).collect();
    let root_motion = (parts[3] == "moves").then(|| (0..count).map(|_| numbers.vector4()).collect());
    let frames = ClipFrames::new(count, [tracks, float_tracks], transforms, floats, root_motion).unwrap();
    let mut data = ClipData::new(frames);
    [data.frame_duration] = numbers.next();
    data.up = numbers.vector4();
    data.forward = numbers.vector4();
    assert_eq!(numbers.next(), [1.0], "the weight of the only layer");
    if parts[4] == "AdditiveParentSpace" {
        data.blend_mode = BlendMode::AdditiveParentSpace;
    }
    let [bones, slots] = maps;
    data.track_to_bone = bones.into();
    data.float_track_to_slot = slots.into();
    data.into()
}

impl World {
    fn edit(&mut self, name: &str, source: usize, mut args: Arguments, expected: &str) {
        let (clip, own_skeleton) = self.clips[source].clone();
        let mut new_skeleton = own_skeleton;
        let skeleton = &self.skeletons[own_skeleton];
        let mut more = String::new();
        let mut extra = Vec::new();
        let mut retimed = |result: Result<Retimed>| {
            result.map(|result| {
                more = format!("{} {} {}", result.events.to_command(), result.merged_keys, result.dropped_keys);
                result.clip
            })
        };
        let result = match name {
            "with_key" => {
                let (track, frame) = (args.track().unwrap(), args.get());
                let offset = BoneOffset { rotation: args.rotation().unwrap(), translation: args.vector().unwrap() };
                Ok(clip.with_key(track, OffsetKey { frame, offset, ease: args.ease() }))
            }
            "without_key" => Ok(clip.without_key(args.track().unwrap(), args.get())),
            "with_key_ease" => {
                let (track, frame) = (args.track().unwrap(), args.get());
                Ok(clip.with_key_ease([(track, frame), (track, 99)], args.ease()))
            }
            "without_keys" => Ok(clip.without_keys(args.track())),
            "with_ease" => Ok(clip.with_ease(args.ease().unwrap())),
            "with_new_layer" => Ok(clip.with_new_layer("New")),
            "with_duplicated_layer" => Ok(clip.with_duplicated_layer(args.get(), "Copy")),
            "without_layer" => Ok(clip.without_layer(args.get())),
            "with_layer_moved" => Ok(clip.with_layer_moved(args.get(), args.get())),
            "with_layer" => Ok(clip.with_layer(args.get(), |layer| {
                (layer.weight, layer.mute, layer.solo) = (args.get(), args.flag(), args.flag());
                let track = |track: i64| usize::try_from(track).map_or(KeyTrack::Root, KeyTrack::Bone);
                layer.mask = args.list().map(|mask| mask.into_iter().map(track).collect());
            })),
            "with_active_layer" => Ok(clip.with_active_layer(args.get())),
            "baked" => Ok(clip.baked().clone()),
            "baked_root" => Ok(clip.baked_root()),
            "keyed_root" => {
                let (frame, position) = (args.get(), args.vector());
                Ok(clip.keyed_root(frame, position, args.text().map(|turn| turn.parse().unwrap())))
            }
            "keyed_to_model_pose" => {
                let (bone, track, frame) = (args.get(), args.get(), args.get());
                Ok(clip.keyed_to_model_pose(skeleton, bone, track, frame, args.vector(), args.rotation()))
            }
            "trimmed" => clip.trimmed(args.get(), args.get()),
            "at_speed" => clip.at_speed(args.get()),
            "retimed" => clip.retimed(args.get()),
            "reversed" => Ok(clip.reversed()),
            "with_range_retimed" => retimed(clip.with_range_retimed(args.get(), args.get(), args.get())),
            "with_frame_held" => retimed(clip.with_frame_held(args.get(), args.get())),
            "without_frames" => retimed(clip.without_frames(args.get(), args.get())),
            "with_scaled_root_motion" => clip.with_scaled_root_motion(args.get(), args.get(), args.get()),
            "with_root_motion_of_bone" => clip.with_root_motion_of_bone(skeleton, args.get(), args.flag(), args.flag()),
            "with_root_path" => clip.with_root_path(&RootPath {
                forward: args.get(),
                sideways: args.get(),
                upward: args.get(),
                turn: args.get(),
                ease: args.ease().unwrap(),
            }),
            "smoothed" => {
                let tracks = args.list();
                let result = clip.smoothed(tracks.as_deref(), args.get(), args.get(), args.get(), args.flag());
                extra = vec![result.largest_turn, result.largest_move];
                Ok(result.clip)
            }
            "spliced" => clip.spliced(&self.clips[args.get::<usize>()].0, args.get()),
            "mirrored" => clip.mirrored(skeleton),
            "with_mirrored_keys" => match clip.with_mirrored_keys(skeleton, args.get(), args.get()) {
                Some(clip) => Ok(clip),
                None => return assert_eq!(expected, "nothing", "{}", self.numbers.line),
            },
            "keyed_reach" => {
                let limb = IkChain::new(&clip, skeleton, args.get()).unwrap();
                Ok(clip.keyed_reach(skeleton, &limb, args.get(), args.vector().unwrap(), args.flag()))
            }
            "planted_at_all" => {
                let limb = IkChain::new(&clip, skeleton, args.get()).unwrap();
                let ranges = args.list().unwrap();
                Ok(clip.planted_at_all(skeleton, &limb, ranges.as_chunks().0, args.get(), args.flag()))
            }
            "child_of" => {
                let (bones, reference) = ([args.get(), args.get()], args.get());
                let result = child_of(&clip, skeleton, bones, reference, args.span(), args.flag(), "Tied");
                more = format!("{} {}", result.layer, result.frames);
                Ok(result.clip)
            }
            "aim" => {
                let (bone, target) = (args.get(), args.text().unwrap().parse().ok());
                let offset = args.vector().unwrap();
                let result = aim(&clip, skeleton, bone, target, offset, args.span(), "Aims");
                more = format!("{} {}", result.layer, result.frames);
                Ok(result.clip)
            }
            "retarget" => {
                new_skeleton = 1 - own_skeleton;
                let target = &self.skeletons[new_skeleton];
                let template = &self.clips[args.get::<usize>()].0;
                let settings = RetargetSettings {
                    scale: args.get(),
                    root_motion: args.flag(),
                    master_offset: args.vector().unwrap(),
                    level_first_frame: args.flag(),
                };
                let map = auto_map(skeleton, target, &HashMap::new());
                retarget(&clip, skeleton, target, &map, template, &settings)
            }
            _ => panic!("{name}"),
        };
        let Ok(result) = result else { return assert_eq!(expected, "fails", "{}", self.numbers.line) };
        assert_ne!(expected, "fails", "{}", self.numbers.line);
        let (expected, expected_more) = expected.split_once('\t').unwrap_or((expected, ""));
        assert_eq!(self.numbers.check_clip(&result), expected, "{}", self.numbers.line);
        self.numbers.check(&extra);
        assert_eq!(more, expected_more, "{}", self.numbers.line);
        self.clips.push((result, new_skeleton));
    }

    /// What changes nothing.
    fn ask(&mut self, source: usize, mut args: Arguments, expected: &str) {
        let (clip, skeleton) = &self.clips[source];
        let (skeleton, numbers) = (&self.skeletons[*skeleton], &mut self.numbers);
        let time: f32 = args.get();
        let (frame, track, bone) = (args.get(), args.track().unwrap(), args.get());
        let (height, speed) = (args.get(), args.get());

        numbers.check_transform(&clip.frames.sample(index(track).max(0) as usize, time));
        if clip.frames.float_track_count() > 0 {
            numbers.check(&[clip.frames.sample_float(0, time)]);
        }
        for (layer, own) in clip.layers.iter().enumerate() {
            numbers.check(&[clip.layer_weight(layer, track)]);
            numbers.check_offset(&own.offset_at(track, time, clip.ease));
        }
        numbers.check_offset(&clip.composite_offset(track, time, ..));
        numbers.check_vector4(clip.root_sample_at(time));
        clip.root_matrix(time).rows().into_iter().for_each(|row| numbers.check_vector4(row));
        clip.model_pose(skeleton, time).iter().for_each(|own| numbers.check_transform(own));
        numbers.check(&[clip.largest_rotation_step(), clip.duration()]);
        numbers.check_vector(aim_axis(clip, skeleton, bone, None, Vector3::ONE, frame));

        let played = clip.to_playback(skeleton);
        numbers.check(&[played.duration, played.frame_duration]);
        played.bone_tracks().flatten().for_each(|track| numbers.check_transform(&played.sample(track, time)));
        let sources = clip.root_motion_sources(skeleton);
        let sources: Vec<_> = sources.iter().map(usize::to_string).collect();
        let contacts = clip.contacts(skeleton, bone, height, speed, 2);
        let contacts: Vec<_> = contacts.iter().map(|[first, last]| format!("{first}-{last}")).collect();
        let answers = [
            sources.join(","),
            clip.unpaired_bones(skeleton).join(","),
            contacts.join(","),
            if played.root_motion.is_some() { "moves" } else { "still" }.into(),
        ];
        assert_eq!(answers.join("\t"), expected, "{}", numbers.line);
    }

    fn map(&mut self, line: &str) {
        let parts: Vec<_> = line.split('\t').collect();
        let [source, target, template] =
            parts[0].split(' ').map(|index| index.parse::<usize>().unwrap()).collect::<Vec<_>>().try_into().unwrap();
        let (source, target) = (&self.skeletons[source], &self.skeletons[target]);
        let manual = parts[1].split(';').filter_map(|pair| pair.split_once('='));
        let map = auto_map(source, target, &manual.map(|(to, from)| (to.into(), from.into())).collect());
        self.numbers.check(&[auto_scale(source, target, &map)]);
        let template = &self.clips[template].0;
        let join = |bones: Vec<usize>| bones.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
        let sources = map.sources.iter().map(|source| source.map_or("-1".into(), |source| source.to_string()));
        let kinds = map.kinds.iter().map(|kind| format!("{kind:?}"));
        let answers = [
            sources.collect::<Vec<_>>().join(","),
            kinds.collect::<Vec<_>>().join(","),
            join(untracked_matches(&map, template)),
            join(master_bones(template, target)),
        ];
        assert_eq!(answers.as_slice(), &parts[2..], "{line}");
        assert_eq!(map.mapped_count(), map.sources.len() - map.sources.iter().filter(|s| s.is_none()).count());
    }
}

fn times(text: &str, expected: &str, last: &mut Option<TimeMap>, numbers: &mut Numbers) {
    let Some(map) = TimeMap::parse(text) else { return assert_eq!(expected, "nothing", "{text}") };
    for time in [-1.0, 0.0, 0.3, 0.5, 1.75, 9.0] {
        numbers.check(&[map.map(time), map.unmap(time)]);
    }
    *last = Some(map.clone());
    let others = [TimeMap::identity(), TimeMap::affine(2.5, -0.3), last.clone().unwrap()];
    let joined = others.map(|other| format!("{} {}", map.then(&other).to_command(), other.then(&map).to_command()));
    let affine = map
        .as_affine()
        .map_or("bent".into(), |[scale, offset]| format!("{} {}", format_f32(scale), format_f32(offset)));
    let answer = [map.to_command(), (map.is_identity() as u8).to_string(), affine, joined.join(" ")];
    assert_eq!(answer.join("\t"), expected, "{text}");
}

#[test]
fn edits_give_what_they_give_in_c_sharp() {
    let steps = String::from_utf8(fixture("steps.txt")).unwrap();
    let mut world = World { numbers: Numbers::new("clips.bin"), skeletons: Vec::new(), clips: Vec::new() };
    let mut last = None;
    for line in steps.lines().filter(|line| !line.is_empty()) {
        world.numbers.line = line.chars().take(400).collect();
        let (head, rest) = line.split_once('\t').unwrap_or((line, ""));
        let (name, arguments) = head.split_once(' ').unwrap();
        match name {
            "skeleton" => {
                let skeleton = skeleton(line, &mut world.numbers);
                world.skeletons.push(skeleton);
            }
            "clip" => {
                let clip = clip(rest, &mut world.numbers);
                world.clips.push((clip, arguments.parse().unwrap()));
            }
            "name" => assert_eq!(format!("{}\t{}", mirror_bone_name(arguments), name_key(arguments)), rest, "{line}"),
            "map" => world.map(line.strip_prefix("map ").unwrap()),
            "times" => times(arguments, rest, &mut last, &mut world.numbers),
            "turn" => {
                let mut arguments = Arguments(arguments.split(' '));
                let turn = turn_between(arguments.vector().unwrap(), arguments.vector().unwrap());
                world.numbers.check_vector4(turn.into());
                world.numbers.check(&[twist_angle(turn, Vector3::UNIT_Y)]);
            }
            _ => {
                let mut arguments = Arguments(arguments.split(' '));
                let source = arguments.get();
                if name == "ask" {
                    world.ask(source, arguments, rest);
                } else {
                    world.edit(name, source, arguments, rest);
                }
            }
        }
    }
    assert_eq!(world.numbers.at, world.numbers.all.len());
}

#[test]
fn files_are_read_and_written_as_in_c_sharp() {
    let lines = String::from_utf8(fixture("files.txt")).unwrap();
    let mut numbers = Numbers::new("files.bin");
    let mut open = None;
    for line in lines.lines() {
        numbers.line = line.into();
        let parts: Vec<_> = line.split('\t').collect();
        if let Some(format) = parts[0].strip_prefix("write ") {
            let (reader, data, clip, skeleton): &(AnimationReader, Vec<u8>, EditableClip, SkeletonData) =
                open.as_ref().unwrap();
            let format = match format {
                "Auto" => ClipFormat::Auto,
                "Spline" => ClipFormat::Spline,
                _ => ClipFormat::Interleaved,
            };
            let written = clip.write(reader, data, None, format, None);
            let Ok((file, written)) = written else {
                assert_eq!(parts[1], "fails", "{line}");
                continue;
            };
            assert_eq!(format!("{:?}", written.format), parts[1], "{line}");
            if cfg!(target_os = "linux") {
                let hash = file.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
                    (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
                });
                assert_eq!([file.len().to_string(), format!("{hash:016x}")], parts[2..], "{line}");
            }
            let again = EditableClip::read(reader, &file, None, skeleton).unwrap().unwrap();
            assert_eq!(again.frame_count(), clip.frame_count());
            assert!((again.duration() - clip.duration()).abs() < 1e-5);
            continue;
        }

        let game = parts[0].split('_').next().unwrap().to_uppercase();
        let reader = AnimationReader::new(game.parse::<ProjectType>().unwrap(), ReadOptions::default()).unwrap();
        let path = format!("../sb-resources/tests/fixtures/animation_data/clips/{}.hkx.dcx", parts[0]);
        let data = std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap();
        let skeleton = reader.skeleton(&data, None).unwrap().unwrap();
        let Some(clip) = EditableClip::read(&reader, &data, None, &skeleton).unwrap() else {
            assert_eq!(parts[1], "nothing");
            continue;
        };
        assert_eq!(numbers.check_clip(&clip), parts[1], "{}", parts[0]);
        let rotation = Quaternion::new(0.1, 0.0, 0.0, 1.0).normalize();
        let offset = BoneOffset { rotation, translation: Vector3::UNIT_X };
        let clip = clip.retimed(clip.frame_count() + 2).unwrap();
        let clip = clip.with_key(KeyTrack::Bone(0), OffsetKey { frame: 1, offset, ease: None });
        open = Some((reader, data, clip, skeleton));
    }
    assert_eq!(numbers.at, numbers.all.len());
}

fn still(frames: usize, tracks: usize) -> ClipData {
    let transforms = vec![QsTransform::IDENTITY; frames * tracks];
    ClipData::new(ClipFrames::new(frames, [tracks, 0], transforms, Vec::new(), None).unwrap())
}

#[test]
fn a_clip_is_always_whole() {
    let transforms = vec![QsTransform::IDENTITY; 6];
    assert!(ClipFrames::new(3, [2, 0], transforms.clone(), Vec::new(), None).is_ok());
    assert!(ClipFrames::new(4, [2, 0], transforms.clone(), Vec::new(), None).is_err());
    assert!(ClipFrames::new(3, [2, 1], transforms.clone(), vec![0.0; 2], None).is_err());
    assert!(ClipFrames::new(3, [2, 0], transforms, Vec::new(), Some(vec![Vector4::ZERO; 2])).is_err());
    assert!(ClipFrames::new(0, [0, 0], Vec::new(), Vec::new(), None).is_err());

    // What was read from elsewhere can be in any order, on tracks that aren't there, and without a layer
    let key = |frame| OffsetKey {
        frame,
        offset: BoneOffset { translation: Vector3::ONE, ..BoneOffset::IDENTITY },
        ease: None,
    };
    let clip: EditableClip = ClipData { layers: Vec::new(), active_layer: 7, ..still(4, 2) }.into();
    assert_eq!((clip.layers.len(), clip.active_layer), (1, 0));
    let clip = clip.with_layer(0, |layer| {
        layer.keys.insert(KeyTrack::Bone(0), vec![key(3), key(1)]);
        layer.keys.insert(KeyTrack::Bone(1), Vec::new());
        layer.keys.insert(KeyTrack::Bone(9), vec![key(0)]);
    });
    assert_eq!(clip.key_count(), 3);
    assert_eq!(clip.active().keys[&KeyTrack::Bone(0)][0].frame, 1);
    assert_eq!(clip.baked().frames.pose(2)[0].translation, Vector3::ONE);

    // A bake is kept, and an edit has its own
    assert!(std::ptr::eq(clip.baked(), clip.baked()));
    assert_eq!(clip.with_layer(0, |layer| layer.mute = true).baked().frames.pose(2)[0].translation, Vector3::ZERO);
}

#[test]
fn edits_that_would_never_end_fail() {
    let clip: EditableClip = still(4, 2).into();
    assert!(clip.retimed(usize::MAX).is_err());
    assert!(clip.at_speed(1e-30).is_err());
    assert!(clip.at_speed(f32::NAN).is_err());
    assert!(clip.with_frame_held(1, usize::MAX).is_err());
    assert!(clip.with_range_retimed(0, 2, usize::MAX).is_err());
    assert!(clip.without_frames(1, usize::MAX).is_err());
    assert_eq!(clip.at_speed(1e30).unwrap().frame_count(), 2);
}

#[test]
fn a_clip_without_tracks_plays() {
    let skeleton = SkeletonData {
        bones: vec![Bone { name: "Master".into(), parent: Some(0), reference_pose: QsTransform::IDENTITY }],
        ..SkeletonData::default()
    };
    let clip: EditableClip = still(3, 0).into();
    let played = clip.to_playback(&skeleton);
    assert_eq!((played.frame_count, played.track_of(0)), (3, None));
    assert_eq!(clip.model_pose(&skeleton, 1.0), [QsTransform::IDENTITY]);
}
