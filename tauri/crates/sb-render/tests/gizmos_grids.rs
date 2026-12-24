//! That the handles and the grids are drawn with the colours and settings of the C#, and follow what they are told. The files are made by
//! `parity-app/Generators/RendererGizmosGrids.cs`; `crates/sb-viewport/tests/gizmos` compares the rest of them.

mod common;
#[path = "common/stage.rs"]
mod stage;

use common::gpu;
use sb_io::{Matrix4x4, Vector3};
use sb_render::gizmos_grids::*;
use sb_render::scene_core::*;
use sb_settings::{GizmosMode, ViewportGridSettings, ViewportSettings};
use sb_viewport::{Axis, GizmoView};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use stage::{Stage, BLACK};

macro_rules! lines {
    ($name:literal) => {
        lines(include_str!(concat!("../../sb-viewport/tests/fixtures/gizmos/", $name, ".jsonl")))
    };
}

fn lines<T: DeserializeOwned>(text: &str) -> Vec<T> {
    text.lines().map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {line}"))).collect()
}

fn floats(words: &[u32]) -> Vec<f32> {
    words.iter().copied().map(f32::from_bits).collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TheirHandle {
    name: String,
    color: [u8; 4],
    highlight: [u8; 4],
    plain: bool,
}

const MODES: [(&str, GizmosMode); 3] =
    [("Translate", GizmosMode::Translate), ("Rotate", GizmosMode::Rotate), ("Scale", GizmosMode::Scale)];
const AXES: [Axis; 6] = [Axis::X, Axis::Y, Axis::Z, Axis::Xy, Axis::Yz, Axis::Xz];

#[test]
fn handles_have_the_colours_of_the_original() {
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu, RenderSet::Overlay);
    let mut gizmo = GizmoProxies::new(&stage.resources, &stage.meshes).unwrap();
    assert!(gizmo.looks().all(|(_, _, look)| !look.visible));
    let world = Matrix4x4::from_translation(Vector3::new(1.0, 2.0, 3.0));
    let theirs: Vec<TheirHandle> = lines!("handles");
    for (name, mode) in MODES {
        for hovered in AXES.map(Some).into_iter().chain([None]) {
            gizmo.show(Some(GizmoView { mode, world, hovered }), &ViewportSettings::default());
            let shown: Vec<_> = gizmo.looks().filter(|(_, _, look)| look.visible).collect();
            assert_eq!(shown.len(), if mode == GizmosMode::Translate { 6 } else { 3 });
            for (of, axis, look) in shown {
                let theirs = theirs.iter().find(|theirs| theirs.name == format!("{name} {axis:?}")).unwrap();
                assert_eq!((of, look.selected, look.world), (mode, hovered == Some(axis), world));
                assert_eq!([look.material.color, look.highlight], [theirs.color, theirs.highlight], "{}", theirs.name);
                assert!(theirs.plain && look.can_be_clicked && !look.only_hidden && look.order == DrawOrder::Opaque);
            }
        }
    }
    gizmo.show(None, &ViewportSettings::default());
    assert!(gizmo.looks().all(|(_, _, look)| !look.visible));
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TheirGrid {
    opacity: f32,
    hidden_opacity: f32,
    major: i32,
    fade: f32,
    axis_lines: bool,
    width: f32,
    grid: ViewportGridSettings,
    camera: Vec<u32>,
    focused: bool,
    seen: Option<Look>,
    hidden: Option<Look>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Look {
    color: [u8; 4],
    world: Vec<u32>,
    cells: f32,
    fade: f32,
    axis_lines: bool,
    major: u16,
    offset: [f32; 2],
    width: f32,
    only_hidden: bool,
    is_before: bool,
    pickable: bool,
}

#[test]
fn grids_are_drawn_as_by_the_original() {
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu, RenderSet::Scene);
    // One for all of them, so that nothing is left of the one before
    let mut grid = GridProxies::new(&stage.resources, &stage.meshes).unwrap();
    for (number, theirs) in (lines!("grids") as Vec<TheirGrid>).into_iter().enumerate() {
        let settings = ViewportSettings {
            Viewport_Grid_Opacity: theirs.opacity,
            Viewport_Grid_Hidden_Opacity: theirs.hidden_opacity,
            Viewport_Grid_Major_Line_Interval: theirs.major,
            Viewport_Grid_Fade_Distance: theirs.fade,
            Viewport_Grid_Display_Axis_Lines: theirs.axis_lines,
            Viewport_Grid_Line_Width: theirs.width,
            ..Default::default()
        };
        let [x, y, z] = floats(&theirs.camera)[..] else { panic!() };
        grid.show(theirs.focused.then_some(&theirs.grid), &settings, Vector3::new(x, y, z));
        for (ours, theirs) in grid.looks().into_iter().zip([theirs.seen, theirs.hidden]) {
            assert_eq!(ours.visible, theirs.is_some(), "{number}");
            let Some(theirs) = theirs else { continue };
            let material = ours.material;
            assert_eq!(material.color, theirs.color, "{number}");
            assert_eq!((material.grid_cells, material.fade_distance), (theirs.cells, theirs.fade), "{number}");
            assert_eq!((material.axis_lines, material.major_interval), (theirs.axis_lines, theirs.major), "{number}");
            assert_eq!(material.line_width, theirs.width, "{number}");
            // With tiny squares it is a large number, whose last digit rounding decides
            for (ours, theirs) in material.offset.into_iter().zip(theirs.offset) {
                assert!((ours - theirs).abs() <= 2e-5 * theirs.abs(), "{number}: {ours} {theirs}");
            }
            assert_eq!((ours.only_hidden, ours.can_be_clicked), (theirs.only_hidden, theirs.pickable), "{number}");
            assert_eq!(ours.order == DrawOrder::BeforeTransparent, theirs.is_before);
            let ours = ours.world.rows().map(|row| [row.x, row.y, row.z, row.w]);
            for (ours, theirs) in ours.as_flattened().iter().zip(floats(&theirs.world)) {
                assert!((ours - theirs).abs() <= 1e-5 * theirs.abs().max(1000.0), "{number}: {ours} {theirs}");
            }
        }
    }
}

#[test]
fn handles_are_drawn_over_the_picture() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu, RenderSet::Overlay);
    let mut gizmo = GizmoProxies::new(&stage.resources, &stage.meshes).unwrap();
    // The cube for x comes to the middle of the picture, and is as large as half of it
    let world =
        Matrix4x4::from_scale(Vector3::new(1.6, 1.6, 0.1)) * Matrix4x4::from_translation(Vector3::new(-8.0, 0.0, 0.5));
    let mut view = GizmoView { mode: GizmosMode::Scale, world, hovered: None };
    gizmo.show(Some(view), &ViewportSettings::default());
    stage.resources.geometry.flush();
    stage.until("they are there", |scene| scene.iter(RenderSet::Overlay).count() == 12);
    let before = stage.draw().at(16, 16);
    assert!(before[0] > before[1] && before[0] > before[2], "{before:?}");
    view.hovered = Some(Axis::X);
    gizmo.show(Some(view), &ViewportSettings::default());
    stage.queue.run(&mut stage.scene, &stage.resources);
    let hovered = stage.draw().at(16, 16);
    assert!(hovered[1] > before[1], "{before:?} {hovered:?}");
    // It hides what is behind it from clicks, and selects nothing itself
    assert_eq!(stage.pick(16, 16), None);
    gizmo.show(None, &ViewportSettings::default());
    stage.queue.run(&mut stage.scene, &stage.resources);
    assert_eq!(stage.draw().at(16, 16), BLACK);
    drop(gizmo);
    stage.queue.run(&mut stage.scene, &stage.resources);
    assert_eq!(stage.count(RenderSet::Overlay), 0);
}
