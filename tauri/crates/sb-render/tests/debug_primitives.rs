//! That markers are drawn and can be clicked, that they follow their changes, and that nothing is left of them.
//! `src/debug_primitives/parity_tests.rs` has what can be compared with the C#.

mod common;
#[path = "common/stage.rs"]
mod stage;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::gpu;
use sb_io::{Matrix4x4, Vector3};
use sb_render::basic_shaders::DebugMaterial;
use sb_render::debug_primitives::*;
use sb_render::scene_core::*;
use sb_settings::{GraphicsSettings, ViewportSettings};
use stage::{Stage, BLACK};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

impl Stage {
    fn primitive(&self, shape: &Shape) -> Arc<Primitive> {
        let primitive = Primitive::new(&self.resources, shape).unwrap();
        self.resources.geometry.flush();
        primitive
    }

    /// A square over the whole picture
    fn square(&self) -> Arc<Primitive> {
        self.primitive(&Shape::solid_box(Vector3::new(-1.0, -1.0, 0.0), Vector3::new(1.0, 1.0, 0.1)))
    }

    /// Makes what there is to change, and draws
    fn next(&mut self) -> stage::Picture {
        self.queue.run(&mut self.scene, &self.resources);
        self.draw()
    }

    /// For a change that needs other pipelines, until which it is drawn as before
    #[track_caller]
    fn until_it_shows(&mut self, wanted: &str) {
        let end = Instant::now() + Duration::from_secs(20);
        while colour(self.next().at(16, 16)) != wanted {
            assert!(Instant::now() < end, "never {wanted}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// The left half with -0.5, the right one with 0.5
fn half(x: f32, z: f32) -> Matrix4x4 {
    Matrix4x4::from_scale(Vector3::new(0.5, 1.0, 1.0)) * Matrix4x4::from_translation(Vector3::new(x, 0.0, z))
}

/// Which of the first two channels there is more of, if there is any
fn colour([red, green, _]: [u8; 3]) -> &'static str {
    match red.cmp(&green) {
        std::cmp::Ordering::Greater => "red",
        std::cmp::Ordering::Less => "green",
        _ => "none",
    }
}

#[test]
fn a_marker_is_drawn_changed_and_taken_out() {
    let Some(gpu) = gpu() else { return };
    for set in [RenderSet::Scene, RenderSet::Overlay] {
        let mut stage = Stage::new(&gpu, set);
        let square = stage.square();
        let look = PrimitiveLook {
            world: half(-0.5, 0.5),
            selects: Some(SelectableId(7)),
            highlight: GREEN,
            ..PrimitiveLook::new(RED)
        };
        let marker = PrimitiveProxy::new(&stage.meshes, &square, look);
        assert!(!marker.is_there());
        stage.until("it is there", |_| marker.is_there());
        let picture = stage.draw();
        assert_eq!([picture.at(8, 16), picture.at(24, 16)].map(colour), ["red", "none"]);
        assert_eq!([stage.pick(8, 16), stage.pick(24, 16)], [Some(7), None]);

        // Changes of what is there are made before the next frame
        marker.change(|look| look.selected = true);
        assert_eq!(colour(stage.next().at(8, 16)), "green");
        marker.change(|look| {
            look.selected = false;
            look.shape = Matrix4x4::from_translation(Vector3::new(2.0, 0.0, 0.0));
        });
        let picture = stage.next();
        assert_eq!([picture.at(8, 16), picture.at(24, 16)].map(colour), ["none", "red"]);
        marker.change(|look| look.visible = false);
        assert_eq!(stage.next().at(24, 16), BLACK);
        marker.change(|look| (look.visible, look.can_be_clicked) = (true, false));
        stage.until("a click goes through it", |scene| {
            scene.iter(set).all(|(_, renderable)| renderable.pipelines.picking.is_none())
        });
        assert_eq!((colour(stage.draw().at(24, 16)), stage.pick(24, 16)), ("red", None));

        drop(marker);
        stage.queue.run(&mut stage.scene, &stage.resources);
        assert_eq!(stage.count(set), 0);
        // Gone before it was there, and without anything to draw
        drop(PrimitiveProxy::new(&stage.meshes, &square, PrimitiveLook::new(RED)));
        let nothing = stage.primitive(&Shape::lines([]));
        let nothing = PrimitiveProxy::new(&stage.meshes, &nothing, PrimitiveLook::new(RED));
        stage.until("all is done", |_| true);
        assert!(stage.count(set) == 0 && !nothing.is_there());
        for pool in [&stage.resources.instances, &stage.resources.materials] {
            assert_eq!(pool.stats().used, 0);
        }
    }
}

#[test]
fn markers_hide_each_other_by_their_order() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu, RenderSet::Scene);
    let square = stage.square();
    let look = |z, color, order| PrimitiveLook {
        world: Matrix4x4::from_translation(Vector3::new(0.0, 0.0, z)),
        order,
        ..PrimitiveLook::new(color)
    };
    let front = PrimitiveProxy::new(&stage.meshes, &square, look(0.6, GREEN, DrawOrder::Opaque));
    let back = PrimitiveProxy::new(&stage.meshes, &square, look(0.2, RED, DrawOrder::OnTop));
    stage.until("both are there", |_| front.is_there() && back.is_there());
    assert_eq!(colour(stage.draw().at(16, 16)), "green");

    // It is what is hidden, so it shows through
    back.change(|look| look.only_hidden = true);
    stage.until_it_shows("red");
    front.change(|look| look.visible = false);
    assert_eq!(stage.next().at(16, 16), BLACK);

    // The one in front doesn't hide what is drawn after it
    front.change(|look| (look.visible, look.order) = (true, DrawOrder::BeforeTransparent));
    back.change(|look| (look.only_hidden, look.order) = (false, DrawOrder::Transparent));
    stage.until_it_shows("red");
}

#[test]
fn a_grid_has_lines_and_is_not_clicked() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu, RenderSet::Scene);
    let grid = stage.primitive(&Shape::grid());
    // It lies on the ground, and here it is seen from above
    let world = Matrix4x4::from_rows([
        sb_io::Vector4::new(1.0, 0.0, 0.0, 0.0),
        sb_io::Vector4::new(0.0, 0.0, 1.0, 0.0),
        sb_io::Vector4::new(0.0, 1.0, 0.0, 0.0),
        sb_io::Vector4::new(0.0, 0.0, 0.5, 1.0),
    ]);
    let material = DebugMaterial { grid_cells: 2.0, line_width: 1.0, ..DebugMaterial::new(GREEN) };
    let look = PrimitiveLook { world, material, selects: Some(SelectableId(1)), ..Default::default() };
    let marker = PrimitiveProxy::new(&stage.meshes, &grid, look);
    stage.until("it is there", |_| marker.is_there());
    let picture = stage.draw();
    let lines = (0..32).filter(|x| picture.at(*x, 12) != BLACK).count();
    assert!((3..=12).contains(&lines), "{lines}");
    assert_eq!(stage.pick(16, 16), None);
}

