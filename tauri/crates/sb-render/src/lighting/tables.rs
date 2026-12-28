use parking_lot::Mutex;
use sb_io::{Matrix4x4, Vector3, Vector4};

use crate::gpu_core::{BufferSlot, OutOfMemory};
use crate::scene_core::SceneResources;
use crate::scene_pipeline::{record, LightKind, LightRecord, LightVolumes, Record, SceneLight, TableRange};

/// A light of a map. It has more than the others of a view: highlights of its own, and a cone that can be wider one way than the other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapLight {
    pub light: SceneLight,
    /// For a cone: the direction in the world that `horizontal_cone_angle` is measured along. The
    /// [outer angle](SceneLight::outer_cone_angle) is then the one across it.
    pub horizontal_axis: Vector3,
    /// In degrees. `None` is for a round cone.
    pub horizontal_cone_angle: Option<f32>,
    /// `None` is as the light
    pub specular_color: Option<Vector3>,
    pub specular_intensity: Option<f32>,
}

impl From<SceneLight> for MapLight {
    fn from(light: SceneLight) -> Self {
        Self {
            light,
            horizontal_axis: Vector3::UNIT_X,
            horizontal_cone_angle: None,
            specular_color: None,
            specular_intensity: None,
        }
    }
}

impl MapLight {
    pub fn record(&self) -> MapLightRecord {
        let color = self.specular_color.unwrap_or(self.light.color);
        MapLightRecord {
            light: self.light.record(),
            specular: color.extend(self.specular_intensity.unwrap_or(self.light.intensity).max(0.0)),
            shape: self.shape(),
        }
    }

    /// 0 for a round cone, which is faster to draw
    fn shape(&self) -> Vector4 {
        let outer = self.light.outer_cone_angle.clamp(0.0, 90.0);
        let angle = self.horizontal_cone_angle.unwrap_or_default().clamp(0.0, 89.0);
        let is_round = angle <= 0.0 || (angle - outer).abs() <= 1e-3 || self.horizontal_axis.length_squared() <= 1e-10;
        if self.light.kind != LightKind::Spot || is_round {
            return Vector4::ZERO;
        }
        let angle = angle.max(SceneLight::MIN_CONE_SEPARATION);
        self.horizontal_axis.normalize().extend((angle * std::f32::consts::PI / 180.0).tan())
    }
}

record! {
    /// An entry of a [`MapLightTable`], `mapLight` in `SceneLights.wgsl`
    pub struct MapLightRecord {
        pub light: LightRecord,
        /// rgb: the colour of the highlights, a: their intensity
        pub specular: Vector4,
        /// Of a cone that isn't round, xyz: its horizontal axis, w: the tangent of its horizontal outer angle. Else 0.
        pub shape: Vector4,
    }
}

record! {
    /// A light volume: a box in the world whose light from around is in textures. `lightVolume` in `SceneLights.wgsl`.
    pub struct LightVolumeRecord {
        /// xyz: the bounds of the box in the world, which are tested first
        pub bounds_min: Vector4,
        pub bounds_max: Vector4,
        /// To the space of the box, which goes from -1 to 1 on each axis
        pub world_to_local: Matrix4x4,
        /// xyz: half the size of the box in metres, w: 1 / the distance over which it fades in
        pub extents_fade: Vector4,
        /// xyz: how many voxels the textures have, w: scales the diffuse light
        pub voxel_counts_scale: Vector4,
        /// The textures X, Y, Z and W of the volume at one time of day, by their numbers in the table of volume textures
        pub bake0: [u32; 4],
        /// Those of the time it blends towards, or the same
        pub bake1: [u32; 4],
        /// The luminance of each, which reflections are divided by
        pub sh_luminance0: Vector4,
        pub sh_luminance1: Vector4,
        /// x: the volume's id, y: the bake, z: the one it blends towards, w: how far, from 0 to 1
        pub info: Vector4,
        /// x: scales the reflections
        pub params: Vector4,
        /// Nothing reads it. It makes the size that the shaders expect.
        pub _reserved: [Vector4; 2],
    }
}

