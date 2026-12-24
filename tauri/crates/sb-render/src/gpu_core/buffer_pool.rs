use std::ops::Range;
use std::sync::Arc;

use parking_lot::Mutex;
use wgpu::{BufferUsages, COPY_BUFFER_ALIGNMENT};

use super::{FreeList, Gpu, OutOfMemory};

const MIN_GROWTH: u64 = 10 << 20;
/// Memory kept for the next frame's writes
const KEPT_WRITES: usize = 4 << 20;

/// One large buffer for many small things, such as instances, materials or bones, so that a draw can pick any of them with
/// an index. It grows when it is full.
///
/// Slots can be taken, written and dropped on any thread. What is written reaches the graphics card with the next
/// [`BufferPool::update`].
pub struct BufferPool {
    gpu: Arc<Gpu>,
    label: String,
    usage: BufferUsages,
    max_size: u64,
    state: Mutex<State>,
}

struct State {
    list: FreeList,
    buffer: wgpu::Buffer,
    /// A larger one that takes its place in the next update
    larger: Option<wgpu::Buffer>,
    writes: Vec<Write>,
    bytes: Vec<u8>,
    bind_groups: Vec<(wgpu::BindGroupLayout, wgpu::BindGroup)>,
    slots: usize,
    used: u64,
}

struct Write {
    offset: u64,
    bytes: Range<usize>,
}

