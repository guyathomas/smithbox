use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_io::encoding::to_lower_invariant;
use sb_io::{Vector3, Vector4};

use crate::gpu_core::{BufferSlot, OutOfMemory};
use crate::scene_core::SceneResources;
use crate::scene_pipeline::{record, Record};

record! {
    /// The lightmap of a part of a map, `lightmapData` in `SceneLights.wgsl`: the two DOL textures of a map piece and the place of
    /// the part in them
    pub struct LightmapRecord {
        /// The colour of the light, with the shadow of the sun in a. By its number in the table of textures.
        pub color_texture: u32,
        /// The main direction of the light in the space of the model, with its sharpness in a
        pub direction_texture: u32,
        _unused: [u32; 2],
        /// xy: scales the second UV set, zw: moves it. For pieces that share a texture.
        pub uv_scale_offset: Vector4,
        /// rgb: scales the colours of the first texture
        pub hdr_scale: Vector4,
    }
}

impl LightmapRecord {
    const EMPTY: Self = Self {
        color_texture: 0,
        direction_texture: 0,
        _unused: [0; 2],
        uv_scale_offset: Vector4::ZERO,
        hdr_scale: Vector4::ZERO,
    };

    pub fn new(color_texture: u16, direction_texture: u16, uv_scale_offset: Vector4, hdr_scale: Vector3) -> Self {
        Self {
            color_texture: color_texture.into(),
            direction_texture: direction_texture.into(),
            uv_scale_offset,
            hdr_scale: hdr_scale.extend(1.0),
            ..Self::EMPTY
        }
    }
}

/// What a map says of all its lightmaps: `Dominant Light Map` of its GPARAM. It is in entry 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightmapGlobals {
    /// Added to the sharpness of each
    pub sharpness_offset: f32,
    /// Scales their light
    pub color: Vector3,
    /// The light of a part whose material wants a lightmap but that has none, in Bloodborne. 0 is for none.
    pub missing_light: f32,
}

impl LightmapGlobals {
    fn record(&self) -> LightmapRecord {
        LightmapRecord {
            uv_scale_offset: Vector4::new(self.sharpness_offset, self.missing_light, 0.0, 0.0),
            hdr_scale: self.color.extend(1.0),
            ..LightmapRecord::EMPTY
        }
    }
}

/// The lightmaps of all parts of the maps that are open. Entries come and go with the parts.
#[derive(Clone)]
pub struct LightmapTable(Arc<Shared>);

struct Shared {
    slot: BufferSlot,
    state: Mutex<State>,
}

struct State {
    globals: Option<LightmapGlobals>,
    /// Given back, the last one at the end
    free: Vec<u32>,
    /// The first entry that nobody has had yet
    next: u32,
}

impl Shared {
    fn write(&self, index: u32, record: &LightmapRecord) {
        self.slot.write_at(u64::from(index) * LightmapRecord::SIZE, &record.to_bytes());
    }
}

impl LightmapTable {
    /// `m30_00_00_00` of Dark Souls 3 has about 2,500
    pub const CAPACITY: u32 = 16_384;

    pub fn new(scene: &SceneResources) -> Result<Self, OutOfMemory> {
        let slot = scene.materials.allocate(u64::from(Self::CAPACITY) * LightmapRecord::SIZE, LightmapRecord::SIZE)?;
        let shared = Shared { slot, state: Mutex::new(State { globals: None, free: Vec::new(), next: 1 }) };
        // The memory can have been someone else's
        shared.write(0, &LightmapRecord::EMPTY);
        Ok(Self(Arc::new(shared)))
    }

    /// For [`LightTables::lightmaps`](crate::scene_pipeline::LightTables::lightmaps)
    pub fn start(&self) -> u32 {
        self.0.slot.index(LightmapRecord::SIZE)
    }

    /// How many entries are in use
    pub fn count(&self) -> usize {
        let state = self.0.state.lock();
        state.next as usize - 1 - state.free.len()
    }

    /// Call it in each frame if you like: nothing happens if they are the same
    pub fn set_globals(&self, globals: LightmapGlobals) {
        let mut state = self.0.state.lock();
        if state.globals != Some(globals) {
            state.globals = Some(globals);
            self.0.write(0, &globals.record());
        }
    }

    /// `None` if the table is full
    pub fn add(&self, lightmap: &LightmapRecord) -> Option<LightmapEntry> {
        let mut state = self.0.state.lock();
        let index = match state.free.pop() {
            Some(index) => index,
            None if state.next < Self::CAPACITY => {
                state.next += 1;
                state.next - 1
            }
            None => return None,
        };
        self.0.write(index, lightmap);
        Some(LightmapEntry { table: self.0.clone(), index })
    }
}

/// An entry of a [`LightmapTable`]. Dropping it gives it back.
pub struct LightmapEntry {
    table: Arc<Shared>,
    index: u32,
}

impl LightmapEntry {
    /// What an instance names it by. It counts from the start of the table and is never 0.
    pub fn index(&self) -> u32 {
        self.index
    }
}

impl Drop for LightmapEntry {
    fn drop(&mut self) {
        let mut state = self.table.state.lock();
        self.table.write(self.index, &LightmapRecord::EMPTY);
        state.free.push(self.index);
    }
}

/// The lightmaps of one part
pub enum LightmapBinding {
    /// One for all its materials, for a piece that is there once
    One(LightmapEntry),
    /// By the name of the material, for one of which there are more
    ByMaterial(HashMap<String, LightmapEntry>),
}

impl LightmapBinding {
    /// Of two for the same material the last one counts. Upper and lower case are the same.
    pub fn by_material<N: AsRef<str>>(entries: impl IntoIterator<Item = (N, LightmapEntry)>) -> Self {
        Self::ByMaterial(entries.into_iter().map(|(name, entry)| (to_lower_invariant(name.as_ref()), entry)).collect())
    }

    pub fn entry(&self, material: &str) -> Option<&LightmapEntry> {
        match self {
            Self::One(entry) => Some(entry),
            Self::ByMaterial(entries) => entries.get(&to_lower_invariant(material)),
        }
    }
}
