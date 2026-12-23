mod common;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use common::{assert_image, gpu, open, TestGpu};
use sb_render::gpu_core::*;
use wgpu::{BufferUsages, IndexFormat, ShaderStages, TextureFormat};

const TIMEOUT: Duration = Duration::from_secs(60);

/// The answers of FreeListAllocator.cs, see parity-app/Generators/RendererGpuCore.cs
#[test]
fn free_list_gives_the_addresses_of_the_csharp_one() {
    let mut list = FreeList::new(0);
    for (line, text) in include_str!("fixtures/gpu_core/free_list.txt").lines().enumerate() {
        let (word, numbers) = text.split_once(' ').unwrap();
        let numbers: Vec<i64> = numbers.split(' ').map(|number| number.parse().unwrap()).collect();
        match (word, &numbers[..]) {
            ("new", &[capacity]) => list = FreeList::new(capacity as u64),
            ("alloc", &[size, align, address]) => {
                assert_eq!(list.alloc(size as u64, align as u64), u64::try_from(address).ok(), "line {}", line + 1);
            }
            ("free", &[address]) => assert!(list.free(address as u64), "line {}", line + 1),
            _ => panic!("{text}"),
        }
    }
}

fn pool(gpu: &TestGpu, size: u64) -> Arc<BufferPool> {
    BufferPool::new(gpu, "test", size, BufferUsages::STORAGE).unwrap()
}

fn update(gpu: &TestGpu, pool: &BufferPool) -> bool {
    let mut encoder = gpu.encoder();
    let replaced = pool.update(&mut encoder);
    gpu.submit(encoder);
    replaced
}

fn read(gpu: &TestGpu, pool: &BufferPool, slot: &BufferSlot) -> Vec<u8> {
    read_buffer(gpu, &pool.buffer(), slot.offset()..slot.offset() + slot.size()).unwrap()
}

#[test]
fn a_pool_keeps_its_content_when_it_grows() {
    let Some(gpu) = gpu() else { return };
    let pool = pool(&gpu, 1024);
    let small = pool.allocate(96, 96).unwrap();
    small.write(&[1; 96]);
    assert!(!update(&gpu, &pool));
    assert_eq!(read(&gpu, &pool, &small), [1; 96]);

    // Written before and after the growth, and all of it before the next update
    small.write_at(4, &[2; 8]);
    let large = pool.allocate(5000, 48).unwrap();
    assert_eq!(large.offset() % 48, 0);
    large.write(&[3; 5000]);
    small.write_at(8, &[4; 8]);
    assert!(pool.try_allocate(100 << 20, 4).is_none());
    assert!(update(&gpu, &pool));
    assert!(!update(&gpu, &pool));

    let mut expected = [1; 96];
    expected[4..8].fill(2);
    expected[8..16].fill(4);
    assert_eq!(read(&gpu, &pool, &small), expected);
    assert_eq!(read(&gpu, &pool, &large), [3; 5000]);

    let stats = pool.stats();
    // By 10 MiB, so that it doesn't grow again with each slot
    assert_eq!(stats, PoolStats { slots: 2, used: 5096, size: 1024 + (10 << 20) });
    assert_eq!(stats.size, pool.buffer().size());
    drop((small, large));
    assert_eq!(pool.stats(), PoolStats { slots: 0, used: 0, ..stats });
}

#[test]
fn slots_begin_and_end_at_whole_words() {
    let Some(gpu) = gpu() else { return };
    let pool = pool(&gpu, 1024);
    let slots = [pool.allocate(6, 6).unwrap(), pool.allocate(6, 6).unwrap()];
    assert_eq!(slots.map(|slot| (slot.offset(), slot.size())), [(0, 8), (12, 8)]);
}

#[test]
fn a_reused_place_has_the_last_content() {
    let Some(gpu) = gpu() else { return };
    let pool = pool(&gpu, 1024);
    let first = pool.allocate(64, 64).unwrap();
    first.write(&[1; 64]);
    let place = first.offset();
    drop(first);
    let second = pool.allocate(64, 64).unwrap();
    assert_eq!(second.offset(), place);
    second.write(&[2; 64]);
    update(&gpu, &pool);
    assert_eq!(read(&gpu, &pool, &second), [2; 64]);
}

