use crate::util::{check_depth, count, get_i32s, len32, pos32, read_list, trailing_data, Budget};
use sb_io::{Error, Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

const VERTICES_OFFSET: i32 = 0x80;

/// The highest obstacle count of a triangle, which has 14 bits in the file.
pub const MAX_OBSTACLES: i32 = 0x3FFF;

/// A navmesh of DeS or DS1. The game finds it by its exact file name. Extension: .nvm
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Nvm {
    /// True for DeS, false for DS1.
    pub big_endian: bool,
    pub vertices: Vec<Vector3>,
    pub triangles: Vec<Triangle>,
    /// The topmost of the boxes around the navmesh.
    pub root_box: SearchBox,
    /// Triangles that event scripts can disable.
    pub entities: Vec<Entity>,
    /// Stale data after the last structure, which 39 of DS1R's 847 files and 706 of DeS's 1,566 have: the tail of an
    /// earlier, larger navmesh.
    pub trailing_data: Vec<u8>,
}

/// A surface with flags for how AI should behave on it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Triangle {
    pub vertex_index1: i32,
    pub vertex_index2: i32,
    pub vertex_index3: i32,
    /// The triangle at the edge from vertex 1 to 2, if any.
    pub edge_index1: i32,
    /// The triangle at the edge from vertex 2 to 3, if any.
    pub edge_index2: i32,
    /// The triangle at the edge from vertex 1 to 3, if any.
    pub edge_index3: i32,
    /// Number of breakable objects on this triangle, up to [`MAX_OBSTACLES`].
    pub obstacle_count: i32,
    /// A combination of the [`triangle_flags`].
    pub flags: u16,
}

pub mod triangle_flags {
    pub const INSIDE_WALL: u16 = 0x0001;
    pub const BLOCK_GATE: u16 = 0x0002;
    pub const CLOSED_DOOR: u16 = 0x0004;
    pub const DOOR: u16 = 0x0008;
    pub const HOLE: u16 = 0x0010;
    pub const LADDER: u16 = 0x0020;
    pub const LARGE_SPACE: u16 = 0x0040;
    pub const EDGE: u16 = 0x0080;
    pub const EVENT: u16 = 0x0100;
    pub const LANDING_POINT: u16 = 0x0200;
    pub const FLOOR_TO_WALL: u16 = 0x0400;
    pub const DEGENERATE: u16 = 0x0800;
    pub const WALL: u16 = 0x1000;
    pub const BLOCK: u16 = 0x2000;
    pub const GATE: u16 = 0x4000;
    pub const DISABLE: u16 = 0x8000;
}

/// A box in the tree that encompasses the navmesh (`Box` in SoulsFormats).
///
/// The four children split it horizontally, so they are all as high as it is. Seen with the lowest corner at the lower
/// left, they are 1 at the lower left, 2 lower right, 3 upper right and 4 upper left.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchBox {
    pub min_value_corner: Vector3,
    pub max_value_corner: Vector3,
    /// The triangles in this box, if it has no children.
    pub triangle_indices: Vec<i32>,
    pub child_box1: Option<Box<SearchBox>>,
    pub child_box2: Option<Box<SearchBox>>,
    pub child_box3: Option<Box<SearchBox>>,
    pub child_box4: Option<Box<SearchBox>>,
}

/// Triangles that can be disabled by event entity ID.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entity {
    pub entity_id: i32,
    pub triangle_indices: Vec<i32>,
}

impl SoulsFile for Nvm {
    /// Nothing in the file identifies it.
    fn matches(_br: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("NVM files can only be told by their extension"))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        let big_endian = br.assert_i32(&[1, 0x1000000])? != 1;
        br.big_endian = big_endian;

        let vertex_count = br.read_i32()?;
        br.assert_i32(&[VERTICES_OFFSET])?;
        let triangle_count = br.read_i32()?;
        br.assert_i32(&[vertex_count.wrapping_mul(0xC).wrapping_add(VERTICES_OFFSET)])?;
        let root_box_offset = br.read_i32()?;
        br.assert_i32(&[0])?;
        let entity_count = count(br.read_i32()?)?;
        let entity_offset = br.read_i32()?;
        for _ in 0..23 {
            br.assert_i32(&[0])?;
        }