#[test]
fn markers_share_their_shapes_and_follow_the_settings() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu, RenderSet::Scene);
    let markers = Markers::new(&stage.resources);
    let (mut viewport, graphics) = (ViewportSettings::default(), GraphicsSettings::default());
    let get = |shape, viewport: &ViewportSettings| markers.primitive(shape, viewport).unwrap();
    let before = [MarkerShape::Dummy, MarkerShape::Box].map(|shape| get(shape, &viewport));
    viewport.DummyMeshSize *= 2.0;
    let after = [MarkerShape::Dummy, MarkerShape::Box].map(|shape| get(shape, &viewport));
    assert!(!Arc::ptr_eq(&before[0], &after[0]) && Arc::ptr_eq(&before[1], &after[1]));
    assert!(after[0].bounds.size().z > before[0].bounds.size().z * 1.9);

    let mut asked = None;
    let of_set = |set| {
        asked = Some(set);
        &stage.meshes
    };
    let world = Matrix4x4::from_translation(Vector3::new(0.0, -0.5, 0.0));
    let enemy = markers.add(of_set, Marker::EnemyFill, &viewport, &graphics, |look| look.world = world).unwrap();
    assert_eq!(asked, Some(RenderSet::Scene));
    assert_eq!(enemy.look().world, world);
    stage.resources.geometry.flush();
    stage.until("it is there", |_| enemy.is_there());
    assert_eq!(colour(stage.draw().at(16, 16)), "red");
}
