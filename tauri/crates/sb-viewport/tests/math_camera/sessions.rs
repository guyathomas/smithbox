//! Whole sessions with the camera: hundreds of frames of input, and the state after each of them.

use std::sync::Arc;

use sb_io::{Quaternion, Vector2};
use sb_settings::{Keybinds, ViewportSettings};
use sb_viewport::*;

use crate::read_changes;
use crate::words::{same_side, Floats, Words};

// Differences add up over a session. With tolerances of 0 it passes on Linux
const POSITION: f32 = 1e-3;
const ROTATION: f32 = 1e-5;
const SIZE: f32 = 2e-5;
/// Its last row is the position, turned, which can be a kilometre.
const VIEW: f32 = 5e-3;

/// Values that a frame changed, as `Words.AddChanges` has them.
fn read_changed(data: &mut Words, values: &mut [u32]) {
    for values in values.chunks_mut(32) {
        let mask = data.word();
        for (bit, value) in values.iter_mut().enumerate() {
            if mask >> bit & 1 == 1 {
                *value = data.word();
            }
        }
    }
}

fn floats(words: &[u32]) -> Vec<f32> {
    words.iter().map(|word| f32::from_bits(*word)).collect()
}

fn read_settings(data: &mut Words) -> ViewportSettings {
    ViewportSettings {
        Viewport_Camera_FOV: data.float(),
        Viewport_Camera_Sensitivity: data.float(),
        Viewport_Camera_MoveSpeed_Slow: data.float(),
        Viewport_Camera_MoveSpeed_Normal: data.float(),
        Viewport_Camera_MoveSpeed_Fast: data.float(),
        Viewport_DefaultOrthographicSize: data.float(),
        Viewport_DefaultObliqueAngle: data.float(),
        Viewport_DefaultObliqueScaling: data.float(),
        Viewport_MousePan_Sensitivity: data.float(),
        Viewport_Slice_Half_Depth: data.float(),
        Viewport_Orthographic_Near_Clip: data.float(),
        Viewport_Orthographic_Far_Clip: data.float(),
        Viewport_Orthographic_Zoom_To_Cursor: data.flag(),
        Viewport_Preset_View_Switch_To_Orthographic: data.flag(),
        Viewport_Oblique_Snap_To_Axis: data.flag(),
        ..ViewportSettings::default()
    }
}

fn read_rect(data: &mut Words) -> ViewportRect {
    ViewportRect::new(data.int(), data.int(), data.int(), data.int())
}

/// What a menu or a tool does between two frames, as `Sessions.Command` has it.
fn run_command(data: &mut Words, camera: &mut ViewportCamera, settings: &mut ViewportSettings) {
    match data.int() {
        0 => camera.rect = read_rect(data),
        1 => {
            settings.Viewport_Camera_FOV = data.float();
            settings.Viewport_Camera_Sensitivity = data.float();
            settings.Viewport_Perspective_Near_Clip = data.float();
            settings.Viewport_Orthographic_Zoom_To_Cursor = data.flag();
            settings.Viewport_Preset_View_Switch_To_Orthographic = data.flag();
            settings.Viewport_Oblique_Snap_To_Axis = data.flag();
        }
        2 => camera.set_view_mode(ViewMode::ALL[data.word() as usize], settings),
        3 => camera.set_preset_view(PresetView::ALL[data.word() as usize], settings),
        4 => camera.snap_to_nearest_axis(),
        5 => {
            let preset = [ObliquePreset::Cabinet, ObliquePreset::Cavalier, ObliquePreset::Plan][data.word() as usize];
            camera.apply_oblique_preset(preset, settings).apply(settings);
        }
        6 => camera.set_slice_half_depth(data.float()).apply(settings),
        7 => camera.frame_box(data.bounds(), data.vector3(), data.float(), settings),
        8 => camera.fit_box(data.bounds(), settings),
        9 => camera.frame_position(data.vector3(), data.float(), settings),
        10 => {
            let (is_overridden, fov) = (data.flag(), data.float());
            camera.fov_override = is_overridden.then_some(fov);
        }
        11 => camera.speed_factor = data.float(),
        12 => camera.slice = data.flag(),
        13 => camera.focus_distance = data.float(),
        other => panic!("command {other}"),
    }
}