#[test]
fn a_pool_can_be_filled_from_many_threads_while_it_grows() {
    let Some(gpu) = gpu() else { return };
    let pool = pool(&gpu, 256);
    let slots: Vec<(u8, BufferSlot)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..8u8)
            .map(|thread| {
                let pool = &pool;
                scope.spawn(move || {
                    let mut slots = Vec::new();
                    for i in 0..200u32 {
                        let slot = pool.allocate(48 * u64::from(1 + i % 5), 48).unwrap();
                        slot.write(&vec![thread * 20 + (i % 20) as u8; slot.size() as usize]);
                        // Some are given up at once, as when a map is closed while it loads
                        if i % 3 != 0 {
                            slots.push((thread * 20 + (i % 20) as u8, slot));
                        }
                    }
                    slots
                })
            })
            .collect();
        for _ in 0..20 {
            update(&gpu, &pool);
        }
        workers.into_iter().flat_map(|worker| worker.join().unwrap()).collect()
    });
    update(&gpu, &pool);
    let content = read_buffer(&gpu, &pool.buffer(), 0..pool.buffer().size()).unwrap();
    for (value, slot) in &slots {
        let range = slot.offset() as usize..(slot.offset() + slot.size()) as usize;
        assert!(content[range].iter().all(|byte| byte == value));
    }
}

#[test]
fn a_pool_says_when_it_can_not_grow() {
    let Some(gpu) = gpu() else { return };
    let pool = pool(&gpu, 1024);
    let limit = gpu.device.limits().max_storage_buffer_binding_size;
    let error = pool.allocate(limit + 4, 4).err().unwrap();
    assert_eq!((error.label.as_str(), error.wanted), ("test", limit + 4));
    assert!(pool.allocate(u64::MAX, u64::MAX).is_err());
    assert!(pool.allocate(4, 4).is_ok());
}

#[test]
fn a_slot_can_only_be_written_inside() {
    let Some(gpu) = gpu() else { return };
    let slot = pool(&gpu, 1024).allocate(16, 4).unwrap();
    for (start, length) in [(0, 20), (16, 4), (u64::MAX - 3, 4), (2, 4), (0, 3)] {
        let write = || slot.write_at(start, &vec![0; length]);
        assert!(catch_unwind(AssertUnwindSafe(write)).is_err(), "{length} bytes at {start}");
    }
}

#[test]
fn a_pool_has_a_bind_group_for_each_layout() {
    let Some(gpu) = gpu() else { return };
    let pipelines = pipelines(&gpu, &[]);
    let pool = pool(&gpu, 1024);
    let drawing = pipelines.layout("drawing", &[storage(0, true, ShaderStages::FRAGMENT)]);
    let computing = pipelines.layout("computing", &[storage(0, false, ShaderStages::COMPUTE)]);
    let groups = [pool.bind_group(&drawing), pool.bind_group(&computing)];
    assert_ne!(groups[0], groups[1]);
    assert_eq!([pool.bind_group(&drawing), pool.bind_group(&computing)], groups, "they are kept");
    let _slot = pool.allocate(5000, 4).unwrap();
    assert!(update(&gpu, &pool));
    assert_ne!(pool.bind_group(&drawing), groups[0], "the buffer is another one");
}

fn storage(binding: u32, read_only: bool, visibility: ShaderStages) -> wgpu::BindGroupLayoutEntry {
    let ty = wgpu::BufferBindingType::Storage { read_only };
    let ty = wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
    wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None }
}

fn pipelines(gpu: &TestGpu, files: &'static [ShaderFile]) -> Pipelines {
    Pipelines::new(gpu, Shaders::new(gpu, &[SHADERS, files]))
}

#[test]
fn a_compute_pass_covers_every_element() {
    let Some(gpu) = gpu() else { return };
    const FILES: ShaderFiles = &[(
        "Count.wgsl",
        "struct Cells { runs: atomic<u32>, cells: array<u32> }
        @group(0) @binding(0) var<storage, read_write> list: Cells;
        @group(1) @binding(0) var<storage, read> size: vec4<u32>;
        @id(7) override step: u32 = 1u;
        @compute @workgroup_size(4, 4, 2) fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
            atomicAdd(&list.runs, 1u);
            if (all(id < size.xyz)) { list.cells[(id.z * size.y + id.y) * size.x + id.x] += step; }
        }",
    )];
    let pipelines = pipelines(&gpu, FILES);
    let layout = pipelines.layout("cells", &[storage(0, false, ShaderStages::COMPUTE)]);
    let size_layout = pipelines.layout("size", &[storage(0, true, ShaderStages::COMPUTE)]);
    // 99 isn't in the shader, which is no mistake
    let constants = Constants::new().with(7, 3).with(99, true);
    let layouts = [&layout, &size_layout];
    let pass = ComputePass::new(&pipelines, &ShaderKey::new("Count"), &constants, &layouts).unwrap();

    let sizes = pool(&gpu, 16);
    let size_slot = sizes.allocate(16, 16).unwrap();
    size_slot.write(bytemuck::cast_slice(&[10u32, 6, 3, 0]));
    let pool = pool(&gpu, 724);
    let cells = pool.allocate(724, 4).unwrap();
    cells.write(bytemuck::cast_slice(&[&[0u32][..], &[5; 180]].concat()));
    let mut encoder = gpu.encoder();
    pool.update(&mut encoder);
    sizes.update(&mut encoder);
    let run = |encoder: &mut wgpu::CommandEncoder, size| {
        let mut compute = encoder.begin_compute_pass(&Default::default());
        pass.dispatch(&mut compute, &[&pool.bind_group(&layout), &sizes.bind_group(&size_layout)], size);
    };
    run(&mut encoder, [10, 6, 3]);
    run(&mut encoder, [10, 0, 3]);
    // What a shader wrote is kept when the buffer grows, also in the same encoder
    let _more = pool.allocate(1000, 4).unwrap();
    assert!(pool.update(&mut encoder));
    run(&mut encoder, [10, 6, 3]);
    gpu.submit(encoder);
    // Twice 3 x 2 x 2 groups, and no more
    let expected = [&[2 * 12 * 32u32][..], &[11; 180]].concat();
    assert_eq!(read(&gpu, &pool, &cells), bytemuck::cast_slice::<u32, u8>(&expected));
}

