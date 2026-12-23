use crate::util::{count, file_enum, len32, Budget};
use sb_io::{Error, Reader, Result, SoulsFile, Vector2, Writer};
use serde::{Deserialize, Serialize};

/// The list of triangles comes right after the header.
const TREE_OFFSET: i64 = 0x48;
const TREE_SIZE: i64 = 0x18;
const CELL_SIZE: i64 = 0x18;
const TRIANGLE_SIZE: i64 = 0x28;

/// Keeps the cells of a damaged file, which can contain themselves, from filling the stack.
const MAX_DEPTH: usize = 100;

/// Marks which parts of a Sekiro collision are walls. It has no geometry of its own: each triangle is a triangle of the
/// low collision with the same ID, found by its shape key, and is split into smaller cells so that only part of a
/// triangle can be marked. Extension: .wall
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    /// The number of the collision this file belongs to, e.g. 100 for h000100.
    pub id: i64,
    /// Points within a triangle that cells are made from, as weights of its second and third corners.
    pub points: Vec<Vector2>,
    /// The collision triangles that are marked, in ascending order of shape key.
    pub triangles: Vec<Triangle>,
    /// Whether the list of triangles is written when there are none. Some files without triangles have it, others don't.
    /// It is always written when there are triangles.
    pub has_tree: bool,
}

file_enum! {
    CellType: u8 {
        /// Not a wall.
        None = 0,
        Wall = 1,
        /// Split into the cells in its children.
        Split = 2,
    }
}

/// A part of a triangle, made from three of the corners and points of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    /// The first corner of the cell: 0, 1 and 2 are the corners of the triangle, and 3 onwards the points of the file.
    pub index1: u16,
    pub index2: u16,
    pub index3: u16,
    /// A split cell has children, any other has none.
    pub r#type: CellType,
    /// The number of the collision a wall belongs to. Usually the ID of the file, but walls along the edge of a collision
    /// can belong to the one next to it. Usually 0 on cells that aren't walls.
    pub collision_id: i64,
    pub children: Vec<Cell>,
}

/// A triangle of the low collision, and the cell covering all of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Triangle {
    #[serde(flatten)]
    pub cell: Cell,
    /// The triangle in the low collision: its section, primitive, and which half of a quad it is, from the top bit down,
    /// with the bits that aren't used set.
    pub shape_key: u32,
}

impl Default for Wall {
    fn default() -> Self {
        Self { id: 0, points: Vec::new(), triangles: Vec::new(), has_tree: true }
    }
}

impl Default for Cell {
    fn default() -> Self {
        Self { index1: 0, index2: 1, index3: 2, r#type: CellType::None, collision_id: 0, children: Vec::new() }
    }
}

impl Default for Triangle {
    fn default() -> Self {
        Self { cell: Cell::default(), shape_key: u32::MAX }
    }
}

impl SoulsFile for Wall {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= TREE_OFFSET && br.get_i32(0)? == 3 && br.get_i64(8)? == TREE_OFFSET)
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_i32(&[3])?;
        let has_tree = br.assert_i32(&[0, 1])? == 1;
        let tree_offset = br.assert_i64(&[TREE_OFFSET])?;
        let id = br.read_i64()?;
        let points_offset = br.read_i64()?;
        let triangles_offset = br.read_i64()?;
        br.read_i64()?; // Cells offset
        let point_count = count(br.read_i32()?)?;
        let triangle_count = br.read_i32()?;
        br.read_i32()?; // Cell count
        br.read_i32()?; // Unsplit cell count
        br.assert_i32(&[1])?;
        br.assert_i32(&[0])?;

        if has_tree {
            br.set_position(tree_offset);
            br.assert_i64(&[0])?;
            br.assert_i64(&[triangles_offset])?;
            br.assert_i64(&[triangle_count.into()])?;
        }

        br.set_position(points_offset);
        let points = (0..point_count).map(|_| br.read_vector2()).collect::<Result<_>>()?;

        br.set_position(triangles_offset);
        let mut budget = Budget::new(br);
        let triangles = (0..count(triangle_count)?)
            .map(|_| {
                let cell = Cell::read(br, 0, &mut budget)?;
                br.assert_i64(&[tree_offset])?;
                let shape_key = br.read_u32()?;
                br.assert_i32(&[0])?;
                Ok(Triangle { cell, shape_key })
            })
            .collect::<Result<_>>()?;
        Ok(Self { id, points, triangles, has_tree })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        // The children of a cell are next to each other, followed by the children of the first of them
        let mut order = Vec::new();
        let mut unsplit_count = 0;
        for triangle in &self.triangles {
            triangle.cell.add_children(&mut order);
            unsplit_count += triangle.cell.count_unsplit();
        }
        let has_tree = self.has_tree || !self.triangles.is_empty();

