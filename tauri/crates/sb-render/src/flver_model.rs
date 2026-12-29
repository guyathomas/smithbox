//! Models as the pools hold them: what `flver_geometry` and `flver_materials` make of a FLVER, on the graphics card.
//!
//! ```ignore
//! let models = Arc::new(ModelLoader::new(scene, settings, move |name| bank.definition(name).map(Arc::new)));
//! let loaders = Loaders::default().with(move |data, context| models.load(data, context));
//! ```

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use sb_assets::flver::flver0::{self, Flver0};
use sb_assets::flver::flver2::{self, Flver2, GxList};
use sb_io::encoding::to_lower_invariant;
use sb_io::{Matrix4x4, Reader, SoulsFile};
use sb_project::locators::textures::DesReferences;
use sb_resources::material_definitions::{shader_name, MaterialDefinition};
use sb_settings::ViewportSettings;
use sb_viewport::BoundingBox;
use wgpu::IndexFormat;

use crate::flver_geometry::{
    fading_materials, from_flver0, from_flver2, uv_scale, FaceRange, GeometryOptions, MeshGeometry, ModelFile,
    ModelGeometry, VertexFormat, FLVER0_UV_SCALE,
};
use crate::flver_materials::{
    is_character_model, FlverMaterial, LoadedMaterial, MaterialOptions, MaterialSource, SourceTexture,
};
use crate::gpu_core::{BufferSlot, GeometrySlot, OutOfMemory};
use crate::mesh_proxies::Parts;
use crate::resources::{
    AccessLevel, Container, Handle, Kind, Load, LoadContext, LoadOptions, Names, Pool, Resource, Resources,
};
use crate::scene_core::SceneResources;
use crate::scene_pipeline::RenderProfile;

