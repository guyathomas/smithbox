//! A scene about as heavy as a map: thousands of objects, each one a draw of its own, and millions of triangles.

use std::f32::consts::TAU;
use std::sync::Arc;

use sb_render::gpu_core::*;
use sb_render::presenter::protocol::{Camera, InputEvent};
use sb_render::presenter::{Change, Scene, TARGET_FORMAT};
use sb_render::wgpu;
use wgpu::util::DrawIndexedIndirectArgs;
use wgpu::{BufferUsages, IndexFormat, ShaderStages, TextureFormat};

pub const SHADERS: &[ShaderFile] = &[("Scene.wgsl", include_str!("Scene.wgsl"))];
const SHAPES: u32 = 40;
/// Of one stone: 32 * 16 * 2 triangles
const AROUND: u32 = 32;
const UP: u32 = 16;
/// A place and a normal
const VERTEX: u64 = 24;
const STONE: u64 = 32;
const DRAW: u64 = 20;
const CAMERA: u64 = 128;
/// Between two objects
const GAP: f32 = 3.0;

pub struct Stones {
    gpu: Arc<Gpu>,
    pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    stone_layout: wgpu::BindGroupLayout,
    stones: Arc<BufferPool>,
    draws: Arc<BufferPool>,
    /// They keep their places in the pools
    _stone_slot: BufferSlot,
    draw_slot: BufferSlot,
    geometry: GeometryBuffers,
    count: u32,
    depth: Option<(wgpu::TextureView, [u32; 2])>,
    turn: [f32; 2],
    distance: f32,
    is_held: bool,
    has_moved: bool,
}

/// The triangles of a picture in which all objects are in view
pub fn triangles(objects: u32) -> u32 {
    objects * AROUND * UP * 2
}

/// The indirect draw binds one pair of buffers. A flush can leave a failed
/// batch, in which case measuring only the background would give a false pass.
fn uploaded_shapes(shapes: &[GeometrySlot]) -> Result<GeometryBuffers, String> {
    let first = shapes.first().ok_or("The benchmark has no geometry")?;
    if shapes.iter().any(|shape| shape.batch() != first.batch()) {
        return Err("The benchmark geometry needs more than one draw batch".to_owned());
    }
    first.buffers().ok_or_else(|| "The benchmark geometry could not be uploaded".to_owned())
}

