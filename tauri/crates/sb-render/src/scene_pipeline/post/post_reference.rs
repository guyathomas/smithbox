//! Common scene setup for the two C# post-processing picture suites.
use std::sync::Arc;

use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector3};
use sb_settings::ViewportSettings;
use sb_viewport::{CameraView, ViewMode, ViewportRect};
use serde_json::Value;

use crate::gpu_core::{self, check_shader, layouts_of, Gpu, ShaderKey};
use crate::parity_pictures::{matrix, vector3, TEST_FILES};
use crate::scene_core::{SceneResources, SceneSizes};
use crate::scene_pipeline::{self, FrameInput, MapLighting};
use crate::textures::TableSizes;

pub(super) fn resources(gpu: &Arc<Gpu>) -> Arc<SceneResources> {
    let textures = TableSizes { textures: 8, cubes: 4, volumes: 4, fill_up: false };
    let sizes = SceneSizes { instances: 8, grass: 8, materials: 64, bones: 8, textures };
    SceneResources::new(gpu, sizes, &[scene_pipeline::SHADERS, TEST_FILES]).unwrap()
}

/// Post uniforms are arrays of 16-byte rows. Each matrix at the start takes four rows.
pub(super) fn shader(name: &'static str, uniform: Option<(&str, u64, u64)>) {
    let files = [gpu_core::SHADERS, scene_pipeline::SHADERS];
    let key = ShaderKey::new(name);
    check_shader(&files, &key).unwrap();
    let Some((record, matrices, rows)) = uniform else { return };
    let layouts = layouts_of(&files, &key).unwrap();
    let (members, size) = &layouts[record];
    let offsets: Vec<_> = members.iter().map(|member| member.1).collect();
    let expected: Vec<_> = (0..matrices).map(|at| at * 4).chain(matrices * 4..rows).map(|at| at * 16).collect();
    assert_eq!(offsets, expected, "{name}: {members:?}");
    assert_eq!(*size, rows * 16, "{name}");
}

/// Both generators emit the settings used by their passes, with the C# field names.
pub(super) fn settings(values: &Value) -> ViewportSettings {
    let mut settings = ViewportSettings::default();
    let mut left = values.as_object().unwrap().clone();
    macro_rules! fill {
        ($($name:ident)*) => {$(
            settings.$name = serde_json::from_value(left.remove(stringify!($name)).unwrap()).unwrap();
        )*};
    }
    fill! {
        Viewport_Post_Ssao Viewport_Post_Ssr Viewport_Post_Taa Viewport_Post_Light_Shafts
        Viewport_Post_Auto_Exposure Viewport_Post_Bloom Viewport_Post_Glow Viewport_Post_Fxaa
        Viewport_Post_Effects Viewport_Map_Lighting Viewport_Render_Mode Viewport_Post_Surface_View
        Viewport_Map_Lighting_Exposure_Scale
    }
    if left.contains_key("Viewport_ToneMap") {
        fill! {
            Viewport_Post_Color_Grading Viewport_Post_Tone_Correction Viewport_ToneMap
            Viewport_ToneMap_Exposure Viewport_ToneMap_White_Point Viewport_Post_Bloom_Strength
            Viewport_Post_Glow_Strength Viewport_Texturing_Mode
        }
    } else {
        fill! { Viewport_Post_Ssao_Strength Viewport_Post_Ssr_Strength }
    }
    assert!(left.is_empty(), "{left:?}");
    settings
}

pub(super) fn input<'a>(
    [width, height]: [u32; 2],
    game: ProjectType,
    settings: &'a ViewportSettings,
    lighting: Option<&'a MapLighting>,
    camera: Option<&Value>,
) -> FrameInput<'a> {
    let view = camera.map_or(Matrix4x4::IDENTITY, |frame| matrix(&frame["View"]));
    let projection = camera.map_or(Matrix4x4::IDENTITY, |frame| matrix(&frame["Projection"]));
    FrameInput {
        view: CameraView {
            mode: if camera.is_some() && projection.m34 == 0.0 {
                ViewMode::Orthographic
            } else {
                ViewMode::Perspective
            },
            rect: ViewportRect { x: 0, y: 0, width: width as i32, height: height as i32 },
            position: camera.map_or(Vector3::ZERO, |frame| vector3(&frame["Eye"])),
            forward: Vector3::UNIT_Z,
            view,
            drawn_view: view,
            projection,
            view_projection: view * projection,
            is_slicing: false,
        },
        focus_distance: 1.0,
        settings,
        game,
        is_map_editor: false,
        lighting,
        part_lighting: &[],
        lights: &[],
        tables: Default::default(),
        material_time: 0.0,
        nav_volume_slice: Default::default(),
        env_map: 0,
        cube_texture: &|_| None,
    }
}
