use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use wgpu::util::DrawIndexedIndirectArgs;
use wgpu::{BufferUsages, IndexFormat, RenderPass, RenderPipeline};

use super::render_key::RenderKey;
use super::scene::Entry;
use super::{InstancePool, MeshDraw, SharedGroups};
use crate::gpu_core::{GeometryBuffers, Gpu};

/// So many draws are recorded one by one. For more, a single command that reads them from a buffer takes less time.
const MAX_DIRECT: usize = 2;
const ARGUMENTS_SIZE: u64 = size_of::<DrawIndexedIndirectArgs>() as u64;

/// What one pass draws, in order. A [`RenderScene`](super::RenderScene) fills it, once in a frame. Keep it for the next
/// one, so that its memory is used again.
///
/// It has all it needs to draw: what happens to the scene afterwards changes nothing in it.
pub struct DrawList {
    gpu: Arc<Gpu>,
    queue: Queue,
    batches: Batches<State>,
    /// The arguments of all draws
    buffer: Option<wgpu::Buffer>,
    /// Whether they were written to it, which is only done if a batch is long enough
    is_uploaded: bool,
    times: ListTimes,
}

/// How long it took to fill a [`DrawList`]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ListTimes {
    /// To find out what is in view. C#: `OctreeCullTime`.
    pub cull: Duration,
    /// To make draws of it. C#: `CPUDrawTime`.
    pub build: Duration,
}

/// A part of the draws. Between two of them a pass has to end, so that what was drawn can be copied and read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// For passes without copies
    All,
    /// Up to the copy of the depth, which transparent things and the fog read
    Opaque,
    /// From there up to the copy of the colour, which screen effects read
    Transparent,
    /// From the first screen effect on, with all that is drawn over it. If it is empty, the copy isn't needed.
    ScreenEffects,
}

impl DrawList {
    pub fn new(gpu: &Arc<Gpu>) -> Self {
        Self {
            gpu: gpu.clone(),
            queue: Queue::default(),
            batches: Batches::default(),
            buffer: None,
            is_uploaded: false,
            times: ListTimes::default(),
        }
    }

    /// Whether any of it can write to the target of the glow. If not, the filter that spreads the glow can be left out.
    pub fn can_glow(&self) -> bool {
        self.queue.can_glow
    }

    pub fn is_empty(&self, part: Part) -> bool {
        self.batches.part(part).is_empty()
    }

    /// How many renderables it draws
    pub fn draws(&self) -> usize {
        self.batches.arguments.len()
    }

    pub fn times(&self) -> ListTimes {
        self.times
    }

    /// Between batches the pipeline or the buffers change
    pub fn batches(&self) -> usize {
        self.batches.batches.len()
    }

    /// Records the draws of a part. The caller sets group 0, the view, before; the others are set here.
    ///
    /// Each call binds the tables of textures once, which takes time for every texture. So call it once in a pass, and
    /// leave out the pass of a part that is [empty](DrawList::is_empty).
    pub fn record(&self, pass: &mut RenderPass, groups: &SharedGroups, part: Part) {
        let batches = self.batches.part(part);
        if batches.is_empty() {
            return;
        }
        pass.set_bind_group(2, &groups.textures, &[]);
        pass.set_bind_group(3, &groups.cubes_and_volumes, &[]);
        pass.set_bind_group(4, &groups.materials, &[]);
        pass.set_bind_group(5, &groups.samplers, &[]);
        pass.set_bind_group(6, &groups.bones, &[]);

        let mut last: Option<&State> = None;
        for batch in batches {
            let state = &batch.state;
            if last.is_none_or(|last| last.pipeline != state.pipeline) {
                pass.set_pipeline(&state.pipeline);
            }
            // wgpu also binds the tables again when this changes, but grass is sorted apart, so it is rare
            if last.is_none_or(|last| last.pool != state.pool) {
                let instances = match state.pool {
                    InstancePool::Meshes => Some(&groups.instances),
                    InstancePool::Grass => groups.grass.as_ref(),
                };
                pass.set_bind_group(1, instances, &[]);
            }
            let is_other_geometry = last.is_none_or(|last| last.geometry != state.geometry);
            if is_other_geometry {
                pass.set_vertex_buffer(0, state.buffers.vertices.slice(..));
            }
            if is_other_geometry || last.is_some_and(|last| last.format != state.format) {
                pass.set_index_buffer(state.buffers.indices.slice(..), state.format);
            }
            last = Some(state);
            self.record_draws(pass, batch.draws.clone());
        }
    }

