//! Real texture readbacks from both particle pipelines. The test view is
//! orthographic [-1,1] and a larger Z is nearer to the camera.
mod common;
#[path = "common/stage.rs"]
mod stage;

use std::sync::Arc;

use common::gpu;
use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};
use sb_render::flver_geometry::VertexFormat;
use sb_render::fx::{Batch, Billboard, Material, ModelParticle, Quad, Submesh};
use sb_render::scene_core::{DrawOrder, RenderSet};
use sb_render::scene_pipeline::Record;
use sb_viewport::BoundingBox;
use stage::{Stage, BLACK};

const RED: Vector4 = Vector4::new(1., 0., 0., 1.);
const GREEN: Vector4 = Vector4::new(0., 1., 0., 1.);

fn square(x: f32, z: f32, color: Vector4) -> Billboard {
    Billboard::new(Vector3::new(x, 0., z), Vector2::ONE, color)
}

fn bounds() -> BoundingBox {
    BoundingBox::around(Vector3::new(0., 0., 0.5), Vector3::ONE)
}

fn color([r, g, _]: [u8; 3]) -> i32 {
    i32::from(r) - i32::from(g)
}

#[test]
fn batches_coalesce_replace_grow_hide_and_release() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu, RenderSet::Scene);
    let quad = Quad::new(&stage.meshes).unwrap();
    // The draw must use the offset of its own slot for both data sets.
    let _materials = stage.resources.materials.allocate(576, 64).unwrap();
    let _instances = stage.resources.instances.allocate(96, 96).unwrap();
    let batch = Batch::billboards(&stage.meshes, &quad).unwrap();
    batch.change(|l| l.material.flags = Material::SOLID);
    let left = square(-0.5, 0.6, RED);
    let right = square(0.5, 0.6, GREEN);
    batch.set_particles(&[left], bounds()).unwrap();
    batch.set_particles(&[right], bounds()).unwrap();
    stage.until("billboard", |_| batch.is_there());
    let image = stage.draw();
    assert_eq!(image.at(8, 16), BLACK);
    assert!(color(image.at(24, 16)) < -80);
    assert_eq!(stage.pick(24, 16), None);
    let mut more = vec![left; 64];
    more.push(right);
    batch.set_particles(&more, bounds()).unwrap();
    stage.until("one draw with 65 particles", |_| batch.is_there());
    assert_eq!(stage.count(RenderSet::Scene), 1);
    let image = stage.draw();
    assert!(color(image.at(8, 16)) > 80);
    assert!(color(image.at(24, 16)) < -80);

    let mut clipped = left;
    clipped.rows[2].w = 0.5;
    clipped.set_thresholds(0.6, 0.);
    batch.set_particles(&[clipped, right], bounds()).unwrap();
    stage.until("new instance bytes", |_| batch.is_there());
    assert_eq!(stage.draw().at(8, 16), BLACK);
    batch.change(|l| l.visible = false);
    stage.until("hidden", |_| batch.is_there());
    assert_eq!(stage.draw().at(24, 16), BLACK);
    batch.set_particles(&[], BoundingBox::default()).unwrap();
    stage.until("empty", |_| !batch.is_there());
    assert_eq!(stage.count(RenderSet::Scene), 0);
    batch.change(|l| l.visible = true);
    batch.set_particles(&[left], bounds()).unwrap();
    stage.until("back", |_| batch.is_there());
    assert!(color(stage.draw().at(8, 16)) > 80);
    drop(batch);
    stage.until("freed", |scene| scene.iter(RenderSet::Scene).next().is_none());
    assert_eq!(stage.draw().at(8, 16), BLACK);
}

fn model(stage: &Stage) -> Submesh {
    let layout = VertexFormat::Standard.layout();
    let mut bytes = Vec::new();
    for (x, y) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
        let n = bytes.len();
        [x, y, 0f32].write(&mut bytes);
        bytes.extend_from_slice(&[0, 0, 0, 0, 0, 0, 127, 0]);
        bytes.resize(n + layout.stride as usize, 0);
    }
    let indices = [0u16, 1, 2, 0, 2, 3].into_iter().flat_map(u16::to_le_bytes).collect();
    let slot = stage.resources.geometry.add(bytes, layout.stride, indices).unwrap();
    stage.resources.geometry.flush();
    Submesh {
        number: 0,
        geometry: Arc::new(slot),
        vertices: layout,
        indices: 0..6,
        index_format: wgpu::IndexFormat::Uint16,
        strip: false,
        cull_back: false,
        opaque: true,
        uv_scale_1024: true,
        local_transform: Matrix4x4::IDENTITY,
        bounds: bounds(),
    }
}

#[test]
fn opaque_models_occlude_particles_and_screen_effects_use_the_colour_copy() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu, RenderSet::Scene);
    let quad = Quad::new(&stage.meshes).unwrap();
    let light = Batch::billboards(&stage.meshes, &quad).unwrap();
    let mesh = Batch::model(&stage.meshes, &model(&stage)).unwrap();
    let p = ModelParticle {
        world: Matrix4x4::from_translation(Vector3::new(0., 0., 0.5)),
        color: Vector4::ONE,
        uv_offset: Vector2::ZERO,
        frame: 0.,
    };
    mesh.change(|l| l.material.flags = Material::LIT);
    mesh.set_particles(&[p], bounds()).unwrap();
    light.change(|l| l.material.flags = Material::SOLID);
    light.set_particles(&[square(0., 0.2, RED)], bounds()).unwrap();
    stage.until("model and light", |_| mesh.is_there() && light.is_there());
    let pixel = stage.draw().at(16, 16);
    assert!(pixel[1] > 80 && color(pixel).abs() < 5, "{pixel:?}");

    for effect in [Material::DISTORTION, Material::RADIAL_BLUR] {
        light.change(|l| l.material.flags = effect);
        let mut effect = square(0., 0.8, GREEN);
        effect.rows[6] = Vector4::new(0., 1., 0., 0.25);
        light.set_particles(&[effect], bounds()).unwrap();
        stage.until("screen pass", |s| s.iter(RenderSet::Scene).any(|(_, r)| r.order == DrawOrder::ScreenEffect));
        assert!(color(stage.draw().at(16, 16)) < -80);
    }
    light.change(|l| {
        l.material.flags = Material::LENS_FLARE | Material::SOLID;
        l.material.orientation = 101;
    });
    light.set_particles(&[square(0., 0.2, RED)], bounds()).unwrap();
    stage.until("flare", |s| s.iter(RenderSet::Scene).any(|(_, r)| r.order == DrawOrder::Transparent));
    assert!(color(stage.draw().at(16, 16)).abs() < 5);
    light.set_particles(&[square(0., 0.8, RED)], bounds()).unwrap();
    stage.until("visible flare", |_| light.is_there());
    assert!(color(stage.draw().at(16, 16)) > 80);
}
