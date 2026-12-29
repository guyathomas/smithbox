use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use wgpu::{BufferUsages, IndexFormat, COPY_BUFFER_ALIGNMENT};

use super::{call, Callback, Gpu, OutOfMemory};

const MAX_VERTICES: u64 = 256 << 20;
const MAX_INDICES: u64 = 128 << 20;

/// Vertices and indices of many meshes in a few large buffers, so that meshes can be drawn together. They don't change once
/// they are there, but for [`GeometrySlot::update_vertices`].
///
/// Meshes are gathered in a batch, which is sent to the graphics card when it is full, when [`GeometryPool::flush`] is
/// called, or when nothing was added for a while. The buffers of a batch go when its last mesh does.
pub struct GeometryPool {
    gpu: Arc<Gpu>,
    max_vertices: u64,
    max_indices: u64,
    open: Mutex<Open>,
    next_id: AtomicU32,
    footprint: Arc<Footprint>,
}

#[derive(Default)]
struct Footprint {
    vertices: AtomicU64,
    indices: AtomicU64,
}

/// The batch that is being filled
struct Open {
    batch: Arc<Batch>,
    meshes: Vec<Mesh>,
    vertices: u64,
    indices: u64,
    last_added: Instant,
}

struct Mesh {
    vertex_start: u64,
    vertices: Vec<u8>,
    index_start: u64,
    indices: Vec<u8>,
}

struct Batch {
    id: u32,
    state: Mutex<BatchState>,
    footprint: Arc<Footprint>,
}

enum BatchState {
    Waiting(Vec<Callback>),
    Resident(GeometryBuffers),
    /// There was no memory for it. It is never drawn.
    Failed,
}

/// The buffers a mesh is drawn from. Bind them whole, and pick the mesh with [`GeometrySlot::base_vertex`] and
/// [`GeometrySlot::first_index`].
#[derive(Debug, Clone)]
pub struct GeometryBuffers {
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
}

impl GeometryPool {
    pub fn new(gpu: &Arc<Gpu>) -> Self {
        Self::with_sizes(gpu, MAX_VERTICES, MAX_INDICES)
    }

    /// With other sizes of a full batch than 256 MiB of vertices and 128 MiB of indices
    pub fn with_sizes(gpu: &Arc<Gpu>, max_vertices: u64, max_indices: u64) -> Self {
        let max_size = gpu.device.limits().max_buffer_size;
        let footprint = Arc::new(Footprint::default());
        Self {
            gpu: gpu.clone(),
            max_vertices: max_vertices.min(max_size),
            max_indices: max_indices.min(max_size),
            open: Mutex::new(Open::new(0, &footprint)),
            next_id: AtomicU32::new(1),
            footprint,
        }
    }

    /// Adds a mesh with vertices of `stride` bytes, which must be a multiple of 4. A mesh larger than a full batch gets one
    /// of its own.
    pub fn add(&self, vertices: Vec<u8>, stride: u64, indices: Vec<u8>) -> Result<GeometrySlot, OutOfMemory> {
        assert!(stride > 0 && stride.is_multiple_of(COPY_BUFFER_ALIGNMENT), "vertices of {stride} bytes");
        let vertex_size = (vertices.len() as u64).next_multiple_of(COPY_BUFFER_ALIGNMENT);
        let index_size = (indices.len() as u64).next_multiple_of(COPY_BUFFER_ALIGNMENT);
        let limit = self.gpu.device.limits().max_buffer_size;
        if vertex_size.max(index_size) > limit {
            let wanted = vertex_size.max(index_size);
            return Err(OutOfMemory { label: "geometry".to_owned(), wanted, limit });
        }

        let mut open = self.open.lock();
        let full = (!open.meshes.is_empty()
            && (open.vertices.next_multiple_of(stride) + vertex_size > self.max_vertices
                || open.indices + index_size > self.max_indices))
            .then(|| self.replace(&mut open));

        let vertex_start = open.vertices.next_multiple_of(stride);
        let index_start = open.indices;
        open.vertices = vertex_start + vertex_size;
        open.indices = index_start + index_size;
        open.last_added = Instant::now();
        open.meshes.push(Mesh { vertex_start, vertices, index_start, indices });
        let slot = GeometrySlot {
            batch: open.batch.clone(),
            gpu: self.gpu.clone(),
            vertex_start,
            vertex_size,
            index_start,
            index_size,
        };
        drop(open);
        if let Some(full) = full {
            self.upload(full);
        }
        Ok(slot)
    }

    /// Sends the meshes that are waiting to the graphics card. False if there are none.
    ///
    /// The copy is made on the calling thread, which may take a tenth of a second for a full batch: call it where loading
    /// happens. Draws submitted after it returns can use them.
    pub fn flush(&self) -> bool {
        self.flush_after(Duration::ZERO)
    }

    /// As [`GeometryPool::flush`], if nothing was added for that long. Without it the last meshes of a long load stay
    /// invisible until it ends.
    pub fn flush_after(&self, idle: Duration) -> bool {
        let mut open = self.open.lock();
        if open.meshes.is_empty() || open.last_added.elapsed() < idle {
            return false;
        }
        let full = self.replace(&mut open);
        drop(open);
        self.upload(full);
        true
    }

    /// Whether meshes are waiting for a flush
    pub fn has_waiting(&self) -> bool {
        !self.open.lock().meshes.is_empty()
    }

    /// Bytes of vertices and of indices on the graphics card
    pub fn footprint(&self) -> (u64, u64) {
        (self.footprint.vertices.load(Relaxed), self.footprint.indices.load(Relaxed))
    }

    fn replace(&self, open: &mut Open) -> Open {
        std::mem::replace(open, Open::new(self.next_id.fetch_add(1, Relaxed), &self.footprint))
    }

