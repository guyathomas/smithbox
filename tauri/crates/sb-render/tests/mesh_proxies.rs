//! That meshes that are put into a scene are drawn and can be clicked, that they follow their changes, and that nothing is left of
//! them. `src/mesh_proxies/parity_tests.rs` has what can be compared with the C#, and `tests/flver_model.rs` models that are loaded.
//!
//! The camera does nothing here: x and y go from -1 to 1 over the picture, and what has the larger z is in front.

mod common;
#[path = "common/stage.rs"]
mod stage;

use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::gpu;
use sb_io::{Matrix4x4, Vector3};
use sb_render::flver_geometry::VertexFormat;
use sb_render::gpu_core::*;
use sb_render::mesh_proxies::*;
use sb_render::scene_core::*;
use sb_settings::RenderFilter;
use sb_viewport::BoundingBox;
use stage::{Stage, BLACK};
use wgpu::{IndexFormat, PrimitiveTopology};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const SCREEN: [Vector3; 4] = [
    Vector3::new(-1.0, -1.0, 0.5),
    Vector3::new(1.0, -1.0, 0.5),
    Vector3::new(1.0, 1.0, 0.5),
    Vector3::new(-1.0, 1.0, 0.5),
];

impl Stage {
    fn square(&self, color: [u8; 4]) -> Arc<MeshPart> {
        let part = triangle_part(&self.resources, &SCREEN, &[0, 1, 2, 0, 2, 3], color).unwrap();
        self.resources.geometry.flush();
        part
    }

    fn add(&self, part: &Arc<MeshPart>, look: MeshLook) -> MeshProxy {
        MeshProxy::new(&self.meshes, [MeshSource::parts([part.clone()])], look)
    }
}

/// Which of the first two channels there is more of
fn is_red([red, green, _]: [u8; 3]) -> bool {
    red > green
}

fn half(x: f32) -> Matrix4x4 {
    Matrix4x4::from_scale(Vector3::new(0.5, 1.0, 1.0)) * Matrix4x4::from_translation(Vector3::new(x, 0.0, 0.0))
}

#[test]
fn an_object_is_drawn_changed_and_taken_out() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu, RenderSet::Scene);
    let (red, green) = (stage.square(RED), stage.square(GREEN));
    let on = |x, number| MeshLook { world: half(x), selects: Some(SelectableId(number)), ..Default::default() };
    let left = stage.add(&red, on(-0.5, 1));
    let right = stage.add(&green, on(0.5, 2));
    assert!(!left.is_complete() && left.has_triangles());
    stage.until("both are there", |_| left.is_complete() && right.is_complete());
    let picture = stage.draw();
    assert!(is_red(picture.at(8, 16)) && !is_red(picture.at(24, 16)) && picture.at(24, 16) != BLACK);
    assert_eq!([stage.pick(8, 16), stage.pick(24, 16)], [Some(1), Some(2)]);
    assert_eq!(left.bounds().unwrap(), BoundingBox::new(Vector3::new(-1.0, -1.0, 0.5), Vector3::new(0.0, 1.0, 0.5)));

    // Changes of what is there are made before the next frame, in one go
    left.change(|look| look.world = half(0.5));
    right.change(|look| look.world = half(-0.5));
    stage.queue.run(&mut stage.scene, &stage.resources);
    let picture = stage.draw();
    assert!(is_red(picture.at(24, 16)) && !is_red(picture.at(8, 16)));
    left.change(|look| look.visible = false);
    right.change(|look| look.selects = None);
    stage.queue.run(&mut stage.scene, &stage.resources);
    let picture = stage.draw();
    assert_eq!(picture.at(24, 16), BLACK);
    assert_eq!([stage.pick(8, 16), stage.pick(24, 16)], [None, None]);

    // One of its sources alone, and where it is in the object
    assert!(!right.change_source(1, |_| panic!("there is only one")));
    assert!(right.change_source(0, |source| source.attach = Matrix4x4::from_translation(Vector3::new(2.0, 0.0, 0.0))));
    stage.queue.run(&mut stage.scene, &stage.resources);
    let picture = stage.draw();
    assert!(picture.at(24, 16) != BLACK && picture.at(8, 16) == BLACK);

    drop(right);
    stage.queue.run(&mut stage.scene, &stage.resources);
    assert_eq!(stage.count(RenderSet::Scene), 1);
    // It is gone before it was there
    drop(stage.add(&green, on(0.5, 3)));
    drop(left);
    stage.until("nothing is left", |scene| scene.iter(RenderSet::Scene).next().is_none());
    assert!(red.geometry.buffers().is_some());
}

