//! The vertices of collision and navmeshes

use std::sync::Arc;

use sb_hkgeom::nav_volume::NavVolume;
use sb_io::Vector3;
use sb_viewport::BoundingBox;
use wgpu::{IndexFormat, PrimitiveTopology};

use crate::basic_shaders::{corner_vertices, line_vertices};
use crate::gpu_core::{OutOfMemory, ShaderKey};
use crate::mesh_proxies::{MeshPart, Outline, PartKind};
use crate::scene_core::SceneResources;

const COST_GRAPH_COLOR: [u8; 3] = [235, 200, 255];

// What `NavSolid` finds in the third byte of a corner
const OF_VOLUME: u8 = 1;
const ON_EDGE: u8 = 2;

// Coloured by what is behind a side of a volume. Floors are under what can be flown through, and ceilings over it.
const FLOOR: [u8; 3] = [80, 220, 255];
const CEILING: [u8; 3] = [40, 90, 200];
const WALL: [u8; 3] = [50, 160, 230];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Collision,
    Navmesh,
    Lines,
}

pub(super) struct Mesh {
    look: Look,
    pub vertices: Vec<u8>,
    pub indices: Vec<u32>,
    pub bounds: BoundingBox,
}

impl Mesh {
    fn new(look: Look, points: &[Vector3]) -> Self {
        let bounds = BoundingBox::from_points(points.iter().copied()).unwrap_or_default();
        Self { look, vertices: Vec::new(), indices: (0..points.len() as u32).collect(), bounds }
    }

    pub fn of_collision(points: &[Vector3], color: Vector3) -> Self {
        Self::of_triangles(Look::Collision, points, |_| color)
    }

    /// `color` gets the number of a triangle
    pub fn of_navmesh(points: &[Vector3], color: impl Fn(usize) -> Vector3) -> Self {
        Self::of_triangles(Look::Navmesh, points, color)
    }

    fn of_triangles(look: Look, points: &[Vector3], color: impl Fn(usize) -> Vector3) -> Self {
        let mut mesh = Self::new(look, points);
        mesh.vertices.reserve(points.len() * 24);
        for (number, [a, b, c]) in points.as_chunks::<3>().0.iter().enumerate() {
            let normal = (*c - *a).cross(*b - *a).normalize();
            let normal = [normal.x, normal.y, normal.z].map(|v| (v * 127.0) as i8);
            let color = color(number);
            let color = [color.x, color.y, color.z].map(|v| v as u8);
            for (point, corner) in [(a, [0, 0, 0]), (b, [1, 0, 0]), (c, [0, 1, 0])] {
                mesh.push(*point, normal, color, corner);
            }
        }
        mesh
    }

    fn push(&mut self, point: Vector3, normal: [i8; 3], [r, g, b]: [u8; 3], [x, y, flags]: [u8; 3]) {
        self.push_point(point);
        let [nx, ny, nz] = normal.map(|v| v as u8);
        self.vertices.extend([nx, ny, nz, 0, r, g, b, 255, x, y, flags, 0]);
    }

    fn push_point(&mut self, point: Vector3) {
        [point.x, point.y, point.z].iter().for_each(|v| self.vertices.extend(v.to_le_bytes()));
    }

    /// The sides that something could be flown against, and the edge of the volume, which closes it when it is cut open
    pub fn of_volume(volume: &NavVolume) -> sb_io::Result<Self> {
        let mut mesh = Self::new(Look::Navmesh, &[]);
        for (number, side) in volume.open_sides()?.into_iter().enumerate() {
            // Out of the volume
            let mut normal = [0; 3];
            normal[side.axis] = if side.is_max { 127 } else { -127 };
            let color = match (side.axis, side.is_max) {
                (1, true) => CEILING,
                (1, false) => FLOOR,
                _ => WALL,
            };
            let flags = if volume.is_on_edge(side) { OF_VOLUME | ON_EDGE } else { OF_VOLUME };
            // The first and third are the same corner to the shader, so it draws only the sides of the square as edges
            for (point, [x, y]) in volume.corners(side).into_iter().zip([[0, 0], [1, 0], [0, 0], [0, 1]]) {
                mesh.push(point, normal, color, [x, y, flags]);
            }
            mesh.indices.extend([0, 1, 3, 1, 2, 3].map(|corner| number as u32 * 4 + corner));
        }
        if !mesh.indices.is_empty() {
            mesh.bounds = BoundingBox::new(volume.aabb.min.xyz(), volume.aabb.max.xyz());
        }
        Ok(mesh)
    }

    /// From each point to the next, two by two
    pub fn of_lines(points: &[Vector3]) -> Self {
        let mut mesh = Self::new(Look::Lines, points);
        let [r, g, b] = COST_GRAPH_COLOR;
        for point in points {
            mesh.push_point(*point);
            mesh.vertices.extend([r, g, b, 255]);
        }
        mesh
    }

    pub fn upload(&self, scene: &SceneResources) -> Result<MeshPart, OutOfMemory> {
        let layout = if self.look == Look::Lines { line_vertices() } else { corner_vertices() };
        let indices = self.indices.iter().flat_map(|index| index.to_le_bytes()).collect();
        let geometry = Arc::new(scene.geometry.add(self.vertices.clone(), layout.stride, indices)?);
        let shader = match self.look {
            Look::Collision => "Collision",
            Look::Navmesh => "NavSolid",
            Look::Lines => "NavWire",
        };
        let mut part = MeshPart::new(ShaderKey::new(shader), geometry, layout, IndexFormat::Uint32, self.bounds);
        part.outline = Outline::Replaces;
        part.is_collision_like = self.look != Look::Lines;
        match self.look {
            Look::Collision => part.kind = PartKind::Collision,
            Look::Navmesh => {}
            Look::Lines => {
                part.topology = PrimitiveTopology::LineList;
                part.has_selected_look = false;
            }
        }
        Ok(part)
    }
}