/// The size of a node's matrix in [`SceneResources::bones`]
pub const NODE_SIZE: u64 = 64;

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error(transparent)]
    File(#[from] sb_io::Error),
    #[error(transparent)]
    Memory(#[from] OutOfMemory),
}

/// The file of a model that was loaded with [`AccessLevel::Full`]
#[derive(Debug)]
pub enum ModelData {
    Flver0(Flver0),
    Flver2(Flver2),
}

/// A model, ready to be drawn
pub struct ModelResource {
    pub data: Option<ModelData>,
    pub materials: Vec<Arc<LoadedMaterial>>,
    pub meshes: Vec<ModelMesh>,
    pub bounds: BoundingBox,
    /// A matrix for each node, for the meshes with [`has_node_in_normal`](ModelMesh::has_node_in_normal). Only there if a mesh
    /// is one.
    pub nodes: Option<Arc<BufferSlot>>,
    /// Of full detail, and their area
    pub triangle_count: u32,
    pub surface_area: f32,
    /// A material or texture is named as those of models that are for far away, such as `m30_00_low_hall_03_a`
    pub has_low_detail_name: bool,
    pub(crate) parts: Parts,
}

impl Resource for ModelResource {
    const KIND: Kind = Kind::Model;
}

/// See [`MeshGeometry`]
pub struct ModelMesh {
    /// Its place in [`ModelResource::materials`]
    pub material: usize,
    pub geometry: Arc<GeometrySlot>,
    pub format: VertexFormat,
    pub index_format: IndexFormat,
    pub vertex_count: usize,
    pub face_sets: Vec<FaceRange>,
    pub bounds: BoundingBox,
    pub local_transform: Matrix4x4,
    pub has_node_in_normal: bool,
    pub is_static: bool,
}

type Definitions = dyn Fn(&str) -> Option<Arc<MaterialDefinition>> + Send + Sync;

/// Loads the models of one project
pub struct ModelLoader {
    scene: Arc<SceneResources>,
    definitions: Box<Definitions>,
    settings: Mutex<ViewportSettings>,
    des_references: OnceLock<DesReferences>,
}

impl ModelLoader {
    /// `definition` finds what the MTD or MATBIN with a short name means, such as `C[DetailBlend]_Rich`
    pub fn new(
        scene: Arc<SceneResources>,
        settings: ViewportSettings,
        definition: impl Fn(&str) -> Option<Arc<MaterialDefinition>> + Send + Sync + 'static,
    ) -> Self {
        Self {
            scene,
            definitions: Box::new(definition),
            settings: Mutex::new(settings),
            des_references: OnceLock::new(),
        }
    }

    /// For the models that are loaded from now on
    pub fn set_settings(&self, settings: ViewportSettings) {
        *self.settings.lock() = settings;
    }

    /// Makes a model of a FLVER without compression. This is a loader for [`Loaders::with`](crate::resources::Loaders::with).
    pub fn load(&self, data: &[u8], context: &LoadContext) -> Result<ModelResource, ModelError> {
        context.pool.loaded_model(&context.source.entry, data.len());
        let game = context.pool.project().profile.project_type;
        let profile = RenderProfile::of(game);
        let (options, geometry_options) = {
            let settings = self.settings.lock();
            let geometry = GeometryOptions {
                has_speed_tree_vertices: profile.has_speed_tree_vertices,
                all_face_sets: settings.Viewport_Enable_LOD_Facesets,
            };
            (MaterialOptions::new(game, &settings), geometry)
        };
        let path = context.source.container.path();
        let options = MaterialOptions {
            has_textures: options.has_textures && !context.pool.is_models_only(),
            is_character: is_character_model(&context.source.name, [path.as_str()]),
            ..options
        };

        if profile.is_flver0 {
            let model = Flver0::read_from(&mut Reader::new(true, data))?;
            let sources: Vec<_> = model.materials.iter().map(source_of_flver0).collect();
            if profile.has_des_materials && options.has_textures {
                self.load_referenced_textures(&sources, &path, context);
            }
            let options = MaterialOptions { uv_scale: FLVER0_UV_SCALE, ..options };
            let materials = self.materials(&sources, options, &[]);
            let geometry = from_flver0(&model, &needs_of(&materials))?;
            let users = model.meshes.iter().map(|mesh| usize::from(mesh.material_index)).collect();
            let resource = self.upload(context, materials, geometry, users)?;
            return Ok(resource.with(context, || ModelData::Flver0(model)));
        }
        if profile.has_optimized_flver_load && context.access == AccessLevel::Drawing {
            let file = ModelFile::open(data)?;
            let tables = &file.tables;
            let sources = sources_of_flver2(&tables.materials, &tables.gx_lists);
            let options = MaterialOptions { uv_scale: uv_scale(tables.header.version), ..options };
            let materials = self.materials(&sources, options, &file.fading_materials()?);
            let geometry = file.geometry(&needs_of(&materials), geometry_options)?;
            let users = tables.meshes.iter().map(|(mesh, _)| mesh.material_index as usize).collect();
            return self.upload(context, materials, geometry, users);
        }
        let model = Flver2::read_from(&mut Reader::new(false, data))?;
        let resource = self.flver2(&model, context, options, geometry_options)?;
        Ok(resource.with(context, || ModelData::Flver2(model)))
    }

    /// The geometry currently being edited. It can be shown even while its FLVER is incomplete and can't be saved.
    pub fn edited(&self, model: &Flver2, context: &LoadContext) -> Result<ModelResource, ModelError> {
        let game = context.pool.project().profile.project_type;
        let settings = self.settings.lock();
        let geometry_options = GeometryOptions {
            has_speed_tree_vertices: RenderProfile::of(game).has_speed_tree_vertices,
            all_face_sets: settings.Viewport_Enable_LOD_Facesets,
        };
        let options = MaterialOptions::new(game, &settings);
        let options = MaterialOptions {
            has_textures: options.has_textures && !context.pool.is_models_only(),
            is_character: is_character_model(&context.source.name, [context.source.container.path().as_str()]),
            ..options
        };
        drop(settings);
        self.flver2(model, context, options, geometry_options)
    }

    fn flver2(
        &self,
        model: &Flver2,
        context: &LoadContext,
        options: MaterialOptions,
        geometry_options: GeometryOptions,
    ) -> Result<ModelResource, ModelError> {
        let sources = sources_of_flver2(&model.materials, &model.gx_lists);
        let options = MaterialOptions { uv_scale: uv_scale(model.header.version), ..options };
        let materials = self.materials(&sources, options, &fading_materials(model));
        let geometry = from_flver2(model, &needs_of(&materials), geometry_options)?;
        let users = model.meshes.iter().map(|mesh| mesh.material_index as usize).collect();
        self.upload(context, materials, geometry, users)
    }

    fn materials(&self, sources: &[MaterialSource], options: MaterialOptions, fading: &[bool]) -> Vec<FlverMaterial> {
        let make = |(i, source): (usize, &MaterialSource)| {
            let options = MaterialOptions { fades: fading.get(i).copied().unwrap_or_default(), ..options };
            FlverMaterial::new(source, (self.definitions)(shader_name(source.mtd)), &options)
        };
        sources.iter().enumerate().map(make).collect()
    }

    /// `users` has the material of each mesh, which `geometry` has found to exist
    fn upload(
        &self,
        context: &LoadContext,
        materials: Vec<FlverMaterial>,
        geometry: ModelGeometry,
        users: Vec<usize>,
    ) -> Result<ModelResource, ModelError> {
        if geometry.bad_triangles > 0 {
            let source = &context.source;
            tracing::warn!("{} in {}: {} damaged triangles", source.entry, source.container, geometry.bad_triangles);
        }
        let nodes = if geometry.meshes.iter().any(|mesh| mesh.has_node_in_normal) && !geometry.nodes.is_empty() {
            let slot = self.scene.bones.allocate(geometry.nodes.len() as u64 * NODE_SIZE, NODE_SIZE)?;
            let numbers = geometry.nodes.iter().flat_map(Matrix4x4::rows).flat_map(|row| [row.x, row.y, row.z, row.w]);
            slot.write(&numbers.flat_map(f32::to_le_bytes).collect::<Vec<_>>());
            Some(Arc::new(slot))
        } else {
            None
        };
        let meshes = geometry.meshes.into_iter().zip(users).map(|(mesh, material)| self.upload_mesh(mesh, material));
        Ok(ModelResource {
            data: None,
            meshes: meshes.collect::<Result<_, _>>()?,
            has_low_detail_name: materials.iter().any(|material| material.has_low_detail_name),
            materials: materials
                .into_iter()
                .map(|material| LoadedMaterial::new(&self.scene, &context.pool, material).map(Arc::new))
                .collect::<Result<_, _>>()?,
            bounds: geometry.bounds,
            nodes,
            triangle_count: geometry.triangle_count,
            surface_area: geometry.surface_area,
            parts: Parts::default(),
        })
    }

    fn upload_mesh(&self, mesh: MeshGeometry, material: usize) -> Result<ModelMesh, OutOfMemory> {
        let vertex_count = mesh.vertex_count();
        Ok(ModelMesh {
            material,
            geometry: Arc::new(self.scene.geometry.add(mesh.vertices, mesh.format.size() as u64, mesh.indices)?),
            format: mesh.format,
            index_format: mesh.index_format,
            vertex_count,
            face_sets: mesh.face_sets,
            bounds: mesh.bounds,
            local_transform: mesh.local_transform,
            has_node_in_normal: mesh.has_node_in_normal,
            is_static: mesh.is_static,
        })
    }

    /// Models of Demon's Souls often use textures of another model, which nothing else would load. The paths of the
    /// textures mostly say which. Pools know what they have loaded, so it doesn't matter how often this asks for the same.
    fn load_referenced_textures(&self, sources: &[MaterialSource], own: &str, context: &LoadContext) {
        let references = self.des_references.get_or_init(|| DesReferences::new(context.pool.project().clone()));
        let own = comparable(own);
        let mut asked = HashSet::new();
        for texture in sources.iter().flat_map(|source| &source.textures) {
            for container in references.containers(texture.path).iter() {
                let path = container.to_string();
                if comparable(&path) == own || !asked.insert(path.clone()) {
                    continue;
                }
                let options = LoadOptions {
                    kinds: Kind::Texture.into(),
                    hidden: true,
                    job: Some(format!("DES textures: {path}")),
                    ..Default::default()
                };
                // It goes on by itself, and tells the materials
                let _: Load = context.pool.load_container(container, &options);
            }
        }
    }
}

impl ModelResource {
    fn with(self, context: &LoadContext, data: impl FnOnce() -> ModelData) -> Self {
        Self { data: (context.access == AccessLevel::Full).then(data), ..self }
    }

    /// Whether any of its materials is of an MTD or MATBIN with one of these short names, in lower case
    fn uses_any(&self, names: &HashSet<String>) -> bool {
        self.materials.iter().any(|material| names.contains(&to_lower_invariant(&material.material().name)))
    }
}

/// Loads the models again that use a material with one of these short names, after it was changed. Only those that are loaded,
/// and not those that `skip` says yes to. The number is how many.
pub fn reload_models_using<'a>(
    resources: &Resources,
    names: impl IntoIterator<Item = &'a str>,
    skip: impl Fn(&str) -> bool,
) -> (usize, Load) {
    let names: HashSet<_> = names.into_iter().filter(|name| !name.is_empty()).map(to_lower_invariant).collect();
    if names.is_empty() {
        return (0, Load::finished());
    }
    let (counts, loads): (Vec<_>, Vec<_>) = resources.pools().iter().map(|pool| reload_in(pool, &names, &skip)).unzip();
    (counts.iter().sum(), Load::all(loads))
}

