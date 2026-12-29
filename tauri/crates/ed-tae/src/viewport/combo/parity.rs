//! Linked TimeActComboBake fixtures. The first step selects the target
//! binding. A later one can introduce a reference frame or have none.
use super::clip::{animation, encode, Segment};
use sb_contract::ProjectType;
use sb_resources::animation_data::AnimationReader;
use sb_scripts::tae::{Animation, Event, EventGroup};
use serde_json::Value;
use std::{fs, path::Path, sync::Arc};

#[test]
fn linked_event_cuts_and_written_hkx() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let clips = root.join("../sb-resources/tests/fixtures/animation_data/clips");
    let combos = root.join("tests/fixtures/playback/combos");
    let data = fs::read(combos.join("baked.json")).unwrap();
    let fixtures: Vec<Value> = serde_json::from_slice(&data).unwrap();
    for result in fixtures {
        let name = result["Name"].as_str().unwrap();
        let game = if result["Game"] == "ER" { ProjectType::ER } else { ProjectType::DS3 };
        let reader = AnimationReader::new(game, Default::default()).unwrap();
        let files = ["First", "Second"]
            .map(|key| fs::read(clips.join(format!("{}.hkx.dcx", result[key].as_str().unwrap()))).unwrap());
        let skeleton = reader.skeleton(&files[0], None).unwrap().unwrap();
        let mut steps = vec![];
        for (i, file) in files.iter().enumerate() {
            let clip = Arc::new(reader.clip(file, None, &skeleton).unwrap().unwrap());
            let start = clip.frame_duration;
            let end = clip.duration - start;
            let mut animation = Animation::new(i as i64, Default::default(), "");
            animation.event_groups.push(EventGroup { group_type: 192, ..Default::default() });
            for (kind, from, to) in
                [(1, end, end), (2, start, 100.), (3, 0., start), (4, 0., clip.duration), (5, start, start)]
            {
                let mut e = Event::new(from, to, kind, i as i32, vec![1, 2, 3, 4]);
                e.group = (kind != 5).then_some(0);
                animation.events.push(e);
            }
            steps.push(Segment { clip, animation, start, end, blend: if i == 0 { 0. } else { start * 2. } });
        }
        let events = animation(4000, "a000_004000.hkx".into(), &steps);
        assert_eq!(events.event_groups.len(), 2);
        let expected = result["Events"].as_array().unwrap();
        assert_eq!(events.events.len(), expected.len(), "{name}");
        for (actual, want) in events.events.iter().zip(expected) {
            assert_eq!(actual.event_type, want["Type"]);
            assert_eq!(actual.unk04, want["Unk04"]);
            assert_eq!(actual.group.map_or(-1, |i| i as i32), want["Group"]);
            assert_eq!(actual.parameter_bytes, [1, 2, 3, 4]);
            assert_eq!(actual.start_time, want["StartTime"].as_f64().unwrap() as f32);
            assert_eq!(actual.end_time, want["EndTime"].as_f64().unwrap() as f32);
        }
        let document = reader.document(&files[0], None).unwrap();
        let actual = encode(document, &skeleton, &steps).unwrap();
        let expected = fs::read(combos.join(format!("{name}.hkx"))).unwrap();
        assert_eq!(actual.frames, result["FrameCount"]);
        assert_eq!(actual.has_root, result["HasRootMotion"]);
        assert_eq!(format!("{:?}", actual.written.format), result["Format"]);
        let read = reader.clip(&actual.bytes, None, &skeleton).unwrap().unwrap();
        assert_eq!(read.duration, result["Duration"].as_f64().unwrap() as f32);
        assert_eq!(actual.bytes.len(), expected.len(), "{name}");
        let mismatch = actual.bytes.iter().zip(&expected).position(|(a, b)| a != b);
        assert_eq!(mismatch, None, "HKX byte mismatch at {mismatch:?} in {name}");
        for step in &mut steps {
            step.animation.events = vec![Event::new(1., Event::INFINITE_END, 42, 0, vec![])];
            step.start = 0.;
            step.end = 100.;
        }
        let events = animation(4001, String::new(), &steps);
        assert_eq!(events.events[0].stored_end_time(), 100.);
        let last = events.events.last().unwrap();
        assert_eq!(last.start_time, 101.);
        assert!(last.is_infinite_end());
    }
}
