use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;
use wgpu::{BindGroupLayout, BindingResource, Buffer, BufferUsages, Sampler, ShaderStages};

use crate::gpu_core::{ComputePass, Constants, ShaderKey};
use crate::scene_core::SceneResources;
use crate::scene_pipeline::{
    bind, create_buffer, record, Addition, Frame, PipelineError, PostDraw, PostKind, PostPass, Record, Slot,
};

/// What was measured, in stops: 1 is twice the light
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExposureState {
    /// How much brighter the picture is made
    pub ev: f32,
    /// Where that is heading
    pub target: f32,
    /// The mean of the light in the units of the game, as a power of 2
    pub mean: f32,
}

/// Shows what the last pictures had
#[derive(Debug, Clone, Default)]
pub struct ExposureWatch(Arc<Mutex<Option<ExposureState>>>);

impl ExposureWatch {
    /// `None` while it is off
    pub fn get(&self) -> Option<ExposureState> {
        *self.0.lock()
    }
}

record! {
    /// `autoExposureParams` of `AutoExposure.wgsl`
    pub struct AutoExposureParams {
        middle_gray: f32,
        adaption_min: f32,
        adaption_max: f32,
        center_weight: f32,
        /// Since the last frame
        seconds: f32,
        light_adapt_speed: f32,
        dark_adapt_speed: f32,
        /// Of the map, which is in the picture
        exposure: f32,
        /// 1 to be at the target at once
        jumps: f32,
        _rest: [f32; 3],
    }
}

/// How many seconds the last frame is ago. The argument is whether the exposure has stood still since.
pub(super) type Clock = Box<dyn FnMut(bool) -> f32 + Send>;

/// Measures the light of the picture and moves the exposure towards it, as fast as the map says.
///
/// Pictures are only drawn when something changes, so it asks for more of them until it stands still.
pub struct AutoExposure {
    pass: ComputePass,
    layout: BindGroupLayout,
    sampler: Sampler,
    params: Buffer,
    state: Buffer,
    watch: ExposureWatch,
    clock: Clock,
    was_active: bool,
}

/// So close to the target that nobody sees a difference
const STILL: f32 = 0.005;