#[test]
fn an_outline_takes_the_place_of_what_is_selected() {
    let Some(gpu) = gpu() else { return };
    for set in [RenderSet::Scene, RenderSet::Overlay] {
        let mut stage = Stage::new(&gpu, set);
        let part = stage.square(GREEN);
        let proxy = stage.add(&part, MeshLook { selects: Some(SelectableId(5)), ..Default::default() });
        stage.until("it is there", |_| proxy.is_complete());
        let usual = stage.draw().at(16, 16);

        // Until the pipelines are made it stays as it was
        proxy.change(|look| look.selected = true);
        stage.queue.run(&mut stage.scene, &stage.resources);
        assert_ne!(stage.draw().at(16, 16), BLACK);
        // Without outlines there is still one renderable
        let ids = |scene: &RenderScene| scene.iter(set).filter(|(_, renderable)| renderable.visible).count();
        stage.until("the look is made", |_| proxy.is_complete());
        assert_eq!((stage.count(set), ids(&stage.scene)), (1, 1));

        stage.meshes.set_options(MeshOptions { selection_outline: true, wireframe: false, ..Default::default() });
        stage.until("the outline is made", |scene| scene.iter(set).count() == 2);
        assert_eq!(ids(&stage.scene), 1);
        let outlined = stage.draw().at(16, 16);
        assert!(outlined != usual && outlined != BLACK, "{outlined:?}");

        proxy.change(|look| look.selected = false);
        stage.until("it is as before", |scene| scene.iter(set).count() == 1);
        assert_eq!(stage.draw().at(16, 16), usual);
    }
}

#[test]
fn many_instances_are_one_draw_and_have_a_limit() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu, RenderSet::Scene);
    let part = stage.square(RED);
    let small = |x: f32, y: f32| {
        Matrix4x4::from_scale(Vector3::new(0.25, 0.25, 1.0)) * Matrix4x4::from_translation(Vector3::new(x, y, 0.0))
    };
    let corners = [small(-0.75, -0.75), small(0.75, 0.75), small(0.75, -0.75)];
    let proxy = stage.add(&part, MeshLook { instances: Some(corners.into()), ..Default::default() });
    stage.until("they are there", |_| proxy.is_complete());
    assert_eq!(stage.count(RenderSet::Scene), 1);
    let picture = stage.draw();
    let seen = [(4, 28), (28, 4), (28, 28), (4, 4), (16, 16)].map(|(x, y)| picture.at(x, y) != BLACK);
    assert_eq!(seen, [true, true, true, false, false]);

    // Another number of them needs other room, and there is some for 10
    proxy.change(|look| look.instances = Some(vec![small(0.0, 0.0); 9].into()));
    stage.until("there are more", |_| proxy.is_complete());
    let picture = stage.draw();
    assert!(picture.at(16, 16) != BLACK && picture.at(4, 28) == BLACK);
    proxy.change(|look| look.instances = Some(vec![small(0.0, 0.0); 11].into()));
    stage.until("they don't fit", |_| !proxy.is_complete());
    assert_eq!(stage.draw().at(16, 16), BLACK);
    proxy.change(|look| look.instances = Some(Arc::new([])));
    stage.until("none at all", |_| !proxy.is_complete());
    proxy.change(|look| look.instances = None);
    stage.until("it is there alone", |_| proxy.is_complete());
    assert_ne!(stage.draw().at(4, 4), BLACK);
}

/// A plain model: a strip of two triangles over the screen, with a hole in its numbers before it
fn plain_model(stage: &Stage) -> Arc<MeshPart> {
    let layout = VertexFormat::Sky.layout();
    let mut vertices = vec![0; layout.stride as usize * 5];
    let normal = layout.attributes.iter().find(|attribute| attribute.format == wgpu::VertexFormat::Sint8x4).unwrap();
    for (vertex, corner) in vertices.chunks_exact_mut(layout.stride as usize).skip(1).zip([0, 1, 3, 2]) {
        let place = SCREEN[corner];
        vertex[..12].copy_from_slice(&[place.x, place.y, place.z].map(f32::to_le_bytes).concat());
        vertex[normal.offset as usize..][..4].copy_from_slice(&[0, 0, 127, 0]);
    }
    let indices = [0, 0, 0, u16::MAX, 1, 2, 3, 4].iter().flat_map(|index| index.to_le_bytes()).collect();
    let geometry = Arc::new(stage.resources.geometry.add(vertices, layout.stride, indices).unwrap());
    stage.resources.geometry.flush();
    let bounds = BoundingBox::from_points(SCREEN).unwrap();
    let mut part = MeshPart::new(ShaderKey::new("SimpleFlver"), geometry, layout, IndexFormat::Uint16, bounds);
    part.kind = PartKind::PlainModel;
    part.topology = PrimitiveTopology::TriangleStrip;
    Arc::new(part)
}

