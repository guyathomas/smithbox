use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};

use wgpu::{
    BindGroupLayout, BindGroupLayoutEntry, BindingType, BufferBindingType, BufferUsages, ShaderStages,
    TextureSampleType, TextureView, TextureViewDimension,
};

use crate::gpu_core::{ComputePass, Constants, PipelineError, ShaderKey};
use crate::scene_core::SceneResources;
use crate::scene_pipeline::{create_buffer, SceneDraw};

/// Asks something of the next picture that a viewport draws. Any thread can have one.
///
/// Nothing is drawn because of it: tell the viewport that something changed.
pub struct Probe<Q, A> {
    waiting: Arc<Mutex<Option<Asked<Q, A>>>>,
}

pub(super) struct Asked<Q, A> {
    pub question: Q,
    pub answer: Sender<A>,
}

impl<Q, A> Clone for Probe<Q, A> {
    fn clone(&self) -> Self {
        Self { waiting: self.waiting.clone() }
    }
}

impl<Q, A> Probe<Q, A> {
    pub(super) fn new() -> Self {
        Self { waiting: Arc::default() }
    }

    /// The answer comes some frames later. None comes, and the channel ends, if something else is asked before the next picture, or if
    /// the card fails.
    pub fn ask(&self, question: Q) -> Receiver<A> {
        let (answer, answers) = channel();
        *self.lock() = Some(Asked { question, answer });
        answers
    }

    /// Whether a picture has to be drawn for it
    pub fn is_waiting(&self) -> bool {
        self.lock().is_some()
    }

    pub(super) fn take(&self) -> Option<Asked<Q, A>> {
        self.lock().take()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Asked<Q, A>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A compute shader that reads a map of the depth and a list, and gives back a number for each entry of the list
pub(super) struct DepthReader {
    pass: ComputePass,
    layout: BindGroupLayout,
}

impl DepthReader {
    pub fn new(resources: &SceneResources, shader: &'static str) -> Result<Self, PipelineError> {
        let entry = |binding, ty| BindGroupLayoutEntry { binding, visibility: ShaderStages::COMPUTE, ty, count: None };
        let list = |read_only| BindingType::Buffer {
            ty: BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let depth = BindingType::Texture {
            sample_type: TextureSampleType::Depth,
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        };
        let entries = [entry(0, depth), entry(1, list(true)), entry(2, list(false))];
        let layout = resources.pipelines.layout("depth reader", &entries);
        let pass = ComputePass::new(&resources.pipelines, &ShaderKey::new(shader), &Constants::default(), &[&layout])?;
        Ok(Self { pass, layout })
    }

    /// `threads` is how many the shader needs for `count` numbers. `then` is called once the card is done, and not if it fails.
    pub fn read(
        &self,
        draw: &mut SceneDraw,
        depth: &TextureView,
        list: &[u8],
        count: usize,
        threads: [u32; 3],
        then: impl FnOnce(Vec<u32>) + Send + 'static,
    ) {
        let gpu = &draw.resources.gpu;
        let size = count as u64 * 4;
        let make = |label, size, usage| {
            let made = create_buffer(gpu, label, size, usage);
            made.map_err(|error| gpu.report(error.to_string())).ok()
        };
        // Not kept, so that one can be asked for while the last is on its way
        let Some(entries) = make("what is asked of the depth", list.len() as u64, BufferUsages::STORAGE) else {
            return;
        };
        let usage = BufferUsages::STORAGE | BufferUsages::COPY_SRC;
        let Some(numbers) = make("what is found in the depth", size, usage) else { return };
        let Some(answer) = make("answer of the depth", size, BufferUsages::MAP_READ) else { return };
        gpu.queue.write_buffer(&entries, 0, list);

        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("depth reader"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth) },
                wgpu::BindGroupEntry { binding: 1, resource: entries.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: numbers.as_entire_binding() },
            ],
        });
        {
            let label = Some("depth reader");
            let descriptor = wgpu::ComputePassDescriptor { label, timestamp_writes: None };
            self.pass.dispatch(&mut draw.encoder.begin_compute_pass(&descriptor), &[&group], threads);
        }
        draw.encoder.copy_buffer_to_buffer(&numbers, 0, &answer, 0, size);
        let mapped = answer.clone();
        draw.encoder.map_buffer_on_submit(&answer, wgpu::MapMode::Read, .., move |result| {
            let Some(bytes) = result.ok().and_then(|()| mapped.get_mapped_range(..).ok()) else { return };
            then(bytes.as_chunks::<4>().0.iter().map(|bytes| u32::from_le_bytes(*bytes)).collect());
        });
    }
}