impl AutoExposure {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        let mut last: Option<Instant> = None;
        let clock = move |stood_still| {
            let now = Instant::now();
            let seconds = last.replace(now).map_or(0.0, |last| (now - last).as_secs_f32());
            // It didn't look for that long, so it can't have adapted meanwhile
            if stood_still {
                seconds.min(1.0 / 30.0)
            } else {
                seconds
            }
        };
        Self::with_clock(resources, Box::new(clock))
    }

    pub(super) fn with_clock(resources: &SceneResources, clock: Clock) -> Result<Self, PipelineError> {
        let gpu = &resources.gpu;
        let storage = wgpu::BindGroupLayoutEntry {
            binding: 3,
            visibility: ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let [params, scene, sampler] = [(0, Slot::Params), (1, Slot::Smooth), (2, Slot::Sampler)]
            .map(|(at, slot)| slot.entry(at, ShaderStages::COMPUTE));
        let layout = resources.pipelines.layout("auto exposure", &[params, scene, sampler, storage]);
        let shader = ShaderKey::new("AutoExposure");
        let state = BufferUsages::STORAGE | BufferUsages::UNIFORM | BufferUsages::COPY_SRC;
        Ok(Self {
            pass: ComputePass::new(&resources.pipelines, &shader, &Constants::default(), &[&layout])?,
            layout,
            // The places next to the edge also get a little of the other side, as in the C#
            sampler: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("auto exposure"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            params: create_buffer(gpu, "params of the auto exposure", AutoExposureParams::SIZE, BufferUsages::UNIFORM)?,
            state: create_buffer(gpu, "auto exposure", 16, state)?,
            watch: ExposureWatch::default(),
            clock,
            was_active: false,
        })
    }

    pub fn watch(&self) -> ExposureWatch {
        self.watch.clone()
    }

    fn is_on(frame: &Frame) -> bool {
        let is_wanted = frame.features.post_effects && frame.input.settings.Viewport_Post_Auto_Exposure;
        is_wanted && frame.lighting.is_some_and(|lighting| lighting.auto_exposure)
    }

    /// Reads what this frame measures, and asks for the next one if the exposure still moves
    fn read_back(&self, draw: &mut PostDraw, speeds: [f32; 2]) {
        let gpu = &draw.resources.gpu;
        // Not kept, because the last one can still be on its way
        let answer = match create_buffer(gpu, "answer of the auto exposure", 16, BufferUsages::MAP_READ) {
            Ok(answer) => answer,
            Err(error) => return gpu.report(error.to_string()),
        };
        draw.encoder.copy_buffer_to_buffer(&self.state, 0, &answer, 0, 16);
        let (mapped, watch, again) = (answer.clone(), self.watch.clone(), draw.again.clone());
        draw.encoder.map_buffer_on_submit(&answer, wgpu::MapMode::Read, .., move |result| {
            let Some(bytes) = result.ok().and_then(|()| mapped.get_mapped_range(..).ok()) else { return };
            let [ev, target, mean, _] =
                [0, 4, 8, 12].map(|at| f32::from_le_bytes([0, 1, 2, 3].map(|byte| bytes[at + byte])));
            *watch.0.lock() = Some(ExposureState { ev, target, mean });
            let [light, dark] = speeds;
            if (target - ev).abs() > STILL && (if target < ev { light } else { dark }) > 0.0 {
                again.ask();
            }
        });
    }
}

impl PostPass for AutoExposure {
    fn name(&self) -> &'static str {
        "Auto Exposure"
    }

    fn kind(&self) -> PostKind {
        PostKind::Measures
    }

    fn begin_frame(&mut self, frame: &Frame) {
        if !Self::is_on(frame) {
            self.was_active = false;
            *self.watch.0.lock() = None;
        }
    }

    fn is_active(&self, frame: &Frame) -> bool {
        Self::is_on(frame)
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let lighting = draw.frame.lighting?;
        let settings = lighting.post_effects.auto_exposure;
        let stood_still = self.watch.get().is_some_and(|state| (state.target - state.ev).abs() <= STILL);
        let params = AutoExposureParams {
            middle_gray: lighting.middle_gray,
            adaption_min: settings.adaption_min,
            adaption_max: settings.adaption_max,
            center_weight: settings.center_weight,
            seconds: (self.clock)(stood_still).clamp(0.0, 0.5),
            light_adapt_speed: settings.light_adapt_speed,
            dark_adapt_speed: settings.dark_adapt_speed,
            exposure: lighting.exposure * draw.frame.input.settings.Viewport_Map_Lighting_Exposure_Scale,
            jumps: if self.was_active { 0.0 } else { 1.0 },
            _rest: [0.0; 3],
        };
        let gpu = &draw.resources.gpu;
        gpu.queue.write_buffer(&self.params, 0, &params.to_bytes());
        let bound = [
            self.params.as_entire_binding(),
            BindingResource::TextureView(draw.source),
            BindingResource::Sampler(&self.sampler),
            self.state.as_entire_binding(),
        ];
        let group = bind(gpu, "auto exposure", &self.layout, &bound);
        {
            let label = Some("auto exposure");
            let descriptor = wgpu::ComputePassDescriptor { label, timestamp_writes: None };
            // One group, which looks at all of the picture
            self.pass.dispatch(&mut draw.encoder.begin_compute_pass(&descriptor), &[&group], [1; 3]);
        }
        self.was_active = true;
        draw.found.exposure = self.state.clone();
        self.read_back(draw, [settings.light_adapt_speed, settings.dark_adapt_speed]);
        None
    }
}