/// `count` vertices of `stride` bytes and `count` 16-bit indices, all of one value
fn mesh(count: usize, stride: usize, value: u8) -> (Vec<u8>, u64, Vec<u8>) {
    (vec![value; count * stride], stride as u64, vec![value; count * 2])
}

fn add(pool: &GeometryPool, (vertices, stride, indices): (Vec<u8>, u64, Vec<u8>)) -> GeometrySlot {
    pool.add(vertices, stride, indices).unwrap()
}

#[track_caller]
fn check_mesh(gpu: &TestGpu, slot: &GeometrySlot, (vertices, stride, indices): (Vec<u8>, u64, Vec<u8>)) {
    let buffers = slot.buffers().unwrap();
    let start = slot.base_vertex(stride) as u64 * stride;
    assert_eq!(read_from(gpu, &buffers.vertices, start, vertices.len()), vertices);
    let start = u64::from(slot.first_index(IndexFormat::Uint16)) * 2;
    assert_eq!(start % 4, 0, "32-bit indices can follow");
    assert_eq!(read_from(gpu, &buffers.indices, start, indices.len()), indices);
}

fn read_from(gpu: &TestGpu, buffer: &wgpu::Buffer, start: u64, len: usize) -> Vec<u8> {
    let end = (start + len as u64).next_multiple_of(4);
    let mut bytes = read_buffer(gpu, buffer, start..end).unwrap();
    bytes.truncate(len);
    bytes
}

#[test]
fn meshes_share_buffers() {
    let Some(gpu) = gpu() else { return };
    let pool = GeometryPool::with_sizes(&gpu, 1000, 200);
    let meshes = [mesh(3, 20, 1), mesh(5, 28, 2), mesh(4, 20, 3)];
    let slots = meshes.clone().map(|mesh| add(&pool, mesh));
    assert!(slots.iter().all(|slot| slot.buffers().is_none() && slot.batch() == slots[0].batch()));
    assert!(pool.has_waiting() && !pool.flush_after(TIMEOUT));

    let resident = Arc::new(AtomicUsize::new(0));
    let count = resident.clone();
    assert!(slots[1].when_uploaded(move || _ = count.fetch_add(1, Ordering::SeqCst)));
    assert!(pool.flush());
    assert!(!pool.has_waiting() && !pool.flush());
    assert_eq!(resident.load(Ordering::SeqCst), 1);
    assert!(!slots[1].when_uploaded(|| panic!("it is there already")));

    for (slot, mesh) in slots.iter().zip(meshes) {
        check_mesh(&gpu, slot, mesh);
    }
}

#[test]
fn a_full_batch_is_sent_and_a_large_mesh_gets_its_own() {
    let Some(gpu) = gpu() else { return };
    let pool = GeometryPool::with_sizes(&gpu, 1000, 200);
    let first = add(&pool, mesh(40, 20, 1));
    let second = add(&pool, mesh(20, 20, 2)); // 800 + 400 bytes of vertices
    assert!(first.buffers().is_some() && second.buffers().is_none());
    let third = add(&pool, mesh(90, 4, 3)); // 40 + 180 bytes of indices
    assert!(second.buffers().is_some() && third.buffers().is_none());
    let large = add(&pool, mesh(500, 20, 4));
    let last = add(&pool, mesh(1, 20, 5));
    assert!(large.buffers().is_some() && last.buffers().is_none());
    pool.flush();
    let slots = [first, second, third, large, last];
    for (slot, mesh) in
        slots.iter().zip([mesh(40, 20, 1), mesh(20, 20, 2), mesh(90, 4, 3), mesh(500, 20, 4), mesh(1, 20, 5)])
    {
        check_mesh(&gpu, slot, mesh);
    }

    assert_eq!(pool.footprint(), (800 + 400 + 360 + 10_000 + 20, 80 + 40 + 180 + 1000 + 4));
    drop(slots);
    assert_eq!(pool.footprint(), (0, 0));
    // Given up before it was sent
    drop(add(&pool, mesh(3, 20, 1)));
    pool.flush();
    assert_eq!(pool.footprint(), (0, 0));
}

