use std::sync::Arc;

use sb_viewport::Frustum;
use wgpu::TextureView;

use super::cascades::{Cascades, MAX_CASCADES};
use super::straight_view::{begin, make_map};
use crate::gpu_core::{Gpu, OutOfMemory};
use crate::scene_core::{DrawList, Part, RenderScene, SceneResources};
use crate::scene_pipeline::{Frame, LightingBuffer, SceneDraw, ScenePass, ViewGroup, ViewLayout, ViewTextures};

/// The shadows of the sun. A square map has up to 4 parts, each for a range of distances from the camera, so that near shadows are
/// sharp and there are also some far away. The casters are the ones that the view shows, also those behind the camera.
pub struct SunShadows {
    gpu: Arc<Gpu>,
    lists: Vec<DrawList>,
    groups: Vec<ViewGroup>,
    map: Option<TextureView>,
    /// The size of the last map there was no memory for, which isn't tried again
    too_large: Option<u32>,
    cascades: Option<Cascades>,
    /// Of each part, in texels
    size: u32,
}

impl SunShadows {
    /// `lighting` is that of the [pipeline](crate::scene_pipeline::ScenePipeline::lighting)
    pub fn new(
        resources: &SceneResources,
        layout: &ViewLayout,
        lighting: &LightingBuffer,
    ) -> Result<Self, OutOfMemory> {
        let gpu = &resources.gpu;
        Ok(Self {
            gpu: gpu.clone(),
            lists: (0..MAX_CASCADES).map(|_| DrawList::new(gpu)).collect(),
            groups: (0..MAX_CASCADES).map(|_| ViewGroup::new(layout, lighting)).collect::<Result<_, _>>()?,
            map: None,
            too_large: None,
            cascades: None,
            size: 0,
        })
    }

    fn map(&mut self) -> Option<&TextureView> {
        let size = self.size * 2;
        if self.map.as_ref().is_none_or(|map| map.texture().width() != size) && self.too_large != Some(size) {
            // First, so that there is room for the next
            self.map = None;
            self.map = make_map(&self.gpu, "map of the shadows", size);
            self.too_large = self.map.is_none().then_some(size);
        }
        self.map.as_ref()
    }
}

impl ScenePass for SunShadows {
    fn name(&self) -> &'static str {
        "shadows"
    }

    fn prepare(&mut self, frame: &mut Frame, scene: &RenderScene, textures: &mut ViewTextures) {
        self.cascades = None;
        let settings = frame.input.settings;
        let Some(request) = frame.shadows() else { return };
        self.size = settings.Viewport_Shadow_Resolution.clamp(256, 8192) as u32;
        let (view, projection) = (&frame.input.view.drawn_view, &frame.projection);
        let bias_scale = settings.Viewport_Shadow_Bias_Scale;
        let Some(cascades) = Cascades::new(&request, view, projection, self.size, bias_scale) else { return };
        let Some(map) = self.map().cloned() else { return };

        let frustums: Vec<Frustum> = cascades.views.iter().map(|view| view.frustum()).collect();
        scene.list_shadow_casters(&frustums, settings.Viewport_Enable_Culling, &mut self.lists);
        cascades.fill(&mut frame.params, self.size);
        textures.shadow_map = Some(map);
        self.cascades = Some(cascades);
    }

    fn before_scene(&mut self, draw: &mut SceneDraw) {
        let Some((cascades, map)) = self.cascades.take().zip(self.map.as_ref()) else { return };
        let mut pass = begin(draw.encoder, "shadows", map);
        let size = self.size;
        for (number, view) in (0u32..).zip(&cascades.views) {
            let (list, group) = (&self.lists[number as usize], &self.groups[number as usize]);
            if list.is_empty(Part::All) {
                continue;
            }
            group.write(&self.gpu, &view.params(&draw.frame.params));
            let [x, y] = [number % 2 * size, number / 2 * size];
            pass.set_viewport(x as f32, y as f32, size as f32, size as f32, 0.0, 1.0);
            pass.set_scissor_rect(x, y, size, size);
            pass.set_bind_group(0, group.group(), &[]);
            list.record(&mut pass, draw.groups, Part::All);
        }
    }
}