impl Stones {
    pub fn new(gpu: &Arc<Gpu>, pipelines: &Pipelines, count: u32) -> Result<Self, String> {
        let text = |error: OutOfMemory| error.to_string();
        let geometry = GeometryPool::new(gpu);
        let shapes: Result<Vec<_>, _> = (0..SHAPES)
            .map(|shape| {
                let (vertices, indices) = stone(shape);
                geometry.add(bytes(vertices), VERTEX, indices.iter().flat_map(|index| index.to_le_bytes()).collect())
            })
            .collect();
        let shapes = shapes.map_err(text)?;
        geometry.flush();
        let geometry = uploaded_shapes(&shapes)?;

        let stones = BufferPool::new(gpu, "stones", u64::from(count) * STONE, BufferUsages::STORAGE).map_err(text)?;
        let stone_slot = stones.allocate(u64::from(count) * STONE, STONE).map_err(text)?;
        let side = (count as f32).sqrt().ceil();
        let places = (0..count).flat_map(|index| {
            let [x, z] = [index % side as u32, index / side as u32].map(|at| (at as f32 - side / 2.0) * GAP);
            let color = |shift: u32| 0.2 + 0.8 * noise(index * 7 + shift);
            [x + noise(index), 0.0, z + noise(index + 5), 0.6 + noise(index + 9), color(1), color(2), color(3), 1.0]
        });
        stone_slot.write(&bytes(places));

        let draws = BufferPool::new(gpu, "draws", u64::from(count) * DRAW, BufferUsages::INDIRECT).map_err(text)?;
        let draw_slot = draws.allocate(u64::from(count) * DRAW, DRAW).map_err(text)?;
        let list: Vec<u8> = (0..count)
            .flat_map(|index| {
                let shape = &shapes[(index % SHAPES) as usize];
                let draw = DrawIndexedIndirectArgs {
                    index_count: AROUND * UP * 6,
                    instance_count: 1,
                    first_index: shape.first_index(IndexFormat::Uint16),
                    base_vertex: shape.base_vertex(VERTEX),
                    first_instance: stone_slot.index(STONE) + index,
                };
                draw.as_bytes().to_vec()
            })
            .collect();
        draw_slot.write(&list);

        // These tables never change. Record their pending copies now so a
        // staging failure cannot leave empty indirect draws during the orbit.
        let mut upload = gpu.device.create_command_encoder(&Default::default());
        stones.update(&mut upload);
        draws.update(&mut upload);
        if gpu.queue.submit([upload.finish()]).is_none() || stones.has_changes() || draws.has_changes() {
            return Err("The benchmark objects and draws could not be uploaded".to_owned());
        }

        let entry = |ty, visibility| wgpu::BindGroupLayoutEntry { binding: 0, visibility, ty, count: None };
        let buffer = |ty| wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let camera_layout =
            pipelines.layout("camera", &[entry(buffer(wgpu::BufferBindingType::Uniform), ShaderStages::VERTEX)]);
        let storage = buffer(wgpu::BufferBindingType::Storage { read_only: true });
        let stone_layout = pipelines.layout("stones", &[entry(storage, ShaderStages::VERTEX)]);
        let camera_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: CAMERA,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: camera_buffer.as_entire_binding() }],
        });

        let mut desc =
            RenderPipelineDesc::new(ShaderKey::new("Scene"), vec![camera_layout, stone_layout.clone()], TARGET_FORMAT);
        desc.vertices = Some(VertexLayout {
            stride: VERTEX,
            step: wgpu::VertexStepMode::Vertex,
            attributes: wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3].to_vec(),
        });
        desc.depth = Some(wgpu::DepthStencilState {
            format: TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        });
        desc.primitive.cull_mode = Some(wgpu::Face::Back);
        let pipeline = pipelines.render(&desc).map_err(|error| error.to_string())?;

        Ok(Self {
            gpu: gpu.clone(),
            pipeline,
            camera_buffer,
            camera_group,
            stone_layout,
            stones,
            draws,
            _stone_slot: stone_slot,
            draw_slot,
            geometry,
            count,
            depth: None,
            turn: [0.6, 0.5],
            // Nearly all of it is in view
            distance: side * GAP * 0.6,
            is_held: false,
            has_moved: false,
        })
    }

    fn depth(&mut self, size: [u32; 2]) -> wgpu::TextureView {
        if let Some((view, made_for)) = &self.depth {
            if *made_for == size {
                return view.clone();
            }
        }
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        self.depth = Some((view.clone(), size));
        view
    }

    fn camera(&self, size: [u32; 2]) -> Camera {
        let ((sin_x, cos_x), (sin_y, cos_y)) = (self.turn[0].sin_cos(), self.turn[1].sin_cos());
        // From above, around the middle of the scene
        let view = [
            [cos_x, -sin_x * sin_y, sin_x * cos_y, 0.0],
            [0.0, cos_y, sin_y, 0.0],
            [-sin_x, -cos_x * sin_y, cos_x * cos_y, 0.0],
            [0.0, 0.0, -self.distance, 1.0],
        ];
        let focus = 1.0 / (0.9f32 / 2.0).tan();
        let aspect = size[0] as f32 / size[1] as f32;
        // Near is 1 and far away is 0
        let projection =
            [[focus / aspect, 0.0, 0.0, 0.0], [0.0, focus, 0.0, 0.0], [0.0, 0.0, 0.0, -1.0], [0.0, 0.0, 0.1, 0.0]];
        Camera { view: view.concat().try_into().unwrap(), projection: projection.concat().try_into().unwrap() }
    }
}

