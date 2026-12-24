//! That what is in a scene is drawn, with the right pipelines and data, while other threads change it and other viewports
//! draw from the same memory. `src/scene_core/parity_tests.rs` has what can be compared with the C#.
//!
//! The camera does nothing here: x and y go from -1 to 1 over the picture, and what has the larger z is in front. Most
//! pictures are a grid with one object in each pixel.

mod common;

use std::collections::HashSet;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::{assert_image, gpu, open};
use sb_io::{Matrix4x4, Vector3};
use sb_render::gpu_core::*;
use sb_render::scene_core::*;
use sb_render::textures::{TableSizes, TextureTables};
use sb_settings::{RenderFilter, ViewportSettings};
use sb_viewport::{BoundingBox, Frustum};
use wgpu::util::DeviceExt;
use wgpu::{BindGroup, BindGroupLayout, IndexFormat, ShaderStages, TextureFormat};

const COLOR: TextureFormat = TextureFormat::Rgba8Unorm;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;
const TIMEOUT: Duration = Duration::from_secs(60);

const FILES: ShaderFiles = &[(
    "Test.wgsl",
    "#include \"InstanceData.wgsl\"
    #include \"TexturePools.wgsl\"
    struct Picked { entity: atomic<u32> }

    @id(0) override variant: u32 = 0;
    @group(0) @binding(0) var<uniform> view: mat4x4<f32>;
    @group(0) @binding(1) var behind: texture_2d<f32>;
    @group(4) @binding(0) var<storage, read> materials: array<vec4<f32>>;
    @group(5) @binding(0) var linearSampler: sampler;
    @group(6) @binding(0) var<storage, read_write> picked: Picked;
    @group(7) @binding(0) var<storage, read> bones: array<mat4x4<f32>>;

    struct Varyings {
        @builtin(position) position: vec4<f32>,
        @location(0) @interpolate(flat) colour: vec4<f32>,
        @location(1) @interpolate(flat) entity: u32,
    }

    @vertex fn vs_main(@location(0) position: vec3<f32>, @builtin(instance_index) index: u32) -> Varyings {
        let instance = idata[index];
        let world = instance.world * bones[instance.materialID.y] * vec4<f32>(position, 1.0);
        var colour = materials[instance.materialID.x & 0x7FFFFFFFu];
        if any(instance.lighting.zw != vec2<u32>(0u)) {
            colour *= vec4<f32>(unpack2x16float(instance.lighting.z), unpack2x16float(instance.lighting.w));
        }
        colour.a *= 1.0 - bitcast<f32>(instance.lighting.y);
        return Varyings(view * world, colour, instance.materialID.w);
    }

    @fragment fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
        let white = SampleTextureLevel(3u, linearSampler, vec2<f32>(0.5), 0.0);
        switch variant {
            case 1u: { return in.colour.bgra * white; }
            case 2u: { return vec4<f32>(1.0 - textureLoad(behind, vec2<u32>(in.position.xy), 0).rgb, 1.0); }
            case 3u: { atomicStore(&picked.entity, in.entity); return in.colour; }
            case 4u: { return vec4<f32>(1.0, 0.0, 0.0, 1.0); }
            case 5u: { return vec4<f32>(0.0, 1.0, 0.0, 1.0); }
            case 6u: { return vec4<f32>(0.0, 0.0, 1.0, 1.0); }
            default: { return in.colour * white; }
        }
    }",
)];

const BGRA: u32 = 1;
const INVERTED: u32 = 2;
const PICKING: u32 = 3;
const RED: u32 = 4;
const GREEN: u32 = 5;
const BLUE: u32 = 6;

fn sizes() -> SceneSizes {
    let textures = TableSizes { textures: 64, cubes: 4, volumes: 4, fill_up: false };
    // They have to grow
    SceneSizes { instances: 1 << 12, grass: 96 * 100, materials: 1 << 10, bones: 1 << 10, textures }
}

struct Mesh {
    slot: GeometrySlot,
    stride: u64,
    format: IndexFormat,
    indices: u32,
}

/// All that is needed to draw a scene, for more than one thread
struct Stage {
    gpu: Arc<Gpu>,
    resources: Arc<SceneResources>,
    view_layout: BindGroupLayout,
    picking_layout: BindGroupLayout,
    view: wgpu::Buffer,
    picked: wgpu::Buffer,
    picking: BindGroup,
    /// Not the first, so that shaders have to find it
    bone: BufferSlot,
    square: Mesh,
}

/// Something in a scene, with its instance and its material
struct Object {
    id: RenderableId,
    _slots: [BufferSlot; 2],
}

