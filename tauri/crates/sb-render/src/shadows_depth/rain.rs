use std::sync::Arc;

use sb_io::Vector3;
use wgpu::TextureView;

use super::straight_view::{begin, make_map, StraightView};
use crate::gpu_core::{Gpu, OutOfMemory};
use crate::scene_core::{DrawList, Part, RenderScene, SceneResources};
use crate::scene_pipeline::{
    Frame, FrameLook, LightingBuffer, SceneDraw, ScenePass, ViewGroup, ViewLayout, ViewTextures,
};

/// What the rain reaches, in a square around the camera, so that it is dry under a roof. The map is kept, and only drawn again when the
/// camera is far from its middle, or when something that casts shadows is another one or elsewhere.
pub struct RainMap {
    gpu: Arc<Gpu>,
    list: DrawList,
    group: ViewGroup,
    map: Option<TextureView>,
    has_no_memory: bool,
    /// What is in the map, or will be with the end of this frame
    drawn: Option<Drawn>,
    is_new: bool,
}

struct Drawn {
    view: StraightView,
    center: Vector3,
    /// See [`RenderScene::shadow_caster_signature`]
    casters: u64,
}

impl RainMap {
    /// How many metres it is wide
    pub(super) const EXTENT: f32 = 256.0;
    pub(super) const SIZE: u32 = 2048;
    /// How far the camera goes from the middle until it is drawn again
    pub(super) const REDRAW_DISTANCE: f32 = 32.0;
    /// How far it reaches above and below the camera
    const HEIGHT: f32 = 1000.0;
    pub(super) const TEXEL: f32 = Self::EXTENT / Self::SIZE as f32;
    pub(super) const DEPTH_SCALE: f32 = 1.0 / (2.0 * Self::HEIGHT);

    /// `lighting` is that of the [pipeline](crate::scene_pipeline::ScenePipeline::lighting)
    pub fn new(
        resources: &SceneResources,
        layout: &ViewLayout,
        lighting: &LightingBuffer,
    ) -> Result<Self, OutOfMemory> {
        let gpu = &resources.gpu;
        Ok(Self {
            gpu: gpu.clone(),
            list: DrawList::new(gpu),
            group: ViewGroup::new(layout, lighting)?,
            map: None,
            has_no_memory: false,
            drawn: None,
            is_new: false,
        })
    }

    /// Straight down, with the middle of the map. That is on the grid of the texels, so that they are in the same places of the world each
    /// time.
    pub(super) fn view(eye: Vector3) -> (StraightView, Vector3) {
        let snap = |at: f32| (at / Self::TEXEL).round_ties_even() * Self::TEXEL;
        let center = Vector3::new(snap(eye.x), eye.y.round_ties_even(), snap(eye.z));
        let axes = [Vector3::UNIT_X, Vector3::UNIT_Z, -Vector3::UNIT_Y];
        let view = StraightView::new(axes, center, [Self::EXTENT * 0.5; 2], -Self::HEIGHT, Self::HEIGHT);
        (view, center)
    }
}

impl ScenePass for RainMap {
    fn name(&self) -> &'static str {
        "rain"
    }

    fn prepare(&mut self, frame: &mut Frame, scene: &RenderScene, textures: &mut ViewTextures) {
        if !frame.needs_rain_map() || self.has_no_memory {
            return;
        }
        if self.map.is_none() {
            self.map = make_map(&self.gpu, "map of the rain", Self::SIZE);
            self.has_no_memory = self.map.is_none();
        }
        let Some(map) = &self.map else { return };
        let eye = frame.input.view.position;
        let casters = scene.shadow_caster_signature();
        let is_right = |drawn: &Drawn| drawn.casters == casters && eye.distance(drawn.center) <= Self::REDRAW_DISTANCE;
        let drawn = match self.drawn.take().filter(is_right) {
            Some(drawn) => drawn,
            None => {
                let (view, center) = Self::view(eye);
                let culling = frame.input.settings.Viewport_Enable_Culling;
                scene.list_shadow_casters(&[view.frustum()], culling, std::slice::from_mut(&mut self.list));
                self.is_new = true;
                Drawn { view, center, casters }
            }
        };
        frame.params.rain_matrix = drawn.view.lookup();
        frame.params.rain_texture = 1;
        frame.params.rain_map_size = Self::SIZE as f32;
        frame.params.rain_texel_size = Self::TEXEL;
        frame.params.rain_depth_scale = Self::DEPTH_SCALE;
        textures.rain_map = Some(map.clone());
        self.drawn = Some(drawn);
    }

    fn before_scene(&mut self, draw: &mut SceneDraw) {
        if !std::mem::take(&mut self.is_new) {
            return;
        }
        let Some((drawn, map)) = self.drawn.as_ref().zip(self.map.as_ref()) else { return };
        self.group.write(&self.gpu, &drawn.view.params(&draw.frame.params));
        let mut pass = begin(draw.encoder, "rain", map);
        pass.set_bind_group(0, self.group.group(), &[]);
        self.list.record(&mut pass, draw.groups, Part::All);
    }

    fn report(&self, frame: &Frame, look: &mut FrameLook) {
        let drawn = self.drawn.as_ref().filter(|_| frame.params.rain_texture == 1);
        look.rain = drawn.map(|drawn| (drawn.center, self.list.draws()));
    }
}