#[test]
fn a_batch_holds_what_was_asked_for_and_has_its_own_number() {
    let Some(gpu) = gpu() else { return };
    let pool = GeometryPool::with_sizes(&gpu, 100, 200);
    let first = add(&pool, (vec![0; 60], 20, vec![0; 6]));
    // From 84, the next multiple of 28, to 112
    let second = add(&pool, (vec![0; 28], 28, vec![0; 6]));
    assert!(first.buffers().is_some() && second.buffers().is_none());
    pool.flush();
    let third = add(&pool, (vec![0; 28], 28, vec![0; 6]));
    let numbers = [first.batch(), second.batch(), third.batch()];
    assert!(numbers[0] != numbers[1] && numbers[1] != numbers[2] && numbers[0] != numbers[2], "{numbers:?}");
}

#[test]
fn a_mesh_has_its_buffers_when_it_says_that_it_is_uploaded() {
    let Some(gpu) = gpu() else { return };
    let pool = GeometryPool::new(&gpu);
    let slot = Arc::new(add(&pool, mesh(3, 20, 1)));
    let (send, receive) = mpsc::channel();
    let seen = Arc::downgrade(&slot);
    assert!(slot.when_uploaded(move || send.send(seen.upgrade().unwrap().buffers().is_some()).unwrap()));
    pool.flush();
    assert_eq!(receive.recv_timeout(TIMEOUT), Ok(true));
}

#[test]
fn vertices_can_be_replaced() {
    let Some(gpu) = gpu() else { return };
    let pool = GeometryPool::new(&gpu);
    let (before, slot) = (add(&pool, mesh(3, 20, 1)), add(&pool, mesh(3, 20, 2)));
    assert!(!slot.update_vertices(&[9; 60]), "it isn't there yet");
    pool.flush();
    assert!(slot.update_vertices(&[9; 60]));
    assert!(!slot.update_vertices(&[8; 64]), "too many");
    assert!(!slot.update_vertices(&[8; 6]), "not whole words");
    check_mesh(&gpu, &before, mesh(3, 20, 1));
    check_mesh(&gpu, &slot, (vec![9; 60], 20, vec![2; 6]));
}

const SCENE: ShaderFiles = &[
    (
        "Instances.wgsl",
        "struct Instance { offset: vec4<f32>, tint: vec4<f32> }
        @group(0) @binding(0) var<storage, read> instances: array<Instance>;",
    ),
    (
        "Scene.wgsl",
        "#include \"Instances.wgsl\"
        @group(1) @binding(0) var linearSampler: sampler;
        @group(1) @binding(1) var anisoLinearSampler: sampler;
        @group(1) @binding(2) var pointClampSampler: sampler;
        @group(2) @binding(0) var pattern: texture_2d<f32>;
        @id(3) override brightness: f32 = 1.0;
        struct Varyings { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) @interpolate(flat) instance: u32 }
        @vertex fn vs_main(@location(0) position: vec2<f32>, @location(1) uv: vec2<f32>, @builtin(instance_index) instance: u32) -> Varyings {
            let offset = instances[instance].offset;
            return Varyings(vec4<f32>(position + offset.xy, offset.z, 1.0), uv, instance);
        }
        @fragment fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
            #ifdef CLAMPED
            let texel = textureSample(pattern, pointClampSampler, in.uv);
            #else
            let texel = textureSample(pattern, anisoLinearSampler, in.uv);
            #endif
            return vec4<f32>(texel.rgb * instances[in.instance].tint.rgb * brightness, 1.0);
        }",
    ),
    (
        "Background.wgsl",
        "#include \"FullScreen.wgsl\"
        @fragment fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> { return vec4<f32>(in.uv, 0.0, 1.0); }",
    ),
];

/// All parts together: a background over the whole target, then squares from shared buffers, drawn with indirect draws
/// that pick their instance, with a repeated and a clamped texture. The nearer square covers the farther one in either
/// order, with 1 as the nearest depth.
#[test]
fn draws_a_scene() {
    // The second as in a release build, where wgpu checks less, and on DX12 also translates the shaders otherwise
    for validation in [true, false] {
        let Some(gpu) = open(validation) else { return };
        draw_scene(&gpu);
    }
}