fn reload_in(pool: &Pool, names: &HashSet<String>, skip: &impl Fn(&str) -> bool) -> (usize, Load) {
    let mut containers: Vec<(String, Container, AccessLevel, Vec<Handle<ModelResource>>)> = Vec::new();
    let mut count = 0;
    for handle in pool.handles::<ModelResource>() {
        let (Some(model), Some(source), Some(access)) = (handle.get(), handle.source(), handle.access()) else {
            continue;
        };
        if skip(handle.name()) || !model.uses_any(names) {
            continue;
        }
        count += 1;
        let place = containers.iter().position(|(path, ..)| *path == source.container.path());
        let place = place.unwrap_or_else(|| {
            containers.push((source.container.path(), source.container.clone(), access, Vec::new()));
            containers.len() - 1
        });
        let (_, _, highest, handles) = &mut containers[place];
        *highest = access.max(*highest);
        handles.push(handle);
    }
    let loads = containers.into_iter().map(|(path, container, access, handles)| {
        pool.release_priority(&handles);
        let options = LoadOptions {
            kinds: Kind::Model.into(),
            only: Some(handles.iter().map(|handle| handle.name()).collect::<Names>()),
            access,
            reload: true,
            hidden: true,
            job: Some(format!("Material Editor refresh: {path}")),
            ..Default::default()
        };
        pool.load_container(container, &options)
    });
    (count, Load::all(loads.collect::<Vec<_>>()))
}

