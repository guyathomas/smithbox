//! Optional per-part grass. The expensive work depends on the MSB slots, regulation
//! version, model and density. Moving, selecting or filtering an item reuses the scatter.
mod patch;
mod scatter;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::dressing::{Layer, Layers};
use sb_containers::{binder::Bnd4Reader, read_file_with, ReadOptions};
use sb_contract::{DocId, Project, Result, TaskContext};
use sb_io::Matrix4x4;
use sb_mapfiles::grass::Grass;
use sb_project::locators::models;
use sb_project::project_model::{containers_game, read_options, FileEntry, FileKind, ProjectModel};
use sb_render::flver_model::ModelResource;
use sb_render::mesh_proxies::{MeshLook, MeshProxy, MeshSource};
use sb_render::scene_core::SelectableId;
use sb_settings::{RenderFilter, Settings};

use super::{assets::Requests, snapshot::Snapshot, Scene};
pub(super) use patch::Patch;

#[derive(PartialEq)]
struct Key {
    patch: Patch,
    density: f32,
    version: Option<(DocId, u64)>,
}

#[derive(Default)]
pub(super) struct Cache {
    types: patch::Types,
    files: HashMap<String, Option<Arc<Grass>>>,
    names: Option<HashMap<String, FileEntry>>,
    layers: HashMap<u32, (Key, Arc<Layer>)>,
}

fn read(file: &FileEntry, project: &ProjectModel, options: &ReadOptions) -> Result<Option<Arc<Grass>>> {
    let binder = Bnd4Reader::new(project.files.fs().read(&file.path)?.to_vec(), options)?;
    let Some(file) = binder
        .files
        .iter()
        .find(|f| f.name.as_deref().is_some_and(|name| name.to_ascii_lowercase().ends_with(".grass")))
    else {
        return Ok(None);
    };
    Ok(Some(Arc::new(read_file_with::<Grass>(&binder.read_file(file)?, options)?.0)))
}

impl Cache {
    pub fn snapshot(&mut self, project: &Project, snapshot: &mut Snapshot) {
        if snapshot.maps.iter().any(|map| !map.patches.is_empty()) {
            self.types.refresh(project, &mut snapshot.docs);
        }
    }

    fn mesh(&mut self, file: &str, project: &ProjectModel, settings: &Settings) -> Option<Arc<Grass>> {
        let index = self.names.get_or_insert_with(|| {
            let mut names = HashMap::new();
            for kind in [FileKind::MapPieces, FileKind::Assets] {
                for file in project.locator.list(kind) {
                    names.entry(file.name.to_ascii_lowercase()).or_insert_with(|| file.clone());
                }
            }
            names
        });
        self.files
            .entry(file.to_owned())
            .or_insert_with(|| {
                let file = index.get(file)?;
                let options = read_options(containers_game(project.descriptor.project_type).ok()?, settings);
                match read(file, project, &options) {
                    Ok(patch) => patch,
                    Err(e) => {
                        tracing::warn!("Couldn't read GRASS in {}: {e}", file.name);
                        None
                    }
                }
            })
            .clone()
    }

    pub fn prepare(
        &mut self,
        cx: &TaskContext,
        scene: &Scene,
        snapshot: &Snapshot,
        settings: &Settings,
        reload: bool,
    ) -> Result<Layers> {
        let mut layers = Layers::default();
        let density = settings.map_editor.MapEditor_Grass_Density;
        if reload {
            self.names = None;
            self.files.clear();
            self.layers.clear();
        }
        if !settings.map_editor.MapEditor_BasicFilter_Grass || density <= 0.0 || self.types.rows.is_empty() {
            self.layers.clear();
            self.files.clear();
            return Ok(layers);
        }
        let pool = scene.assets.resources.default_pool();
        let project = pool.project();
        let mut requests = Requests::default();
        let mut current = HashSet::new();
        let mut needed = false;
        let mut pending = Vec::new();
        for (&id, patch) in snapshot.maps.iter().flat_map(|map| &map.patches) {
            cx.check()?;
            current.insert(&patch.file);
            let key = Key { patch: patch.clone(), density, version: self.types.version };
            if let Some((_, existing)) = self.layers.get(&id).filter(|(k, _)| *k == key) {
                layers.insert(id, existing.clone());
                continue;
            }
            let Some(mesh) = self.mesh(&patch.file, project, settings) else { continue };
            let mut proxies = vec![];
            for (slot, row) in patch.types.iter().enumerate() {
                let Some(kind) = self.types.rows.get(row) else { continue };
                let instances = match kind.scatter(&mesh, slot, density, patch.seed, || cx.check()) {
                    Ok(transforms) => transforms,
                    Err(e) => {
                        cx.check()?;
                        tracing::warn!("Couldn't place grass {} in {}: {e}", row, patch.file);
                        continue;
                    }
                };
                if instances.is_empty() {
                    continue;
                }
                let descriptor = models::object(project, &kind.model_name);
                let handle = pool.find::<ModelResource>(&descriptor.name());
                let look = MeshLook {
                    instances: Some(instances.into()),
                    visible: false,
                    filter: RenderFilter::Grass,
                    selects: Some(SelectableId(id.into())),
                    ..Default::default()
                };
                proxies.push((
                    Matrix4x4::IDENTITY,
                    MeshProxy::new(&scene.stage.scene, [MeshSource::resource(&handle)], look),
                ));
                requests.dressing(descriptor, &kind.model_name, settings);
                needed = true;
            }
            let layer = Arc::new(Layer { proxies });
            pending.push((id, (key, layer.clone())));
            layers.insert(id, layer);
        }
        if needed {
            requests.load(cx, scene, settings, reload)?;
        }
        cx.check()?;
        self.layers.extend(pending);
        self.files.retain(|file, _| current.contains(file));
        self.layers.retain(|id, _| layers.contains_key(id));
        Ok(layers)
    }
}
