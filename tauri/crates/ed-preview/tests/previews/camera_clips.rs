//! `parity-app/Generators/CorePreviewTools.cs` made the clips

use ed_preview::camera_clips::*;
use sb_contract::ProjectType;
use sb_io::{Quaternion, Vector3};
use serde_json::Value;

use super::TempFolder;

const CASES: &str = include_str!("../fixtures/camera_clips.json");

fn numbers(value: &Value) -> Vec<f32> {
    value.as_str().unwrap().split_whitespace().map(|number| number.parse().unwrap()).collect()
}

/// Slerp calls the C runtime, which rounds differently on Windows. The fixtures are from Linux.
#[track_caller]
fn check(sample: &ClipSample, expected: &Value) {
    let ClipSample { time, position: p, rotation: r } = sample;
    let found = [*time, p.x, p.y, p.z, r.x, r.y, r.z, r.w];
    let tolerance = if cfg!(target_os = "linux") { 0.0 } else { 1e-5 };
    let expected = numbers(expected);
    let is_same = found.iter().zip(&expected).all(|(a, b)| (a - b).abs() <= tolerance * b.abs().max(1.0));
    assert!(is_same && expected.len() == 8, "{found:?} is not {expected:?}");
}

#[test]
fn clips_move_and_are_smoothed_as_in_the_other_program() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    for case in &cases {
        let before = case["Before"].as_str().unwrap();
        let mut clip = CameraClip::parse(before.as_bytes()).unwrap();
        // Digit for digit, but for whole numbers, which have ".0" here
        let digits = |text: &str| text.replace(".0,", ",").replace(".0]", "]");
        let (found, expected) = (digits(&clip.to_json()), digits(case["Read"].as_str().unwrap()));
        let same = found.bytes().zip(expected.bytes()).take_while(|(a, b)| a == b).count();
        let near = |text: &str| text[same.saturating_sub(20)..text.len().min(same + 20)].to_owned();
        assert!(found == expected, "{} is not {}", near(&found), near(&expected));
        for (time, expected) in numbers(&case["Times"]).iter().zip(case["Sampled"].as_array().unwrap()) {
            check(&clip.sample(*time), expected);
        }
        clip.smooth(numbers(&case["Seconds"])[0]);
        let smoothed = case["Smoothed"].as_array().unwrap();
        assert_eq!(clip.samples.len(), smoothed.len());
        clip.samples.iter().zip(smoothed).for_each(|(sample, expected)| check(sample, expected));
        let after = CameraClip::parse(case["After"].as_str().unwrap().as_bytes()).unwrap();
        assert_eq!(clip.smoothed_seconds, after.smoothed_seconds);
    }
}

#[test]
fn directions_that_say_nothing_have_no_rotation() {
    assert_eq!(looking(Vector3::ZERO, Vector3::UNIT_Y), None);
    assert_eq!(looking(Vector3::UNIT_Y, Vector3::UNIT_Y), None);
    assert_eq!(looking(Vector3::UNIT_Z * 3.0, Vector3::UNIT_Y), Some(Quaternion::IDENTITY));
}

#[test]
fn clips_are_saved_renamed_and_deleted() {
    let [own, other] = [TempFolder::new(), TempFolder::new()];
    let store = ClipStore::with([own.0.clone(), other.0.clone()], ProjectType::ER);
    assert!(store.list().is_empty());
    let sample = ClipSample { time: 0.0, position: Vector3::ONE, rotation: Quaternion::IDENTITY };
    let mut clip = CameraClip { name: " a:b ".to_owned(), samples: vec![sample], ..Default::default() };
    clip.created = "2026-01-01T00:00:00Z".to_owned();
    let path = store.save(&mut clip).unwrap();
    assert_eq!((clip.name.as_str(), clip.game.as_str()), ("a_b", "ER"));
    assert_eq!(path, own.0.join("Camera Clips/ER/a_b.json"));
    assert_eq!([store.unique_name("a:b"), store.unique_name("c"), store.unique_name(" ")], ["a_b_2", "c", "Clip"]);

    // Those that the other program has are there too. The newest is first, and what is broken is left out.
    let folder = other.0.join("Camera Clips/ER");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Old.json"), br#"{"Created":"2025-01-01T00:00:00Z","Samples":[null,[1,2]]}"#).unwrap();
    std::fs::write(folder.join("broken.json"), b"{").unwrap();
    std::fs::write(folder.join("else.txt"), b"{}").unwrap();
    let names = || store.list().into_iter().map(|(_, clip)| clip.name).collect::<Vec<_>>();
    assert_eq!(names(), ["a_b", "Old"]);
    assert_eq!(store.read(&path).unwrap(), clip);

    // A name that is taken is refused, and nothing is lost
    let mut second = CameraClip { name: "second".to_owned(), ..clip.clone() };
    let second = store.save(&mut second).unwrap();
    assert!(store.rename(&second, "a?b").is_err());
    let renamed = store.rename(&second, "third").unwrap();
    assert!(!second.exists() && store.read(&renamed).unwrap().samples == clip.samples);
    assert_eq!(store.rename(&renamed, "third").unwrap(), renamed);
    let renamed = store.rename(&renamed, "Third").unwrap();
    assert!(names().contains(&"Third".to_owned()) && !names().contains(&"third".to_owned()));
    // It comes to the folder of this program
    let old = store.rename(&folder.join("Old.json"), "New").unwrap();
    assert_eq!(old.parent(), path.parent());

    store.delete(&renamed).unwrap();
    store.delete(&old).unwrap();
    assert_eq!(names(), ["a_b"]);
    // Nothing else can be read or deleted with it
    let secret = own.0.join("secret.json");
    std::fs::write(&secret, b"{}").unwrap();
    assert!(store.read(&secret).is_err() && store.delete(&secret).is_err() && secret.exists());
}