impl Stage {
    fn new(gpu: &Arc<Gpu>) -> Arc<Self> {
        let resources = SceneResources::new(gpu, sizes(), &[FILES]).unwrap();
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let buffer = |ty| wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let view_layout = resources.pipelines.layout(
            "view",
            &[
                entry(0, ShaderStages::VERTEX, buffer(wgpu::BufferBindingType::Uniform)),
                entry(
                    1,
                    ShaderStages::FRAGMENT,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        );
        let storage = buffer(wgpu::BufferBindingType::Storage { read_only: false });
        let picking_layout = resources.pipelines.layout("picking", &[entry(0, ShaderStages::FRAGMENT, storage)]);
        let filled = |bytes: &[u8], usage| {
            let usage = usage | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST;
            gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytes, usage })
        };
        let view = filled(&matrix_bytes(&Matrix4x4::IDENTITY), wgpu::BufferUsages::UNIFORM);
        let picked = filled(&u32::MAX.to_le_bytes(), wgpu::BufferUsages::STORAGE);
        let picking = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &picking_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: picked.as_entire_binding() }],
        });
        let first = resources.bones.allocate(64, 64).unwrap();
        let bone = resources.bones.allocate(64, 64).unwrap();
        drop(first);
        bone.write(&matrix_bytes(&Matrix4x4::IDENTITY));
        let corners = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        // Something in front of it, so that its first vertex and index aren't 0
        let _before = mesh(&resources, &corners, 3, IndexFormat::Uint16, &[0, 1, 2]);
        let square = mesh(&resources, &corners, 3, IndexFormat::Uint16, &[0, 1, 2, 0, 2, 3]);
        resources.geometry.flush();
        Arc::new(Self { gpu: gpu.clone(), resources, view_layout, picking_layout, view, picked, picking, bone, square })
    }

    fn desc(&self, variant: u32, stride: u64) -> RenderPipelineDesc {
        let layouts = self.resources.layouts(&self.view_layout, &self.picking_layout);
        RenderPipelineDesc {
            constants: Constants::new().with(0, variant),
            vertices: Some(VertexLayout {
                stride,
                step: wgpu::VertexStepMode::Vertex,
                attributes: wgpu::vertex_attr_array![0 => Float32x3].to_vec(),
            }),
            depth: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            targets: vec![Some(wgpu::ColorTargetState {
                format: COLOR,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            ..RenderPipelineDesc::new(ShaderKey::new("Test"), layouts, COLOR)
        }
    }

    fn pipeline(&self, variant: u32, mesh: &Mesh) -> wgpu::RenderPipeline {
        self.resources.pipelines.render(&self.desc(variant, mesh.stride)).unwrap()
    }

    /// Room for one more object, and what it is drawn as. Only its entity is missing in the instance.
    fn object(&self, mesh: &Mesh, world: Matrix4x4, colour: [f32; 4]) -> (Renderable, InstanceData, [BufferSlot; 2]) {
        let instance = self.resources.instances.allocate(InstanceData::SIZE, InstanceData::SIZE).unwrap();
        let material = self.resources.materials.allocate(16, 16).unwrap();
        material.write(&colour.map(f32::to_le_bytes).concat());
        let data =
            InstanceData { material: material.index(16), first_bone: self.bone.index(64), ..InstanceData::new(world) };
        let instances = Instances::all_in(InstancePool::Meshes, &instance);
        let draw = MeshDraw::new(&mesh.slot, mesh.stride, mesh.format, 0..mesh.indices, instances).unwrap();
        let unit = Vector3::new(1.0, 1.0, 0.0);
        let bounds = BoundingBox::new(-unit, unit).transform(&world);
        (Renderable::new(bounds, draw, self.pipeline(0, mesh).into()), data, [instance, material])
    }

    /// Puts something into the scene
    fn add(
        &self,
        scene: &mut RenderScene,
        mesh: &Mesh,
        world: Matrix4x4,
        colour: [f32; 4],
        change: impl FnOnce(&mut Renderable),
    ) -> Object {
        let (mut renderable, data, [instance, material]) = self.object(mesh, world, colour);
        change(&mut renderable);
        let id = scene.add(RenderSet::Scene, renderable);
        instance.write(&InstanceData { entity: id.entity(), ..data }.to_bytes());
        Object { id, _slots: [instance, material] }
    }

    /// Draws a list in one pass for each part, and gives the picture after each
    fn draw(&self, list: &DrawList, groups: &SharedGroups, size: u32) -> [Image; 3] {
        let picture = Picture::new(self, size);
        [Part::Opaque, Part::Transparent, Part::ScreenEffects].map(|part| {
            picture.pass(self, list, groups, part);
            read_texture(&self.gpu, &picture.target).unwrap()
        })
    }
}

struct Picture {
    target: wgpu::Texture,
    behind: wgpu::Texture,
    depth: wgpu::TextureView,
    group: BindGroup,
}

impl Picture {
    fn new(stage: &Stage, size: u32) -> Self {
        let texture = |format| {
            stage.gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let [target, behind] = [texture(COLOR), texture(COLOR)];
        let group = stage.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &stage.view_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: stage.view.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&behind.create_view(&Default::default())),
                },
            ],
        });
        Self { target, behind, depth: texture(DEPTH).create_view(&Default::default()), group }
    }

    /// Copies what is there, for screen effects, and draws a part over it
    fn pass(&self, stage: &Stage, list: &DrawList, groups: &SharedGroups, part: Part) {
        let mut encoder = stage.gpu.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(self.target.as_image_copy(), self.behind.as_image_copy(), self.target.size());
        {
            let begins = matches!(part, Part::All | Part::Opaque);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.target.create_view(&Default::default()),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if begins { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: if begins { wgpu::LoadOp::Clear(0.0) } else { wgpu::LoadOp::Load },
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.group, &[]);
            pass.set_bind_group(6, &stage.picking, &[]);
            list.record(&mut pass, groups, part);
        }
        stage.gpu.queue.submit([encoder.finish()]);
    }
}

fn matrix_bytes(matrix: &Matrix4x4) -> [u8; 64] {
    let rows = matrix.rows().map(|row| [row.x, row.y, row.z, row.w].map(f32::to_le_bytes).concat());
    rows.concat().try_into().unwrap()
}

/// A mesh whose vertices have `floats` numbers, of which the first three are the place
fn mesh(resources: &SceneResources, places: &[[f32; 3]], floats: usize, format: IndexFormat, indices: &[u32]) -> Mesh {
    let vertex = |place: &[f32; 3]| {
        let mut vertex = vec![9.0; floats];
        vertex[..3].copy_from_slice(place);
        vertex.into_iter().flat_map(f32::to_le_bytes).collect::<Vec<u8>>()
    };
    let bytes = match format {
        IndexFormat::Uint16 => indices.iter().flat_map(|&index| (index as u16).to_le_bytes()).collect(),
        IndexFormat::Uint32 => indices.iter().flat_map(|index| index.to_le_bytes()).collect(),
    };
    let stride = floats as u64 * 4;
    let slot = resources.geometry.add(places.iter().flat_map(vertex).collect(), stride, bytes).unwrap();
    Mesh { slot, stride, format, indices: indices.len() as u32 }
}

fn place(x: f32, y: f32, z: f32, half: f32) -> Matrix4x4 {
    Matrix4x4::from_scale(Vector3::new(half, half, 1.0)) * Matrix4x4::from_translation(Vector3::new(x, y, z))
}

