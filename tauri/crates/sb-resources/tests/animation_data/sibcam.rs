//! Rumble cameras.

use crate::{assert_same, file, floats, integer, json, list, text, Match, Values};
use sb_resources::animation_data::Sibcam;

#[test]
fn cameras_in_both_byte_orders() {
    let mut values = Values::read("sibcam.bin");
    for expected in list(&json("sibcam.json")) {
        let name = text(&expected["File"]);
        let Some(camera) = Sibcam::read(&file(&format!("sibcam/{name}.sibcam"))).unwrap() else {
            assert!(expected["KeyCount"].is_null(), "{name} isn't read.");
            continue;
        };
        assert_eq!(i64::from(camera.last_frame()), integer(&expected["LastFrame"]), "{name}");
        assert_same(&[camera.duration()], &floats(&expected["Duration"]), Match::Exact, || name.to_owned());
        assert_eq!(camera.key_count() as i64, integer(&expected["KeyCount"]), "{name}");
        assert_eq!(i64::from(camera.last_key_frame()), integer(&expected["LastKeyFrame"]), "{name}");
        let mut frame = -1.0;
        while frame < camera.last_key_frame() as f32 + 3.0 {
            let matrix = camera.sample(frame / 30.0);
            values.check_matrix(&matrix, Match::Sines, || format!("{name} at frame {frame}"));
            frame += 0.375;
        }
        values.check_matrix(&camera.sample(f32::NAN), Match::Sines, || format!("{name} at no time"));
    }
    values.finish();
}

/// A camera animation whose cameras all have the same keys.
fn shared_keys(cameras: i32, keys: i32) -> Vec<u8> {
    let cameras_end = 33 + 61 * cameras;
    let mut numbers = vec![0; (cameras_end + 2 + 8 * keys + 3) as usize];
    // The offsets are in bytes
    numbers[..11].copy_from_slice(&[1, 8, 12, 0x2005_1014, 0, 90, 33 * 4, cameras, (cameras_end + 2) * 4, 0, 1]);
    for camera in 0..cameras {
        numbers[(33 + 61 * camera + 14) as usize] = cameras_end * 4;
    }
    numbers[cameras_end as usize..][..2].copy_from_slice(&[(cameras_end + 2) * 4, keys]);
    numbers.iter().flat_map(|number: &i32| number.to_le_bytes()).collect()
}

#[test]
fn cameras_that_share_keys() {
    let camera = Sibcam::read(&shared_keys(3, 4)).unwrap().unwrap();
    // Every camera starts after the last frame of the one before
    assert_eq!((camera.key_count(), camera.last_key_frame()), (12, 2));
    // A small file could ask for any number of keys this way
    let error = Sibcam::read(&shared_keys(300, 3000)).unwrap_err();
    assert_eq!(error.to_string(), "The camera animation has more keys than fit in it.");
}

#[test]
fn negative_counts() {
    for at in [0x1C, 0x28] {
        let mut data = shared_keys(1, 1);
        assert!(Sibcam::read(&data).unwrap().is_some());
        data[at..at + 4].copy_from_slice(&(-1_i32).to_le_bytes());
        assert_eq!(Sibcam::read(&data).unwrap(), None);
    }
}
