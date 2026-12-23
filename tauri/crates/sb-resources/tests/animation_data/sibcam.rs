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