    fn upload(&self, full: Open) {
        // All of its meshes are gone already
        if Arc::strong_count(&full.batch) == 1 {
            return;
        }
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        let vertices = full.meshes.iter().map(|mesh| (mesh.vertex_start, mesh.vertices.as_slice()));
        let vertices = self.fill(&mut encoder, "geometry vertices", BufferUsages::VERTEX, full.vertices, vertices);
        let indices = full.meshes.iter().map(|mesh| (mesh.index_start, mesh.indices.as_slice()));
        let indices = self.fill(&mut encoder, "geometry indices", BufferUsages::INDEX, full.indices, indices);

        let state = match (vertices, indices) {
            (Some(vertices), Some(indices)) => {
                if self.gpu.submit("uploading mesh geometry", encoder.finish()).is_some() {
                    self.footprint.vertices.fetch_add(vertices.size(), Relaxed);
                    self.footprint.indices.fetch_add(indices.size(), Relaxed);
                    BatchState::Resident(GeometryBuffers { vertices, indices })
                } else {
                    BatchState::Failed
                }
            }
            _ => {
                let size = full.vertices + full.indices;
                self.gpu.report(format!("no video memory for {} meshes ({size} bytes)", full.meshes.len()));
                BatchState::Failed
            }
        };
        let before = std::mem::replace(&mut *full.batch.state.lock(), state);
        if let BatchState::Waiting(callbacks) = before {
            call(&self.gpu, callbacks);
        }
    }

    /// Makes a buffer and records the copy that fills it
    fn fill<'a>(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        label: &str,
        usage: BufferUsages,
        size: u64,
        parts: impl Iterator<Item = (u64, &'a [u8])>,
    ) -> Option<wgpu::Buffer> {
        let size = size.max(COPY_BUFFER_ALIGNMENT);
        let create = |usage, mapped_at_creation| {
            self.gpu.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation })
        };
        // COPY_SRC is for tests and tools that look at what is there
        let buffer = create(usage | BufferUsages::COPY_DST | BufferUsages::COPY_SRC, false)?;
        let staging = create(BufferUsages::MAP_WRITE | BufferUsages::COPY_SRC, true)?;
        // A new buffer is zero, so the gaps are too
        let mut view = staging.get_mapped_range_mut(..).ok()?;
        for (start, bytes) in parts {
            let start = start as usize;
            view.slice(start..start + bytes.len()).copy_from_slice(bytes);
        }
        drop(view);
        staging.unmap();
        encoder.copy_buffer_to_buffer(&staging, 0, &buffer, 0, size);
        Some(buffer)
    }
}

impl Open {
    fn new(id: u32, footprint: &Arc<Footprint>) -> Self {
        let state = Mutex::new(BatchState::Waiting(Vec::new()));
        Self {
            batch: Arc::new(Batch { id, state, footprint: footprint.clone() }),
            meshes: Vec::new(),
            vertices: 0,
            indices: 0,
            last_added: Instant::now(),
        }
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        if let BatchState::Resident(buffers) = self.state.get_mut() {
            self.footprint.vertices.fetch_sub(buffers.vertices.size(), Relaxed);
            self.footprint.indices.fetch_sub(buffers.indices.size(), Relaxed);
        }
    }
}

/// One mesh of a [`GeometryPool`]. Dropping it gives it up.
pub struct GeometrySlot {
    batch: Arc<Batch>,
    gpu: Arc<Gpu>,
    vertex_start: u64,
    vertex_size: u64,
    index_start: u64,
    index_size: u64,
}

impl GeometrySlot {
    /// The buffers to draw from, or `None` while the mesh waits for its upload, and when that has [failed](Self::failed)
    pub fn buffers(&self) -> Option<GeometryBuffers> {
        match &*self.batch.state.lock() {
            BatchState::Resident(buffers) => Some(buffers.clone()),
            _ => None,
        }
    }

    /// Whether there was no memory for the mesh. It has to be added again.
    pub fn failed(&self) -> bool {
        matches!(&*self.batch.state.lock(), BatchState::Failed)
    }

    /// The same for meshes that share buffers and so can be drawn together
    pub fn batch(&self) -> u32 {
        self.batch.id
    }

    /// The first vertex, for vertices of the size the mesh was added with
    pub fn base_vertex(&self, stride: u64) -> i32 {
        debug_assert_eq!(self.vertex_start % stride, 0, "added with another vertex size");
        (self.vertex_start / stride) as i32
    }

    pub fn first_index(&self, format: IndexFormat) -> u32 {
        (self.index_start / format.byte_size() as u64) as u32
    }

    pub fn vertex_size(&self) -> u64 {
        self.vertex_size
    }

    pub fn index_size(&self) -> u64 {
        self.index_size
    }

    /// Runs `callback` after the upload of the mesh, whether it worked or not, on the thread that does it. It should only
    /// leave a message. False, and it is never called, if the upload is over already.
    pub fn when_uploaded(&self, callback: impl FnOnce() + Send + 'static) -> bool {
        match &mut *self.batch.state.lock() {
            BatchState::Waiting(callbacks) => {
                callbacks.push(Box::new(callback));
                true
            }
            _ => false,
        }
    }

    /// Replaces the vertices from the first on, for meshes that change shape such as faces. It takes effect with the next
    /// submit. False, and nothing happens, while the mesh isn't resident or if there are too many bytes.
    pub fn update_vertices(&self, bytes: &[u8]) -> bool {
        let size = bytes.len() as u64;
        let fits = size <= self.vertex_size && size.is_multiple_of(COPY_BUFFER_ALIGNMENT);
        let Some(buffers) = self.buffers().filter(|_| fits) else { return false };
        self.gpu.queue.write_buffer(&buffers.vertices, self.vertex_start, bytes);
        true
    }
}