fn needs_of(materials: &[FlverMaterial]) -> Vec<crate::flver_geometry::MeshNeeds> {
    materials.iter().map(|material| material.needs.clone()).collect()
}

fn source_of_flver0(material: &flver0::Material) -> MaterialSource<'_> {
    MaterialSource {
        name: Some(&material.name),
        mtd: &material.mtd,
        textures: material
            .textures
            .iter()
            .map(|texture| SourceTexture {
                r#type: texture.param_name.as_deref(),
                path: &texture.path,
                scale: [1.0; 2],
            })
            .collect(),
        blend_mask_intensity: None,
    }
}

/// What the materials of a FLVER say, for [`FlverMaterial::new`]
pub fn sources_of_flver2<'a>(materials: &'a [flver2::Material], gx_lists: &[GxList]) -> Vec<MaterialSource<'a>> {
    let source = |material: &'a flver2::Material| MaterialSource {
        name: Some(&material.name),
        mtd: &material.mtd,
        textures: material
            .textures
            .iter()
            .map(|texture| SourceTexture {
                r#type: Some(&texture.param_name),
                path: &texture.path,
                scale: [texture.tiling_scale.x, texture.tiling_scale.y],
            })
            .collect(),
        blend_mask_intensity: usize::try_from(material.gx_index)
            .ok()
            .and_then(|list| gx_lists.get(list)?.items.iter().find(|item| item.id == "GX01"))
            .and_then(|item| item.data.first_chunk())
            .map(|bytes| f32::from_le_bytes(*bytes))
            .filter(|intensity| intensity.is_finite()),
    };
    materials.iter().map(source).collect()
}

/// A path of a container, for comparing: they can be written in different ways
fn comparable(path: &str) -> String {
    let path = to_lower_invariant(&path.replace('\\', "/"));
    let path = path.trim_start_matches('/');
    path.strip_suffix(".dcx").unwrap_or(path).to_owned()
}