fn draw_scene(gpu: &TestGpu) {
    let pipelines = pipelines(gpu, SCENE);
    let samplers = Samplers::new(gpu);

    let instances = BufferPool::new(gpu, "instances", 1024, BufferUsages::STORAGE).unwrap();
    let place = |x: f32, y: f32, z: f32, tint: [f32; 3]| {
        let slot = instances.allocate(32, 32).unwrap();
        slot.write(bytemuck::cast_slice(&[x, y, z, 0.0, tint[0], tint[1], tint[2], 1.0]));
        slot
    };
    // Something else first, so that nothing starts at 0 by chance
    let _other = instances.allocate(32, 32).unwrap();
    let near = place(-0.7, 0.5, 0.9, [1.0, 1.0, 1.0]);
    let far = place(-0.2, 0.1, 0.1, [1.0, 0.3, 0.3]);
    let clamped = place(0.4, -0.7, 0.5, [0.4, 0.6, 1.0]);

    let geometry = GeometryPool::new(gpu);
    let _other = add(&geometry, mesh(3, 20, 0));
    // Up to 1.9, because with 2 a column of pixels lies on the border of two texels, where cards differ
    let corners =
        [(-0.25f32, 0.25f32, 0f32, 0f32), (0.25, 0.25, 1.9, 0.0), (0.25, -0.25, 1.9, 1.9), (-0.25, -0.25, 0.0, 1.9)];
    let vertices: Vec<f32> = corners.iter().flat_map(|&(x, y, u, v)| [x, y, u, v]).collect();
    let square = geometry
        .add(bytemuck::cast_slice(&vertices).to_vec(), 16, bytemuck::cast_slice(&[0u16, 1, 2, 0, 2, 3]).to_vec())
        .unwrap();
    geometry.flush();

    let pattern = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("pattern"),
        size: wgpu::Extent3d { width: 2, height: 2, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let texels = [[255u8, 255, 255, 255], [60, 60, 60, 255], [60, 200, 60, 255], [255, 255, 0, 255]].concat();
    let rows = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8), rows_per_image: None };
    gpu.queue.write_texture(pattern.as_image_copy(), &texels, rows, pattern.size());

    let instance_layout = pipelines.layout("instances", &[storage(0, true, ShaderStages::VERTEX_FRAGMENT)]);
    let texture_layout = pipelines.layout(
        "pattern",
        &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    );
    let texture_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &texture_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&pattern.create_view(&Default::default())),
        }],
    });

    let depth = |compare, write| {
        Some(wgpu::DepthStencilState {
            format: TextureFormat::Depth32Float,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: Default::default(),
            bias: Default::default(),
        })
    };
    let mut background =
        RenderPipelineDesc::full_screen(ShaderKey::new("Background"), vec![], TextureFormat::Rgba8Unorm);
    background.depth = depth(wgpu::CompareFunction::Always, false);
    let mut squares = RenderPipelineDesc::new(
        ShaderKey::new("Scene"),
        vec![instance_layout.clone(), samplers.layout.clone(), texture_layout],
        TextureFormat::Rgba8Unorm,
    );
    squares.vertices = Some(VertexLayout {
        stride: 16,
        step: wgpu::VertexStepMode::Vertex,
        attributes: wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2].to_vec(),
    });
    squares.depth = depth(wgpu::CompareFunction::GreaterEqual, true);
    squares.primitive.cull_mode = Some(wgpu::Face::Back);
    squares.primitive.front_face = wgpu::FrontFace::Cw;
    squares.constants = Constants::new().with(3, 0.9f32);
    let mut clamped_squares = squares.clone();
    clamped_squares.shader = clamped_squares.shader.with("CLAMPED");
    let [background, squares, clamped_squares] =
        [background, squares, clamped_squares].map(|desc| pipelines.render(&desc).unwrap());

    let draws: Vec<u8> = [&near, &far, &clamped]
        .into_iter()
        .flat_map(|slot| {
            wgpu::util::DrawIndexedIndirectArgs {
                index_count: 6,
                instance_count: 1,
                first_index: square.first_index(IndexFormat::Uint16),
                base_vertex: square.base_vertex(16),
                first_instance: slot.index(32),
            }
            .as_bytes()
            .to_vec()
        })
        .collect();
    let indirect = BufferPool::new(gpu, "draws", 1024, BufferUsages::INDIRECT).unwrap();
    let draw_slot = indirect.allocate(60, 20).unwrap();
    draw_slot.write(&draws);

    let target = gpu.target(200, 150, TextureFormat::Rgba8Unorm);
    let depth_target = gpu.target(200, 150, TextureFormat::Depth32Float);
    let mut encoder = gpu.encoder();
    instances.update(&mut encoder);
    indirect.update(&mut encoder);
    {
        let (view, depth_view) =
            (target.create_view(&Default::default()), depth_target.create_view(&Default::default()));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::RED), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&background);
        pass.draw(0..3, 0..1);

        let buffers = square.buffers().unwrap();
        pass.set_bind_group(0, &instances.bind_group(&instance_layout), &[]);
        pass.set_bind_group(1, &samplers.bind_group, &[]);
        pass.set_bind_group(2, &texture_group, &[]);
        pass.set_vertex_buffer(0, buffers.vertices.slice(..));
        pass.set_index_buffer(buffers.indices.slice(..), IndexFormat::Uint16);
        pass.set_pipeline(&squares);
        pass.multi_draw_indexed_indirect(&indirect.buffer(), draw_slot.offset(), 2);
        pass.set_pipeline(&clamped_squares);
        pass.draw_indexed_indirect(&indirect.buffer(), draw_slot.offset() + 40);
    }
    gpu.submit(encoder);
    let image = read_texture(gpu, &target).unwrap();
    assert_eq!(image.bytes[..4], [1, 1, 0, 255], "the top left is the start of a texture");
    assert_image("gpu_core/scene", &image, 3);

    let depths = read_texture(gpu, &depth_target).unwrap();
    let depths: &[f32] = bytemuck::cast_slice(&depths.bytes);
    for (x, y, expected) in [(0, 0, 0.0), (20, 25, 0.9), (90, 60, 0.1)] {
        assert!((depths[y * 200 + x] - expected).abs() < 1e-6, "{} at {x}, {y}", depths[y * 200 + x]);
    }
}