/// Where a pixel of a picture is, counted from the left and then down
fn cell(index: u32, size: u32) -> Matrix4x4 {
    let at = |pixel: u32| (pixel as f32 + 0.5) * 2.0 / size as f32 - 1.0;
    place(at(index % size), -at(index / size), 0.5, 0.8 / size as f32)
}

/// Another one for each number below 65,536
fn colour(number: u32) -> [f32; 4] {
    [number % 256, number / 256, 200, 255].map(|value| value as f32 / 255.0)
}

fn pixels(image: &Image) -> Vec<[u8; 4]> {
    image.bytes.as_chunks().0.to_vec()
}

fn bytes_of(number: u32) -> [u8; 4] {
    [number as u8, (number / 256) as u8, 200, 255]
}

fn view(look: Look) -> View {
    View {
        frustum: Frustum::new(&Matrix4x4::IDENTITY),
        eye: Vector3::new(0.0, 0.0, 2.0),
        culling: true,
        depth_prepass: false,
        look,
    }
}

/// Lists a set and gives the picture of all of it
fn picture(stage: &Stage, scene: &RenderScene, look: Look, size: u32) -> Vec<[u8; 4]> {
    let mut list = DrawList::new(&stage.gpu);
    scene.list_view(RenderSet::Scene, &view(look), &mut list);
    let groups = stage.resources.update();
    pixels(&stage.draw(&list, &groups, size)[2])
}

#[test]
fn a_small_scene_is_drawn_in_order() {
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu);
    let resources = &stage.resources;
    let top = [0.0, 1.0, 0.0];
    // Other vertices, and 32-bit indices that begin somewhere in the mesh
    let triangle = mesh(
        resources,
        &[[9.0, 9.0, 0.0], [-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], top],
        5,
        IndexFormat::Uint32,
        &[0, 0, 0, 1, 2, 3, 1, 2, 0],
    );
    // In the same buffers, with 16-bit indices
    let corners = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
    let square = mesh(resources, &corners, 3, IndexFormat::Uint16, &[0, 1, 2, 0, 2, 3]);
    resources.geometry.flush();
    assert_eq!(square.slot.batch(), triangle.slot.batch());
    let mut scene = RenderScene::new();
    let mut list = DrawList::new(&stage.gpu);
    let mut objects = Vec::new();

    // In front of each other, and added in the wrong order. The glass nearer to the eye is over the other.
    let is_glass = |renderable: &mut Renderable| renderable.order = DrawOrder::Transparent;
    objects.push(stage.add(&mut scene, &stage.square, place(-0.1, 0.1, 0.8, 0.4), [0.0, 0.0, 1.0, 0.5], is_glass));
    objects.push(stage.add(&mut scene, &stage.square, place(0.2, 0.3, 0.7, 0.4), [1.0, 1.0, 0.0, 0.5], is_glass));
    objects.push(stage.add(&mut scene, &square, place(-0.4, -0.3, 0.5, 0.4), [0.0, 0.6, 0.2, 1.0], |_| {}));
    let blue = stage.pipeline(BGRA, &square);
    objects.push(stage.add(&mut scene, &square, place(0.0, 0.0, 0.1, 0.9), [0.5, 0.3, 0.2, 1.0], |renderable| {
        renderable.pipelines.main = blue
    }));

    // Two instances of the triangle, one of them turned, tinted and faded
    let turned = Matrix4x4::from_rotation_z(2.0) * place(0.6, 0.6, 0.6, 0.25);
    let (mut two, data, [_single, _material]) = stage.object(&triangle, turned, [1.0, 1.0, 1.0, 1.0]);
    two.pipelines.main = stage.pipeline(0, &triangle);
    let both = resources.instances.allocate(2 * InstanceData::SIZE, InstanceData::SIZE).unwrap();
    let instances = Instances::all_in(InstancePool::Meshes, &both);
    two.mesh = MeshDraw::new(&triangle.slot, triangle.stride, triangle.format, 3..6, instances).unwrap();
    two.bounds = BoundingBox::new(Vector3::new(-1.0, -1.0, 0.0), Vector3::new(1.0, 1.0, 1.0));
    scene.add(RenderSet::Scene, two);
    let tint = InstanceData::pack_tint([1.0, 0.25, 0.0, 1.0]);
    let second = InstanceData { world: place(0.6, -0.6, 0.6, 0.3), tint, fade: 0.25, ..data };
    both.write(&[data.to_bytes(), second.to_bytes()].concat());

    // Outside of the picture, and hidden
    objects.push(stage.add(&mut scene, &stage.square, place(5.0, 0.0, 0.5, 0.5), [1.0; 4], |_| {}));
    objects.push(stage.add(&mut scene, &stage.square, place(0.0, 0.0, 0.9, 0.5), [1.0; 4], |renderable| {
        renderable.visible = false;
    }));

    scene.list_view(RenderSet::Scene, &view(Look::Shaded), &mut list);
    let groups = resources.update();
    let [opaque, _, all] = stage.draw(&list, &groups, 64);
    assert_eq!((list.draws(), list.batches()), (5, 4));
    assert!(!list.is_empty(Part::Opaque) && !list.is_empty(Part::Transparent) && list.is_empty(Part::ScreenEffects));
    assert_image("scene_core/opaque", &opaque, 2);
    assert_image("scene_core/scene", &all, 2);
}

#[test]
fn a_list_is_split_where_the_picture_is_copied() {
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu);
    let mut scene = RenderScene::new();
    let mut list = DrawList::new(&stage.gpu);
    let inverted = stage.pipeline(INVERTED, &stage.square);
    let full = place(0.0, 0.0, 0.5, 1.0);
    let mut add = |colour: [f32; 4], order: DrawOrder| {
        stage.add(&mut scene, &stage.square, full, colour, |renderable| {
            renderable.order = order;
            if order == DrawOrder::ScreenEffect {
                renderable.pipelines.main = inverted.clone();
            }
        })
    };
    let _all = [
        add([0.0, 0.0, 0.0, 0.5], DrawOrder::OnTop),
        add([1.0, 1.0, 1.0, 1.0], DrawOrder::ScreenEffect),
        add([1.0, 1.0, 1.0, 0.5], DrawOrder::Transparent),
        add([1.0, 0.0, 0.0, 1.0], DrawOrder::BeforeTransparent),
        add([0.0, 1.0, 0.0, 1.0], DrawOrder::Opaque),
    ];
    scene.list_view(RenderSet::Scene, &view(Look::Shaded), &mut list);
    let groups = stage.resources.update();
    let images = stage.draw(&list, &groups, 1).map(|image| pixels(&image)[0]);
    // White over red, then what that isn't, and half of it
    let expected = [[0, 255, 0, 255], [255, 128, 128, 255], [0, 64, 64, 255]];
    for (image, expected) in images.iter().zip(expected) {
        assert!(image.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1), "{images:?}");
    }
    // The pipeline is the same up to the effect, but the copies come in between
    assert_eq!((list.draws(), list.batches()), (5, 4));
}