        let vertices = read_list(count(vertex_count)?, || br.read_vector3())?;
        let triangles = read_list(count(triangle_count)?, || Triangle::read(br))?;

        let budget = &mut Budget::new(br);
        // The furthest byte any structure reaches
        let mut end = br.position().max(root_box_offset.into());
        br.set_position(root_box_offset.into());
        let root_box = SearchBox::read(br, budget, &mut end, 1)?;

        br.set_position(entity_offset.into());
        let entities = read_list(entity_count, || {
            let entity_id = br.read_i32()?;
            let index_offset = br.read_i32()?;
            let index_count = br.read_i32()?;
            br.assert_i32(&[0])?;
            end = end.max(br.position()).max(i64::from(index_offset) + i64::from(index_count) * 4);
            Ok(Entity { entity_id, triangle_indices: get_i32s(br, budget, index_offset, index_count)? })
        })?;
        Ok(Self { big_endian, vertices, triangles, root_box, entities, trailing_data: trailing_data(br, end)? })
    }

    /// SoulsFormats writes a count that doesn't fit over the flags.
    fn validate(&self) -> Result<()> {
        for (i, triangle) in self.triangles.iter().enumerate() {
            if !(0..=MAX_OBSTACLES).contains(&triangle.obstacle_count) {
                return Err(Error::invalid_operation(format!(
                    "Triangle {i} has {} obstacles, but {MAX_OBSTACLES} are the most it can have",
                    triangle.obstacle_count
                )));
            }
        }
        Ok(())
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.big_endian;
        bw.write_i32s(&[1, len32(&self.vertices)?, VERTICES_OFFSET, len32(&self.triangles)?]);
        bw.reserve_i32("TriangleOffset")?;
        bw.reserve_i32("RootBoxOffset")?;
        bw.write_i32s(&[0, len32(&self.entities)?]);
        bw.reserve_i32("EntityOffset")?;
        bw.write_i32s(&[0; 23]);

        for &vertex in &self.vertices {
            bw.write_vector3(vertex);
        }
        let triangle_offset = pos32(bw)?;
        bw.fill_i32("TriangleOffset", triangle_offset)?;
        for triangle in &self.triangles {
            triangle.write(bw);
        }

        let mut index_offsets = Vec::new();
        self.root_box.write_triangle_indices(bw, &mut index_offsets, 1)?;
        let root_box_offset = self.root_box.write(bw, &mut index_offsets.into_iter())?;
        bw.fill_i32("RootBoxOffset", root_box_offset)?;

        let mut index_offsets = Vec::with_capacity(self.entities.len());
        for entity in &self.entities {
            index_offsets.push(pos32(bw)?);
            bw.write_i32s(&entity.triangle_indices);
        }
        // The games' files have no offset if there are no entities
        let entity_offset = if self.entities.is_empty() { 0 } else { pos32(bw)? };
        bw.fill_i32("EntityOffset", entity_offset)?;
        for (entity, index_offset) in self.entities.iter().zip(index_offsets) {
            bw.write_i32s(&[entity.entity_id, index_offset, len32(&entity.triangle_indices)?, 0]);
        }
        bw.write_bytes(&self.trailing_data);
        Ok(())
    }
}