fn simple(shader: ShaderKey) -> RenderPipelineDesc {
    RenderPipelineDesc::full_screen(shader, vec![], TextureFormat::Rgba8Unorm)
}

#[test]
fn a_pipeline_is_made_once_on_another_thread() {
    let Some(gpu) = gpu() else { return };
    let pipelines = pipelines(&gpu, SCENE);
    let desc = simple(ShaderKey::new("Background"));
    let (done, built) = mpsc::channel();
    let callback = |name: &'static str| {
        let done = done.clone();
        move || done.send((name, std::thread::current().id())).unwrap()
    };
    assert!(matches!(pipelines.request(&desc, callback("first")), PipelineState::Building));
    let second = matches!(pipelines.request(&desc, callback("second")), PipelineState::Building);
    let mut calls: Vec<_> = (0..1 + usize::from(second)).map(|_| built.recv_timeout(TIMEOUT).unwrap()).collect();
    calls.sort_by_key(|(name, _)| *name);
    assert_eq!(calls[0].0, "first");
    assert!(calls.iter().all(|(_, thread)| *thread != std::thread::current().id()));

    let PipelineState::Ready(pipeline) = pipelines.request(&desc, || panic!("it is there")) else { panic!() };
    assert!(!pipelines.is_building());
    assert_eq!(pipelines.render(&desc).unwrap(), pipeline);
}

/// `count` pipelines that differ
fn many(count: u16) -> Vec<RenderPipelineDesc> {
    let desc = simple(ShaderKey::new("Background"));
    (0..count).map(|i| RenderPipelineDesc { constants: Constants::new().with(1000, i), ..desc.clone() }).collect()
}

#[test]
fn dropping_the_pipelines_leaves_out_what_is_not_begun() {
    let Some(gpu) = gpu() else { return };
    let pipelines = pipelines(&gpu, SCENE);
    let (done, built) = mpsc::channel();
    for desc in many(200) {
        let done = done.clone();
        assert!(matches!(pipelines.request(&desc, move || done.send(()).unwrap()), PipelineState::Building));
    }
    drop(done);
    built.recv_timeout(TIMEOUT).unwrap();
    assert!(pipelines.is_building());
    drop(pipelines);
    let in_time = built.try_iter().count();
    assert!(in_time < 190, "{in_time}");
    // All threads have ended, and the callbacks are gone
    assert_eq!(built.try_recv(), Err(mpsc::TryRecvError::Disconnected));
}

#[test]
fn a_callback_can_drop_the_pipelines() {
    let Some(gpu) = gpu() else { return };
    let pipelines = Arc::new(pipelines(&gpu, SCENE));
    let (done, built) = mpsc::channel();
    let (go, wait) = mpsc::channel::<()>();
    let last = pipelines.clone();
    let callback = move || {
        wait.recv().unwrap();
        drop(last);
        done.send(()).unwrap();
    };
    assert!(matches!(pipelines.request(&many(1)[0], callback), PipelineState::Building));
    drop(pipelines);
    go.send(()).unwrap();
    built.recv_timeout(TIMEOUT).unwrap();
}