/// The C# drops all that comes after 1,000 batches
#[test]
fn thousands_of_batches_are_all_drawn() {
    const SIZE: u32 = 50;
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu);
    let mut scene = RenderScene::new();
    let pipelines = [0, BGRA].map(|variant| stage.pipeline(variant, &stage.square));
    let shadows = [RED, GREEN].map(|variant| stage.pipeline(variant, &stage.square));
    let mut objects = Vec::new();
    for index in 0..SIZE * SIZE {
        objects.push(stage.add(&mut scene, &stage.square, cell(index, SIZE), colour(index), |renderable| {
            renderable.pipelines.main = pipelines[index as usize % 2].clone();
            renderable.pipelines.shadow = Some(shadows[index as usize / 2 % 2].clone());
            renderable.order = DrawOrder::BeforeTransparent;
        }));
    }
    let expected: Vec<[u8; 4]> = (0..SIZE * SIZE)
        .map(|index| {
            let [r, g, b, a] = bytes_of(index);
            if index % 2 == 1 {
                [b, g, r, a]
            } else {
                [r, g, b, a]
            }
        })
        .collect();

    let mut list = DrawList::new(&stage.gpu);
    let mut draw = |scene: &RenderScene, batches: usize| {
        scene.list_view(RenderSet::Scene, &view(Look::Shaded), &mut list);
        assert_eq!((list.draws(), list.batches()), (expected.len(), batches));
        let groups = stage.resources.update();
        let [_, _, image] = stage.draw(&list, &groups, SIZE);
        assert!(pixels(&image) == expected, "{batches} batches");
    };
    draw(&scene, 2_500);
    // The same in any order, and so in two batches
    for object in &objects {
        scene.update(object.id, |renderable| renderable.order = DrawOrder::Opaque);
    }
    draw(&scene, 2);
    // Fewer afterwards, in the same buffer
    for (index, object) in objects.iter().enumerate() {
        scene.update(object.id, |renderable| {
            renderable.order = if index < 20 { DrawOrder::BeforeTransparent } else { DrawOrder::Opaque };
        });
    }
    draw(&scene, 22);
    // Shadows are drawn in the order of their own pipelines
    scene.list_shadow_casters(&[view(Look::Shaded).frustum], true, std::slice::from_mut(&mut list));
    assert_eq!((list.draws(), list.batches()), (expected.len(), 2));
}

#[test]
fn a_slot_can_be_given_out_again_before_a_list_is_drawn() {
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu);
    let mut scene = RenderScene::new();
    let mut list = DrawList::new(&stage.gpu);
    let selects = |number| move |renderable: &mut Renderable| renderable.selects = Some(SelectableId(number));
    let old = stage.add(&mut scene, &stage.square, cell(0, 2), colour(1), selects(1));
    scene.list_view(RenderSet::Scene, &view(Look::Shaded), &mut list);
    let moment = scene.moment();
    let groups = stage.resources.update();
    assert_eq!(scene.picked(old.id.entity(), moment), Some(SelectableId(1)));

    assert!(scene.remove(old.id));
    assert_eq!(scene.picked(old.id.entity(), moment), None);
    let new = stage.add(&mut scene, &stage.square, cell(3, 2), colour(2), selects(2));
    assert_eq!(new.id.entity(), old.id.entity());
    // The list is of the scene as it was
    let [_, _, image] = stage.draw(&list, &groups, 2);
    let black = [0, 0, 0, 255];
    assert_eq!(pixels(&image), [bytes_of(1), black, black, black]);

    // What was clicked on is gone, and isn't taken for what has its slot
    assert_eq!(scene.picked(old.id.entity(), moment), None);
    assert_eq!(scene.picked(new.id.entity(), scene.moment()), Some(SelectableId(2)));
    assert!(!scene.remove(old.id) && !scene.update(old.id, |_| panic!("it is another one")));
    assert!(scene.get(old.id).is_none() && scene.get(new.id).is_some());
    assert_eq!(scene.iter(RenderSet::Scene).map(|(id, _)| id).collect::<Vec<_>>(), [new.id]);
    drop(old);
    assert_eq!(picture(&stage, &scene, Look::Shaded, 2), [black, black, black, bytes_of(2)]);
}

