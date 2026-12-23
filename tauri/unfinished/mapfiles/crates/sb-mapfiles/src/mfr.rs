use crate::util::{assert_zeros, count, len32, read_array};
use sb_io::{Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

/// Boxes of an ER map in which the game won't save the player's position or limits multiplayer ("Multi Forbidden
/// Region"), in the space of the map. Each box is filed under the quadtree cell that holds its XZ footprint, so the game
/// can find the boxes near a point. Extension: .mfr
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mfr {
    /// Depth of the quadtree: the finest level has 2^grid_depth cells per side. 6 or 7 in the game's files.
    pub grid_depth: i32,
    /// Half the side of the quadtree's square, in metres.
    pub grid_size: f32,
    /// Centre of the quadtree. Only X and Z place the cells.
    pub origin: Vector3,
    /// Unknown; always 0.
    pub unk24: i32,
    /// Unknown; always 74.
    pub unk28: i32,
    /// Unknown; always 0.
    pub unk2c: i32,
    /// Not sorted by cell.
    pub entries: Vec<Entry>,
}

/// An oriented box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// The quadtree cell the box is filed under; see [`Mfr::compute_cell`].
    pub cell: u32,
    /// What the box blocks.
    pub r#type: EntryType,
    /// The three bytes after the type: 0 or 0xFF in the game's files (uninitialised padding).
    pub padding05: [u8; 3],
    /// Half the box's size along its own axes.
    pub half_extents: Vector3,
    /// 0 or about 1 in the game's files.
    pub half_extents_w: f32,
    /// The box's local X axis in map space (a unit vector).
    pub axis_x: Vector3,
    pub axis_y: Vector3,
    /// The axes are mirrored in some of the game's boxes.
    pub axis_z: Vector3,
    pub center: Vector3,
}

/// Any value can be stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntryType(pub u8);

impl EntryType {
    /// The player's position isn't saved inside the box.
    pub const SAVE_LIMIT: Self = Self(1);
    /// Multiplayer is limited inside the box.
    pub const MULTIPLAY_LIMIT: Self = Self(2);
}

impl Default for Mfr {
    /// The settings of the game's empty files.
    fn default() -> Self {
        Self {
            grid_depth: 6,
            grid_size: 128.0,
            origin: Vector3::default(),
            unk24: 0,
            unk28: 74,
            unk2c: 0,
            entries: Vec::new(),
        }
    }
}

impl Default for Entry {
    /// An axis-aligned box of half size 1 at the origin.
    fn default() -> Self {
        Self {
            cell: 0,
            r#type: EntryType::SAVE_LIMIT,
            padding05: [0; 3],
            half_extents: Vector3::new(1.0, 1.0, 1.0),
            half_extents_w: 0.0,
            axis_x: Vector3::new(1.0, 0.0, 0.0),
            axis_y: Vector3::new(0.0, 1.0, 0.0),
            axis_z: Vector3::new(0.0, 0.0, 1.0),
            center: Vector3::default(),
        }
    }
}

impl SoulsFile for Mfr {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 0x30 && br.get_ascii_len(0, 4)? == "MFRF")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_ascii(&["MFRF"])?;
        br.assert_i32(&[2])?;
        let grid_depth = br.read_i32()?;
        let grid_size = br.read_f32()?;
        let origin = br.read_vector3()?;
        br.read_i32()?; // File size
        let entry_count = count(br.read_i32()?)?;
        let unk24 = br.read_i32()?;
        let unk28 = br.read_i32()?;
        let unk2c = br.read_i32()?;
        let entries = (0..entry_count).map(|_| Entry::read(br)).collect::<Result<_>>()?;
        Ok(Self { grid_depth, grid_size, origin, unk24, unk28, unk2c, entries })
    }

    /// Writes the cells the entries have; call [`Mfr::update_cells`] first after changing boxes.
    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let entry_count = len32(&self.entries)?;
        bw.big_endian = false;
        bw.write_ascii("MFRF", false);
        bw.write_i32s(&[2, self.grid_depth]);
        bw.write_f32(self.grid_size);
        bw.write_vector3(self.origin);
        bw.write_i32s(&[entry_count.wrapping_mul(0x60).wrapping_add(0x30), entry_count]);
        bw.write_i32s(&[self.unk24, self.unk28, self.unk2c]);
        for entry in &self.entries {
            entry.write(bw);
        }
        Ok(())
    }
}