#[test]
fn a_callback_that_panics_stops_no_other() {
    let Some(gpu) = gpu() else { return };
    let pipelines = pipelines(&gpu, SCENE);
    let (done, built) = mpsc::channel();
    // More than there are threads
    for desc in many(6) {
        assert!(matches!(pipelines.request(&desc, || panic!("on purpose")), PipelineState::Building));
        let done = done.clone();
        pipelines.request(&desc, move || done.send(()).unwrap());
    }
    let after = &many(7)[6];
    assert!(matches!(pipelines.request(after, move || done.send(()).unwrap()), PipelineState::Building));
    built.recv_timeout(TIMEOUT).unwrap();
    while pipelines.is_building() {
        built.recv_timeout(TIMEOUT).unwrap();
    }
    drop(pipelines);
    assert_eq!(gpu.take_errors(), ["a callback panicked"]);
}

#[test]
fn callbacks_are_never_called_by_render() {
    let Some(gpu) = gpu() else { return };
    let pipelines = pipelines(&gpu, SCENE);
    let (done, built) = mpsc::channel();
    let descs = many(40);
    for desc in &descs {
        let done = done.clone();
        let callback = move || done.send(std::thread::current().id()).unwrap();
        assert!(matches!(pipelines.request(desc, callback), PipelineState::Building));
    }
    // The other threads begin at the front
    let rendered: Vec<_> = descs.iter().rev().map(|desc| pipelines.render(desc).unwrap()).collect();
    for _ in &descs {
        assert_ne!(built.recv_timeout(TIMEOUT).unwrap(), std::thread::current().id());
    }
    let kept: Vec<_> = descs.iter().rev().map(|desc| pipelines.render(desc).unwrap()).collect();
    assert_eq!(rendered, kept);
}

#[test]
fn what_the_card_can_not_do_is_said_with_its_place() {
    let Some(gpu) = gpu() else { return };
    // Never asked for by `Gpu::open`
    assert!(!gpu.has(wgpu::Features::SHADER_F16));
    const FILES: ShaderFiles = &[
        ("Half.wgsl", "#include \"FullScreen.wgsl\"\n#include \"Lights.wgsl\""),
        ("Lights.wgsl", "// Lights\nenable f16;\nfn half(x: f32) -> f16 { return f16(x); }"),
    ];
    let error = pipelines(&gpu, FILES).render(&simple(ShaderKey::new("Half"))).unwrap_err().to_string();
    assert!(error.contains("f16") && error.contains("Lights.wgsl:2"), "{error}");
    gpu.take_errors();
}

#[test]
fn reading_from_a_lost_card_is_an_error() {
    let Some(gpu) = gpu() else { return };
    let pool = pool(&gpu, 64);
    gpu.device.destroy();
    assert_eq!(read_buffer(&gpu, &pool.buffer(), 0..64), Err(ReadError::Lost));
    gpu.take_errors();
}

#[test]
fn a_broken_pipeline_is_reported_once() {
    let Some(gpu) = gpu() else { return };
    const FILES: ShaderFiles = &[
        ("Included.wgsl", "\nfn broken() -> f32 { return missing; }"),
        ("Unknown.wgsl", "#include \"FullScreen.wgsl\"\n#include \"Included.wgsl\""),
        ("NoFragment.wgsl", "#include \"FullScreen.wgsl\""),
    ];
    let pipelines = pipelines(&gpu, FILES);
    let (done, built) = mpsc::channel();
    let desc = simple(ShaderKey::new("Unknown"));
    assert!(matches!(pipelines.request(&desc, move || done.send(()).unwrap()), PipelineState::Building));
    built.recv_timeout(TIMEOUT).unwrap();
    assert!(matches!(pipelines.request(&desc, || panic!("it failed")), PipelineState::Failed));
    let error = pipelines.render(&desc).unwrap_err().to_string();
    assert!(
        error.contains("shader Unknown: ") && error.contains("missing") && error.contains("Included.wgsl:2"),
        "{error}"
    );

    let error = pipelines.render(&simple(ShaderKey::new("NoFragment"))).unwrap_err().to_string();
    assert!(error.contains("pipeline NoFragment: ") && error.contains("fs_main"), "{error}");
    assert!(pipelines.render(&simple(ShaderKey::new("Nowhere"))).unwrap_err().to_string().contains("Nowhere.wgsl"));
    assert_eq!(gpu.take_errors().len(), 3);
}

#[test]
fn a_mistake_is_kept() {
    let Some(gpu) = gpu() else { return };
    let usage = BufferUsages::MAP_READ | BufferUsages::STORAGE;
    let _ =
        gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 4, usage, mapped_at_creation: false });
    assert_eq!(gpu.take_errors().len(), 1);
}

