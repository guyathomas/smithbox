use std::num::NonZero;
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
    /// At most 65,536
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
}

/// One or more tables that are bound together, then how many textures each has bound
struct Set {
    layout: BindGroupLayout,
    group: Mutex<BindGroup>,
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
        match (pollster::block_on(refused.pop()).or(error), tables) {
            (Some(error), _) => Err(TablesError(error.to_string())),
            (None, None) => Err(TablesError("there is no video memory".to_owned())),
            (None, Some(tables)) => Ok(Arc::new(tables)),
        }
    }

    fn make(gpu: &Arc<Gpu>, sizes: TableSizes) -> Option<Self> {
        let fill_up = sizes.fill_up || !gpu.has(Features::PARTIALLY_BOUND_BINDING_ARRAY);
        let textures = Table::new(gpu, TextureKind::D2, sizes.textures, fill_up);
        let cubes = Table::new(gpu, TextureKind::Cube, sizes.cubes, fill_up);
        let volumes = Table::new(gpu, TextureKind::Volume, sizes.volumes, fill_up);
        let texture_set = Set::new(gpu, "textures", &[&textures])?;
        let cube_and_volume_set = Set::new(gpu, "cubes and volumes", &[&cubes, &volumes])?;
        Some(Self { gpu: gpu.clone(), textures, cubes, volumes, texture_set, cube_and_volume_set })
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

    /// Takes the lowest free slot. `None` if the table is full: what needs one then keeps the default texture.
    pub fn reserve(self: &Arc<Self>, kind: TextureKind) -> Option<TextureSlot> {
        let index = self.table(kind).reserve()?;
        Some(TextureSlot::new(self.clone(), kind, index))
    }

    /// Lets shaders see what has changed. Call it once per frame, before its passes. False if nothing has.
    ///
    /// wgpu can't change a bind group, so this makes a new one. Frames that are still being drawn go on with the old one, and
    /// it keeps its textures: a bind group holds them, an encoder its bind groups, and the queue its encoders until the
    /// card is done. That is why a slot can be given out again at once, and there is nothing like the retired textures of
    /// the C#.
    pub fn update(&self) -> bool {
        let textures = self.texture_set.update(&self.gpu, &[&self.textures]);
        self.cube_and_volume_set.update(&self.gpu, &[&self.cubes, &self.volumes]) || textures
    }

    /// Whether the next [`TextureTables::update`] has something to do, so that a frame is due
    pub fn has_changes(&self) -> bool {
        [&self.textures, &self.cubes, &self.volumes].into_iter().any(Table::has_changes)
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
        self.texture_set.group.lock().clone()
    }

    /// As of the last [`TextureTables::update`], so ask in every frame
    pub fn cube_and_volume_group(&self) -> BindGroup {
        self.cube_and_volume_set.group.lock().clone()
    }

    pub fn stats(&self, kind: TextureKind) -> TableStats {
        self.table(kind).stats()
    }
}

impl Set {
    fn new(gpu: &Gpu, label: &str, tables: &[&Table]) -> Option<Self> {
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
        let group = make_group(gpu, &layout, tables)?;
        Some(Self { layout, group: Mutex::new(group) })
    }

    fn update(&self, gpu: &Gpu, tables: &[&Table]) -> bool {
        // All are asked, so without a short cut
        let changed = tables.iter().fold(false, |changed, table| table.set_changed(false) | changed);
        if !changed {
            return false;
        }
        let Some(group) = make_group(gpu, &self.layout, tables) else {
            // This frame goes on with the old one, and the next tries again
            tables[0].set_changed(true);
            return false;
        };
        *self.group.lock() = group;
        true
    }
}

/// Binds only the textures up to the last one that is loaded. wgpu allows fewer than the layout's count, but doesn't check
/// what a shader reads: past them is whatever was there, so shaders need to know how many there are.
fn make_group(gpu: &Gpu, layout: &BindGroupLayout, tables: &[&Table]) -> Option<BindGroup> {
    let views: Vec<Vec<TextureView>> = tables.iter().map(|table| table.views()).collect();
    let views: Vec<Vec<&TextureView>> = views.iter().map(|views| views.iter().collect()).collect();
    let counts: Vec<u8> = views.iter().flat_map(|views| (views.len() as u32).to_le_bytes()).collect();

    let no_memory = gpu.device.push_error_scope(ErrorFilter::OutOfMemory);
    // Never changed, since frames before this one still read the old counts
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("counts of textures"),
        size: counts.len() as u64,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&buffer, 0, &counts);
    let textures = (0..)
        .zip(&views)
        .map(|(binding, views)| BindGroupEntry { binding, resource: BindingResource::TextureViewArray(views) });
    let counts = BindGroupEntry { binding: tables.len() as u32, resource: buffer.as_entire_binding() };
    let entries: Vec<_> = textures.chain([counts]).collect();
    let group =
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("textures"), layout, entries: &entries });
    match pollster::block_on(no_memory.pop()) {
        Some(error) => {
            gpu.report(format!("no memory for the tables of textures: {error}"));
            None
        }
        None => Some(group),
    }
}