        bw.big_endian = false;
        bw.write_i32s(&[3, has_tree.into()]);
        bw.write_i64s(&[TREE_OFFSET, self.id]);
        bw.reserve_i64("PointsOffset")?;
        bw.reserve_i64("TrianglesOffset")?;
        bw.reserve_i64("CellsOffset")?;
        bw.write_i32s(&[len32(&self.points)?, len32(&self.triangles)?, len32(&order)?, unsplit_count, 1, 0]);
        if has_tree {
            bw.write_i64s(&[0, TREE_OFFSET + TREE_SIZE, self.triangles.len() as i64]);
        }

        let triangles_offset = bw.position();
        let cells_offset = triangles_offset + self.triangles.len() as i64 * TRIANGLE_SIZE;
        let mut next_children = cells_offset;

        // Every cell has a fixed size, so the offset of its children is known before they are written
        let mut offsets = Vec::with_capacity(order.len());
        bw.fill_i64("TrianglesOffset", triangles_offset)?;
        for triangle in &self.triangles {
            let first = triangle.cell.children_offsets(&mut next_children, &mut offsets);
            triangle.cell.write(bw, first)?;
            bw.write_i64(TREE_OFFSET);
            bw.write_u32(triangle.shape_key);
            bw.write_i32(0);
        }
        bw.fill_i64("CellsOffset", cells_offset)?;
        for (cell, children_offset) in order.into_iter().zip(offsets) {
            cell.write(bw, children_offset)?;
        }
        let points_offset = bw.position();
        bw.fill_i64("PointsOffset", points_offset)?;
        for &point in &self.points {
            bw.write_vector2(point);
        }
        Ok(())
    }
}

impl Cell {
    fn read(br: &mut Reader, depth: usize, budget: &mut Budget) -> Result<Self> {
        if depth > MAX_DEPTH {
            return Err(Error::invalid_data("The cells of a wall are split too many times"));
        }
        let children_offset = br.read_i64()?;
        let mut cell = Self {
            collision_id: br.read_i64()?,
            index1: br.read_u16()?,
            index2: br.read_u16()?,
            index3: br.read_u16()?,
            ..Self::default()
        };
        let child_count = usize::from(br.read_u8()?);
        cell.r#type = br.read_u8()?.try_into()?;

        if children_offset != 0 && child_count != 0 {
            budget.take_list(child_count, CELL_SIZE as usize)?;
            cell.children.reserve_exact(child_count);
            br.at(children_offset, |br| {
                for _ in 0..child_count {
                    cell.children.push(Self::read(br, depth + 1, budget)?);
                }
                Ok(())
            })?;
        }
        Ok(cell)
    }

    fn write(&self, bw: &mut Writer, children_offset: i64) -> Result<()> {
        let child_count = u8::try_from(self.children.len())
            .map_err(|_| Error::invalid_operation("A cell can be split into at most 255 cells"))?;
        bw.write_i64s(&[children_offset, self.collision_id]);
        bw.write_u16s(&[self.index1, self.index2, self.index3]);
        bw.write_bytes(&[child_count, self.r#type as u8]);
        Ok(())
    }

    /// Lists the cells below this one in the order they are stored.
    fn add_children<'a>(&'a self, order: &mut Vec<&'a Self>) {
        order.extend(&self.children);
        for child in &self.children {
            child.add_children(order);
        }
    }

    /// Lists the offsets of the children of the cells below this one, in the same order as `add_children`. Returns that
    /// of this cell's own.
    fn children_offsets(&self, next: &mut i64, offsets: &mut Vec<i64>) -> i64 {
        if self.children.is_empty() {
            return 0;
        }
        let offset = *next;
        *next += self.children.len() as i64 * CELL_SIZE;
        let first = offsets.len();
        offsets.resize(first + self.children.len(), 0);
        for (i, child) in self.children.iter().enumerate() {
            offsets[first + i] = child.children_offsets(next, offsets);
        }
        offset
    }

    fn count_unsplit(&self) -> i32 {
        if self.children.is_empty() {
            i32::from(self.r#type != CellType::Split)
        } else {
            self.children.iter().map(Self::count_unsplit).sum()
        }
    }
}