#[test]
fn all_defines_count_in_any_order() {
    const FILES: ShaderFiles = &[("Two.wgsl", "#if !(defined(A) && defined(B))\nbroken\n#endif")];
    let key = ShaderKey::new("Two").with("A").with("B");
    check_shader(&[FILES], &key).unwrap();
    assert_eq!(key, ShaderKey::new("Two").with("B").with("A"));
}

#[test]
#[should_panic(expected = "two shader files")]
fn two_shader_files_can_not_have_one_name() {
    let _ = check_shader(&[SHADERS, SHADERS], &ShaderKey::new("FullScreen"));
}

#[test]
fn shaders_are_checked_without_a_card() {
    const FILES: ShaderFiles = &[(
        "Variant.wgsl",
        "@group(0) @binding(0) var<storage, read_write> value: u32;
        @compute @workgroup_size(1) fn cs_main() {
        #ifdef WRONG
            value = 1.5 + value;
        #elif defined(INVALID)
            value = array<u32, 2>(1u, 2u)[3];
        #endif
        }
        #ifdef NO_POSITION
        @vertex fn vs_main() -> @location(0) vec4<f32> { return vec4<f32>(); }
        #endif",
    )];
    let key = ShaderKey::new("Variant");
    check_shader(&[FILES], &key).unwrap();
    for define in ["WRONG", "INVALID"] {
        let error = check_shader(&[FILES], &key.clone().with(define)).unwrap_err();
        assert_eq!(error.shader, format!("Variant {define}"));
        let line = if define == "WRONG" { "Variant.wgsl:4" } else { "Variant.wgsl:6" };
        assert!(error.message.contains(line), "{error}");
    }
    // This one is no mistake to the parser
    let error = check_shader(&[FILES], &key.with("NO_POSITION")).unwrap_err();
    assert!(error.message.contains("position"), "{error}");
    check_shader(&[SHADERS], &ShaderKey::new("FullScreen")).unwrap();

    const MISTAKES: ShaderFiles = &[
        ("Open.wgsl", "#include \"FullScreen.wgsl\"\nfn a() -> f32 {\n    return 1.0;"),
        ("Size.wgsl", "@id(1) override side: u32 = 8u;\n@compute @workgroup_size(side) fn cs_main() {}"),
    ];
    for (name, expected) in [("Open", "Open.wgsl:3"), ("Size", "the workgroup size of cs_main must be a constant")] {
        let error = check_shader(&[SHADERS, MISTAKES], &ShaderKey::new(name)).unwrap_err();
        assert!(error.message.contains(expected), "{error}");
    }
}

/// The C# binds tables of 32,768 textures, 500 cubes and 2,048 volumes. They must fit in one bind group layout, and pixels
/// next to each other can read different ones.
#[test]
fn a_table_holds_as_many_textures_as_the_csharp_one() {
    let Some(gpu) = gpu() else { return };
    const FILES: ShaderFiles = &[(
        "Table.wgsl",
        "enable wgpu_binding_array;
        #include \"FullScreen.wgsl\"
        @group(0) @binding(0) var globalTextures: binding_array<texture_2d<f32>>;
        @fragment fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
            let index = u32(in.position.x) * 4681u;
            return textureLoad(globalTextures[index], vec2<i32>(0), 0);
        }",
    )];
    const COUNT: u32 = 32_768;
    let pipelines = pipelines(&gpu, FILES);
    let layout = pipelines.layout(
        "textures",
        &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: std::num::NonZero::new(COUNT),
        }],
    );
    let colors = [[10u8, 20, 30, 255], [200, 100, 50, 255]].map(|color| {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let rows = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: None };
        gpu.queue.write_texture(texture.as_image_copy(), &color, rows, texture.size());
        texture.create_view(&Default::default())
    });
    let views: Vec<_> = (0..COUNT as usize).map(|index| &colors[index % 2]).collect();
    let table = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureViewArray(&views) }],
    });
    let desc = RenderPipelineDesc::full_screen(ShaderKey::new("Table"), vec![layout], TextureFormat::Rgba8Unorm);
    let pipeline = pipelines.render(&desc).unwrap();
    let target = gpu.target(8, 1, TextureFormat::Rgba8Unorm);
    let mut encoder = gpu.encoder();
    {
        let view = target.create_view(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &table, &[]);
        pass.draw(0..3, 0..1);
    }
    gpu.submit(encoder);
    let image = read_texture(&gpu, &target).unwrap();
    // 7 * 4681 is 32,767, the last one
    let expected: Vec<u8> =
        (0..8).flat_map(|x| if x % 2 == 0 { [10, 20, 30, 255] } else { [200, 100, 50, 255] }).collect();
    assert_eq!(image.bytes, expected);
}