#[test]
fn sessions() {
    let mut data = Words::open("sessions");
    let (count, frames) = (data.word(), data.word());
    for session in 0..count {
        let mut settings = read_settings(&mut data);
        let mut camera = ViewportCamera::new(read_rect(&mut data), &settings);
        assert!(!camera.slice && camera.view_mode == ViewMode::Perspective);
        camera.set_view_mode(ViewMode::ALL[data.word() as usize], &settings);
        camera.slice = data.flag();

        let mut input = Input::new(Arc::new(Keybinds::default()));
        let mut frame_words = [0; 7];
        let mut state = [0; 26];
        let mut matrices = [0; 32];
        for frame in 0..frames {
            data.case = format!("session {session}, frame {frame}");
            for _ in 0..data.word() {
                run_command(&mut data, &mut camera, &mut settings);
            }

            read_changed(&mut data, &mut frame_words);
            let values = floats(&frame_words);
            input.advance(&InputFrame {
                dt: values[0],
                pointer: Vector2::new(values[1], values[2]),
                motion: Vector2::new(values[3], values[4]),
                wheel: values[5],
                changes: read_changes(&mut data),
            });
            let mut update = CameraUpdate::default();
            if frame_words[6] != 0 {
                update = camera.update(&input, &settings);
                update.settings.apply(&mut settings);
                assert_eq!(update.capture.is_some(), camera.is_turning());
            }

            read_changed(&mut data, &mut state);
            let expected = floats(&state[..20]);
            let sizes = [camera.orthographic_size, camera.focus_distance, camera.slice_half_depth()];
            // Only multiplied, or just set
            let exact = [
                camera.oblique_angle,
                camera.oblique_scaling,
                camera.speed_fast,
                camera.speed_normal,
                camera.speed_slow,
            ];
            let saved = [settings.Viewport_DefaultObliqueAngle, settings.Viewport_DefaultObliqueScaling];
            data.compare("the position", &camera.transform.position.list(), &expected[..3], POSITION);
            let [x, y, z, w] = [3, 4, 5, 6].map(|i| expected[i]);
            let rotation = same_side(camera.transform.rotation, Quaternion::new(x, y, z, w));
            data.compare("the rotation", &rotation.list(), &expected[3..7], ROTATION);
            data.compare("the sizes", &sizes, &expected[7..10], SIZE);
            data.compare("the oblique view and the speeds", &exact, &expected[10..15], 0.0);
            data.compare("the saved slice", &[settings.Viewport_Slice_Half_Depth], &expected[15..16], SIZE);
            data.compare("the saved oblique view", &saved, &expected[16..18], 0.0);
            if frame_words[6] != 0 {
                let place = update.capture.unwrap_or(Vector2::ZERO);
                data.compare("where the pointer is held", &place.list(), &expected[18..], 0.0);
            }
            let is_slicing = camera.view(&settings).is_slicing;
            let flags = [
                camera.view_mode as u32,
                u32::from(update.is_busy),
                u32::from(camera.is_turning()),
                u32::from(camera.slice),
                u32::from(is_slicing),
                u32::from(camera.rect.has_pointer(input.pointer)),
            ];
            data.same("the mode and flags", flags.as_slice(), &state[20..]);

            if frame % 6 == 5 {
                read_changed(&mut data, &mut matrices);
                let view = camera.view(&settings);
                let expected = floats(&matrices);
                data.compare("the view matrix", &view.view.list(), &expected[..16], VIEW);
                data.compare("the projection", &view.projection.list(), &expected[16..], SIZE);
            }
        }
    }
    data.finish();
}
