use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_settings::ViewportSettings;
use sb_viewport::Frustum;
use wgpu::{BindGroup, CommandEncoder, TextureUsages, TextureView};

use super::chain::PostChain;
use super::picking::{self, Picking};
use super::target::{attachment, depth_attachment, texture};
use super::tone_map::ToneMap;
use super::{
    Frame, FrameInput, FrameLook, LightingBuffer, PickFrom, Picked, PostPass, SceneDraw, ScenePass, SceneTarget,
    ViewGroup, ViewLayout, ViewTextures, DEPTH_FORMAT,
};
use crate::gpu_core::{self, read_buffer, OutOfMemory};
use crate::scene_core::{DrawList, Look, Part, RenderScene, RenderSet, SceneResources, SharedGroups, View};

#[derive(Debug, Clone, thiserror::Error)]
pub enum PipelineError {
    #[error(transparent)]
    Memory(#[from] OutOfMemory),
    #[error(transparent)]
    Pipeline(#[from] gpu_core::PipelineError),
}

/// What the last frame took of the processor, for the numbers over the picture
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameTimes {
    /// To find out what is in view
    pub cull: Duration,
    /// To make draws of it
    pub build: Duration,
    /// All of it. C#: `CPURenderTime`.
    pub total: Duration,
    /// How many renderables of the scene were drawn. C#: `RenderObjectCount`.
    pub visible: usize,
}

/// Draws the scene of one viewport, or of a preview, into a picture. The thread that draws the viewport owns it.
///
/// See the [module](super) for the order of a frame.
pub struct ScenePipeline {
    resources: Arc<SceneResources>,
    layout: Arc<ViewLayout>,
    passes: Vec<Box<dyn ScenePass>>,
    effects: PostChain,
    pub(crate) probe: super::Probe,
    tone_map: ToneMap,
    fxaa: super::post::fxaa::Fxaa,
    lighting: LightingBuffer,
    view: ViewGroup,
    /// As `view`, without the jitter
    steady_view: ViewGroup,
    scene_list: DrawList,
    overlay_list: DrawList,
    target: Option<SceneTarget>,
    /// Of the overlay, which isn't hidden by the scene
    overlay_depth: Option<TextureView>,
    picking: Option<Picking>,
    /// How many frames were moved by a part of a pixel
    jittered: u64,
    /// Additional samples for up to one temporal cycle when the user stops moving.
    /// Cap idle redraws even if a GPARAM specifies a very long jitter sequence.
    pub(crate) temporal_samples: u8,
    material_capture: bool,
    pub(crate) depth: super::DepthStatus,
    times: FrameTimes,
    look: FrameLook,
}

impl ScenePipeline {
    /// Includes the built-in effects. Editor mode bypasses them except for surface inspection.
    pub fn new(resources: &Arc<SceneResources>, layout: &Arc<ViewLayout>) -> Result<Self, PipelineError> {
        let gpu = &resources.gpu;
        let lighting = LightingBuffer::new(gpu)?;
        let meter = super::post::exposure::Meter::new(resources)?;
        let probe = meter.probe.clone();
        let exposure = meter.state.clone();
        let mut effects = PostChain::default();
        let inspection = super::post::screen_space::Inspection::default();
        effects.add(Box::new(super::post::screen_space::ambient::Ambient::new(resources, &inspection)?));
        effects.add(Box::new(super::post::screen_space::reflection::Reflection::new(resources, &inspection)?));
        effects.add(Box::new(super::post::screen_space::temporal::Temporal::new(resources)?));
        effects.add(Box::new(meter));
        effects.add(Box::new(super::post::screen_space::shaft::Shaft::new(resources, &exposure)?));
        for source in [super::post::bloom::Source::Bloom, super::post::bloom::Source::Glow] {
            effects.add(Box::new(super::post::bloom::Filter::new(resources, &exposure, source)?));
        }
        effects.add(Box::new(super::post::surface::Surface::new(resources, inspection)?));
        let mut passes = super::depth::passes(gpu, layout, &lighting)?;
        passes.push(Box::new(super::fog::Fog::new(resources, layout)?));
        Ok(Self {
            passes,
            effects,
            probe,
            tone_map: ToneMap::new(resources, exposure)?,
            fxaa: super::post::fxaa::Fxaa::new(resources)?,
            view: ViewGroup::new(layout, &lighting)?,
            steady_view: ViewGroup::new(layout, &lighting)?,
            lighting,
            scene_list: DrawList::new(gpu),
            overlay_list: DrawList::new(gpu),
            target: None,
            overlay_depth: None,
            picking: None,
            jittered: 0,
            temporal_samples: 0,
            material_capture: false,
            depth: super::DepthStatus::default(),
            times: FrameTimes::default(),
            look: FrameLook::default(),
            resources: resources.clone(),
            layout: layout.clone(),
        })
    }

    pub fn add_pass(&mut self, pass: Box<dyn ScenePass>) {
        self.passes.push(pass);
    }

    pub fn add_effect(&mut self, effect: Box<dyn PostPass>) {
        self.effects.add(effect);
    }

    /// The lightings of the view, for the [`ViewGroup`] of a pass
    pub fn lighting(&self) -> &LightingBuffer {
        &self.lighting
    }

    /// The scene as it was last drawn, before the effects
    pub fn target(&self) -> Option<&SceneTarget> {
        self.target.as_ref()
    }

    /// Enable before drawing a frame for [`crate::capture::MaterialOracleImages`].
    /// Ordinary viewports can avoid reserving an extra full HDR image.
    pub fn capture_materials(&mut self, enabled: bool) {
        self.material_capture = enabled;
    }

    pub fn times(&self) -> FrameTimes {
        self.times
    }

    /// The plane along the requested direction under each group of the selection. This draws
    /// a private 512 square depth map and reads one float per group, without changing the view.
    pub fn snap_depth(
        &self,
        scene: &RenderScene,
        input: &FrameInput,
        request: &super::SnapDepthRequest,
    ) -> sb_contract::Result<Vec<Option<f32>>> {
        request.draw(&self.resources, &self.layout, &self.lighting, scene, &Frame::new(input))
    }

    pub fn look(&self) -> &FrameLook {
        &self.look
    }

    /// The names of the effects over the whole picture that the last frame has
    pub fn effects(&self) -> &[&'static str] {
        &self.effects.ran
    }

    /// The last completed exposure reading for the rendering tool.
    pub fn exposure(&self) -> Option<super::ExposureReading> {
        self.probe.reading()
    }

    /// Draws `scene` into `output`, which has the [format of pictures](crate::presenter::TARGET_FORMAT) and the size of the
    /// view. False if there was no memory or the graphics card refused the work.
    pub fn draw(&mut self, scene: &RenderScene, input: &FrameInput, output: &TextureView) -> bool {
        let begun = Instant::now();
        let mut frame = Frame::new(input);
        if !super::post::exposure::enabled(&frame) {
            self.probe.clear();
        }
        if !self.resize(frame.size) {
            return false;
        }
        let temporal = self.effects.needs_jitter(&frame);
        self.temporal_samples = if temporal {
            frame.lighting.map_or(8, |l| l.post_effects.anti_alias.jitter_count).clamp(1, 64) as u8 - 1
        } else {
            0
        };
        if temporal {
            frame.jitter(self.jittered);
            self.jittered += 1;
        }
        // What is drawn after the opaque part finds it
        frame.params.scene_depth_texture = 1;
        let mut textures = ViewTextures::default();
        for pass in &mut self.passes {
            pass.prepare(&mut frame, scene, &mut textures);
        }
        let look = if input.settings.Viewport_Wireframe_Enable { Look::Wireframe } else { Look::Shaded };
        let view = view_of(&frame, input.view.frustum(), look);
        scene.list_view(RenderSet::Scene, &view, &mut self.scene_list);
        scene.list_view(RenderSet::Overlay, &view, &mut self.overlay_list);
        frame.can_glow = self.scene_list.can_glow();

        let resources = self.resources.clone();
        // It submits, so the buffers of the frame are written after it
        let groups = resources.update();
        self.write(&frame);
        let label = Some("scene");
        let mut encoder = resources.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label });
        self.draw_scene(&mut encoder, &groups, &frame, textures);
        let Some(target) = &self.target else { return false };
        let finished = self.effects.run(&mut encoder, &resources, &frame, target);
        // A temporal pass already reconstructs the jittered picture. Never filter that result a second time.
        let intermediate = if temporal { None } else { self.fxaa.image(&resources, &frame) };
        let tone_map =
            self.tone_map.draw(&mut encoder, &resources, &frame, &finished, intermediate.as_ref().unwrap_or(output));
        self.look = FrameLook::of(&frame, tone_map);
        self.passes.iter().for_each(|pass| pass.report(&frame, &mut self.look));
        if let Some(source) = intermediate {
            self.fxaa.draw(&mut encoder, &resources, &frame, &source, output);
            self.effects.ran.push("FXAA");
        }
        self.draw_overlay(&mut encoder, &groups, output);
        if resources.gpu.submit("drawing the scene and its effects", encoder.finish()).is_none() {
            return false;
        }
        let (scene, overlay) = (self.scene_list.times(), self.overlay_list.times());
        self.depth = frame.depth;
        self.times = FrameTimes {
            cull: scene.cull + overlay.cull,
            build: scene.build + overlay.build,
            total: begun.elapsed(),
            visible: self.scene_list.draws(),
        };
        true
    }