impl Write {
    fn end(&self) -> u64 {
        self.offset + self.bytes.len() as u64
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolStats {
    pub size: u64,
    pub used: u64,
    pub slots: usize,
}

impl BufferPool {
    pub fn new(gpu: &Arc<Gpu>, label: &str, size: u64, usage: BufferUsages) -> Result<Arc<Self>, OutOfMemory> {
        let limits = gpu.device.limits();
        let max_size = if usage.contains(BufferUsages::STORAGE) {
            limits.max_buffer_size.min(limits.max_storage_buffer_binding_size)
        } else {
            limits.max_buffer_size
        };
        let max_size = max_size - max_size % COPY_BUFFER_ALIGNMENT;
        let usage = usage | BufferUsages::COPY_DST | BufferUsages::COPY_SRC;
        let size = size.max(COPY_BUFFER_ALIGNMENT).next_multiple_of(COPY_BUFFER_ALIGNMENT);
        let buffer = (size <= max_size).then(|| create(gpu, label, size, usage)).flatten();
        let buffer = buffer.ok_or_else(|| OutOfMemory { label: label.to_owned(), wanted: size, limit: max_size })?;
        Ok(Arc::new(Self {
            gpu: gpu.clone(),
            label: label.to_owned(),
            usage,
            max_size,
            state: Mutex::new(State {
                list: FreeList::new(size),
                buffer,
                larger: None,
                writes: Vec::new(),
                bytes: Vec::new(),
                bind_groups: Vec::new(),
                slots: 0,
                used: 0,
            }),
        }))
    }

    /// Room for `size` bytes at a multiple of `align`, usually the size of one element so that [`BufferSlot::index`] is
    /// whole. The buffer grows if it must.
    pub fn allocate(self: &Arc<Self>, size: u64, align: u64) -> Result<BufferSlot, OutOfMemory> {
        self.take(size, align, true)
    }

    /// As [`BufferPool::allocate`], for things that can be left out when the buffer is full
    pub fn try_allocate(self: &Arc<Self>, size: u64, align: u64) -> Option<BufferSlot> {
        self.take(size, align, false).ok()
    }

    fn take(self: &Arc<Self>, size: u64, align: u64, may_grow: bool) -> Result<BufferSlot, OutOfMemory> {
        let error = OutOfMemory { label: self.label.clone(), wanted: size, limit: self.max_size };
        if size > self.max_size || align > self.max_size {
            return Err(error);
        }
        let size = size.max(1).next_multiple_of(COPY_BUFFER_ALIGNMENT);
        let align = least_common_multiple_with_4(align.max(1));

        let mut state = self.state.lock();
        let mut offset = state.list.alloc(size, align);
        if offset.is_none() && may_grow && self.grow(&mut state, size, align) {
            offset = state.list.alloc(size, align);
        }
        let offset = offset.ok_or(error)?;
        state.slots += 1;
        state.used += size;
        Ok(BufferSlot { pool: self.clone(), offset, size })
    }

    /// Makes room for a slot: half as much again as there is, or only what is needed if there is no memory for that
    fn grow(&self, state: &mut State, size: u64, align: u64) -> bool {
        let capacity = state.list.capacity();
        let needed = state.list.capacity_for(size, align).filter(|&needed| needed <= self.max_size);
        let Some(needed) = needed else { return false };
        let wanted = needed.max(capacity + capacity / 2).max(capacity + MIN_GROWTH);
        let wanted = wanted.next_multiple_of(COPY_BUFFER_ALIGNMENT).min(self.max_size);
        let make = |size| create(&self.gpu, &self.label, size, self.usage);
        let Some(buffer) = make(wanted).or_else(|| make(needed)) else { return false };
        state.list.grow(buffer.size());
        state.larger = Some(buffer);
        true
    }

    /// Records the copies that bring the buffer up to date: into a larger one if it has grown, then all that was written
    /// since the last call. Call it before the frame's draws. True if the buffer was replaced, and bind groups with it
    /// must be made again.
    ///
    /// The encoder must be submitted, before that of the next update and also if the frame fails. Otherwise the writes are
    /// lost, and with a buffer that was replaced all that is in the pool.
    ///
    /// Each place that touches no other written one is a copy of its own, which takes about a microsecond. So what changes
    /// in every frame, such as thousands of objects that are dragged, belongs in one slot.
    pub fn update(&self, encoder: &mut wgpu::CommandEncoder) -> bool {
        let mut state = self.state.lock();
        let state = &mut *state;
        let larger = state.larger.take();
        let replaced = larger.is_some();
        if let Some(larger) = larger {
            encoder.copy_buffer_to_buffer(&state.buffer, 0, &larger, 0, state.buffer.size());
            state.buffer = larger;
            state.bind_groups.clear();
        }
        // What can't be copied now is tried again with the next frame
        if self.copy_writes(state, encoder) || self.gpu.lost().is_some() {
            state.writes.clear();
            state.bytes.clear();
            state.bytes.shrink_to(KEPT_WRITES);
        }
        replaced
    }

    /// Writes that touch or overlap are copied as one, because each copy waits for the one before
    fn copy_writes(&self, state: &State, encoder: &mut wgpu::CommandEncoder) -> bool {
        if state.writes.is_empty() {
            return true;
        }
        let runs = Runs::new(state.writes.iter().map(|write| write.offset..write.end()).collect());
        let staging = self.gpu.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pool writes"),
            size: runs.total,
            usage: BufferUsages::MAP_WRITE | BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        let Some(staging) = staging else {
            self.gpu.report(format!("no memory to fill {} ({} bytes)", self.label, runs.total));
            return false;
        };
        let Ok(mut view) = staging.get_mapped_range_mut(..) else { return false };
        // In the order of the calls, so the last write to a place wins
        for write in &state.writes {
            let start = runs.staged(write.offset) as usize;
            view.slice(start..start + write.bytes.len()).copy_from_slice(&state.bytes[write.bytes.clone()]);
        }
        drop(view);
        staging.unmap();
        for (range, staged) in &runs.runs {
            encoder.copy_buffer_to_buffer(&staging, *staged, &state.buffer, range.start, range.end - range.start);
        }
        true
    }

    /// Whether the next [`BufferPool::update`] has something to do
    pub fn has_changes(&self) -> bool {
        let state = self.state.lock();
        state.larger.is_some() || !state.writes.is_empty()
    }

    /// The buffer as of the last [`BufferPool::update`]. A later one can replace it, so ask in every frame.
    pub fn buffer(&self) -> wgpu::Buffer {
        self.state.lock().buffer.clone()
    }

    /// A bind group with the buffer alone, as binding 0. Ask in every frame: it is only made again when it must be.
    ///
    /// It has the whole buffer, so it is for storage. A uniform binding may only have 64 KiB: make one with
    /// [`BufferPool::buffer`] and the slot's place.
    pub fn bind_group(&self, layout: &wgpu::BindGroupLayout) -> wgpu::BindGroup {
        let mut state = self.state.lock();
        if let Some((_, bind_group)) = state.bind_groups.iter().find(|(made_for, _)| made_for == layout) {
            return bind_group.clone();
        }
        let bind_group = self.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&self.label),
            layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: state.buffer.as_entire_binding() }],
        });
        state.bind_groups.push((layout.clone(), bind_group.clone()));
        bind_group
    }

    pub fn stats(&self) -> PoolStats {
        let state = self.state.lock();
        PoolStats { size: state.list.capacity(), used: state.used, slots: state.slots }
    }

    /// Bytes that wait for the next update
    #[cfg(test)]
    pub(super) fn waiting(&self) -> usize {
        self.state.lock().bytes.len()
    }
}

