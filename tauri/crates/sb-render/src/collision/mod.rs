//! Collision and navmeshes as the pools hold them, ready to be drawn, and the colours they have.
//!
//! ```ignore
//! let collision = Arc::new(CollisionLoader::new(scene, settings));
//! let loaders = collision.add_to(Loaders::default());
//! ```

mod colors;
mod mesh;
#[cfg(test)]
mod parity_tests;

use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::ProjectType;
use sb_havok::{file, HavokCompendium, HavokDocument, HavokProfile, ObjectGraph};
use sb_hkgeom::collision::{graph_segments, nav_mesh_triangles, submeshes};
use sb_hkgeom::nav::{DirectedGraph, NavMesh};
use sb_hkgeom::nav_volume::NavVolume;
use sb_io::{Reader, SoulsFile, Vector3};
use sb_nav::nvm::{triangle_flags, Nvm};
use sb_settings::ViewportSettings;
use sb_viewport::BoundingBox;

pub use colors::{default_hit_filter_color, hit_filter_color, is_player_hit_filter, is_see_through};
use mesh::Mesh;

use crate::gpu_core::OutOfMemory;
use crate::mesh_proxies::{HasMeshes, MeshPart};
use crate::resources::{AccessLevel, Handle, Kind, LoadContext, Loaders, Resource};
use crate::scene_core::SceneResources;

/// The colour of navmeshes in the games that don't use the one of the settings
const NAVMESH_COLOR: Vector3 = Vector3::new(157.0, 53.0, 255.0);
const NAVMESH: &str = "hkaiNavMesh";
const VOLUME: &str = "hkaiNavVolume";
const COST_GRAPH: &str = "hkaiDirectedGraphExplicitCost";

