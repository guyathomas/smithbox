//! Collision and navigation resources. Each triangle has its own corners for flat normals, picking and
//! barycentrics. Volume cells share corners across the two triangles of a face.
#[cfg(test)]
mod parity_tests;
mod volume;
pub use volume::volume_mesh;

use parking_lot::Mutex;
use sb_contract::ProjectType;
use sb_havok::{HavokDocument, HavokProfile};
use sb_hkgeom::{
    collision::{graph_segments, nav_mesh_triangles, submeshes},
    nav::{DirectedGraph, NavMesh},
};
use sb_io::{Error, Matrix4x4, Reader, SoulsFile, Vector3};
use sb_nav::{nvm::triangle_flags, Nvm};
use sb_settings::ViewportSettings;
use sb_viewport::{BoundingBox, Ray};
use std::sync::Arc;

use crate::basic_shaders::corner_vertices;
use crate::gpu_core::{OutOfMemory, ShaderKey};
use crate::mesh_proxies::{line_part, HasMeshes, MeshPart, Outline, PartKind, ALPHA_BLEND};
use crate::resources::{AccessLevel, Kind, LoadContext, Loaders, Resource};
use crate::scene_core::SceneResources;

#[derive(Debug, thiserror::Error)]
pub enum MeshError {
    #[error(transparent)]
    Data(#[from] Error),
    #[error(transparent)]
    Memory(#[from] OutOfMemory),
}

pub type Color = [u8; 4];

fn rgb(value: sb_settings::settings::Vector3) -> Color {
    [value.x as u8, value.y as u8, value.z as u8, 255]
}

/// The baked colour, which is overridden per instance for hit filters.
pub fn collision_color(settings: &ViewportSettings, file: &str, container: &str, connect: bool) -> Color {
    if connect {
        return rgb(settings.Viewport_Connect_Collision_Color);
    }
    if !container.to_ascii_lowercase().contains(".geomhkxbnd") {
        match file.as_bytes().first().map(u8::to_ascii_lowercase) {
            Some(b'h') => return rgb(settings.Viewport_High_Collision_Color),
            Some(b'f') => return rgb(settings.Viewport_FallProtection_Collision_Color),
            _ => {}
        }
    }
    rgb(settings.Viewport_Collision_Color)
}

/// One instance's hit filter colour, per game. A walkable surface retains the configured collision colour.
pub fn hit_filter(settings: &ViewportSettings, game: ProjectType, id: i32) -> Option<[f32; 4]> {
    if !settings.Viewport_Collision_Color_By_Hit_Filter {
        return None;
    }
    if let Some(c) = settings.Viewport_Collision_Hit_Filter_Colors.get(&format!("{game:?}_{id}")) {
        return Some([c.x, c.y, c.z, c.w]);
    }
    if id == if matches!(game, ProjectType::DS2 | ProjectType::DS2S) { 100 } else { 8 } {
        let c = settings.Viewport_Collision_Color;
        return Some([c.x / 255.0, c.y / 255.0, c.z / 255.0, 1.0]);
    }
    let hue = (id as f32 * 137.508) % 360.0 / 360.0 * 6.0;
    let f = hue - hue.floor();
    let (p, q, t) = (1.0 - 0.65, 1.0 - f * 0.65, 1.0 - (1.0 - f) * 0.65);
    let [r, g, b] = match hue as i32 % 6 {
        0 => [1.0, t, p],
        1 => [q, 1.0, p],
        2 => [p, 1.0, t],
        3 => [p, q, 1.0],
        4 => [t, p, 1.0],
        _ => [1.0, p, q],
    };
    Some([r, g, b, 1.0])
}

/// A change across this boundary requires rebuilding the collision and navigation pipelines.
pub fn transparent(settings: &ViewportSettings, game: ProjectType) -> bool {
    let prefix = format!("{game:?}_");
    settings.Viewport_Collision_Opacity < 1.0
        || (settings.Viewport_Collision_Color_By_Hit_Filter
            && settings
                .Viewport_Collision_Hit_Filter_Colors
                .iter()
                .any(|(key, value)| value.w < 1.0 && key.starts_with(&prefix)))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    pub position: Vector3,
    pub normal: [i8; 3],
    pub color: Color,
    pub barycentric: [u8; 2],
    /// 1 for a volume face, with 2 for its outer grid.
    pub flags: u8,
}

impl Corner {
    pub fn bytes(&self) -> [u8; 24] {
        let mut result = [0; 24];
        let p = self.position;
        result[0..4].copy_from_slice(&p.x.to_le_bytes());
        result[4..8].copy_from_slice(&p.y.to_le_bytes());
        result[8..12].copy_from_slice(&p.z.to_le_bytes());
        result[12..15].copy_from_slice(&self.normal.map(|i| i as u8));
        result[16..20].copy_from_slice(&self.color);
        result[20..22].copy_from_slice(&self.barycentric);
        result[22] = self.flags;
        result
    }
}

/// An unuploaded collision submesh, navmesh or volume.
#[derive(Debug, Default)]
pub struct Surface {
    pub vertices: Vec<Corner>,
    pub indices: Vec<u32>,
}

impl Surface {
    pub fn triangles(triangles: &[Vector3], color: Color) -> Self {
        let mut surface = Self::default();
        surface.vertices.reserve(triangles.len());
        surface.indices.reserve(triangles.len());
        for triangle in triangles.as_chunks::<3>().0 {
            surface.add(*triangle, color)
        }
        surface
    }

    fn add(&mut self, [a, b, c]: [Vector3; 3], color: Color) {
        let n = (c - a).cross(b - a).normalize();
        let normal = [n.x, n.y, n.z].map(|v| (v * 127.0) as i8);
        for (position, barycentric) in [(a, [0, 0]), (b, [1, 0]), (c, [0, 1])] {
            self.indices.push(self.vertices.len() as u32);
            self.vertices.push(Corner { position, normal, color, barycentric, flags: 0 });
        }
    }

    /// NVM gate triangles have their own colour.
    pub fn nvm(mesh: &Nvm, settings: &ViewportSettings) -> sb_io::Result<Self> {
        let mut surface = Self::default();
        let point = |i: i32| {
            mesh.vertices
                .get(i as usize)
                .copied()
                .ok_or_else(|| Error::invalid_data("An NVM triangle has an invalid vertex index."))
        };
        for triangle in &mesh.triangles {
            let color = if triangle.flags & triangle_flags::GATE != 0 {
                settings.Viewport_Navmesh_Gate_Color
            } else {
                settings.Viewport_Navmesh_Color
            };
            surface.add(
                [point(triangle.vertex_index1)?, point(triangle.vertex_index2)?, point(triangle.vertex_index3)?],
                rgb(color),
            );
        }
        Ok(surface)
    }

    fn packed(&self) -> (Vec<u8>, Vec<u8>, BoundingBox) {
        let vertices = self.vertices.iter().flat_map(Corner::bytes).collect();
        let indices = self.indices.iter().copied().flat_map(u32::to_le_bytes).collect();
        let bounds = BoundingBox::from_points(self.vertices.iter().map(|v| v.position)).unwrap_or_default();
        (vertices, indices, bounds)
    }

    pub fn upload(
        &self,
        scene: &SceneResources,
        number: usize,
        collision: bool,
        translucent: bool,
    ) -> Result<Arc<MeshPart>, OutOfMemory> {
        let layout = corner_vertices();
        let (vertices, indices, bounds) = self.packed();
        let geometry = Arc::new(scene.geometry.add(vertices, layout.stride, indices)?);
        let shader = ShaderKey::new(if collision { "Collision" } else { "NavSolid" });
        let mut part = MeshPart::new(shader, geometry, layout, wgpu::IndexFormat::Uint32, bounds);
        part.number = number;
        part.kind = if collision { PartKind::Collision } else { PartKind::Other };
        part.outline = Outline::Replaces;
        part.blend = translucent.then_some(ALPHA_BLEND);
        part.is_transparent = translucent;
        part.depth_write = !translucent;
        Ok(Arc::new(part))
    }
}

pub struct CollisionResource {
    pub document: Option<Arc<HavokDocument>>,
    pub parts: Vec<Arc<MeshPart>>,
}

pub struct NavmeshResource {
    pub file: Option<Nvm>,
    pub parts: Vec<Arc<MeshPart>>,
    triangles: Vec<[Vector3; 3]>,
}

impl NavmeshResource {
    /// Nearest hit in the space of the ray, even when the map instance is scaled.
    pub fn ray_cast(&self, ray: Ray, world: Matrix4x4) -> Option<f32> {
        let local = ray.transform(&world.invert()?);
        self.triangles.iter().filter_map(|t| local.hit_triangle(*t)).min_by(f32::total_cmp)
    }
}

pub struct HavokNavmeshResource {
    pub document: Option<Arc<HavokDocument>>,
    pub parts: Vec<Arc<MeshPart>>,
    /// Cost graph edges are drawn separately so that a mesh can be shown without them.
    pub graph: Option<Arc<MeshPart>>,
}

macro_rules! drawable {
    ($name:ty, $kind:expr) => {
        impl Resource for $name {
            const KIND: Kind = $kind;
        }
        impl HasMeshes for $name {
            fn parts(&self) -> &[Arc<MeshPart>] {
                &self.parts
            }
        }
    };
}
drawable!(CollisionResource, Kind::Collision);
drawable!(NavmeshResource, Kind::Navmesh);
drawable!(HavokNavmeshResource, Kind::HavokNavmesh);

fn document(bytes: &[u8], context: &LoadContext, game: ProjectType) -> sb_io::Result<Arc<HavokDocument>> {
    let profile = HavokProfile::from_game(&format!("{game:?}"))
        .ok_or_else(|| Error::invalid_data("No Havok profile for this game."))?;
    let known = context.compendium.as_ref().map(|types| {
        types.parsed(|bytes| sb_havok::file::read_compendium(bytes, profile).map(Arc::new).map_err(|e| e.to_string()))
    });
    let known =
        known.as_deref().map(|result| result.as_ref().map_err(|text| Error::invalid_data(text.clone()))).transpose()?;
    HavokDocument::read(bytes, profile, known).map(Arc::new)
}

fn collision_surfaces(document: &HavokDocument, color: Color) -> impl Iterator<Item = Surface> {
    let meshes = submeshes(&document.objects);
    for (shape, error) in &meshes.errors {
        tracing::warn!("Couldn't draw collision {shape:?}: {error}");
    }
    meshes.meshes.into_iter().map(move |positions| Surface::triangles(&positions, color))
}

impl CollisionResource {
    pub fn from_document(
        scene: &SceneResources,
        document: Arc<HavokDocument>,
        access: AccessLevel,
        color: Color,
        translucent: bool,
    ) -> Result<Self, MeshError> {
        let mut parts = Vec::new();
        for (number, surface) in collision_surfaces(&document, color).enumerate() {
            if !surface.indices.is_empty() {
                parts.push(surface.upload(scene, number, true, translucent)?)
            }
        }
        Ok(Self { document: (access == AccessLevel::Full).then_some(document), parts })
    }
}

const COST_GRAPH_COLOR: Color = [235, 200, 255, 255];

fn navmesh_surfaces(
    document: &HavokDocument,
    game: ProjectType,
    settings: &ViewportSettings,
) -> sb_io::Result<Vec<Surface>> {
    let objects = &document.objects;
    let mut parts = Vec::new();
    if let Some((id, _)) = objects.objects_of("hkaiNavMesh").next() {
        let triangles = nav_mesh_triangles(&NavMesh::read(objects, id)?)?;
        let color = match game {
            ProjectType::DS3 | ProjectType::BB => rgb(settings.Viewport_Navmesh_Color),
            _ => [157, 53, 255, 255],
        };
        if !triangles.is_empty() {
            parts.push(Surface::triangles(&triangles, color));
        }
    }
    if let Some((_, volume)) = objects.objects_of("hkaiNavVolume").next() {
        let surface = volume_mesh(volume)?;
        if !surface.indices.is_empty() {
            parts.push(surface);
        }
    }
    Ok(parts)
}

fn cost_graph(document: &HavokDocument) -> sb_io::Result<(Vec<Vector3>, Vec<u32>)> {
    let objects = &document.objects;
    let Some((id, _)) = objects.objects_of("hkaiDirectedGraphExplicitCost").next() else {
        return Ok((Vec::new(), Vec::new()));
    };
    let points = graph_segments(&DirectedGraph::read(objects, id)?)?;
    let indices = (0..points.len() as u32).collect();
    Ok((points, indices))
}

impl HavokNavmeshResource {
    /// Also used after an edit. Old parts remain alive until the scene takes the new ones.
    pub fn from_document(
        scene: &SceneResources,
        document: Arc<HavokDocument>,
        access: AccessLevel,
        game: ProjectType,
        settings: &ViewportSettings,
    ) -> Result<Self, MeshError> {
        let mut parts = Vec::new();
        let translucent = transparent(settings, game);
        for surface in navmesh_surfaces(&document, game, settings)? {
            parts.push(surface.upload(scene, parts.len(), false, translucent)?);
        }
        let (points, indices) = cost_graph(&document)?;
        let graph = (!points.is_empty()).then(|| line_part(scene, &points, &indices, COST_GRAPH_COLOR)).transpose()?;
        Ok(Self { document: (access == AccessLevel::Full).then_some(document), parts, graph })
    }
}

/// Include all three kind-specific readers in a project's resource pools.
pub fn with_collision(
    loaders: Loaders,
    scene: &Arc<SceneResources>,
    settings: &Arc<Mutex<ViewportSettings>>,
) -> Loaders {
    let (card, config) = (scene.clone(), settings.clone());
    let loaders = loaders.with(move |bytes, context| {
        let game = context.pool.project().profile.project_type;
        let data = document(bytes, context, game)?;
        let (color, translucent) = {
            let settings = config.lock();
            let color = collision_color(
                &settings,
                context.source.file_name(),
                &context.source.container.path(),
                context.connect_collision,
            );
            (color, transparent(&settings, game))
        };
        CollisionResource::from_document(&card, data, context.access, color, translucent)
    });
    let (card, config) = (scene.clone(), settings.clone());
    let loaders = loaders.with(move |bytes, context| -> Result<NavmeshResource, MeshError> {
        let game = context.pool.project().profile.project_type;
        let data = Nvm::read_from(&mut Reader::new(false, bytes))?;
        let settings = config.lock().clone();
        let surface = Surface::nvm(&data, &settings)?;
        let mut parts = Vec::new();
        if !surface.indices.is_empty() {
            parts.push(surface.upload(&card, 0, false, transparent(&settings, game))?)
        }
        let triangles = surface.vertices.as_chunks::<3>().0.iter().map(|v| v.map(|c| c.position)).collect();
        Ok(NavmeshResource { file: (context.access == AccessLevel::Full).then_some(data), parts, triangles })
    });
    let (card, config) = (scene.clone(), settings.clone());
    loaders.with(move |bytes, context| {
        let game = context.pool.project().profile.project_type;
        let data = document(bytes, context, game)?;
        let settings = config.lock().clone();
        HavokNavmeshResource::from_document(&card, data, context.access, game, &settings)
    })
}