impl Scene for Stones {
    fn input(&mut self, _size: [u32; 2], events: &[InputEvent]) {
        for event in events {
            match event {
                InputEvent::Down { .. } => self.is_held = true,
                InputEvent::Up { .. } | InputEvent::Blur => self.is_held = false,
                InputEvent::Move { by, .. } if self.is_held => {
                    self.turn[0] -= by[0] * 0.004;
                    self.turn[1] = (self.turn[1] + by[1] * 0.004).clamp(0.05, 1.5);
                    self.has_moved = true;
                }
                InputEvent::Wheel { steps, .. } => {
                    self.distance = (self.distance * 0.9f32.powf(*steps)).clamp(3.0, 2000.0);
                    self.has_moved = true;
                }
                _ => {}
            }
        }
    }

    fn advance(&mut self) -> Change {
        match std::mem::take(&mut self.has_moved) {
            true => Change::Moving,
            false => Change::None,
        }
    }

    fn draw(&mut self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, size: [u32; 2]) -> Camera {
        let camera = self.camera(size);
        self.gpu.queue.write_buffer(&self.camera_buffer, 0, &bytes([camera.view, camera.projection].concat()));
        let depth = self.depth(size);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("stones"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.45, g: 0.6, b: 0.8, a: 1.0 }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.camera_group, &[]);
        pass.set_bind_group(1, &self.stones.bind_group(&self.stone_layout), &[]);
        pass.set_vertex_buffer(0, self.geometry.vertices.slice(..));
        pass.set_index_buffer(self.geometry.indices.slice(..), IndexFormat::Uint16);
        pass.multi_draw_indexed_indirect(&self.draws.buffer(), self.draw_slot.offset(), self.count);
        camera
    }
}

/// A sphere with bumps: places and normals, and triangles
fn stone(shape: u32) -> (Vec<f32>, Vec<u16>) {
    let mut vertices = Vec::new();
    for row in 0..=UP {
        for column in 0..=AROUND {
            let (up, around) = (row as f32 / UP as f32 * TAU / 2.0, column as f32 / AROUND as f32 * TAU);
            let normal = [up.sin() * around.cos(), up.cos(), up.sin() * around.sin()];
            let bumps = 1.0 + 0.15 * (around * (2 + shape % 5) as f32).sin() * (up * (1 + shape % 7) as f32).sin();
            vertices.extend(normal.map(|length| length * bumps));
            vertices.extend(normal);
        }
    }
    let mut indices = Vec::new();
    for row in 0..UP {
        for column in 0..AROUND {
            let corner = (row * (AROUND + 1) + column) as u16;
            let below = corner + AROUND as u16 + 1;
            indices.extend([corner, corner + 1, below, corner + 1, below + 1, below]);
        }
    }
    (vertices, indices)
}

/// From 0 to 1, always the same for a number
fn noise(number: u32) -> f32 {
    let mixed = (number ^ (number >> 15)).wrapping_mul(0x2c1b_3c6d);
    let mixed = (mixed ^ (mixed >> 12)).wrapping_mul(0x297a_2d39);
    (mixed ^ (mixed >> 15)) as f32 / u32::MAX as f32
}

fn bytes(numbers: impl IntoIterator<Item = f32>) -> Vec<u8> {
    numbers.into_iter().flat_map(f32::to_le_bytes).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stones_require_one_resident_geometry_batch() {
        let gpu = match Gpu::open(GpuOptions { validation: false, ..Default::default() }) {
            Ok(gpu) => gpu,
            Err(error) => {
                assert!(std::env::var("SMITHBOX_REQUIRE_GPU").is_err(), "{error}");
                return;
            }
        };
        let pool = GeometryPool::new(&gpu);
        let add = || pool.add(vec![0; VERTEX as usize], VERTEX, vec![0; 6]).unwrap();
        let mut shapes = vec![add(), add()];
        assert!(uploaded_shapes(&shapes).is_err());
        pool.flush();
        assert!(uploaded_shapes(&shapes).is_ok());
        shapes.push(add());
        pool.flush();
        assert!(uploaded_shapes(&shapes).is_err());
    }
}
