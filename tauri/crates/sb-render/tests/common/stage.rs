//! A scene that is drawn into a small picture. The camera does nothing here: x and y go from -1 to 1 over it, and what has the larger z
//! is in front.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector3};
use sb_render::gpu_core::{read_texture, Gpu, ShaderFiles};
use sb_render::mesh_proxies::MeshScene;
use sb_render::presenter::TARGET_FORMAT;
use sb_render::scene_core::*;
use sb_render::scene_pipeline::*;
use sb_render::textures::TableSizes;
use sb_render::{basic_shaders, scene_pipeline};
use sb_settings::ViewportSettings;
use sb_viewport::{CameraView, ViewMode, ViewportRect};

pub const SIZE: u32 = 32;
pub const BLACK: [u8; 3] = [0; 3];

pub struct Stage {
    pub gpu: Arc<Gpu>,
    pub resources: Arc<SceneResources>,
    pub meshes: Arc<MeshScene>,
    pub changes: ChangeSender,
    pub queue: ChangeQueue,
    pub scene: RenderScene,
    pub pipeline: ScenePipeline,
    pub settings: ViewportSettings,
}

impl Stage {
    #[allow(dead_code, reason = "not every test has only markers and plain meshes")]
    pub fn new(gpu: &Arc<Gpu>, set: RenderSet) -> Self {
        Self::with_shaders(gpu, set, &[])
    }

    pub fn with_shaders(gpu: &Arc<Gpu>, set: RenderSet, more: &[ShaderFiles]) -> Self {
        let textures = TableSizes { textures: 64, cubes: 4, volumes: 4, fill_up: false };
        // Room for 10 instances in the grass
        let sizes = SceneSizes { instances: 384, grass: 960, materials: 1 << 12, bones: 1 << 10, textures };
        let shaders = [&[scene_pipeline::SHADERS, basic_shaders::SHADERS], more].concat();
        let resources = SceneResources::new(gpu, sizes, &shaders).unwrap();
        let layout = Arc::new(ViewLayout::new(&resources).unwrap());
        let (changes, queue) = scene_changes();
        Self {
            gpu: gpu.clone(),
            meshes: MeshScene::new(&resources, &layout, set, changes.clone()),
            changes,
            queue,
            scene: RenderScene::new(),
            pipeline: ScenePipeline::new(&resources, &layout).unwrap(),
            settings: ViewportSettings {
                Viewport_Bg_Color: sb_settings::Vector3::new(0.0, 0.0, 0.0),
                Viewport_Enable_Selection_Tint: false,
                ..Default::default()
            },
            resources,
        }
    }

    /// Makes changes as frames do, until it is so
    #[track_caller]
    pub fn until(&mut self, what: &str, is_so: impl Fn(&RenderScene) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            self.queue.run(&mut self.scene, &self.resources);
            if self.changes.waiting() == 0 && is_so(&self.scene) {
                return;
            }
            assert!(Instant::now() < end, "never: {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    pub fn count(&self, set: RenderSet) -> usize {
        self.scene.iter(set).count()
    }

    pub fn with_input<T>(&mut self, then: impl FnOnce(&mut ScenePipeline, &RenderScene, &FrameInput) -> T) -> T {
        let identity = Matrix4x4::IDENTITY;
        let input = FrameInput {
            view: CameraView {
                mode: ViewMode::Orthographic,
                rect: ViewportRect { x: 0, y: 0, width: SIZE as i32, height: SIZE as i32 },
                position: Vector3::new(0.0, 0.0, 1.0),
                forward: -Vector3::UNIT_Z,
                view: identity,
                drawn_view: identity,
                projection: identity,
                view_projection: identity,
                is_slicing: false,
            },
            focus_distance: 1.0,
            settings: &self.settings,
            game: ProjectType::ER,
            is_map_editor: true,
            lighting: None,
            part_lighting: &[],
            lights: &[],
            luts: None,
            tables: LightTables::default(),
            material_time: 0.0,
            nav_volume_slice: NavVolumeSlice::default(),
            env_map: 0,
            cube_texture: &|_| None,
        };
        then(&mut self.pipeline, &self.scene, &input)
    }

    pub fn draw(&mut self) -> Picture {
        let size = wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 };
        let target = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = target.create_view(&Default::default());
        assert!(self.with_input(|pipeline, scene, input| pipeline.draw(scene, input, &view)));
        Picture(read_texture(&self.gpu, &target).unwrap().bytes)
    }

    pub fn pick(&mut self, x: i32, y: i32) -> Option<u64> {
        let picked = self.with_input(|pipeline, scene, input| pipeline.pick(scene, input, [x, y], PickFrom::All));
        picked?.selects.map(|id| id.0)
    }
}

pub struct Picture(pub Vec<u8>);

impl Picture {
    pub fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let start = ((y * SIZE + x) * 4) as usize;
        [0, 1, 2].map(|channel| self.0[start + channel])
    }
}
