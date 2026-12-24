use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use parking_lot::{Condvar, Mutex};
use sb_core::app_host::crash::guarded;
use wgpu::{BindGroupLayout, BindGroupLayoutEntry, ColorTargetState, DepthStencilState, PrimitiveState};

use super::{call, Callback, Gpu, Shader, ShaderError, ShaderKey, Shaders};

/// Values for a shader's `override`s by their `@id`, which are the numbers of the C# shaders' specialization constants. A
/// shader that has no constant with a number ignores its value, as in Vulkan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Constants(BTreeMap<u16, u64>);

impl Constants {
    pub fn new() -> Self {
        Self::default()
    }

    /// `true` is 1. Every `i32`, `u32` and `f32` can be given.
    pub fn with(mut self, id: u16, value: impl Into<f64>) -> Self {
        self.0.insert(id, value.into().to_bits());
        self
    }

    pub fn iter(&self) -> impl Iterator<Item = (u16, f64)> + '_ {
        self.0.iter().map(|(id, value)| (*id, f64::from_bits(*value)))
    }

    /// Those the shader has
    fn of(&self, shader: &Shader) -> Vec<(String, f64)> {
        let used = self.0.iter().filter(|(id, _)| shader.overrides.contains(id));
        used.map(|(id, value)| (id.to_string(), f64::from_bits(*value))).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VertexLayout {
    pub stride: u64,
    pub step: wgpu::VertexStepMode,
    pub attributes: Vec<wgpu::VertexAttribute>,
}

/// All that makes one render pipeline different from another
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RenderPipelineDesc {
    pub shader: ShaderKey,
    pub vertex: &'static str,
    /// `None` for passes that only write depth
    pub fragment: Option<&'static str>,
    pub constants: Constants,
    /// In the order of the groups. Take them from [`Pipelines::layout`], so that equal ones are the same.
    pub layouts: Vec<BindGroupLayout>,
    pub vertices: Option<VertexLayout>,
    pub primitive: PrimitiveState,
    pub depth: Option<DepthStencilState>,
    pub targets: Vec<Option<ColorTargetState>>,
}

impl RenderPipelineDesc {
    /// A mesh pipeline with the entry points `vs_main` and `fs_main`, drawing triangles to one target without depth
    pub fn new(shader: ShaderKey, layouts: Vec<BindGroupLayout>, target: wgpu::TextureFormat) -> Self {
        Self {
            shader,
            vertex: "vs_main",
            fragment: Some("fs_main"),
            constants: Constants::new(),
            layouts,
            vertices: None,
            primitive: PrimitiveState::default(),
            depth: None,
            targets: vec![Some(target.into())],
        }
    }

    /// A pass over the whole target. The shader includes `FullScreen.wgsl`; draw it with `draw(0..3, 0..1)`.
    pub fn full_screen(shader: ShaderKey, layouts: Vec<BindGroupLayout>, target: wgpu::TextureFormat) -> Self {
        Self { vertex: "vs_full_screen", ..Self::new(shader, layouts, target) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PipelineError {
    #[error(transparent)]
    Shader(#[from] ShaderError),
    #[error("pipeline {shader}: {message}")]
    Pipeline { shader: String, message: String },
}

type Built = Result<wgpu::RenderPipeline, PipelineError>;

pub enum PipelineState {
    Ready(wgpu::RenderPipeline),
    /// The callback will be called
    Building,
    /// It never will be ready. The error was reported.
    Failed,
}

enum Entry {
    Building(Vec<Callback>),
    Built(Built),
}

/// Shaders, layouts and pipelines, each made once. Making a render pipeline compiles its shaders for the card, which can
/// take a second, so [`Pipelines::request`] does it on other threads.
///
/// Dropping it waits for the pipelines that are being made, and leaves out those that aren't begun. Do so before the program
/// ends: a driver that is unloaded while it works crashes.
pub struct Pipelines {
    shared: Arc<Shared>,
    layouts: Mutex<HashMap<Vec<BindGroupLayoutEntry>, BindGroupLayout>>,
    threads: Vec<JoinHandle<()>>,
}

struct Shared {
    gpu: Arc<Gpu>,
    shaders: Shaders,
    render: Mutex<HashMap<RenderPipelineDesc, Entry>>,
    /// Pipelines with the same groups share theirs, because DX12 binds all groups again after a change to another
    pipeline_layouts: Mutex<HashMap<Vec<BindGroupLayout>, wgpu::PipelineLayout>>,
    queue: Mutex<Queue>,
    wake: Condvar,
    /// How many render pipelines were compiled
    #[cfg(test)]
    made: std::sync::atomic::AtomicUsize,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    stopped: bool,
}

enum Job {
    Build(Box<RenderPipelineDesc>),
    Call(Vec<Callback>),
}

impl Pipelines {
    pub fn new(gpu: &Arc<Gpu>, shaders: Shaders) -> Self {
        let shared = Arc::new(Shared {
            gpu: gpu.clone(),
            shaders,
            render: Default::default(),
            pipeline_layouts: Default::default(),
            queue: Default::default(),
            wake: Condvar::new(),
            #[cfg(test)]
            made: Default::default(),
        });
        // Half of the processors, since models are being loaded at the same time
        let count = thread::available_parallelism().map_or(1, |count| (count.get() / 2).clamp(1, 4));
        let start = |_| {
            let shared = shared.clone();
            let thread = thread::Builder::new().name("pipelines".to_owned());
            thread.spawn(move || shared.work()).expect("a thread can be started")
        };
        let threads = (0..count).map(start).collect();
        Self { shared, layouts: Default::default(), threads }
    }

    pub fn shaders(&self) -> &Shaders {
        &self.shared.shaders
    }

    /// The bind group layout with these entries. Equal entries give the same layout, with the label it was first made with.
    pub fn layout(&self, label: &str, entries: &[BindGroupLayoutEntry]) -> BindGroupLayout {
        let make = || {
            let descriptor = wgpu::BindGroupLayoutDescriptor { label: Some(label), entries };
            self.shared.gpu.device.create_bind_group_layout(&descriptor)
        };
        self.layouts.lock().entry(entries.to_vec()).or_insert_with(make).clone()
    }

    /// The pipeline, made on this thread if it isn't there yet. For passes there are few of.
    pub fn render(&self, desc: &RenderPipelineDesc) -> Built {
        if let Some(Entry::Built(built)) = self.shared.render.lock().get(desc) {
            return built.clone();
        }
        let (built, waiting) = self.shared.build(desc);
        if !waiting.is_empty() {
            // Not here: they may lock what the caller holds
            self.shared.add(Job::Call(waiting));
        }
        built
    }

    /// The pipeline if it is there. If not it is made on another thread, and `when_built` is then called there, once,
    /// whether that worked or not: ask again after it. It isn't called if self is dropped before.
    pub fn request(&self, desc: &RenderPipelineDesc, when_built: impl FnOnce() + Send + 'static) -> PipelineState {
        let mut render = self.shared.render.lock();
        match render.get_mut(desc) {
            Some(Entry::Built(Ok(pipeline))) => PipelineState::Ready(pipeline.clone()),
            Some(Entry::Built(Err(_))) => PipelineState::Failed,
            Some(Entry::Building(callbacks)) => {
                callbacks.push(Box::new(when_built));
                PipelineState::Building
            }
            None => {
                render.insert(desc.clone(), Entry::Building(vec![Box::new(when_built)]));
                drop(render);
                self.shared.add(Job::Build(Box::new(desc.clone())));
                PipelineState::Building
            }
        }
    }

    /// Whether pipelines are being made on other threads, so meshes are missing or look as they did before
    pub fn is_building(&self) -> bool {
        self.shared.render.lock().values().any(|entry| matches!(entry, Entry::Building(_)))
    }

    #[cfg(test)]
    pub(super) fn made(&self) -> usize {
        self.shared.made.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// A compute pipeline with the entry point `cs_main`, and its workgroup size. It isn't kept.
    pub(super) fn compute(
        &self,
        key: &ShaderKey,
        constants: &Constants,
        layouts: &[&BindGroupLayout],
    ) -> Result<(wgpu::ComputePipeline, [u32; 3]), PipelineError> {
        self.shared.catch(key, || self.shared.make_compute(key, constants, layouts))
    }
}

impl Drop for Pipelines {
    fn drop(&mut self) {
        let left_out = {
            let mut queue = self.shared.queue.lock();
            queue.stopped = true;
            std::mem::take(&mut queue.jobs)
        };
        self.shared.wake.notify_all();
        for thread in self.threads.drain(..) {
            // A callback can be what had the last reference to self
            if thread.thread().id() != thread::current().id() {
                let _ = thread.join();
            }
        }
        drop(left_out);
    }
}

impl Shared {
    fn add(&self, job: Job) {
        self.queue.lock().jobs.push_back(job);
        self.wake.notify_one();
    }

    /// The next job, or `None` when it is time to end
    fn next(&self) -> Option<Job> {
        let mut queue = self.queue.lock();
        while !queue.stopped {
            if let Some(job) = queue.jobs.pop_front() {
                return Some(job);
            }
            self.wake.wait(&mut queue);
        }
        None
    }

    fn work(&self) {
        while let Some(job) = self.next() {
            let callbacks = match job {
                Job::Build(desc) if self.is_built(&desc) => continue,
                Job::Build(desc) => self.build(&desc).1,
                Job::Call(callbacks) => callbacks,
            };
            call(&self.gpu, callbacks);
        }
    }

    fn is_built(&self, desc: &RenderPipelineDesc) -> bool {
        matches!(self.render.lock().get(desc), Some(Entry::Built(_)))
    }

    fn make_compute(
        &self,
        key: &ShaderKey,
        constants: &Constants,
        layouts: &[&BindGroupLayout],
    ) -> Result<(wgpu::ComputePipeline, [u32; 3]), PipelineError> {
        const ENTRY: &str = "cs_main";
        let shader = self.shaders.get(key)?;
        let error = |message| PipelineError::Pipeline { shader: key.to_string(), message };
        let group = shader.workgroups.iter().find(|(name, _)| name == ENTRY).map(|(_, size)| *size);
        let group = group.ok_or_else(|| error(format!("it has no compute shader {ENTRY}")))?;
        let constants = constants.of(&shader);
        let constants: Vec<_> = constants.iter().map(|(id, value)| (id.as_str(), *value)).collect();
        let layout = self.pipeline_layout(layouts.iter().copied().cloned().collect()).map_err(error)?;
        let pipeline = self.checked(|device| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(&key.to_string()),
                layout: Some(&layout),
                module: &shader.module,
                entry_point: Some(ENTRY),
                compilation_options: wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() },
                cache: None,
            })
        });
        Ok((pipeline.map_err(error)?, group))
    }

    /// Makes a pipeline and keeps it, and gives it with the callbacks that wait for it. Two threads may make the same one;
    /// the first is kept.
    fn build(&self, desc: &RenderPipelineDesc) -> (Built, Vec<Callback>) {
        let built = self.catch(&desc.shader, || self.make(desc));
        if let Err(error) = &built {
            self.gpu.report(error.to_string());
        }
        let mut render = self.render.lock();
        let entry = render.entry(desc.clone()).or_insert_with(|| Entry::Building(Vec::new()));
        let callbacks = match entry {
            Entry::Built(first) => return (first.clone(), Vec::new()),
            Entry::Building(callbacks) => std::mem::take(callbacks),
        };
        *entry = Entry::Built(built.clone());
        (built, callbacks)
    }

    fn make(&self, desc: &RenderPipelineDesc) -> Built {
        #[cfg(test)]
        self.made.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let error = |message| PipelineError::Pipeline { shader: desc.shader.to_string(), message };
        let shader = self.shaders.get(&desc.shader)?;
        let constants = desc.constants.of(&shader);
        let constants: Vec<_> = constants.iter().map(|(id, value)| (id.as_str(), *value)).collect();
        let options = wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() };
        let vertices = desc.vertices.as_ref().map(|layout| wgpu::VertexBufferLayout {
            array_stride: layout.stride,
            step_mode: layout.step,
            attributes: &layout.attributes,
        });
        let layout = self.pipeline_layout(desc.layouts.clone()).map_err(error)?;
        let pipeline = self.checked(|device| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&desc.shader.to_string()),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader.module,
                    entry_point: Some(desc.vertex),
                    compilation_options: options.clone(),
                    buffers: if vertices.is_some() { std::slice::from_ref(&vertices) } else { &[] },
                },
                primitive: desc.primitive,
                depth_stencil: desc.depth.clone(),
                multisample: Default::default(),
                fragment: desc.fragment.map(|entry| wgpu::FragmentState {
                    module: &shader.module,
                    entry_point: Some(entry),
                    compilation_options: options,
                    targets: &desc.targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        pipeline.map_err(error)
    }

    fn pipeline_layout(&self, layouts: Vec<BindGroupLayout>) -> Result<wgpu::PipelineLayout, String> {
        let mut made = self.pipeline_layouts.lock();
        if let Some(layout) = made.get(&layouts) {
            return Ok(layout.clone());
        }
        let layout = self.checked(|device| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("3D view"),
                bind_group_layouts: &layouts.iter().map(Some).collect::<Vec<_>>(),
                immediate_size: 0,
            })
        })?;
        made.insert(layouts, layout.clone());
        Ok(layout)
    }

    /// Takes a panic as an error: it is a fault in translating the shader, and shouldn't end the program or leave meshes
    /// waiting for ever
    fn catch<T>(
        &self,
        shader: &ShaderKey,
        make: impl FnOnce() -> Result<T, PipelineError>,
    ) -> Result<T, PipelineError> {
        guarded(make).unwrap_or_else(|| {
            let message = "the shader compiler failed, the log says how".to_owned();
            Err(PipelineError::Pipeline { shader: shader.to_string(), message })
        })
    }

    /// What `make` gives, or the error it causes
    fn checked<T>(&self, make: impl FnOnce(&wgpu::Device) -> T) -> Result<T, String> {
        let scopes = [wgpu::ErrorFilter::Validation, wgpu::ErrorFilter::Internal, wgpu::ErrorFilter::OutOfMemory]
            .map(|filter| self.gpu.device.push_error_scope(filter));
        let made = make(&self.gpu.device);
        // The last one pushed is popped first, and all of them are
        let errors = scopes.into_iter().rev().filter_map(|scope| pollster::block_on(scope.pop()));
        match errors.reduce(|first, _| first) {
            Some(error) => Err(error.to_string()),
            None => Ok(made),
        }
    }
}
