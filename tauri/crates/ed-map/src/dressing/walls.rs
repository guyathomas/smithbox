//! Which triangles of the collision of Sekiro are walls that can be jumped off. C#: `WallGeometry` and the display half of `WallBank`.

use std::collections::HashMap;

use sb_contract::Result;
use sb_havok::HavokDocument;
use sb_hkgeom::collision::{bodies, compressed_triangles};
use sb_hkgeom::shapes::Shape;
use sb_io::{Vector2, Vector3};
use sb_mapfiles::wall::{Cell, CellType};
use sb_mapfiles::{NoJumpWall, Wall};
use sb_viewport::{BoundingBox, Ray};

/// They are lifted off the collision, or it would hide them
const LIFT: f32 = 0.02;
/// These are in front of the walls of the same triangle
const NO_JUMP_LIFT: f32 = 0.035;

/// The triangles of a collision by their shape keys, in the space of its part
#[derive(Debug, Default)]
pub struct WallGeometry {
    keys: Vec<u32>,
    corners: Vec<[Vector3; 3]>,
    places: HashMap<u32, usize>,
    bounds: Option<BoundingBox>,
}

impl WallGeometry {
    /// Of the first body with a compressed mesh. `None` for a file without one.
    pub fn read(document: &HavokDocument) -> Result<Option<Self>> {
        let graph = &document.objects;
        for body in bodies(graph)? {
            let shape = body.shape.map(|shape| Shape::read(graph, shape)).transpose()?.flatten();
            let Some(Shape::CompressedMesh(mesh)) = shape else { continue };
            let transform = body.transform();
            let triangles = compressed_triangles(&mesh)?.into_iter();
            let triangles =
                triangles.map(|triangle| (triangle.key, triangle.vertices.map(|corner| corner.transform(&transform))));
            return Ok(Some(Self::new(triangles)));
        }
        Ok(None)
    }

    pub fn new(triangles: impl IntoIterator<Item = (u32, [Vector3; 3])>) -> Self {
        let (keys, corners): (Vec<_>, Vec<_>) = triangles.into_iter().unzip();
        let places = keys.iter().enumerate().map(|(index, key)| (*key, index)).collect();
        let bounds = corners.iter().flatten().map(|corner| BoundingBox { min: *corner, max: *corner });
        let bounds = bounds.reduce(BoundingBox::combine);
        Self { keys, corners, places, bounds }
    }

    pub fn triangle(&self, key: u32) -> Option<[Vector3; 3]> {
        Some(self.corners[*self.places.get(&key)?])
    }

    /// The nearest triangle that a ray hits from either side, and how far away it is in lengths of its direction
    pub fn ray_cast(&self, ray: &Ray) -> Option<(u32, f32)> {
        self.bounds.as_ref().and_then(|bounds| ray.hit_box(bounds))?;
        let mut nearest: Option<(u32, f32)> = None;
        for (key, corners) in self.keys.iter().zip(&self.corners) {
            if let Some(distance) = ray.hit_triangle(*corners) {
                if nearest.is_none_or(|(_, other)| distance < other) {
                    nearest = Some((*key, distance));
                }
            }
        }
        nearest
    }
}

/// The triangles to show for a collision, by what they are
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WallCells {
    pub walls: Vec<[Vector3; 3]>,
    /// Parts of a wall that belong to another collision
    pub of_others: Vec<[Vector3; 3]>,
    /// Marked as not being walls
    pub none: Vec<[Vector3; 3]>,
    pub no_jump: Vec<[Vector3; 3]>,
}

pub fn wall_cells(wall: Option<&Wall>, no_jump: Option<&NoJumpWall>, geometry: &WallGeometry) -> WallCells {
    let mut cells = WallCells::default();
    let lifted = |corners: [Vector3; 3], by: f32| {
        let offset = front(&corners) * by;
        corners.map(|corner| corner + offset)
    };
    if let Some(wall) = wall {
        for triangle in &wall.triangles {
            let Some(corners) = geometry.triangle(triangle.shape_key) else { continue };
            if front(&corners) != Vector3::ZERO {
                add(wall, &triangle.cell, &lifted(corners, LIFT), &mut cells);
            }
        }
    }
    let keys = no_jump.map(|file| file.shape_keys.as_slice()).unwrap_or_default();
    let marked = keys.iter().filter_map(|key| geometry.triangle(*key));
    cells.no_jump = marked.map(|corners| lifted(corners, NO_JUMP_LIFT)).collect();
    cells
}

/// Where a triangle faces. Nothing for one without an area.
pub fn front([a, b, c]: &[Vector3; 3]) -> Vector3 {
    let normal = (*b - *a).cross(*c - *a);
    match normal.length_squared() < 1e-12 {
        true => Vector3::ZERO,
        false => normal.normalize(),
    }
}

/// A cell can be cut into smaller ones, down to any depth
fn add(wall: &Wall, cell: &Cell, corners: &[Vector3; 3], cells: &mut WallCells) {
    if !cell.children.is_empty() {
        return cell.children.iter().for_each(|child| add(wall, child, corners, cells));
    }
    let [a, b, c] = *corners;
    // The first three are the corners, and the others are inside or on a side
    let point = |index: u16| match usize::from(index) {
        0 => a,
        1 => b,
        2 => c,
        index => {
            let Vector2 { x, y } = wall.points.get(index - 3).copied().unwrap_or(Vector2::ZERO);
            a + (b - a) * x + (c - a) * y
        }
    };
    let corners = [cell.index1, cell.index2, cell.index3].map(point);
    match cell.r#type {
        CellType::Wall if cell.collision_id == wall.id => cells.walls.push(corners),
        CellType::Wall => cells.of_others.push(corners),
        CellType::None => cells.none.push(corners),
        #[allow(unreachable_patterns)]
        _ => {}
    }
}