#[test]
fn the_wireframe_view_shows_the_edges_of_triangles() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu, RenderSet::Scene);
    // So that the numbers of the vertices in the pool don't begin with a multiple of 3
    let _before = stage.square(RED);
    let part = plain_model(&stage);
    let proxies = [(); 2].map(|()| stage.add(&part, MeshLook::default()));
    stage.until("they are there", |_| proxies.iter().all(MeshProxy::is_complete));
    let shaded = stage.draw();

    stage.settings.Viewport_Wireframe_Enable = true;
    stage.settings.Viewport_Wireframe_Only = true;
    stage.meshes.set_options(MeshOptions { selection_outline: false, wireframe: true, ..Default::default() });
    stage.until("each has a pipeline for it", |scene| {
        scene.iter(RenderSet::Scene).all(|(_, renderable)| renderable.pipelines.wireframe.is_some())
    });
    stage.scene.request_wireframes(&stage.resources.pipelines, &stage.changes);
    let end = Instant::now() + Duration::from_secs(20);
    let picture = loop {
        stage.queue.run(&mut stage.scene, &stage.resources);
        let picture = stage.draw();
        if picture.at(24, 12) != shaded.at(24, 12) {
            break picture;
        }
        assert!(Instant::now() < end, "the view never shows lines");
        std::thread::sleep(Duration::from_millis(5));
    };
    // The diagonal goes from the upper left to the lower right, and there is nothing in the triangles
    for (x, y) in (4..28).flat_map(|y| (4..28).map(move |x| (x, y))) {
        let is_line = picture.at(x, y) != BLACK;
        match x.abs_diff(y) {
            0 => assert!(is_line, "{x} {y}"),
            3.. => assert!(!is_line, "{x} {y}"),
            _ => {}
        }
    }
    // A click still hits what is between the lines
    proxies.iter().for_each(|proxy| proxy.change(|look| look.selects = Some(SelectableId(9))));
    stage.queue.run(&mut stage.scene, &stage.resources);
    assert_eq!(stage.pick(24, 12), Some(9));
}

#[test]
fn an_object_can_have_lines_and_parts_that_are_not_drawn() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu, RenderSet::Overlay);
    let points = [Vector3::new(-1.0, 0.03, 0.5), Vector3::new(1.0, 0.03, 0.5)];
    // The second line has an end that isn't there
    let lines = line_part(&stage.resources, &points, &[0, 1, 1, 2], RED).unwrap();
    assert_eq!(lines.indices, 0..2);
    let nothing = triangle_part(&stage.resources, &points, &[0, 1, 2], RED).unwrap();
    assert!(nothing.indices.is_empty());
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let sources = [MeshSource::parts([lines]), MeshSource::parts([nothing.clone()])];
    let look = MeshLook { filter: RenderFilter::Navmesh, selects: Some(SelectableId(1)), ..Default::default() };
    // It isn't uploaded yet
    let proxy = MeshProxy::with_listener(&stage.meshes, sources, look, move || {
        counted.fetch_add(1, SeqCst);
    });
    assert_eq!(calls.load(SeqCst), 2);
    stage.queue.run(&mut stage.scene, &stage.resources);
    assert!(!proxy.is_complete());
    stage.resources.geometry.flush();
    stage.until("it is uploaded", |_| proxy.is_complete());
    assert_eq!([proxy.parts(0).len(), proxy.parts(1).len(), proxy.parts(2).len()], [1, 1, 0]);
    let picture = stage.draw();
    assert!([4, 16, 28].iter().all(|x| is_red(picture.at(*x, 15))));
    // They can't be clicked
    assert_eq!(stage.pick(16, 15), None);
    stage.scene.show(RenderFilter::Navmesh, false);
    assert_eq!(stage.draw().at(16, 15), BLACK);

    let empty = stage.add(&nothing, MeshLook::default());
    stage.until("there is nothing to do", |_| true);
    assert!(!empty.has_triangles() && !empty.is_complete());
}

#[test]
fn other_threads_can_change_objects_while_they_come() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu, RenderSet::Scene);
    let parts = [stage.square(RED), stage.square(GREEN)];
    let last = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for number in 0..3 {
            let (meshes, parts, last) = (&stage.meshes, &parts, &last);
            scope.spawn(move || {
                for round in 0..40 {
                    let source = MeshSource::parts([parts[round % 2].clone()]);
                    let proxy = MeshProxy::new(meshes, [source], MeshLook::default());
                    proxy.change(|look| look.selected = round % 3 == 0);
                    meshes.set_options(MeshOptions {
                        selection_outline: round % 5 < 2,
                        wireframe: false,
                        ..Default::default()
                    });
                    proxy.change(|look| look.out_of_focus = round % 4 == 0);
                    if round == 39 {
                        last.lock().unwrap().push((number, proxy));
                    }
                }
            });
        }
    });
    let mut last = last.into_inner().unwrap();
    stage.until("the last ones are there", |_| last.iter().all(|(_, proxy)| proxy.is_complete()));
    assert_eq!(stage.count(RenderSet::Scene), 3);
    last.pop();
    stage.until("two are left", |scene| scene.iter(RenderSet::Scene).count() == 2);
}