impl LightVolumeRecord {
    /// To begin with
    pub const EMPTY: Self = Self {
        bounds_min: Vector4::ZERO,
        bounds_max: Vector4::ZERO,
        world_to_local: Matrix4x4::IDENTITY,
        extents_fade: Vector4::ZERO,
        voxel_counts_scale: Vector4::ZERO,
        bake0: [0; 4],
        bake1: [0; 4],
        sh_luminance0: Vector4::ZERO,
        sh_luminance1: Vector4::ZERO,
        info: Vector4::ZERO,
        params: Vector4::ZERO,
        _reserved: [Vector4::ZERO; 2],
    };
}

/// Entries of one kind that are always replaced together
struct Table {
    slot: BufferSlot,
    entry_size: u64,
    capacity: usize,
    /// What is in it
    written: Mutex<Vec<u8>>,
}

impl Table {
    fn new<T: Record>(scene: &SceneResources, capacity: usize) -> Result<Self, OutOfMemory> {
        // Aligned to the entries, so that shaders can count in those
        let slot = scene.materials.allocate(capacity as u64 * T::SIZE, T::SIZE)?;
        Ok(Self { slot, entry_size: T::SIZE, capacity, written: Mutex::default() })
    }

    fn write<T: Record>(&self, entries: &[T]) {
        let mut bytes = Vec::with_capacity(entries.len().min(self.capacity) * T::SIZE as usize);
        entries.iter().take(self.capacity).for_each(|entry| entry.write(&mut bytes));
        let mut written = self.written.lock();
        if *written != bytes {
            self.slot.write(&bytes);
            *written = bytes;
        }
    }

    fn range(&self) -> TableRange {
        let count = self.written.lock().len() as u64 / self.entry_size;
        TableRange { start: self.slot.index(self.entry_size), count: count as u32 }
    }
}

/// The lights of the maps that are open, besides the [`MAX_LIGHTS`](crate::scene_pipeline::MAX_LIGHTS) of a view
pub struct MapLightTable(Table);

impl MapLightTable {
    pub const CAPACITY: usize = 1024;

    pub fn new(scene: &SceneResources) -> Result<Self, OutOfMemory> {
        Table::new::<MapLightRecord>(scene, Self::CAPACITY).map(Self)
    }

    /// Replaces all. Those beyond [`CAPACITY`](Self::CAPACITY) are left out, so give those nearest to the camera first.
    pub fn write(&self, lights: &[MapLightRecord]) {
        self.0.write(lights);
    }

    /// For [`LightTables::lights`](crate::scene_pipeline::LightTables::lights)
    pub fn range(&self) -> TableRange {
        self.0.range()
    }
}

/// The light volumes of the maps that are open
pub struct LightVolumeTable {
    table: Table,
    auto_exposure: Mutex<f32>,
}

impl LightVolumeTable {
    /// Maps of Elden Ring have about 130 each
    pub const CAPACITY: usize = 512;

    /// `capacity` is at most [`CAPACITY`](Self::CAPACITY). A preview needs less.
    pub fn new(scene: &SceneResources, capacity: usize) -> Result<Self, OutOfMemory> {
        let table = Table::new::<LightVolumeRecord>(scene, capacity.clamp(1, Self::CAPACITY))?;
        Ok(Self { table, auto_exposure: Mutex::new(1.0) })
    }

    /// Replaces all, in the order they are drawn in: coarse ones first, as the finer ones blend over them. What is too much is
    /// left out.
    ///
    /// `auto_exposure` brings their average light to that of the view, as it is in the units of the game.
    pub fn write(&self, volumes: &[LightVolumeRecord], auto_exposure: f32) {
        self.table.write(volumes);
        *self.auto_exposure.lock() = auto_exposure;
    }

    /// For [`LightTables::volumes`](crate::scene_pipeline::LightTables::volumes)
    pub fn volumes(&self) -> LightVolumes {
        LightVolumes { entries: self.table.range(), auto_exposure: *self.auto_exposure.lock() }
    }
}
