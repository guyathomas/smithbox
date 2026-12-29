use super::*;
#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-preview/clips", register);
}

use sb_contract::ProjectType;
use sb_io::{Quaternion, Vector3};
use sb_render::presenter::Change;
use sb_settings::Settings;
use sb_viewport::{ViewportCamera, ViewportRect};
use std::time::Duration;

fn clip() -> CameraClip {
    let samples = (0..5)
        .map(|i| Sample {
            time: i as f32,
            position: Vector3::new(i as f32, if i == 2 { 3.0 } else { 0.0 }, 0.0),
            rotation: Quaternion::from_yaw_pitch_roll(i as f32 * 0.3, 0.0, 0.0),
        })
        .collect();
    CameraClip { name: "walk".into(), map_id: "m10_00_00_00".into(), samples, ..Default::default() }
}

#[test]
fn csharp_wire_format_and_symmetric_smoothing() {
    let source = clip();
    let data = source.bytes().unwrap();
    let json: serde_json::Value = serde_json::from_slice(&data).unwrap();
    assert_eq!(json["MapId"], "m10_00_00_00");
    assert_eq!(json["Samples"][2].as_array().unwrap().len(), 8);
    let mut parsed = CameraClip::parse(&data).unwrap();
    assert_eq!(parsed.duration(), 4.0);
    assert_eq!(parsed.sample(-1.0), parsed.samples.first().copied());
    assert_eq!(parsed.sample(100.0), parsed.samples.last().copied());
    let between = parsed.sample(1.5).unwrap();
    assert_eq!(between.position, Vector3::new(1.5, 1.5, 0.0));
    assert!((between.rotation.length() - 1.0).abs() < 1e-5);
    parsed.smooth(2.2);
    assert_eq!(parsed.samples[2].position, Vector3::new(2.0, 1.0, 0.0));
    assert_eq!(parsed.samples[0].position, source.samples[0].position);
    assert_eq!(parsed.samples[4].position, source.samples[4].position);
    assert!((parsed.samples[2].rotation.dot(source.samples[2].rotation).abs() - 1.0).abs() < 1e-5);
    let sorted = CameraClip::parse(br#"{"Samples":[[1,2,3,4,0,0,0,4],null,[0,0,0,0,0,0,0,1],[]]}"#).unwrap();
    assert_eq!(sorted.samples.len(), 2);
    assert_eq!(sorted.samples[0].time, 0.0);
    assert_eq!(sorted.samples[1].rotation, Quaternion::IDENTITY);
    assert_eq!(rotation_from_view(Vector3::ZERO, Vector3::UNIT_Y, between.rotation), between.rotation);
}

/// CorePreviewTools.cs records the JSON before and after normalization and the cameras sampled by the C# editor.
#[test]
fn saved_recordings_match_csharp_at_every_sample() {
    use serde_json::Value;

    let cases: Vec<Value> = serde_json::from_str(include_str!("../../tests/fixtures/camera_clips.json")).unwrap();
    let numbers = |value: &Value| {
        value.as_str().unwrap().split_whitespace().map(|v| v.parse::<f32>().unwrap()).collect::<Vec<_>>()
    };
    let check = |sample: Sample, expected: &Value| {
        let Sample { time, position: p, rotation: r } = sample;
        let found = [time, p.x, p.y, p.z, r.x, r.y, r.z, r.w];
        // The C runtime used by slerp rounds angles differently on other systems.
        let tolerance = if cfg!(target_os = "linux") { 0.0 } else { 1e-5 };
        let expected = numbers(expected);
        assert_eq!(expected.len(), found.len());
        let same = found.iter().zip(&expected).all(|(a, b)| (a - b).abs() <= tolerance * b.abs().max(1.0));
        assert!(same, "{found:?} vs {expected:?}");
    };
    assert_eq!(cases.len(), 8);
    for case in cases {
        let mut clip = CameraClip::parse(case["Before"].as_str().unwrap().as_bytes()).unwrap();
        let digits = |text: &str| text.replace(".0,", ",").replace(".0]", "]");
        let written = String::from_utf8(clip.bytes().unwrap()).unwrap();
        assert_eq!(digits(&written), digits(case["Read"].as_str().unwrap()));
        let times = numbers(&case["Times"]);
        let samples = case["Sampled"].as_array().unwrap();
        assert_eq!(times.len(), samples.len());
        for (time, expected) in times.into_iter().zip(samples) {
            check(clip.sample_or_origin(time), expected);
        }
        clip.smooth(numbers(&case["Seconds"])[0]);
        let smoothed = case["Smoothed"].as_array().unwrap();
        assert_eq!(clip.samples.len(), smoothed.len());
        for (&sample, expected) in clip.samples.iter().zip(smoothed) {
            check(sample, expected);
        }
        let after = CameraClip::parse(case["After"].as_str().unwrap().as_bytes()).unwrap();
        assert_eq!(clip.smoothed_seconds, after.smoothed_seconds);
    }
}

#[test]
fn recording_is_local_to_the_map_and_playback_reapplies_placement() {
    let mut settings = Settings::default();
    settings.map_editor.MapEditor_CameraRecord_Auto_Smooth = false;
    settings.map_editor.MapEditor_CameraRecord_Capture_Rate = 10.0;
    let mut camera = ViewportCamera::new(ViewportRect::new(0, 0, 640, 480), &settings.viewport);
    let origin = Vector3::new(10.0, 1.0, 2.0);
    let placement = Matrix4x4::from_rotation_y(0.5) * Matrix4x4::from_translation(origin);
    camera.transform.position = origin;
    let rotation = Quaternion::from_yaw_pitch_roll(-0.4, 0.25, 0.1);
    camera.transform.rotation = rotation;
    let mut state = Transport::default();
    let start = Instant::now();
    let later = |ms| start + Duration::from_millis(ms);
    state.start(start, &camera, &settings, "m10".to_owned(), placement).unwrap();
    assert_eq!(state.advance(later(5), &mut camera), Change::Moving);
    state.advance(later(30), &mut camera);
    camera.transform.position.x += 3.0;
    state.advance(later(108), &mut camera);
    state.advance(later(256), &mut camera);
    let recorded = state.finish(later(300), &camera, &settings).unwrap().unwrap();
    assert_eq!(recorded.samples.len(), 5);
    assert!(recorded.samples[0].position.length() < 1e-4);
    assert_eq!(recorded.capture_rate, 10.0);
    assert_eq!(recorded.aspect, 4.0 / 3.0);
    assert!(state.finish(later(301), &camera, &settings).is_err());
    state.saved(false);
    assert_eq!(state.status(later(301)).mode, CameraMode::Unsaved);
    let retry = state.finish(later(302), &camera, &settings).unwrap().unwrap();
    assert!(Arc::ptr_eq(&retry, &recorded));
    state.saved(true);
    state.play((*recorded).clone(), placement).unwrap();
    state.advance(later(400), &mut camera);
    assert!(camera.transform.position.distance(origin) < 1e-4);
    assert!((camera.transform.rotation.dot(rotation).abs() - 1.0).abs() < 1e-5);
    assert_eq!(state.advance(later(800), &mut camera), Change::Still);
    assert!(camera.transform.position.distance(origin + Vector3::UNIT_X * 3.0) < 1e-4);
    assert_eq!(state.status(later(800)).mode, CameraMode::Idle);
}

#[test]
fn store_keeps_unique_files_and_refuses_stale_edits() {
    let root = std::env::temp_dir().join(format!(
        "sb-clips-{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap()
    ));
    let store = Store::at(&root, ProjectType::ER);
    let first = store.save_new(clip()).unwrap();
    let other = store.save_new(clip()).unwrap();
    assert_eq!(other.name, "walk_2");
    assert!(store.rename(&other.file, "walk").is_err());
    let changed = store.rename(&other.file, "short").unwrap();
    assert_eq!(store.list().unwrap().len(), 2);
    assert_eq!(store.load(&changed.file).unwrap().name, "short");
    let mut stale = first.file.clone();
    stale.revision.push('0');
    assert!(store.remove(&stale).is_err());
    stale.key = "../walk".to_owned();
    assert!(store.load(&stale).is_err());
    store.remove(&first.file).unwrap();
    assert_eq!(store.list().unwrap().len(), 1);

    let legacy = root.join("old");
    let folder = legacy.join("Camera Clips/ER");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("short.JSON");
    std::fs::write(&path, br#"{"Created":"2026-01-01","Name":null,"MapId":null,"Samples":[]}"#).unwrap();
    let store = store.with_legacy(&legacy);
    let entries = store.list().unwrap();
    assert_eq!(entries.len(), 2);
    let old = &entries[0];
    assert_eq!(old.name, "short");
    assert_ne!(old.file.key, changed.file.key);
    assert!(store.load(&old.file).unwrap().samples.is_empty());
    assert_eq!(store.load(&changed.file).unwrap().samples.len(), 5);
    let mut escape = old.file.clone();
    escape.key = "legacy:../short.JSON".to_owned();
    assert!(store.load(&escape).is_err());
    std::fs::write(&path, br#"{"Name":"New"}"#).unwrap();
    assert!(store.load(&old.file).is_err());
    let latest = store.list().unwrap().into_iter().find(|clip| clip.name == "New").unwrap();
    let moved = store.rename(&latest.file, "imported").unwrap();
    assert_eq!(moved.file.key, "imported");
    assert!(!path.exists());
    assert_eq!(store.load(&moved.file).unwrap().name, "imported");
    std::fs::remove_dir_all(root).unwrap();
}

fn mount(players: &mut Players, id: ViewportId) -> Arc<Mutex<Transport>> {
    players.mount(id, |_, _, _| Ok((String::new(), Matrix4x4::IDENTITY)))
}

#[test]
fn page_replacement_keeps_sampled_recordings_once_without_duplicating_a_running_save() {
    let id = ViewportId(8);
    let mut players = Players::default();
    let recorded = clip();
    let state = mount(&mut players, id);
    *state.lock() =
        Transport::Recording { clip: recorded.clone(), start: Instant::now(), next: 5.0, inverse: Matrix4x4::IDENTITY };
    players.interrupted(id);
    // The old viewport can still own the camera hook while its threads end.
    assert_eq!(state.lock().status(Instant::now()).mode, CameraMode::Idle);
    let panel = mount(&mut players, ViewportId(9));
    let settings = Settings::default();
    let camera = ViewportCamera::new(ViewportRect::new(0, 0, 640, 480), &settings.viewport);
    let take = panel.lock().finish(Instant::now(), &camera, &settings).unwrap().unwrap();
    assert_eq!(take.bytes().unwrap(), recorded.bytes().unwrap());
    let other = mount(&mut players, ViewportId(10));
    assert_eq!(other.lock().status(Instant::now()).mode, CameraMode::Idle);
}

#[test]
fn a_running_save_follows_repeated_reloads_until_it_succeeds_or_allows_one_retry() {
    let settings = Settings::default();
    let camera = ViewportCamera::new(ViewportRect::new(0, 0, 640, 480), &settings.viewport);
    let now = Instant::now();
    for ok in [false, true] {
        let mut players = Players::default();
        let old = mount(&mut players, ViewportId(1));
        let writer = players.0[&ViewportId(1)].pending.clone();
        old.lock().start(now, &camera, &settings, String::new(), Matrix4x4::IDENTITY).unwrap();
        let take = old.lock().finish(now + Duration::from_secs(2), &camera, &settings).unwrap().unwrap();
        players.interrupted(ViewportId(1));
        let next = mount(&mut players, ViewportId(2));
        assert_eq!(next.lock().status(now).mode, CameraMode::Saving);
        players.interrupted(ViewportId(2));
        let current = mount(&mut players, ViewportId(3));
        assert_eq!(current.lock().status(now).mode, CameraMode::Saving);
        assert!(current.lock().finish(now, &camera, &settings).is_err());
        assert!(current.lock().play(clip(), Matrix4x4::IDENTITY).is_err());
        assert_eq!(old.lock().status(now).mode, CameraMode::Idle);
        assert_eq!(next.lock().status(now).mode, CameraMode::Idle);
        writer.lock().saved(take.clone(), ok);
        if !ok {
            assert_eq!(current.lock().status(now).mode, CameraMode::Unsaved);
            let retry = current.lock().finish(now, &camera, &settings).unwrap().unwrap();
            assert!(Arc::ptr_eq(&retry, &take));
            assert!(current.lock().finish(now, &camera, &settings).is_err());
            players.0[&ViewportId(3)].pending.lock().saved(retry, true);
        }
        assert_eq!(current.lock().status(now).mode, CameraMode::Idle);
        assert!(current.lock().finish(now, &camera, &settings).unwrap().is_none());
        players.interrupted(ViewportId(3));
        let last = mount(&mut players, ViewportId(4));
        assert_eq!(last.lock().status(now).mode, CameraMode::Idle);
    }
}

#[test]
fn failed_writes_reopen_once_only_after_the_recording_view_is_closed() {
    let mut players = Players::default();
    let retained = Arc::new(clip());
    let state = mount(&mut players, ViewportId(5));
    *state.lock() = Transport::Pending { clip: retained.clone(), saving: true };
    players.0[&ViewportId(5)].pending.lock().saved(retained.clone(), false);
    assert_eq!(mount(&mut players, ViewportId(6)).lock().status(Instant::now()).mode, CameraMode::Idle);
    drop(state);
    let reopened = mount(&mut players, ViewportId(7));
    assert!(matches!(&*reopened.lock(), Transport::Pending { clip, saving: false } if Arc::ptr_eq(clip, &retained)));
    assert_eq!(mount(&mut players, ViewportId(8)).lock().status(Instant::now()).mode, CameraMode::Idle);
}

#[test]
fn malformed_rotations_are_discarded_before_normalization() {
    let parsed =
        CameraClip::parse(br#"{"Samples":[[0,0,0,0,3e38,0,0,0],[1,0,0,0,0,0,0,0],[2,0,0,0,0,0,0,1]]}"#).unwrap();
    assert_eq!(parsed.samples.len(), 1);
    assert_eq!(parsed.samples[0].time, 2.0);
}

#[test]
fn rename_never_publishes_a_second_clip_when_archival_fails() {
    let root = std::env::temp_dir().join(format!(
        "sb-clips-{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap()
    ));
    let store = Store::at(&root, ProjectType::ER);
    let first = store.save_new(clip()).unwrap();
    std::fs::write(root.join("Camera Clips/ER/.archive"), b"busy").unwrap();
    assert!(store.rename(&first.file, "second").is_err());
    assert_eq!(store.list().unwrap().len(), 1);
    assert_eq!(store.load(&first.file).unwrap().name, "walk");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_first_pose_survives_a_late_first_frame_and_duplicate_start_times() {
    let mut take = clip();
    let first = take.samples[0];
    take.samples[1].time = first.time;
    assert_eq!(take.sample(first.time), Some(first));
    let mut camera = ViewportCamera::new(ViewportRect::new(0, 0, 640, 480), &Settings::default().viewport);
    camera.transform.position = Vector3::UNIT_Z;
    let start = Instant::now();
    let delayed = start + Duration::from_secs(5);
    let mut state = Transport::default();
    state.play(take, Matrix4x4::IDENTITY).unwrap();
    assert_eq!(state.status(delayed).seconds, 0.0);
    assert_eq!(state.advance(delayed, &mut camera), Change::Moving);
    assert_eq!(camera.transform.position, first.position);
    assert_eq!(state.status(delayed).seconds, 0.0);
    assert_eq!(state.advance(delayed + Duration::from_secs(4), &mut camera), Change::Still);
    assert_eq!(state.status(delayed).mode, CameraMode::Idle);
}

#[test]
fn degenerate_directions_retain_the_previous_rotation() {
    let fallback = Quaternion::from_yaw_pitch_roll(0.1, 0.2, 0.3);
    for forward in [Vector3::ZERO, Vector3::UNIT_Y, Vector3::UNIT_Z * f32::MAX] {
        assert_eq!(rotation_from_view(forward, Vector3::UNIT_Y, fallback), fallback);
    }
    assert_eq!(rotation_from_view(Vector3::UNIT_Z * 3.0, Vector3::UNIT_Y, fallback), Quaternion::IDENTITY);
}

#[test]
fn local_and_legacy_clips_are_sorted_by_instant_and_renamed_without_clobbering() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("sb-camera-rename-{}", std::process::id()));
    let store = Store::at(&root, ProjectType::ER).with_legacy(&root.join("old"));
    let own = root.join("Camera Clips/ER");
    let legacy = root.join("old/Camera Clips/ER");
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("Old.json"), br#"{"Created":"2026-01-01T01:00:00+02:00","Samples":[null,[1,2]]}"#).unwrap();
    fs::write(legacy.join("broken.json"), b"{").unwrap();
    fs::write(legacy.join("else.txt"), b"{}").unwrap();
    let take = CameraClip { name: " a:b ".into(), created: "2026-01-01T00:00:00Z".into(), ..clip() };
    let first = store.save_new(take.clone()).unwrap();
    assert_eq!(first.name, "a_b");
    assert!(own.join("a_b.json").is_file());
    assert_eq!(store.load(&first.file).unwrap().game, "ER");
    let list = store.list().unwrap();
    assert_eq!(list.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), ["a_b", "Old"]);
    assert!(store.load(&list[1].file).unwrap().samples.is_empty());
    let same = store.rename(&list[1].file, "Old").unwrap();
    assert_eq!(same.file.key, list[1].file.key);
    assert!(legacy.join("Old.json").is_file());
    let second = store.save_new(take).unwrap();
    assert_eq!(second.name, "a_b_2");
    assert!(store.rename(&second.file, "a?b").is_err());
    let third = store.rename(&second.file, "third").unwrap();
    let same = store.rename(&third.file, "third").unwrap();
    assert_eq!(same.file.revision, third.file.revision);
    let renamed = store.rename(&same.file, "Third").unwrap();
    assert_eq!(store.load(&renamed.file).unwrap().name, "Third");
    assert_eq!(store.list().unwrap().len(), 3);
    store.remove(&renamed.file).unwrap();
    store.remove(&list[1].file).unwrap();
    assert_eq!(store.list().unwrap().len(), 1);
    assert!(legacy.join("broken.json").exists());
    assert_eq!(store.save_new(CameraClip { name: "  ".into(), ..clip() }).unwrap().name, "Clip");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn renaming_a_clip_to_its_filename_updates_the_embedded_name_and_date() {
    let root = std::env::temp_dir().join(format!("sb-camera-name-{}", std::process::id()));
    let store = Store::at(&root, ProjectType::ER);
    let folder = root.join("Camera Clips/ER");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("new.json"), br#"{"Name":"old","Samples":[]}"#).unwrap();
    let first = store.list().unwrap().remove(0);
    let updated = store.rename(&first.file, "new").unwrap();
    let loaded = store.load(&updated.file).unwrap();
    assert_eq!(loaded.name, "new");
    assert_eq!(loaded.created, "0001-01-01T00:00:00");
    assert!(store.remove(&first.file).is_err());
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn an_archive_link_cannot_stand_in_for_a_backup() {
    use std::{fs, os::unix::fs::symlink};
    for directory in [false, true] {
        let root = std::env::temp_dir().join(format!("sb-camera-backup-{}-{directory}", std::process::id()));
        let store = Store::at(&root, ProjectType::ER);
        let folder = root.join("Camera Clips/ER");
        let archive = folder.join(".archive");
        let saved = store.save_new(clip()).unwrap();
        let outside = root.join("outside");
        fs::create_dir(&outside).unwrap();
        if directory {
            symlink(&outside, &archive).unwrap();
        } else {
            fs::create_dir(&archive).unwrap();
            symlink(folder.join("walk.json"), archive.join(format!("walk-{}.json", saved.file.revision))).unwrap();
        }
        assert!(store.remove(&saved.file).is_err());
        assert_eq!(store.load(&saved.file).unwrap().name, "walk");
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn a_case_sensitive_sibling_is_never_replaced() {
    let root = std::env::temp_dir().join(format!("sb-camera-case-{}", std::process::id()));
    let store = Store::at(&root, ProjectType::ER);
    let folder = root.join("Camera Clips/ER");
    let saved = store.save_new(clip()).unwrap();
    if !folder.join("Walk.json").exists() {
        std::fs::write(folder.join("Walk.json"), b"unrelated").unwrap();
        assert!(store.rename(&saved.file, "Walk").is_err());
        assert_eq!(std::fs::read(folder.join("Walk.json")).unwrap(), b"unrelated");
        assert_eq!(store.load(&saved.file).unwrap().name, "walk");
    }
    let reserved = store.rename(&saved.file, "CON").unwrap();
    assert_eq!(reserved.name, "_CON");
    #[cfg(unix)]
    {
        std::fs::write(folder.join("CON.json"), b"{}").unwrap();
        let old = store.list().unwrap().into_iter().find(|clip| clip.file.key == "CON").unwrap();
        assert_eq!(store.load(&old.file).unwrap().name, "CON");
    }
    std::fs::remove_dir_all(root).unwrap();
}