/// Adds, removes, moves, hides and clicks at random, and compares what is there with a plain list of it after each step
#[test]
fn any_order_of_changes_leaves_what_it_should() {
    const SIZE: u32 = 8;
    struct Known {
        object: Object,
        set: RenderSet,
        number: u32,
        cell: u32,
        is_visible: bool,
    }
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu);
    let mut scene = RenderScene::new();
    let (mut known, mut gone): (Vec<Known>, Vec<RenderableId>) = Default::default();
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 32) as usize % below
    };
    let mut clicked: Vec<(u32, Moment, RenderableId)> = Vec::new();

    for step in 0..2000_u32 {
        let at = random(known.len().max(1));
        match random(10) {
            0..=3 if known.len() < 48 => {
                let set = [RenderSet::Scene, RenderSet::Overlay][random(2)];
                let free: Vec<u32> = (0..SIZE * SIZE).filter(|cell| known.iter().all(|it| it.cell != *cell)).collect();
                let place = free[random(free.len())];
                let (mut renderable, data, [instance, material]) =
                    stage.object(&stage.square, cell(place, SIZE), colour(step));
                renderable.selects = Some(SelectableId(step.into()));
                let id = scene.add(set, renderable);
                instance.write(&InstanceData { entity: id.entity(), ..data }.to_bytes());
                let object = Object { id, _slots: [instance, material] };
                known.push(Known { object, set, number: step, cell: place, is_visible: true });
            }
            4..=6 if !known.is_empty() => {
                let Known { object, .. } = known.swap_remove(at);
                assert!(scene.remove(object.id));
                gone.push(object.id);
            }
            7 if !known.is_empty() => {
                let it = &mut known[at];
                it.is_visible = !it.is_visible;
                assert!(scene.update(it.object.id, |renderable| renderable.visible = it.is_visible));
            }
            8 if !known.is_empty() => {
                let id = known[at].object.id;
                clicked.push((id.entity(), scene.moment(), id));
            }
            _ => {}
        }

        for set in [RenderSet::Scene, RenderSet::Overlay] {
            let there: HashSet<RenderableId> = scene.iter(set).map(|(id, _)| id).collect();
            assert_eq!(there, known.iter().filter(|it| it.set == set).map(|it| it.object.id).collect(), "{step}");
        }
        for (entity, moment, id) in &clicked {
            let number = known.iter().find(|it| it.object.id == *id).map(|it| SelectableId(it.number.into()));
            assert_eq!(scene.picked(*entity, *moment), number, "{step}");
        }
        for id in gone.iter().rev().take(20) {
            assert!(scene.get(*id).is_none() && !scene.remove(*id), "{step}");
        }
        if step % 100 != 99 {
            continue;
        }
        let groups = stage.resources.update();
        for set in [RenderSet::Scene, RenderSet::Overlay] {
            let mut list = DrawList::new(&stage.gpu);
            scene.list_view(set, &view(Look::Shaded), &mut list);
            let mut expected = vec![[0, 0, 0, 255]; (SIZE * SIZE) as usize];
            for it in known.iter().filter(|it| it.set == set && it.is_visible) {
                expected[it.cell as usize] = bytes_of(it.number);
            }
            assert_eq!(pixels(&stage.draw(&list, &groups, SIZE)[2]), expected, "{step} {set:?}");
        }
    }
    assert!(gone.len() > 400 && clicked.len() > 100);
}

#[test]
fn each_look_and_pass_has_its_pipeline() {
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu);
    let mut scene = RenderScene::new();
    let special = |variant| Some(stage.pipeline(variant, &stage.square));
    // The first pixel has all pipelines, the second only what it needs, and the others are left out somewhere
    let all = stage.add(&mut scene, &stage.square, cell(0, 2), colour(10), |renderable| {
        renderable.selects = Some(SelectableId(7));
        renderable.pipelines.picking = special(PICKING);
        renderable.pipelines.shadow = special(RED);
        renderable.pipelines.depth = special(GREEN);
    });
    let _plain = stage.add(&mut scene, &stage.square, cell(1, 2), colour(11), |renderable| renderable.can_glow = true);
    let _hidden = stage.add(&mut scene, &stage.square, cell(2, 2), colour(12), |renderable| {
        renderable.hidden_in_wireframe = true;
        renderable.pipelines.shadow = special(BLUE);
        renderable.pipelines.depth = special(BLUE);
        renderable.selects = Some(SelectableId(8));
    });
    let _prepass = stage.add(&mut scene, &stage.square, cell(3, 2), colour(13), |renderable| {
        renderable.order = DrawOrder::DepthPrepass;
    });
    let black = [0, 0, 0, 255];
    let [ten, eleven, twelve, thirteen] = [10, 11, 12, 13].map(bytes_of);
    let (red, green, blue) = ([255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]);

    assert_eq!(picture(&stage, &scene, Look::Shaded, 2), [ten, eleven, twelve, black]);
    assert_eq!(picture(&stage, &scene, Look::Wireframe, 2), [ten, eleven, black, black]);

    let entity = || u32::from_le_bytes(read_buffer(&stage.gpu, &stage.picked, 0..4).unwrap().try_into().unwrap());
    assert_eq!((entity(), scene.picked(entity(), scene.moment())), (u32::MAX, None));
    assert_eq!(picture(&stage, &scene, Look::Picking, 2), [ten, eleven, twelve, black]);
    assert_eq!(entity(), all.id.entity());
    assert_eq!(scene.picked(entity(), scene.moment()), Some(SelectableId(7)));

    let everywhere = Frustum::new(&Matrix4x4::IDENTITY);
    let nowhere = Frustum::new(&Matrix4x4::from_translation(Vector3::new(5.0, 0.0, 0.0)));
    let mut lists: Vec<DrawList> = (0..4).map(|_| DrawList::new(&stage.gpu)).collect();
    let draw = |list: &DrawList| pixels(&stage.draw(list, &stage.resources.update(), 2)[2]);
    scene.list_shadow_casters(&[everywhere; 4], true, &mut lists);
    assert!(lists.iter().all(|list| draw(list) == [red, black, blue, black]));
    scene.list_shadow_casters(&[nowhere, everywhere], true, &mut lists);
    assert_eq!(lists.iter().map(DrawList::draws).collect::<Vec<_>>(), [0, 2, 0, 0]);
    scene.list_shadow_casters(&[nowhere], false, &mut lists);
    assert_eq!(lists.iter().map(DrawList::draws).collect::<Vec<_>>(), [2, 0, 0, 0]);

    let list = &mut lists[0];
    scene.list_depth_casters(&everywhere, RenderFilter::All, &HashSet::new(), list);
    assert_eq!(draw(list), [green, black, blue, black]);
    scene.list_depth_casters(&everywhere, RenderFilter::All, &HashSet::from([SelectableId(8)]), list);
    assert_eq!(draw(list), [green, black, black, black]);
    scene.list_depth_casters(&nowhere, RenderFilter::All, &HashSet::new(), list);
    assert_eq!(list.draws(), 0);

    scene.list_view(RenderSet::Scene, &View { depth_prepass: true, ..view(Look::Shaded) }, list);
    assert!(list.can_glow());
    assert_eq!(draw(list), [ten, eleven, twelve, thirteen]);
    scene.list_view(RenderSet::Overlay, &view(Look::Shaded), list);
    assert!(!list.can_glow() && list.is_empty(Part::All));
    // The overlay is the same in the wireframe view
    let (mut gizmo, data, [instance, _material]) = stage.object(&stage.square, cell(1, 2), colour(14));
    gizmo.hidden_in_wireframe = true;
    gizmo.selects = Some(SelectableId(9));
    let gizmo = scene.add(RenderSet::Overlay, gizmo);
    instance.write(&InstanceData { entity: gizmo.entity(), ..data }.to_bytes());
    scene.list_view(RenderSet::Overlay, &view(Look::Wireframe), list);
    assert_eq!(draw(list), [black, bytes_of(14), black, black]);
    assert_ne!(gizmo.entity(), all.id.entity());
    assert_eq!(scene.picked(gizmo.entity(), scene.moment()), Some(SelectableId(9)));

    let signature = scene.shadow_caster_signature();
    assert_eq!(scene.shadow_caster_signature(), signature);
    scene.update(all.id, |renderable| renderable.bounds.max.y += 1.0);
    assert_ne!(scene.shadow_caster_signature(), signature);
}