#[derive(Debug, thiserror::Error)]
pub enum CollisionError {
    #[error(transparent)]
    File(#[from] sb_io::Error),
    #[error(transparent)]
    Memory(#[from] OutOfMemory),
    #[error("{0} has no Havok files that can be read.")]
    Game(ProjectType),
}

type Result<T> = std::result::Result<T, CollisionError>;

/// The collision of a part of a map, or of an asset
pub struct CollisionResource {
    /// If it was loaded with [`AccessLevel::Full`]
    pub document: Option<HavokDocument>,
    pub bounds: BoundingBox,
    color: Vector3,
    parts: Vec<Arc<MeshPart>>,
}

/// A navmesh from BB on, with its cost graph, or a volume that AC6 can be flown through
pub struct HavokNavmeshResource {
    /// If it was loaded with [`AccessLevel::Full`]
    pub document: Option<HavokDocument>,
    pub bounds: BoundingBox,
    parts: Vec<Arc<MeshPart>>,
}

/// A navmesh of DeS and DS1
pub struct NavmeshResource {
    /// If it was loaded with [`AccessLevel::Full`]
    pub nvm: Option<Nvm>,
    pub bounds: BoundingBox,
    parts: Vec<Arc<MeshPart>>,
}

macro_rules! resources {
    ($($resource:ty: $kind:ident),*) => {
        $(
            impl Resource for $resource {
                const KIND: Kind = Kind::$kind;
            }

            impl HasMeshes for $resource {
                fn parts(&self) -> &[Arc<MeshPart>] {
                    &self.parts
                }
            }
        )*
    };
}

resources!(CollisionResource: Collision, HavokNavmeshResource: HavokNavmesh, NavmeshResource: Navmesh);

/// Loads the collision and navmeshes of one project
pub struct CollisionLoader {
    scene: Arc<SceneResources>,
    settings: Mutex<ViewportSettings>,
}

impl CollisionLoader {
    pub fn new(scene: Arc<SceneResources>, settings: ViewportSettings) -> Self {
        Self { scene, settings: Mutex::new(settings) }
    }

    /// For the colours of what is loaded from now on
    pub fn set_settings(&self, settings: ViewportSettings) {
        *self.settings.lock() = settings;
    }

    pub fn add_to(self: &Arc<Self>, loaders: Loaders) -> Loaders {
        let [collision, havok, nvm] = [(); 3].map(|()| self.clone());
        loaders
            .with(move |data, context| collision.load_collision(data, context))
            .with(move |data, context| havok.load_havok_navmesh(data, context))
            .with(move |data, context| nvm.load_navmesh(data, context))
    }

    fn load_collision(&self, data: &[u8], context: &LoadContext) -> Result<CollisionResource> {
        let color = {
            let source = &context.source;
            let container = source.container.path();
            let settings = self.settings.lock();
            vector(colors::collision_color(&settings, source.file_name(), &container, context.connect_collision))
        };
        let profile = profile_of(context)?;
        // Of all collision in the binder
        let compendium = context.compendium.as_ref().and_then(|compendium| {
            let parsed = compendium.parsed(|bytes| match file::read_compendium(bytes, profile) {
                Ok(compendium) => Some(Arc::new(compendium)),
                Err(error) => {
                    tracing::error!("Failed to read the compendium beside {}: {error}", context.source.name);
                    None::<Arc<HavokCompendium>>
                }
            });
            (*parsed).clone()
        });
        let document = HavokDocument::read(data, profile, compendium.as_ref())?;
        self.collision(document, color, context.access, &context.source.name)
    }

    fn collision(
        &self,
        document: HavokDocument,
        color: Vector3,
        access: AccessLevel,
        name: &str,
    ) -> Result<CollisionResource> {
        let meshes = collision_meshes(&document.objects, color, name);
        let parts = self.upload(&meshes)?;
        Ok(CollisionResource { document: kept(document, access), bounds: bounds_of(&meshes), color, parts })
    }

    /// Shows loaded collision as it is in an edited document. It keeps its colour.
    pub fn show_edited(&self, handle: &Handle<CollisionResource>, document: HavokDocument) -> Result<()> {
        if let Some((loaded, access)) = handle.get().zip(handle.access()) {
            handle.replace(self.collision(document, loaded.color, access, handle.name())?);
        }
        Ok(())
    }

    fn load_havok_navmesh(&self, data: &[u8], context: &LoadContext) -> Result<HavokNavmeshResource> {
        let document = HavokDocument::read(data, profile_of(context)?, None)?;
        self.havok_navmesh(document, context.pool.project().profile.project_type, context.access)
    }

    fn havok_navmesh(
        &self,
        document: HavokDocument,
        game: ProjectType,
        access: AccessLevel,
    ) -> Result<HavokNavmeshResource> {
        let color = navmesh_color(game, vector(self.settings.lock().Viewport_Navmesh_Color));
        let meshes = navmesh_meshes(&document.objects, color)?;
        let parts = self.upload(&meshes)?;
        Ok(HavokNavmeshResource { document: kept(document, access), bounds: bounds_of(&meshes), parts })
    }

    /// Shows a loaded navmesh as it is in an edited document
    pub fn show_edited_navmesh(
        &self,
        handle: &Handle<HavokNavmeshResource>,
        document: HavokDocument,
        game: ProjectType,
    ) -> Result<()> {
        if let Some(access) = handle.access() {
            handle.replace(self.havok_navmesh(document, game, access)?);
        }
        Ok(())
    }

    fn load_navmesh(&self, data: &[u8], context: &LoadContext) -> Result<NavmeshResource> {
        let nvm = Nvm::read_from(&mut Reader::new(false, data))?;
        let colors = {
            let settings = self.settings.lock();
            [settings.Viewport_Navmesh_Color, settings.Viewport_Navmesh_Gate_Color].map(vector)
        };
        let meshes = [nvm_mesh(&nvm, colors)?];
        let parts = self.upload(&meshes)?;
        let nvm = (context.access == AccessLevel::Full).then_some(nvm);
        Ok(NavmeshResource { nvm, bounds: bounds_of(&meshes), parts })
    }

    /// Meshes without triangles are left out
    fn upload(&self, meshes: &[Mesh]) -> Result<Vec<Arc<MeshPart>>> {
        let there = meshes.iter().filter(|mesh| !mesh.indices.is_empty());
        there.map(|mesh| Ok(Arc::new(mesh.upload(&self.scene)?))).collect()
    }
}

fn vector(color: sb_settings::Vector3) -> Vector3 {
    Vector3::new(color.x, color.y, color.z)
}

fn navmesh_color(game: ProjectType, chosen: Vector3) -> Vector3 {
    match game {
        ProjectType::DS3 | ProjectType::BB => chosen,
        _ => NAVMESH_COLOR,
    }
}

fn profile_of(context: &LoadContext) -> Result<&'static HavokProfile> {
    let game = context.pool.project().profile.project_type;
    HavokProfile::from_game(&game.to_string()).ok_or(CollisionError::Game(game))
}

fn kept(document: HavokDocument, access: AccessLevel) -> Option<HavokDocument> {
    (access == AccessLevel::Full).then_some(document)
}

fn bounds_of(meshes: &[Mesh]) -> BoundingBox {
    let boxes = meshes.iter().filter(|mesh| !mesh.indices.is_empty()).map(|mesh| mesh.bounds);
    boxes.reduce(BoundingBox::combine).unwrap_or_default()
}

/// One for each body. What can't be read is logged and left out.
fn collision_meshes(graph: &ObjectGraph, color: Vector3, name: &str) -> Vec<Mesh> {
    let read = submeshes(graph);
    for (shape, error) in read.errors {
        let shape = shape.and_then(|id| graph.get(id)).map(|record| record.ty().identity.to_string());
        tracing::error!("Failed to load collision of {name} ({}): {error}", shape.unwrap_or_default());
    }
    read.meshes.iter().map(|triangles| Mesh::of_collision(triangles, color)).collect()
}

/// The first navmesh, volume and cost graph of a file
fn navmesh_meshes(graph: &ObjectGraph, color: Vector3) -> Result<Vec<Mesh>> {
    let first = |identity| graph.objects_of(identity).next().map(|(id, _)| id);
    let mut meshes = Vec::new();
    if let Some(id) = first(NAVMESH) {
        meshes.push(Mesh::of_navmesh(&nav_mesh_triangles(&NavMesh::read(graph, id)?)?, |_| color));
    }
    if let Some(id) = first(VOLUME) {
        meshes.push(Mesh::of_volume(&NavVolume::read(graph, id)?)?);
    }
    if let Some(id) = first(COST_GRAPH) {
        meshes.push(Mesh::of_lines(&graph_segments(&DirectedGraph::read(graph, id)?)?));
    }
    Ok(meshes)
}

fn nvm_mesh(nvm: &Nvm, [color, gate]: [Vector3; 2]) -> Result<Mesh> {
    let past_end = || sb_io::Error::invalid_data("A triangle of the navmesh goes past its vertices.");
    let at = |index: i32| usize::try_from(index).ok().and_then(|i| nvm.vertices.get(i)).copied().ok_or_else(past_end);
    let mut points = Vec::with_capacity(nvm.triangles.len() * 3);
    for triangle in &nvm.triangles {
        for index in [triangle.vertex_index1, triangle.vertex_index2, triangle.vertex_index3] {
            points.push(at(index)?);
        }
    }
    let color_of =
        |triangle: usize| if nvm.triangles[triangle].flags & triangle_flags::GATE != 0 { gate } else { color };
    Ok(Mesh::of_navmesh(&points, color_of))
}