impl Mfr {
    /// Sets every entry's cell from its box.
    pub fn update_cells(&mut self) {
        for i in 0..self.entries.len() {
            self.entries[i].cell = self.compute_cell(&self.entries[i]);
        }
    }

    /// The ID of the smallest quadtree cell that holds the entry's XZ footprint: the cells of all coarser levels come
    /// first ((4^level - 1) / 3 of them), then the cell's Morton index (X in the even bits, Z in the odd).
    pub fn compute_cell(&self, entry: &Entry) -> u32 {
        let (h, x, y, z) = (entry.half_extents, entry.axis_x, entry.axis_y, entry.axis_z);
        let world_half_x = x.x.abs() * h.x + y.x.abs() * h.y + z.x.abs() * h.z;
        let world_half_z = x.z.abs() * h.x + y.z.abs() * h.y + z.z.abs() * h.z;

        // Shifts only use the lowest bits of their distance, as in C#
        let leaf = self.grid_size * 2.0 / 2f32.powf(self.grid_depth as f32);
        let max = 1i32.wrapping_shl(self.grid_depth as u32).wrapping_sub(1);
        let cell = |v: f32, origin: f32| {
            let raw = f64::from((self.grid_size + (v - origin)) / leaf);
            if raw < 0.0 {
                0
            } else if raw > f64::from(max) {
                max as u32
            } else {
                raw as u32
            }
        };
        let c = entry.center;
        let mut x0 = cell(c.x - world_half_x, self.origin.x);
        let mut x1 = cell(c.x + world_half_x, self.origin.x);
        let mut z0 = cell(c.z - world_half_z, self.origin.z);
        let mut z1 = cell(c.z + world_half_z, self.origin.z);

        let mut level = self.grid_depth;
        while level > 0 && (x0 != x1 || z0 != z1) {
            for coordinate in [&mut x0, &mut x1, &mut z0, &mut z1] {
                *coordinate >>= 1;
            }
            level -= 1;
        }
        let level_offset = 1i64.wrapping_shl(level.wrapping_mul(2) as u32).wrapping_sub(1) / 3;
        (level_offset as u32).wrapping_add(spread(x0) | (spread(z0) << 1))
    }
}

/// Moves the lowest 16 bits to the even bits.
fn spread(v: u32) -> u32 {
    let v = v & 0xFFFF;
    let v = (v | (v << 8)) & 0x00FF00FF;
    let v = (v | (v << 4)) & 0x0F0F0F0F;
    let v = (v | (v << 2)) & 0x33333333;
    (v | (v << 1)) & 0x55555555
}

impl Entry {
    /// The box's rotation and centre as a matrix (rows are the axes, then the centre), without its size.
    pub fn transform(&self) -> [[f32; 4]; 4] {
        let row = |v: Vector3, w: f32| [v.x, v.y, v.z, w];
        [row(self.axis_x, 0.0), row(self.axis_y, 0.0), row(self.axis_z, 0.0), row(self.center, 1.0)]
    }

    pub fn set_transform(&mut self, matrix: [[f32; 4]; 4]) {
        let [axis_x, axis_y, axis_z, center] = matrix.map(|[x, y, z, _]| Vector3::new(x, y, z));
        (self.axis_x, self.axis_y, self.axis_z, self.center) = (axis_x, axis_y, axis_z, center);
    }

    fn read(br: &mut Reader) -> Result<Self> {
        let cell = br.read_u32()?;
        let r#type = EntryType(br.read_u8()?);
        let padding05 = read_array(br)?;
        assert_zeros(br, 2)?;
        let half_extents = br.read_vector3()?;
        let half_extents_w = br.read_f32()?;
        let axis_x = br.read_vector3()?;
        br.assert_f32(&[0.0])?;
        let axis_y = br.read_vector3()?;
        br.assert_f32(&[0.0])?;
        let axis_z = br.read_vector3()?;
        br.assert_f32(&[0.0])?;
        let center = br.read_vector3()?;
        br.assert_f32(&[1.0])?;
        Ok(Self { cell, r#type, padding05, half_extents, half_extents_w, axis_x, axis_y, axis_z, center })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_u32(self.cell);
        bw.write_u8(self.r#type.0);
        bw.write_bytes(&self.padding05);
        bw.write_i32s(&[0, 0]);
        bw.write_vector3(self.half_extents);
        bw.write_f32(self.half_extents_w);
        bw.write_f32s(self.transform().as_flattened());
    }
}