#[test]
fn wireframes_are_made_when_they_are_first_shown() {
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu);
    let mut scene = RenderScene::new();
    let (changes, mut queue) = scene_changes();
    let (wake, woken) = mpsc::channel();
    changes.wake_with(move || _ = wake.send(()));
    let wireframe = |variant| Some(Arc::new(stage.desc(variant, stage.square.stride)));
    let objects: Vec<Object> = [Some(RED), Some(RED), Some(GREEN), None]
        .into_iter()
        .zip(0..)
        .map(|(variant, index)| {
            stage.add(&mut scene, &stage.square, cell(index, 2), colour(index), |renderable| {
                renderable.pipelines.wireframe = variant.and_then(wireframe);
            })
        })
        .collect();
    let plain = [0, 1, 2, 3].map(bytes_of);
    let (red, green, blue) = ([255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]);
    assert_eq!(picture(&stage, &scene, Look::Wireframe, 2), plain);
    assert!(!stage.resources.pipelines.is_building());

    let mut frame_until = |scene: &mut RenderScene, expected: [[u8; 4]; 4]| {
        let begun = Instant::now();
        loop {
            queue.run(scene, &stage.resources);
            scene.request_wireframes(&stage.resources.pipelines, &changes);
            let picture = picture(&stage, scene, Look::Wireframe, 2);
            if picture == expected {
                return;
            }
            assert!(begun.elapsed() < TIMEOUT, "{picture:?} isn't {expected:?}");
            woken.recv_timeout(TIMEOUT).unwrap();
        }
    };
    frame_until(&mut scene, [red, red, green, plain[3]]);
    // Another one later on, and one less
    scene.update(objects[1].id, |renderable| renderable.pipelines.wireframe = wireframe(BLUE));
    scene.update(objects[2].id, |renderable| renderable.pipelines.wireframe = None);
    scene.update(objects[0].id, |renderable| renderable.can_glow = true);
    frame_until(&mut scene, [red, blue, plain[2], plain[3]]);
    assert_eq!(picture(&stage, &scene, Look::Shaded, 2), plain);

    // One that is ready only when another one is wanted
    while woken.try_recv().is_ok() {}
    scene.update(objects[0].id, |renderable| renderable.pipelines.wireframe = wireframe(BGRA));
    scene.request_wireframes(&stage.resources.pipelines, &changes);
    scene.update(objects[0].id, |renderable| renderable.pipelines.wireframe = wireframe(GREEN));
    scene.request_wireframes(&stage.resources.pipelines, &changes);
    woken.recv_timeout(TIMEOUT).unwrap();
    assert!(queue.run(&mut scene, &stage.resources).changed);
    assert_eq!(picture(&stage, &scene, Look::Wireframe, 2), [green, blue, plain[2], plain[3]]);
}

#[test]
fn grass_has_instances_of_its_own() {
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu);
    let mut scene = RenderScene::new();
    let _mesh = stage.add(&mut scene, &stage.square, cell(0, 4), colour(1), |_| {});
    let (mut renderable, data, [_unused, _material]) = stage.object(&stage.square, cell(5, 4), colour(5));
    assert!(stage.resources.update().grass.is_none());

    let pool = stage.resources.grass().unwrap();
    assert!(!pool.has_changes());
    let _before = pool.try_allocate(InstanceData::SIZE, InstanceData::SIZE).unwrap();
    let blades = pool.try_allocate(3 * InstanceData::SIZE, InstanceData::SIZE).unwrap();
    let each = [5, 10, 15].map(|index| InstanceData { world: cell(index, 4), ..data }.to_bytes());
    blades.write(&each.concat());
    let instances = Instances::all_in(InstancePool::Grass, &blades);
    assert_eq!(instances, Instances { pool: InstancePool::Grass, first: 1, count: 3 });
    renderable.mesh.set_instances(instances);
    renderable.bounds = BoundingBox::new(Vector3::splat(-1.0), Vector3::splat(1.0));
    scene.add(RenderSet::Scene, renderable);
    // It has a limit
    assert!(pool.try_allocate(100 * InstanceData::SIZE, InstanceData::SIZE).is_none());
    assert!(pool.has_changes());

    let expected: Vec<_> = (0..16)
        .map(|index| match index {
            0 => bytes_of(1),
            5 | 10 | 15 => bytes_of(5),
            _ => [0, 0, 0, 255],
        })
        .collect();
    assert_eq!(picture(&stage, &scene, Look::Shaded, 4), expected);
}

/// An object that a thread adds to a grid, and that some later change can still find
type Grid = Arc<Mutex<Vec<Option<Object>>>>;

fn grid(size: u32) -> Grid {
    Arc::new(Mutex::new((0..size * size).map(|_| None).collect()))
}