    fn record_draws(&self, pass: &mut RenderPass, draws: Range<usize>) {
        if let Some(buffer) = self.buffer.as_ref().filter(|_| self.is_uploaded && draws.len() > MAX_DIRECT) {
            let start = draws.start as u64 * ARGUMENTS_SIZE;
            return pass.multi_draw_indexed_indirect(buffer, start, draws.len() as u32);
        }
        for draw in &self.batches.arguments[draws] {
            let indices = draw.first_index..draw.first_index + draw.index_count;
            let instances = draw.first_instance..draw.first_instance + draw.instance_count;
            pass.draw_indexed(indices, draw.base_vertex, instances);
        }
    }

    /// Empties it, and gives the queue to fill before [`DrawList::build`]
    pub(super) fn clear(&mut self) -> &mut Queue {
        self.queue.draws.clear();
        self.queue.can_glow = false;
        self.queue.begun = Some(Instant::now());
        &mut self.queue
    }

    /// Gathers what is in the queue in batches. What has no pipeline is left out.
    pub(super) fn build(&mut self, entries: &[Option<Entry>], pick: impl Fn(&Entry) -> Option<Draw<'_>>) {
        let queued = Instant::now();
        let draw = |slot: u32| {
            let entry = entries[slot as usize].as_ref()?;
            let (pipeline, mesh) = pick(entry)?;
            Some(((pipeline, mesh), mesh.arguments))
        };
        self.batches.fill(&mut self.queue.draws, draw, are_alike, State::new);
        self.is_uploaded = self.batches.batches.iter().any(|batch| batch.draws.len() > MAX_DIRECT) && self.upload();
        let cull = self.queue.begun.map_or(Duration::ZERO, |begun| queued - begun);
        self.times = ListTimes { cull, build: queued.elapsed() };
    }

