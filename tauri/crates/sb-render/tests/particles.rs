//! Batches of particles in a scene. That they look as in the C# is tested in `src/particles/parity_tests.rs`.

mod common;
#[path = "common/stage.rs"]
mod stage;

use std::sync::Arc;

use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};
use sb_render::basic_shaders;
use sb_render::flver_geometry::VertexFormat;
use sb_render::gpu_core::{Gpu, ShaderKey};
use sb_render::mesh_proxies::MeshPart;
use sb_render::particles::{self, *};
use sb_render::scene_core::{DrawOrder, RenderSet};
use sb_settings::RenderFilter;
use sb_viewport::BoundingBox;
use stage::{Picture, Stage, BLACK, SIZE};
use wgpu::IndexFormat;

const RED: Vector4 = Vector4::new(1.0, 0.0, 0.0, 1.0);
const GREEN: Vector4 = Vector4::new(0.0, 1.0, 0.0, 1.0);
const ALL: BoundingBox = BoundingBox { min: Vector3::new(-1.0, -1.0, -1.0), max: Vector3::new(1.0, 1.0, 1.0) };

impl Stage {
    /// Makes what there is to change, and draws
    fn next(&mut self) -> Picture {
        self.queue.run(&mut self.scene, &self.resources);
        self.draw()
    }
}

fn stage(gpu: &Arc<Gpu>) -> Stage {
    Stage::with_shaders(gpu, RenderSet::Scene, &[particles::SHADERS])
}

/// Half as wide and high as the picture, without a texture or a spot
fn square(x: f32, y: f32, color: Vector4) -> Billboard {
    Billboard::from(&Sprite { center: Vector3::new(x, y, 0.5), color, ..Default::default() })
}

fn plain() -> BillboardMaterial {
    BillboardMaterial { is_plain: true, ..Default::default() }
}

#[test]
fn billboards_come_change_and_go() {
    let Some(gpu) = common::gpu() else { return };
    let mut stage = stage(&gpu);
    let quad = Quad::new(&stage.resources).unwrap();
    let batch = Billboards::new(&stage.meshes, quad.clone(), plain());
    stage.resources.geometry.flush();
    stage.until("it is there", |scene| scene.iter(RenderSet::Scene).count() == 1);
    assert!(batch.is_there());
    assert_eq!(stage.draw().at(8, 8), BLACK, "no particles");

    // x to the right and y up
    batch.set(vec![square(-0.5, 0.5, RED), square(0.5, -0.5, GREEN)], ALL);
    let picture = stage.next();
    let [red, green] = [picture.at(8, 8), picture.at(24, 24)];
    assert!(red[0] > 100 && red[1] < 50, "{red:?}");
    assert!(green[1] > 100 && green[0] < 50, "{green:?}");
    assert_eq!([picture.at(24, 8), picture.at(8, 24)], [BLACK; 2]);
    // A click goes through
    assert_eq!(stage.pick(8, 8), None);

    // More than there was room for, and the last one is on top
    let mut many = vec![square(-0.5, 0.5, GREEN); 200];
    many.push(square(-0.5, 0.5, RED));
    batch.set(many, ALL);
    let picture = stage.next();
    assert_eq!([picture.at(8, 8), picture.at(24, 24)], [red, BLACK]);
    assert_eq!(batch.count(), 201);

    batch.set_material(BillboardMaterial { brightness: 0.0, ..plain() });
    assert_eq!(stage.next().at(8, 8), BLACK, "another material with the same particles");
    batch.set_material(plain());
    batch.set_visible(false);
    assert_eq!(stage.next().at(8, 8), BLACK);
    batch.set_visible(true);
    assert_eq!(stage.next().at(8, 8), red);
    batch.set_filter(RenderFilter::Character, None);
    stage.next();
    let (_, renderable) = stage.scene.iter(RenderSet::Scene).next().unwrap();
    assert_eq!((renderable.filter, renderable.order), (RenderFilter::Character, DrawOrder::Transparent));

    assert_eq!(stage.count(RenderSet::Scene), 1);
    batch.set(Vec::new(), ALL);
    assert_eq!(stage.next().at(8, 8), BLACK);
    assert_eq!(batch.bounds(), BoundingBox { min: Vector3::ZERO, max: Vector3::ZERO });
    drop(batch);
    stage.until("it is gone", |scene| scene.iter(RenderSet::Scene).count() == 0);
}