/// The change that puts an object in a pixel, in place of what was there
fn put(
    stage: &Arc<Stage>,
    grid: &Grid,
    size: u32,
    index: u32,
    number: u32,
) -> impl FnOnce(&mut RenderScene, &Arc<SceneResources>) + Send + 'static {
    let (stage, grid) = (stage.clone(), grid.clone());
    let (renderable, data, [instance, material]) = stage.object(&stage.square, cell(index, size), colour(number));
    move |scene, _| {
        let id = scene.add(RenderSet::Scene, renderable);
        instance.write(&InstanceData { entity: id.entity(), ..data }.to_bytes());
        let object = Object { id, _slots: [instance, material] };
        if let Some(before) = grid.lock().unwrap()[index as usize].replace(object) {
            assert!(scene.remove(before.id));
        }
    }
}

#[test]
fn other_threads_change_a_scene_while_it_is_drawn() {
    const SIZE: u32 = 32;
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu);
    let grid = grid(SIZE);
    let (changes, mut queue) = scene_changes();
    let (wake, woken) = mpsc::channel();
    changes.wake_with(move || _ = wake.send(()));
    let (seen, is_seen) = mpsc::channel();
    let loading = {
        let (stage, grid, changes) = (stage.clone(), grid.clone(), changes.clone());
        thread::spawn(move || {
            let load = changes.start_load();
            for index in 0..SIZE * SIZE {
                if index == 100 {
                    is_seen.recv_timeout(TIMEOUT).unwrap();
                }
                assert!(changes.send_later(put(&stage, &grid, SIZE, index, index)));
            }
            drop(load);
            // Then a person changes some of it
            for number in 0..500 {
                let index = number * 7 % (SIZE * SIZE);
                assert!(changes.send(put(&stage, &grid, SIZE, index, 5_000 + number)));
                thread::sleep(Duration::from_micros(200));
            }
        })
    };

    let mut scene = RenderScene::new();
    let mut list = DrawList::new(&stage.gpu);
    let picture = Picture::new(&stage, SIZE);
    let mut pictures = 0;
    while !loading.is_finished() || changes.waiting() > 0 {
        woken.recv_timeout(TIMEOUT).unwrap();
        let ran = queue.run(&mut scene, &stage.resources);
        if ran.is_loading {
            let _ = seen.send(());
        }
        if !ran.changed || ran.is_loading {
            continue;
        }
        scene.list_view(RenderSet::Scene, &view(Look::Shaded), &mut list);
        // Whatever is drawn is there: a scene that has loaded has no gaps
        assert_eq!(list.draws(), (SIZE * SIZE) as usize);
        let groups = stage.resources.update();
        picture.pass(&stage, &list, &groups, Part::All);
        pictures += 1;
    }
    loading.join().unwrap();
    assert!(pictures > 1, "{pictures} pictures");
    let mut expected: Vec<u32> = (0..SIZE * SIZE).collect();
    for number in 0..500 {
        expected[(number * 7 % (SIZE * SIZE)) as usize] = 5_000 + number;
    }
    let expected: Vec<_> = expected.into_iter().map(bytes_of).collect();
    assert!(pixels(&read_texture(&stage.gpu, &picture.target).unwrap()) == expected);
}

/// Each has its own thread. They take room in the same pools, which grow, and give it back, in every frame.
#[test]
fn two_scenes_share_the_resources() {
    const SIZE: u32 = 16;
    const FRAMES: u32 = 40;
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu);
    let draw = |viewport: u32| {
        let (mut scene, mut list) = (RenderScene::new(), DrawList::new(&stage.gpu));
        let grid = grid(SIZE);
        let mut shown = vec![0; (SIZE * SIZE) as usize];
        for frame in 0..FRAMES {
            // All in the first frame, then a third of them
            for index in (0..SIZE * SIZE).filter(|index| frame == 0 || (index + frame) % 3 == 0) {
                let number = (frame * 256 + index) * 2 + viewport;
                put(&stage, &grid, SIZE, index, number)(&mut scene, &stage.resources);
                shown[index as usize] = number;
            }
            scene.list_view(RenderSet::Scene, &view(Look::Shaded), &mut list);
            let groups = stage.resources.update();
            // The other one comes in between
            thread::sleep(Duration::from_millis(u64::from((frame + viewport) % 3)));
            let [_, _, image] = stage.draw(&list, &groups, SIZE);
            let expected: Vec<_> = shown.iter().copied().map(bytes_of).collect();
            assert!(pixels(&image) == expected, "viewport {viewport}, frame {frame}");
        }
    };
    thread::scope(|scope| {
        let other = scope.spawn(|| draw(1));
        draw(0);
        other.join().unwrap();
    });
}

