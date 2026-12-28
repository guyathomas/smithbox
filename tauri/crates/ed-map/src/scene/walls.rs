//! Sekiro WALL and NOJUMPWALL address triangles by compressed mesh shape key.
//! Keep file order and the body transform. Welding or sorting can break that association.
use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{Project, Result};
use sb_havok::HavokDocument;
use sb_hkgeom::{
    collision::{bodies, compressed_triangles},
    shapes::Shape,
};
use sb_io::{Matrix4x4, Vector2, Vector3};
use sb_mapfiles::{
    wall::{Cell, CellType},
    NoJumpWall, Wall,
};
use sb_settings::ViewportSettings;
use sb_viewport::{BoundingBox, Ray};

use super::failed;

pub type Face = [Vector3; 3];

#[derive(Clone, Debug)]
pub struct Geometry {
    pub bounds: BoundingBox,
    faces: Arc<[(u32, Face)]>,
    indices: Arc<HashMap<u32, usize>>,
}

#[derive(Debug, Default)]
pub struct Cells {
    pub walls: Vec<Face>,
    pub other_collision_walls: Vec<Face>,
    pub none: Vec<Face>,
    pub no_jump: Vec<Face>,
}

pub fn front_normal([a, b, c]: Face) -> Vector3 {
    let normal = (b - a).cross(c - a);
    if normal.length_squared() < 1e-12 {
        Vector3::ZERO
    } else {
        normal.normalize()
    }
}

pub(super) fn color(view: &ViewportSettings, rgb: sb_settings::Vector3) -> [u8; 4] {
    [rgb.x as u8, rgb.y as u8, rgb.z as u8, (255.0 * (view.Viewport_Wall_Alpha / 100.0)) as u8]
}

/// WallPaintTool lifts the cursor farther than both the wall and no-jump fills.
/// The lift is in collision-local space, before the instance's world transform.
pub fn hover(face: Face, world: &Matrix4x4, view: &ViewportSettings) -> (Face, [u8; 4]) {
    let offset = front_normal(face) * 0.05;
    (face.map(|v| (v + offset).transform(world)), color(view, view.Viewport_Wall_Hover_Color))
}

impl Geometry {
    pub fn of(doc: &HavokDocument) -> Result<Option<Self>> {
        Ok(Self::all(doc)?.into_iter().next())
    }

    /// Collision bodies in document order. EDGE snapping can hit any of these.
    pub fn all(doc: &HavokDocument) -> Result<Vec<Self>> {
        let mut result = Vec::new();
        for body in bodies(&doc.objects).map_err(failed)? {
            let Some(shape) = body.shape else { continue };
            let Some(Shape::CompressedMesh(mesh)) = Shape::read(&doc.objects, shape).map_err(failed)? else { continue };
            let transform = body.transform();
            let triangles = compressed_triangles(&mesh).map_err(failed)?;
            let faces =
                triangles.into_iter().map(|tri| (tri.key, tri.vertices.map(|p| p.transform(&transform)))).collect();
            if let Some(geometry) = Self::new(faces) {
                result.push(geometry);
            }
        }
        Ok(result)
    }

    fn new(faces: Vec<(u32, Face)>) -> Option<Self> {
        let bounds = BoundingBox::from_points(faces.iter().flat_map(|(_, points)| *points))?;
        let indices = faces.iter().enumerate().map(|(i, (key, _))| (*key, i)).collect();
        Some(Self { bounds, faces: faces.into(), indices: Arc::new(indices) })
    }

    /// In model space (body transform applied, MSB part transform pending).
    pub fn triangle(&self, key: u32) -> Option<Face> {
        self.indices.get(&key).map(|&index| self.faces[index].1)
    }

    pub fn triangles(&self) -> impl ExactSizeIterator<Item = (u32, Face)> + '_ {
        self.faces.iter().copied()
    }

    /// Transform the world ray with Ray::transform before calling. The resulting
    /// distance remains comparable between differently scaled parts.
    pub fn ray_cast(&self, ray: Ray) -> Option<(u32, f32)> {
        ray.hit_box(&self.bounds)?;
        self.triangles()
            .filter_map(|(key, triangle)| Some((key, intersect(ray, triangle)?)))
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
    }

    pub fn cells(&self, wall: Option<&Wall>, no_jump: Option<&NoJumpWall>) -> Cells {
        let mut result = Cells::default();
        if let Some(wall) = wall {
            for entry in &wall.triangles {
                let Some(face) = self.triangle(entry.shape_key) else { continue };
                let normal = front_normal(face);
                if normal == Vector3::ZERO {
                    continue;
                }
                let corners = face.map(|p| p + normal * 0.02);
                result.add(wall, &entry.cell, corners);
            }
        }
        if let Some(no_jump) = no_jump {
            for &key in &no_jump.shape_keys {
                let Some(face) = self.triangle(key) else { continue };
                let offset = front_normal(face) * 0.035;
                result.no_jump.push(face.map(|p| p + offset));
            }
        }
        result
    }
}