    /// False without memory for it. All draws are then recorded one by one.
    fn upload(&mut self) -> bool {
        let arguments = &self.batches.arguments;
        let size = arguments.len() as u64 * ARGUMENTS_SIZE;
        let mut bytes = Vec::with_capacity(size as usize);
        arguments.iter().for_each(|draw| bytes.extend_from_slice(draw.as_bytes()));
        if self.buffer.as_ref().is_none_or(|buffer| buffer.size() < size) {
            self.buffer = self.gpu.create_buffer(&wgpu::BufferDescriptor {
                label: Some("arguments of draws"),
                size: size.next_power_of_two(),
                usage: BufferUsages::INDIRECT | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        let Some(buffer) = &self.buffer else { return false };
        self.gpu.queue.write_buffer(buffer, 0, &bytes);
        true
    }
}

/// The slots of what is drawn, before the order is known
#[derive(Debug, Default)]
pub(super) struct Queue {
    pub draws: Vec<(RenderKey, u32)>,
    pub can_glow: bool,
    /// When it was emptied
    pub begun: Option<Instant>,
}

/// A mesh and what it is drawn with
pub(super) type Draw<'a> = (&'a RenderPipeline, &'a MeshDraw);

/// Whether nothing has to be set between two draws
fn are_alike(a: Draw, b: Draw) -> bool {
    let ((a_pipeline, a), (b_pipeline, b)) = (a, b);
    (a.pool, a.geometry, a.format, a_pipeline) == (b.pool, b.geometry, b.format, b_pipeline)
}

/// What is set for a batch
struct State {
    pipeline: RenderPipeline,
    pool: InstancePool,
    geometry: u32,
    format: IndexFormat,
    buffers: GeometryBuffers,
}

impl State {
    fn new((pipeline, mesh): Draw) -> Self {
        let MeshDraw { buffers, geometry, format, pool, .. } = mesh.clone();
        Self { pipeline: pipeline.clone(), pool, geometry, format, buffers }
    }
}

/// Draws gathered in batches. It knows nothing of the graphics card, so that it can be tested without one.
pub(super) struct Batches<S> {
    pub batches: Vec<Batch<S>>,
    pub arguments: Vec<DrawIndexedIndirectArgs>,
    /// The first batches of [`Part::Transparent`] and of [`Part::ScreenEffects`]
    transparent: usize,
    screen_effects: usize,
}

#[derive(Debug, PartialEq)]
pub(super) struct Batch<S> {
    pub state: S,
    pub draws: Range<usize>,
}

impl<S> Default for Batches<S> {
    fn default() -> Self {
        Self { batches: Vec::new(), arguments: Vec::new(), transparent: 0, screen_effects: 0 }
    }
}

impl<S> Batches<S> {
    /// Takes the slots out of `queue` in the order of their keys. Draws that follow each other and are alike become one
    /// batch.
    pub fn fill<D: Copy>(
        &mut self,
        queue: &mut Vec<(RenderKey, u32)>,
        draw: impl Fn(u32) -> Option<(D, DrawIndexedIndirectArgs)>,
        are_alike: impl Fn(D, D) -> bool,
        state: impl Fn(D) -> S,
    ) {
        self.batches.clear();
        self.arguments.clear();
        let (mut transparent, mut screen_effects, mut last) = (None, None, None);
        // Equal keys by slot. The sort of the C# leaves their order open, so that things that are equally far away can change
        // places from one frame to the next, and flicker.
        queue.sort_unstable();
        for (key, slot) in queue.drain(..) {
            let Some((draw, arguments)) = draw(slot) else { continue };
            let next = self.batches.len();
            let mut fits = last.is_some_and(|last| are_alike(last, draw));
            if transparent.is_none() && key >= RenderKey::TRANSPARENT {
                transparent = Some(next);
                fits = false;
            }
            if screen_effects.is_none() && key == RenderKey::SCREEN_EFFECT {
                screen_effects = Some(next);
                fits = false;
            }
            let at = self.arguments.len();
            self.arguments.push(arguments);
            match self.batches.last_mut() {
                Some(batch) if fits => batch.draws.end = at + 1,
                _ => self.batches.push(Batch { state: state(draw), draws: at..at + 1 }),
            }
            last = Some(draw);
        }
        self.transparent = transparent.unwrap_or(self.batches.len());
        self.screen_effects = screen_effects.unwrap_or(self.batches.len());
    }

    pub fn part(&self, part: Part) -> &[Batch<S>] {
        match part {
            Part::All => &self.batches,
            Part::Opaque => &self.batches[..self.transparent],
            Part::Transparent => &self.batches[self.transparent..self.screen_effects],
            Part::ScreenEffects => &self.batches[self.screen_effects..],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_ends_at_a_copy_even_if_the_draws_are_alike() {
        let order = [0, 1, RenderKey::TRANSPARENT.0, RenderKey::back_to_front(5.0).0];
        let order = order.into_iter().chain([RenderKey::SCREEN_EFFECT.0, RenderKey::ON_TOP.0]).map(RenderKey);
        let mut queue: Vec<(RenderKey, u32)> = order.zip(0..).collect();
        let mut batches = Batches::default();
        let arguments = |slot| DrawIndexedIndirectArgs { first_instance: slot, ..Default::default() };
        batches.fill(&mut queue, |slot| Some(((), arguments(slot))), |_, _| true, |_| ());
        let draws = |part| {
            let batches = batches.part(part).iter();
            batches.map(|batch| (batch.draws.start, batch.draws.end)).collect::<Vec<_>>()
        };
        assert_eq!([Part::Opaque, Part::Transparent, Part::ScreenEffects].map(draws), [[(0, 2)], [(2, 4)], [(4, 6)]]);
        assert_eq!(batches.part(Part::All).len(), 3);

        // What isn't drawn can't be the first either
        queue.extend([(RenderKey(0), 0), (RenderKey::SCREEN_EFFECT, 1)]);
        batches.fill(&mut queue, |slot| (slot == 0).then(|| ((), arguments(slot))), |_, _| true, |_| ());
        assert_eq!((batches.part(Part::Opaque).len(), batches.part(Part::ScreenEffects).len()), (1, 0));
    }
}