    /// What is at `cursor`, in pixels from the top left. Renderables without a pipeline for it let a click through.
    ///
    /// It draws them once more and waits for the answer, so call it for a click and not in every frame.
    pub fn pick(
        &mut self,
        scene: &RenderScene,
        input: &FrameInput,
        cursor: [i32; 2],
        from: PickFrom,
    ) -> Option<Picked> {
        let frame = Frame::new(input);
        let resources = self.resources.clone();
        let gpu = &resources.gpu;
        if self.picking.is_none() {
            let made = Picking::new(gpu);
            self.picking = made.map_err(|error| gpu.report(error.to_string())).ok();
        }
        let is_inside = (0..2).all(|axis| (0..frame.size[axis] as i32).contains(&cursor[axis]));
        let picking = self.picking.as_ref().filter(|_| is_inside)?;

        // As when it is drawn, that goes by the view without the shaking of the camera
        let around = picking::around(&input.view.view_projection, cursor, frame.size);
        let view = view_of(&frame, Frustum::new(&around), Look::Picking);
        let lists = [(RenderSet::Scene, &mut self.scene_list), (RenderSet::Overlay, &mut self.overlay_list)];
        let lists = lists.into_iter().filter(|(set, _)| from == PickFrom::All || *set == RenderSet::Overlay);
        let lists: Vec<&mut DrawList> = lists
            .map(|(set, list)| {
                scene.list_view(set, &view, list);
                list
            })
            .filter(|list| !list.is_empty(Part::All))
            .collect();
        if lists.is_empty() {
            return None;
        }

        let groups = resources.update();
        self.steady_view.write(gpu, &frame.params);
        self.lighting.write(gpu, &frame.lighting_sets);
        let label = Some("picking");
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label });
        {
            let mut pass = picking.begin(&mut encoder, cursor, frame.size);
            pass.set_bind_group(0, self.steady_view.with(&self.layout, &ViewTextures::default()), &[]);
            lists.iter().for_each(|list| list.record(&mut pass, &groups, Part::All));
        }
        picking.copy(&mut encoder);
        gpu.submit("picking a scene object", encoder.finish())?;
        let (buffer, range) = picking.bytes();
        let (entity, depth) = picking::nearest(&read_buffer(gpu, buffer, range).ok()?)?;
        Some(Picked { selects: scene.picked(entity, scene.moment()), depth })
    }

    /// False without memory for it
    fn resize(&mut self, size: [u32; 2]) -> bool {
        if self.target.as_ref().is_none_or(|target| target.size != size) {
            // First, so that there is room for the next
            self.target = None;
            self.overlay_depth = None;
            self.target = SceneTarget::new(&self.resources.gpu, size);
        }
        self.target.as_mut().is_some_and(|t| t.reserve_opaque_color(&self.resources.gpu, self.material_capture))
    }

    fn write(&self, frame: &Frame) {
        let gpu = &self.resources.gpu;
        self.view.write(gpu, &frame.params);
        let mut params = frame.params;
        params.projection = frame.projection;
        self.steady_view.write(gpu, &params);
        self.lighting.write(gpu, &frame.lighting_sets);
    }

    fn draw_scene(
        &mut self,
        encoder: &mut CommandEncoder,
        groups: &SharedGroups,
        frame: &Frame,
        mut textures: ViewTextures,
    ) {
        let Some(target) = &mut self.target else { return };
        let (layout, resources, list) = (&self.layout, &self.resources, &self.scene_list);
        let view = self.view.with(layout, &textures);
        for pass in &mut self.passes {
            pass.before_scene(&mut SceneDraw { encoder, resources, groups, view, frame, target });
        }
        draw_part(target.begin(encoder, "opaque", Some(frame.background)), view, groups, list, Part::Opaque);

        target.copy_depth(encoder);
        textures.scene_depth = target.depth_copy().cloned();
        let view = self.view.with(layout, &textures);
        for pass in &mut self.passes {
            pass.after_opaque(&mut SceneDraw { encoder, resources, groups, view, frame, target });
        }
        if !list.is_empty(Part::Transparent) {
            draw_part(target.begin(encoder, "transparent", None), view, groups, list, Part::Transparent);
        }
        if !list.is_empty(Part::ScreenEffects) {
            // Distortion and blur must leave the scene alone if no copy could be made.
            if let Some(color) = target.copy_color(&resources.gpu, encoder).cloned() {
                textures.scene_color = Some(color);
                let view = self.view.with(layout, &textures);
                draw_part(target.begin(encoder, "screen effects", None), view, groups, list, Part::ScreenEffects);
            }
        }
        let view = self.view.group();
        for pass in &mut self.passes {
            pass.after_scene(&mut SceneDraw { encoder, resources, groups, view, frame, target });
        }
    }

    /// Over the finished picture, so that its colours are shown as they are
    fn draw_overlay(&mut self, encoder: &mut CommandEncoder, groups: &SharedGroups, output: &TextureView) {
        if self.overlay_list.is_empty(Part::All) {
            return;
        }
        let Some(target) = &self.target else { return };
        if self.overlay_depth.is_none() {
            let usage = TextureUsages::RENDER_ATTACHMENT;
            self.overlay_depth = texture(&self.resources.gpu, "depth of the overlay", target.size, DEPTH_FORMAT, usage);
        }
        let Some(depth) = &self.overlay_depth else { return };
        let textures = ViewTextures { scene_depth: target.depth_copy().cloned(), ..Default::default() };
        let view = self.steady_view.with(&self.layout, &textures);
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("overlay"),
            color_attachments: &[Some(attachment(output, None))],
            depth_stencil_attachment: Some(depth_attachment(depth, true)),
            ..Default::default()
        });
        draw_part(pass, view, groups, &self.overlay_list, Part::All);
    }
}

fn draw_part(mut pass: wgpu::RenderPass, view: &BindGroup, groups: &SharedGroups, list: &DrawList, part: Part) {
    pass.set_bind_group(0, view, &[]);
    list.record(&mut pass, groups, part);
}

fn view_of(frame: &Frame, frustum: Frustum, look: Look) -> View {
    let settings: &ViewportSettings = frame.input.settings;
    View {
        frustum,
        eye: frame.input.view.position,
        culling: settings.Viewport_Enable_Culling,
        // Its shaders are only slow with the lighting of the game
        depth_prepass: settings.Viewport_Depth_Prepass && frame.features.is_game,
        look,
    }
}