fn intersect(ray: Ray, [a, b, c]: Face) -> Option<f32> {
    let (edge1, edge2) = (b - a, c - a);
    let p = ray.direction.cross(edge2);
    let determinant = edge1.dot(p);
    if determinant.abs() < 1e-8 {
        return None;
    }
    let inverse = determinant.recip();
    let s = ray.origin - a;
    let u = s.dot(p) * inverse;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(edge1);
    let v = ray.direction.dot(q) * inverse;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = edge2.dot(q) * inverse;
    (t > 0.0).then_some(t)
}

impl Cells {
    fn add(&mut self, wall: &Wall, cell: &Cell, [a, b, c]: Face) {
        let point = |index: u16| match index {
            0 => a,
            1 => b,
            2 => c,
            _ => {
                let p = wall.points.get(usize::from(index - 3)).copied().unwrap_or(Vector2::ZERO);
                a + (b - a) * p.x + (c - a) * p.y
            }
        };
        let mut stack = vec![cell];
        while let Some(cell) = stack.pop() {
            if !cell.children.is_empty() {
                stack.extend(cell.children.iter().rev());
                continue;
            }
            let corners = [cell.index1, cell.index2, cell.index3].map(point);
            match cell.r#type {
                CellType::Wall if cell.collision_id == wall.id => self.walls.push(corners),
                CellType::Wall => self.other_collision_walls.push(corners),
                CellType::None => self.none.push(corners),
                _ => {}
            }
        }
    }
}

/// Geometry of the current low collision, available while the EDGE point or wall filter is on.
pub fn geometry(project: &Project, view: u32, object: u32) -> Option<Arc<Geometry>> {
    let scene = super::tools::scene(project, view).ok()?;
    let result = scene.drawn.read().sekiro.geometry.get(&object).cloned();
    result
}

/// All compressed bodies of the high collision, falling back to low when unavailable.
/// Retains the Arc as long as the collision document stays unchanged. Present while EDGE is shown.
pub fn edge_surfaces(project: &Project, view: u32, object: u32) -> Option<Arc<Vec<Geometry>>> {
    let scene = super::tools::scene(project, view).ok()?;
    let result = scene.drawn.read().sekiro.surfaces.get(&object).cloned();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_mapfiles::wall::Triangle;

    fn sample() -> Geometry {
        let triangle = [Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y];
        Geometry::new(vec![(44, triangle.map(|p| p + Vector3::UNIT_Z * 2.0)), (7, triangle)]).unwrap()
    }

    #[test]
    fn wall_cursor_uses_the_hover_color_and_clears_the_no_jump_fill() {
        let face = sample().triangle(7).unwrap();
        let view = ViewportSettings {
            Viewport_Wall_Hover_Color: sb_settings::Vector3::new(68.0, 89.0, 201.0),
            Viewport_Wall_Alpha: 50.0,
            ..ViewportSettings::default()
        };
        let mut world = Matrix4x4::IDENTITY;
        world.m33 = 3.0;
        world.set_translation(Vector3::UNIT_Y);
        let (triangle, color) = hover(face, &world, &view);
        assert_eq!(color, [68, 89, 201, 127]);
        for (point, original) in triangle.into_iter().zip(face) {
            let expected = original + Vector3::UNIT_Y + Vector3::UNIT_Z * 0.15;
            assert!(point.distance(expected) < 1e-6);
        }
    }

    #[test]
    fn nearest_triangle_from_both_sides_and_miss_behind_ray() {
        let geometry = sample();
        let origin = Vector3::new(0.1, 0.2, -2.0);
        assert_eq!(geometry.ray_cast(Ray::new(origin, Vector3::UNIT_Z)), Some((7, 2.0)));
        assert_eq!(geometry.ray_cast(Ray::new(origin, -Vector3::UNIT_Z)), None);
        let other = origin + Vector3::UNIT_Z * 6.0;
        assert_eq!(geometry.ray_cast(Ray::new(other, -Vector3::UNIT_Z * 0.5)), Some((44, 4.0)));
    }

    #[test]
    fn children_use_parent_barycentrics_and_each_kind_has_its_own_offset() {
        let child = Cell { r#type: CellType::Wall, index3: 3, collision_id: 15, ..Default::default() };
        let split = Cell {
            r#type: CellType::Split,
            children: vec![child.clone(), Cell { collision_id: 17, ..child }, Cell::default()],
            ..Default::default()
        };
        let wall = Wall {
            id: 15,
            points: vec![Vector2::new(0.5, 0.2)],
            triangles: vec![Triangle { shape_key: 7, cell: split }],
            ..Default::default()
        };
        let no_jump = NoJumpWall { shape_keys: vec![99, 7] };
        let cells = sample().cells(Some(&wall), Some(&no_jump));
        assert_eq!(cells.walls[0][2], Vector3::new(0.5, 0.2, 0.02));
        assert_eq!(cells.other_collision_walls, cells.walls);
        assert_eq!(cells.none[0][2], Vector3::new(0.0, 1.0, 0.02));
        assert_eq!(cells.no_jump.len(), 1);
        assert_eq!(cells.no_jump[0][2], Vector3::new(0.0, 1.0, 0.035));
    }
}
