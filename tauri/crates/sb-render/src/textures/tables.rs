use std::num::NonZero;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::Arc;

use parking_lot::Mutex;
use wgpu::{
    BindGroup, BindGroupEntry, BindGroupLayout, BindGroupLayoutEntry, BindingResource, BindingType, BufferBindingType,
    BufferUsages, ErrorFilter, Features, ShaderStages, TextureSampleType, TextureView,
};

use super::table::Table;
use super::{TextureKind, TextureSlot};
use crate::gpu_core::Gpu;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the tables of textures can't be made: {0}")]
pub struct TablesError(String);

/// How many textures there can be. The room for them is taken at once, on the graphics card too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSizes {
    /// At most 65,536. All three together can't be more than `Gpu` asks the card for, which is what `default` has.
    pub textures: u32,
    pub cubes: u32,
    pub volumes: u32,
    /// Fill the tables up with the default texture, as must be done on cards without `PARTIALLY_BOUND_BINDING_ARRAY`. Every
    /// pass is slower then, so ask for smaller tables there.
    pub fill_up: bool,
}

impl Default for TableSizes {
    /// As in the C#. A volume of light has four textures per bake, and maps of Elden Ring have around 130 volumes.
    fn default() -> Self {
        Self { textures: 32_768, cubes: 500, volumes: 2_048, fill_up: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableStats {
    pub size: u32,
    /// With the default textures
    pub taken: u32,
    /// Up to the last slot that is filled. Each costs time in every pass that binds the table.
    pub bound: u32,
}

/// Every texture that is loaded, in a table each for 2D textures, cubes and volumes, so that a shader can read any of them
/// by its index (`TexturePools.wgsl`).
///
/// Slots can be taken, filled and dropped on any thread. Shaders see it after the next [`TextureTables::update`]. An index
/// without a texture, because it is still loading or because there is none, reads as texture 0.
pub struct TextureTables {
    gpu: Arc<Gpu>,
    textures: Table,
    cubes: Table,
    volumes: Table,
    texture_set: Set,
    cube_and_volume_set: Set,
    /// Called when a texture was put into a table
    filled: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

/// One or more tables that are bound together, then how many textures each has bound
struct Set {
    layout: BindGroupLayout,
    /// How often a texture was put in or taken out. The tables count it.
    changes: Arc<AtomicU64>,
    /// Held while a group is made
    updating: Mutex<()>,
    current: Mutex<Current>,
}

struct Current {
    group: BindGroup,
    /// The changes that are in it
    changes: u64,
}

enum GroupError {
    NoMemory,
    Refused(String),
}

impl TextureTables {
    /// The 2D textures that are always there, for materials without one of their own. Cube 0 and volume 0 are 0.5, which
    /// stands for no light.
    pub const GREY: u16 = 0;
    /// A flat normal. Its blue is 0, which newer games read as a rough surface.
    pub const FLAT_NORMAL: u16 = 1;
    pub const BLACK: u16 = 2;
    pub const WHITE: u16 = 3;

    pub fn new(gpu: &Arc<Gpu>, sizes: TableSizes) -> Result<Arc<Self>, TablesError> {
        let refused = gpu.device.push_error_scope(ErrorFilter::Validation);
        let no_memory = gpu.device.push_error_scope(ErrorFilter::OutOfMemory);
        let tables = Self::make(gpu, sizes);
        let error = pollster::block_on(no_memory.pop());
        match pollster::block_on(refused.pop()).or(error) {
            Some(error) => Err(TablesError(error.to_string())),
            None => tables.map(Arc::new),
        }
    }

    fn make(gpu: &Arc<Gpu>, sizes: TableSizes) -> Result<Self, TablesError> {
        let fill_up = sizes.fill_up || !gpu.has(Features::PARTIALLY_BOUND_BINDING_ARRAY);
        let [changes, more_changes] = [(); 2].map(|_| Arc::default());
        let textures = Table::new(gpu, TextureKind::D2, sizes.textures, fill_up, &changes);
        let cubes = Table::new(gpu, TextureKind::Cube, sizes.cubes, fill_up, &more_changes);
        let volumes = Table::new(gpu, TextureKind::Volume, sizes.volumes, fill_up, &more_changes);
        // wgpu counts all groups of a pipeline together, and would only refuse the pipelines
        let count = textures.size + cubes.size + volumes.size;
        let limit = gpu.device.limits().max_binding_array_elements_per_shader_stage;
        if count > limit {
            return Err(TablesError(format!("{count} textures are more than the {limit} the card was opened for")));
        }
        let texture_set = Set::new(gpu, "textures", &[&textures], changes)?;
        let cube_and_volume_set = Set::new(gpu, "cubes and volumes", &[&cubes, &volumes], more_changes)?;
        Ok(Self {
            gpu: gpu.clone(),
            textures,
            cubes,
            volumes,
            texture_set,
            cube_and_volume_set,
            filled: Mutex::new(None),
        })
    }

    pub(super) fn table(&self, kind: TextureKind) -> &Table {
        match kind {
            TextureKind::D2 => &self.textures,
            TextureKind::Cube => &self.cubes,
            TextureKind::Volume => &self.volumes,
        }
    }

    pub(super) fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    /// Sets what is called, on any thread, after a texture was put into a table: pictures that were drawn before may lack it.
    pub fn wake_with(&self, wake: impl Fn() + Send + Sync + 'static) {
        *self.filled.lock() = Some(Arc::new(wake));
    }

    pub(super) fn tell_filled(&self) {
        // Not with the lock held, since it may lock what the caller holds
        let wake = self.filled.lock().clone();
        if let Some(wake) = wake {
            wake();
        }
    }

    /// Takes the lowest free slot. `None` if the table is full: what needs one then keeps the default texture.
    pub fn reserve(self: &Arc<Self>, kind: TextureKind) -> Option<TextureSlot> {
        let index = self.table(kind).reserve()?;
        Some(TextureSlot::new(self.clone(), kind, index))
    }

    /// Lets shaders see what has changed. Call it once per frame, when it is known what the frame draws. Then take each
    /// group once, for all passes: another viewport can call this at any time, and the slots of this frame may hold other
    /// textures afterwards. Returns the version of the groups, for [`TextureTables::has_changes`].
    ///
    /// Without changes it returns at once. When another viewport is making groups, it waits for them, since what has changed
    /// may be in this frame too. It only makes its own if they lack something that was there when it was called.
    ///
    /// wgpu can't change a bind group, so this makes a new one. Frames that are still being drawn go on with the old one, and
    /// it keeps its textures: a bind group holds them, an encoder its bind groups, and the queue its encoders until the
    /// card is done. So there is nothing like the retired textures of the C#.
    pub fn update(&self) -> u64 {
        let textures = self.texture_set.update(&self.gpu, &[&self.textures]);
        textures + self.cube_and_volume_set.update(&self.gpu, &[&self.cubes, &self.volumes])
    }

    /// Whether a picture that was drawn with this version of the groups is out of date, so that a frame is due. Before the
    /// first frame the version is 0.
    pub fn has_changes(&self, drawn: u64) -> bool {
        // Both only grow, so the sum is only the same if both are
        self.texture_set.changes.load(SeqCst) + self.cube_and_volume_set.changes.load(SeqCst) != drawn
    }

    /// Group 2 of the shaders: the 2D textures
    pub fn texture_layout(&self) -> &BindGroupLayout {
        &self.texture_set.layout
    }

    /// Group 3 of the shaders: cubes and volumes
    pub fn cube_and_volume_layout(&self) -> &BindGroupLayout {
        &self.cube_and_volume_set.layout
    }

    /// As of the last [`TextureTables::update`], so ask in every frame
    pub fn texture_group(&self) -> BindGroup {
        self.texture_set.current.lock().group.clone()
    }

    /// As of the last [`TextureTables::update`], so ask in every frame
    pub fn cube_and_volume_group(&self) -> BindGroup {
        self.cube_and_volume_set.current.lock().group.clone()
    }

    pub fn stats(&self, kind: TextureKind) -> TableStats {
        self.table(kind).stats()
    }
}

impl Set {
    fn new(gpu: &Gpu, label: &str, tables: &[&Table], changes: Arc<AtomicU64>) -> Result<Self, TablesError> {
        let textures = (0..).zip(tables).map(|(binding, table)| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable: true },
                view_dimension: table.kind.view_dimension(),
                multisampled: false,
            },
            // Pipelines are made for this layout, so it has the largest count from the start
            count: NonZero::new(table.size),
        });
        let counts = BindGroupLayoutEntry {
            binding: tables.len() as u32,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            // Not a uniform: wgpu doesn't allow one in a bind group with a table
            ty: BindingType::Buffer {
                ty: BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let entries: Vec<_> = textures.chain([counts]).collect();
        let layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries: &entries });
        let group = make_group(gpu, &layout, tables).map_err(|error| match error {
            GroupError::NoMemory => TablesError("there is no video memory".to_owned()),
            GroupError::Refused(error) => TablesError(error),
        })?;
        let current = Mutex::new(Current { group, changes: 0 });
        Ok(Self { layout, changes, updating: Mutex::new(()), current })
    }

    /// Returns the changes that are in the group
    fn update(&self, gpu: &Gpu, tables: &[&Table]) -> u64 {
        let wanted = self.changes.load(SeqCst);
        let current = || self.current.lock().changes;
        if current() < wanted {
            let _updating = self.updating.lock();
            // Another viewport may have made it in the meantime
            if current() < wanted {
                self.renew(gpu, tables);
            }
        }
        current()
    }

    fn renew(&self, gpu: &Gpu, tables: &[&Table]) {
        // Before the tables are read, so that nothing is taken for done that isn't in the group
        let changes = self.changes.load(SeqCst);
        match make_group(gpu, &self.layout, tables) {
            Ok(group) => *self.current.lock() = Current { group, changes },
            // This frame goes on with the old one, and the next tries again
            Err(GroupError::NoMemory) => gpu.report("no memory for the tables of textures".to_owned()),
            // It would be refused again until something else changes
            Err(GroupError::Refused(error)) => {
                gpu.report(error);
                self.current.lock().changes = changes;
            }
        }
    }
}

/// Binds only the textures up to the last one that is loaded. wgpu allows fewer than the layout's count, but doesn't check
/// what a shader reads: past them is whatever was there, so shaders need to know how many there are.
///
/// Only a lack of memory for the counts is found. If there is none for the group itself, wgpu gives up the card.
fn make_group(gpu: &Gpu, layout: &BindGroupLayout, tables: &[&Table]) -> Result<BindGroup, GroupError> {
    let views: Vec<Vec<TextureView>> = tables.iter().map(|table| table.views()).collect();
    let views: Vec<Vec<&TextureView>> = views.iter().map(|views| views.iter().collect()).collect();
    let counts: Vec<u8> = views.iter().flat_map(|views| (views.len() as u32).to_le_bytes()).collect();

    // A new one each time, since frames before this one still read the old counts
    let buffer = gpu.create_buffer(&wgpu::BufferDescriptor {
        label: Some("counts of textures"),
        size: counts.len() as u64,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let buffer = buffer.ok_or(GroupError::NoMemory)?;
    gpu.queue.write_buffer(&buffer, 0, &counts);
    let textures = (0..)
        .zip(&views)
        .map(|(binding, views)| BindGroupEntry { binding, resource: BindingResource::TextureViewArray(views) });
    let counts = BindGroupEntry { binding: tables.len() as u32, resource: buffer.as_entire_binding() };
    let entries: Vec<_> = textures.chain([counts]).collect();
    let refused = gpu.device.push_error_scope(ErrorFilter::Validation);
    let group =
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("textures"), layout, entries: &entries });
    match pollster::block_on(refused.pop()) {
        Some(error) => Err(GroupError::Refused(error.to_string())),
        None => Ok(group),
    }
}