impl Triangle {
    fn read(br: &mut Reader) -> Result<Self> {
        let mut triangle = Self {
            vertex_index1: br.read_i32()?,
            vertex_index2: br.read_i32()?,
            vertex_index3: br.read_i32()?,
            edge_index1: br.read_i32()?,
            edge_index2: br.read_i32()?,
            edge_index3: br.read_i32()?,
            ..Self::default()
        };
        // Two unused bits, the obstacle count and the flags. Not proven, but it fits all files.
        let packed = br.read_i32()?;
        if packed & 3 != 0 {
            return Err(Error::invalid_data(format!(
                "The lowest 2 bits of a triangle's flags are set: 0x{packed:08X}"
            )));
        }
        triangle.obstacle_count = (packed >> 2) & MAX_OBSTACLES;
        triangle.flags = (packed >> 16) as u16;
        Ok(triangle)
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_i32s(&[self.vertex_index1, self.vertex_index2, self.vertex_index3]);
        bw.write_i32s(&[self.edge_index1, self.edge_index2, self.edge_index3]);
        bw.write_i32((self.obstacle_count << 2) | (i32::from(self.flags) << 16));
    }
}

impl SearchBox {
    /// The children there are, in order.
    pub fn children(&self) -> impl Iterator<Item = &SearchBox> {
        self.child_boxes().into_iter().flatten().map(Box::as_ref)
    }

    fn child_boxes(&self) -> [&Option<Box<SearchBox>>; 4] {
        [&self.child_box1, &self.child_box2, &self.child_box3, &self.child_box4]
    }

    fn read(br: &mut Reader, budget: &mut Budget, end: &mut i64, depth: usize) -> Result<Self> {
        check_depth(depth)?;
        budget.take(1, 0x40)?;
        let min_value_corner = br.read_vector3()?;
        let triangle_count = br.read_i32()?;
        let max_value_corner = br.read_vector3()?;
        let triangle_offset = br.read_i32()?;
        let child_offsets = [br.read_i32()?, br.read_i32()?, br.read_i32()?, br.read_i32()?];
        for _ in 0..4 {
            br.assert_i32(&[0])?;
        }
        *end = (*end).max(br.position());

        let mut triangle_indices = Vec::new();
        if triangle_count != 0 {
            triangle_indices = get_i32s(br, budget, triangle_offset, triangle_count)?;
            *end = (*end).max(i64::from(triangle_offset) + i64::from(triangle_count) * 4);
        }

        let mut read_child = |offset: i32| -> Result<Option<Box<Self>>> {
            if offset == 0 {
                return Ok(None);
            }
            br.set_position(offset.into());
            Ok(Some(Box::new(Self::read(br, budget, end, depth + 1)?)))
        };
        Ok(Self {
            min_value_corner,
            max_value_corner,
            triangle_indices,
            child_box1: read_child(child_offsets[0])?,
            child_box2: read_child(child_offsets[1])?,
            child_box3: read_child(child_offsets[2])?,
            child_box4: read_child(child_offsets[3])?,
        })
    }

    /// Writes the indices of the children before those of the box, and lists their offsets in the same order.
    fn write_triangle_indices(&self, bw: &mut Writer, offsets: &mut Vec<i32>, depth: usize) -> Result<()> {
        check_depth(depth)?;
        for child in self.children() {
            child.write_triangle_indices(bw, offsets, depth + 1)?;
        }
        offsets.push(if self.triangle_indices.is_empty() { 0 } else { pos32(bw)? });
        bw.write_i32s(&self.triangle_indices);
        Ok(())
    }

    /// Writes the children before the box, and returns the offset of the box.
    fn write(&self, bw: &mut Writer, index_offsets: &mut impl Iterator<Item = i32>) -> Result<i32> {
        let mut child_offsets = [0; 4];
        for (offset, child) in child_offsets.iter_mut().zip(self.child_boxes()) {
            if let Some(child) = child {
                *offset = child.write(bw, index_offsets)?;
            }
        }
        let offset = pos32(bw)?;
        let index_offset =
            index_offsets.next().ok_or_else(|| Error::invalid_operation("A box has no triangle indices offset"))?;
        bw.write_vector3(self.min_value_corner);
        bw.write_i32(len32(&self.triangle_indices)?);
        bw.write_vector3(self.max_value_corner);
        bw.write_i32(index_offset);
        bw.write_i32s(&child_offsets);
        bw.write_i32s(&[0; 4]);
        Ok(offset)
    }
}