#[test]
fn another_blending_needs_another_pipeline() {
    let Some(gpu) = common::gpu() else { return };
    let mut stage = stage(&gpu);
    let quad = Quad::new(&stage.resources).unwrap();
    let [below, above] = [(), ()].map(|()| Billboards::new(&stage.meshes, quad.clone(), plain()));
    stage.resources.geometry.flush();
    below.set(vec![square(0.0, 0.0, RED)], ALL);
    stage.until("the first", |scene| scene.iter(RenderSet::Scene).any(|(_, renderable)| renderable.visible));
    // Nearer, so it is drawn later
    let near = BoundingBox { min: Vector3::new(-1.0, -1.0, 0.9), max: Vector3::new(1.0, 1.0, 1.0) };
    above.set(vec![square(0.0, 0.0, GREEN)], near);
    let middle = stage.next().at(SIZE / 2, SIZE / 2);
    assert!(middle[1] > 100 && middle[0] < 50, "{middle:?}");

    above.set_material(BillboardMaterial { blend: ParticleBlend::Add, ..plain() });
    let is_both = |[red, green, _]: [u8; 3]| red > 100 && green > 100;
    // It looks as before until the pipeline is made
    let mut middle = middle;
    for _ in 0..2000 {
        middle = stage.next().at(SIZE / 2, SIZE / 2);
        if is_both(middle) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(is_both(middle), "{middle:?}");
}

#[test]
fn what_shows_the_scene_is_drawn_last() {
    let Some(gpu) = common::gpu() else { return };
    let mut stage = stage(&gpu);
    let quad = Quad::new(&stage.resources).unwrap();
    let colors = Billboards::new(&stage.meshes, quad.clone(), plain());
    let effect = BillboardEffect::Distortion { how: Distortion::Twist, normal_map: None, bulges: false };
    let twist = Billboards::new(&stage.meshes, quad, BillboardMaterial { effect, ..Default::default() });
    stage.resources.geometry.flush();
    colors.set(vec![square(-0.5, 0.0, RED), square(0.5, 0.0, GREEN)], ALL);
    // As far as half around, so that left and right change places in the middle
    let strength = Some(EffectStrength { intensity: 2.0, radius: 1.0, ..Default::default() });
    let sprite = Sprite { center: Vector3::new(0.0, 0.0, 0.9), strength, ..Default::default() };
    twist.set(vec![Billboard::from(&sprite)], ALL);
    stage.until("both", |scene| scene.iter(RenderSet::Scene).filter(|(_, renderable)| renderable.visible).count() == 2);
    let picture = stage.draw();
    let (left, right) = (picture.at(SIZE / 2 - 1, SIZE / 2), picture.at(SIZE / 2, SIZE / 2));
    assert!(left[1] > left[0] && right[0] > right[1], "{left:?} {right:?}");
}

#[test]
fn models_are_opaque_if_their_material_is() {
    let Some(gpu) = common::gpu() else { return };
    let mut stage = stage(&gpu);
    // A triangle over the lower left of a square from -0.5 to 0.5
    let layout = VertexFormat::Standard.layout();
    let mut vertices = Vec::new();
    for [x, y] in [[-0.5f32, -0.5], [0.5, -0.5], [-0.5, 0.5]] {
        let mut vertex = [x, y, 0.0].map(f32::to_le_bytes).concat();
        vertex.resize(layout.stride as usize, 0);
        vertices.extend(vertex);
    }
    let indices = [0u16, 1, 2].map(u16::to_le_bytes).concat();
    let geometry = Arc::new(stage.resources.geometry.add(vertices, layout.stride, indices).unwrap());
    let mut part = MeshPart::new(ShaderKey::new("FlverShader"), geometry.clone(), layout, IndexFormat::Uint16, ALL);
    part.local_transform = Matrix4x4::from_translation(Vector3::new(0.0, 0.0, 0.5));
    let batch = ModelParticles::new(&stage.meshes, ModelShape::new(part.into()).unwrap(), ModelMaterial::default());
    stage.resources.geometry.flush();
    let at = |x: f32, z: f32, color: Vector4| ModelParticle {
        world: Matrix4x4::from_translation(Vector3::new(x, 0.0, z)),
        color,
        uv_offset: Vector2::ZERO,
        frame: 0.0,
    };
    // The nearer one comes first, and hides the other
    batch.set(vec![at(-0.5, 0.2, RED), at(-0.5, 0.0, GREEN), at(0.5, 0.0, GREEN)], ALL);
    stage.until("they are there", |scene| scene.iter(RenderSet::Scene).any(|(_, renderable)| renderable.visible));
    let picture = stage.draw();
    let [left, right] = [picture.at(4, 20), picture.at(20, 20)];
    assert!(left[0] > 100 && left[1] < 50, "{left:?}");
    assert!(right[1] > 100 && right[0] < 50, "{right:?}");
    assert_eq!(picture.at(14, 9), BLACK);

    // A sky has no UVs
    let sky = MeshPart::new(
        ShaderKey::new(basic_shaders::SHADERS[0].0),
        geometry,
        VertexFormat::Sky.layout(),
        IndexFormat::Uint16,
        ALL,
    );
    assert!(ModelShape::new(sky.into()).is_none());
}