#[test]
fn changes_come_in_order_and_in_time() {
    let Some(gpu) = gpu() else { return };
    let resources = SceneResources::new(&gpu, sizes(), &[]).unwrap();
    let mut scene = RenderScene::new();
    let (changes, mut queue) = scene_changes();
    let woken = Arc::new(AtomicUsize::new(0));
    let made: Arc<Mutex<Vec<u32>>> = Arc::default();
    let note = |number: u32, time: Duration| {
        let made = made.clone();
        move |_: &mut RenderScene, _: &Arc<SceneResources>| {
            thread::sleep(time);
            made.lock().unwrap().push(number);
        }
    };
    let taken = || std::mem::take(&mut *made.lock().unwrap());
    let numbers = |range: Range<u32>| range.collect::<Vec<u32>>();
    let quick = Duration::ZERO;
    let nothing = Ran { changed: false, is_loading: false };
    assert_eq!(queue.run(&mut scene, &resources), nothing);

    // The urgent ones first, though they were sent last
    assert!(changes.send_later(note(1, quick)) && changes.send_later(note(2, quick)));
    let counter = woken.clone();
    changes.wake_with(move || _ = counter.fetch_add(1, SeqCst));
    assert_eq!(woken.load(SeqCst), 1);
    assert!(changes.send(note(3, quick)) && changes.send(note(4, quick)));
    assert_eq!((woken.load(SeqCst), changes.waiting()), (3, 4));
    assert_eq!(queue.run(&mut scene, &resources), Ran { changed: true, is_loading: false });
    assert_eq!((taken(), woken.load(SeqCst), changes.waiting()), (vec![3, 4, 1, 2], 3, 0));

    // At least 500 in a frame, and more only if there is time
    for number in 0..700 {
        changes.send_later(note(number, if number < 10 { Duration::from_millis(2) } else { quick }));
    }
    let before = woken.load(SeqCst);
    queue.run(&mut scene, &resources);
    assert_eq!((taken(), woken.load(SeqCst)), (numbers(0..500), before + 1));
    assert_eq!(queue.run(&mut scene, &resources), Ran { changed: true, is_loading: false });
    assert_eq!(taken(), numbers(500..700));
    for number in 0..700 {
        changes.send_later(note(number, quick));
    }
    let begun = Instant::now();
    queue.run(&mut scene, &resources);
    let done = taken().len();
    assert!(done == 700 || begun.elapsed() > Duration::from_millis(12), "{done}");
    while changes.waiting() > 0 {
        queue.run(&mut scene, &resources);
    }
    taken();

    // Only two while something loads, and it lasts until all is done
    let load = changes.start_load();
    let second = changes.start_load();
    for number in 0..7 {
        changes.send_later(note(number, Duration::from_millis(10)));
    }
    let loading = Ran { changed: true, is_loading: true };
    assert_eq!(queue.run(&mut scene, &resources), loading);
    assert_eq!(taken(), [0, 1]);
    drop(load);
    assert_eq!(queue.run(&mut scene, &resources), loading);
    let before = woken.load(SeqCst);
    drop(second);
    assert_eq!(woken.load(SeqCst), before + 1);
    assert_eq!(taken(), [2, 3]);
    assert_eq!(queue.run(&mut scene, &resources), loading);
    assert_eq!(taken(), [4, 5]);
    assert_eq!(queue.run(&mut scene, &resources), Ran { changed: true, is_loading: false });
    assert_eq!(taken(), [6]);
    assert_eq!(queue.run(&mut scene, &resources), nothing);
    // One without any changes still ends with a picture
    drop(changes.start_load());
    assert_eq!(queue.run(&mut scene, &resources), Ran { changed: true, is_loading: false });

    // What a change sends waits for the next frame, and one that panics doesn't keep the others from being made
    let sender = changes.clone();
    let (first, later) = (note(1, quick), note(2, quick));
    changes.send(move |scene, resources| {
        first(scene, resources);
        sender.send(later);
    });
    changes.send(|_, _| panic!("on purpose"));
    changes.send_later(note(3, quick));
    queue.run(&mut scene, &resources);
    assert_eq!(taken(), [1, 3]);
    queue.run(&mut scene, &resources);
    assert_eq!(taken(), [2]);
    assert_eq!(gpu.take_errors(), ["a change of the scene panicked"]);

    // A scene that is gone lets go of what was sent to it
    let held = Arc::new(());
    for _ in 0..2 {
        let held = held.clone();
        changes.send(move |_, _| drop(held));
    }
    drop(queue);
    assert_eq!(Arc::strong_count(&held), 1);
    assert!(!changes.send(|_, _| {}) && !changes.send_later(|_, _| {}));
    assert_eq!(changes.waiting(), 0);
}

#[test]
fn sizes_come_from_the_settings() {
    let bones = |count| {
        let settings = ViewportSettings { Viewport_Limit_Buffer_Flver_Bone: count, ..Default::default() };
        SceneSizes::from_settings(&settings).bones
    };
    assert_eq!([0, 1 << 16, u32::MAX].map(bones), [64 << 10, 64 << 16, 64 << 22]);
    assert_eq!(SceneSizes::from_settings(&ViewportSettings::default()), SceneSizes::default());
}

#[test]
fn indices_past_the_end_of_a_mesh_are_left_out() {
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu);
    let mut scene = RenderScene::new();
    let mut objects = Vec::new();
    for (index, indices) in [0..u32::MAX, 0..3, 90..99].into_iter().enumerate() {
        objects.push(stage.add(&mut scene, &stage.square, cell(index as u32, 2), colour(1), |renderable| {
            let instances = Instances { pool: InstancePool::Meshes, first: 0, count: 1 };
            let Mesh { slot, stride, format, .. } = &stage.square;
            let mut mesh = MeshDraw::new(slot, *stride, *format, indices, instances).unwrap();
            let first = objects.len() as u32;
            mesh.set_instances(Instances { first, ..instances });
            renderable.mesh = mesh;
        }));
    }
    let black = [0, 0, 0, 255];
    let picture = picture(&stage, &scene, Look::Shaded, 2);
    assert_eq!((picture[0], picture[2], picture[3]), (bytes_of(1), black, black));
    // Not on the graphics card yet
    let waiting = mesh(&stage.resources, &[[0.0; 3]; 3], 3, IndexFormat::Uint16, &[0, 1, 2]);
    let instances = Instances { pool: InstancePool::Meshes, first: 0, count: 1 };
    let draw = || MeshDraw::new(&waiting.slot, waiting.stride, waiting.format, 0..3, instances);
    assert!(draw().is_none());
    stage.resources.geometry.flush();
    assert!(draw().is_some());
}

#[test]
fn a_pool_that_has_grown_is_updated_without_a_write() {
    let Some(gpu) = gpu() else { return };
    let resources = SceneResources::new(&gpu, sizes(), &[]).unwrap();
    let pool = &resources.instances;
    assert!(!pool.has_changes());
    let _slot = pool.allocate(1 << 20, 4).unwrap();
    assert!(pool.has_changes());
    resources.update();
    assert!(!pool.has_changes());
    assert_eq!(pool.buffer().size(), pool.stats().size);
}

/// With the real sizes, since the tests above have small ones
#[test]
fn the_default_sizes_can_be_had() {
    let Some(gpu) = open(false) else { return };
    let resources = SceneResources::new(&gpu, SceneSizes::default(), &[]).unwrap();
    assert_eq!(resources.instances.stats().size, 64 << 20);
    assert_eq!(resources.textures.stats(sb_render::textures::TextureKind::D2).size, 32_768);
    assert_eq!(TextureTables::WHITE, 3);
    resources.update();
}