fn create(gpu: &Gpu, label: &str, size: u64, usage: BufferUsages) -> Option<wgpu::Buffer> {
    gpu.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
}

fn least_common_multiple_with_4(align: u64) -> u64 {
    align << (2 - align.trailing_zeros().min(2))
}

/// Ranges joined where they touch or overlap, laid out one after the other
struct Runs {
    runs: Vec<(Range<u64>, u64)>,
    total: u64,
}

impl Runs {
    fn new(mut ranges: Vec<Range<u64>>) -> Self {
        ranges.sort_by_key(|range| range.start);
        let mut runs: Vec<(Range<u64>, u64)> = Vec::new();
        for range in ranges {
            match runs.last_mut() {
                Some((last, _)) if range.start <= last.end => last.end = last.end.max(range.end),
                _ => runs.push((range, 0)),
            }
        }
        let mut total = 0;
        for (range, staged) in &mut runs {
            *staged = total;
            total += range.end - range.start;
        }
        Self { runs, total }
    }

    /// Where the byte at `offset`, which must be in one of the ranges, is laid out
    fn staged(&self, offset: u64) -> u64 {
        let (range, staged) = &self.runs[self.runs.partition_point(|(range, _)| range.start <= offset) - 1];
        staged + (offset - range.start)
    }
}

/// A part of a [`BufferPool`]. Dropping it gives the room back.
pub struct BufferSlot {
    pool: Arc<BufferPool>,
    offset: u64,
    size: u64,
}

impl BufferSlot {
    pub fn offset(&self) -> u64 {
        self.offset
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    /// The slot's place counted in elements of `stride` bytes, for shaders and first instances
    pub fn index(&self, stride: u64) -> u32 {
        debug_assert_eq!(self.offset % stride, 0, "allocated with another alignment");
        (self.offset / stride) as u32
    }

    /// Writes from the start of the slot
    pub fn write(&self, bytes: &[u8]) {
        self.write_at(0, bytes);
    }

    /// Writes from `start` bytes into the slot. Both must be multiples of 4, and the bytes fit.
    pub fn write_at(&self, start: u64, bytes: &[u8]) {
        let len = bytes.len() as u64;
        assert!(
            start <= self.size && len <= self.size - start,
            "{len} bytes at {start} in {} of {}",
            self.size,
            self.pool.label
        );
        assert!(
            start.is_multiple_of(COPY_BUFFER_ALIGNMENT) && len.is_multiple_of(COPY_BUFFER_ALIGNMENT),
            "{len} bytes at {start}"
        );
        if bytes.is_empty() {
            return;
        }
        let mut state = self.pool.state.lock();
        let from = state.bytes.len();
        state.bytes.extend_from_slice(bytes);
        let bytes = from..state.bytes.len();
        state.writes.push(Write { offset: self.offset + start, bytes });
    }
}

impl Drop for BufferSlot {
    fn drop(&mut self) {
        let mut state = self.pool.state.lock();
        state.list.free(self.offset);
        state.slots -= 1;
        state.used -= self.size;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_join_and_keep_their_order() {
        let runs = Runs::new(vec![40..44, 0..8, 8..16, 12..20, 100..104, 40..44]);
        assert_eq!(runs.runs, [(0..20, 0), (40..44, 20), (100..104, 24)]);
        assert_eq!(runs.total, 28);
        assert_eq!([0, 12, 40, 100].map(|offset| runs.staged(offset)), [0, 12, 20, 24]);
    }

    #[test]
    fn alignments_hold_whole_words() {
        assert_eq!([1, 2, 3, 4, 6, 12, 96].map(least_common_multiple_with_4), [4, 4, 12, 4, 12, 12, 96]);
    }
}
