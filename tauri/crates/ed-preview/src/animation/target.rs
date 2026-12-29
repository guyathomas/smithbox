use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use sb_assets::Flver2;
use sb_containers::ReadOptions;
use sb_contract::{AppError, Result, TaskContext};
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_render::mesh_proxies::MeshProxy;
use sb_resources::animation_data::{is_supported_game, AnimatedModel, AnimationPackage, ModelKind, ModelRig};
use sb_settings::Settings;

use super::{Binding, RiggedPart};
use crate::composition::AnimatedPart;

/// The source of a model and its animations. The model editor supplies a snapshot of the live FLVER
/// so that an inserted bone or an edited weight does not get a skin for an earlier version.
pub struct Source {
    pub name: String,
    pub kind: ModelKind,
    pub container: VfsPath,
    pub animation_source: Option<String>,
    pub edited: Option<Arc<Flver2>>,
}

#[derive(Clone, Hash, PartialEq, Eq)]
pub(super) struct SharedRig {
    name: String,
    kind: ModelKind,
    container: VfsPath,
    animation_source: Option<String>,
}

impl Source {
    pub fn new(name: impl Into<String>, kind: ModelKind, container: VfsPath) -> Self {
        Self { name: name.into(), kind, container, animation_source: None, edited: None }
    }

    pub fn kind_of(path: &VfsPath) -> Option<ModelKind> {
        let folder = path.as_str().trim_start_matches('/').split('/').next()?.to_ascii_lowercase();
        match folder.as_str() {
            "chr" => Some(ModelKind::Character),
            "obj" | "asset" | "mapobj" => Some(ModelKind::Asset),
            _ => None,
        }
    }
}

/// The host keeps the target alive for as long as the corresponding set of proxies exists.
pub struct Target {
    pub id: u32,
    pub source: Source,
    pub meshes: Vec<Binding>,
    parts: Vec<(Binding, AnimatedPart)>,
}

pub struct Loaded {
    pub package: Arc<AnimationPackage>,
    pub rig: Arc<ModelRig>,
    pub parts: Vec<RiggedPart>,
}

static TARGET: AtomicU32 = AtomicU32::new(1);

impl Target {
    /// A set with equipment contains instance-specific bindings, so only share plain model data.
    pub(super) fn shared_rig(&self) -> Option<SharedRig> {
        (self.source.edited.is_none() && self.parts.is_empty()).then(|| SharedRig {
            name: self.source.name.to_ascii_lowercase(),
            container: self.source.container.clone(),
            kind: self.source.kind,
            animation_source: self.source.animation_source.clone(),
        })
    }
    pub fn new(source: Source, meshes: Vec<Binding>) -> Self {
        Self { id: TARGET.fetch_add(1, Ordering::Relaxed), source, meshes, parts: vec![] }
    }

    /// For characters composed of multiple FLVERs, source numbers correspond to the part list.
    pub fn with_parts(mut self, proxy: &Arc<MeshProxy>, parts: Vec<AnimatedPart>) -> Self {
        self.parts.extend(parts.into_iter().map(|part| (Binding::new(proxy, part.source), part)));
        self
    }

    pub fn load(&self, cx: &TaskContext) -> Result<Option<Loaded>> {
        let model = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.clone()))?;
        let game = model.descriptor.project_type;
        if !is_supported_game(game) {
            return Ok(None);
        }
        let options = read_options(containers_game(game)?, &cx.shared().get::<Settings>());
        let who = AnimatedModel {
            kind: self.source.kind,
            name: &self.source.name,
            container: &self.source.container,
            animation_source: self.source.animation_source.as_deref(),
        };
        let Some(package) = AnimationPackage::load(model.files.fs(), game, &options, &who)? else { return Ok(None) };
        cx.check()?;
        let rig = match &self.source.edited {
            Some(flver) => ModelRig::from_flver2(flver)?,
            None => read(&model, &options, &self.source.container, &self.source.name)?
                .ok_or_else(|| AppError::not_found("Model has no readable rig"))?,
        };
        let parts = self.load_parts(cx, &model, &options)?;
        Ok(Some(Loaded { package: Arc::new(package), rig: Arc::new(rig), parts }))
    }

    pub fn load_parts(&self, cx: &TaskContext, model: &ProjectModel, options: &ReadOptions) -> Result<Vec<RiggedPart>> {
        let mut result = vec![];
        for (mesh, part) in &self.parts {
            cx.check()?;
            let mut rig = None;
            if part.attachment.is_none() {
                let Some(container) = part.container.as_ref() else { continue };
                match read(model, options, container, &part.name) {
                    Ok(value) => rig = value.map(Arc::new),
                    Err(error) => tracing::warn!("Could not load the rig of {}: {error}", part.name),
                }
            }
            result.push(RiggedPart { mesh: mesh.clone(), rig, part: part.clone() });
        }
        Ok(result)
    }
}

fn read(model: &ProjectModel, options: &ReadOptions, path: &VfsPath, name: &str) -> Result<Option<ModelRig>> {
    let Some(bytes) = model.files.fs().try_read(path)? else { return Ok(None) };
    Ok(ModelRig::read(model.descriptor.project_type, bytes.to_vec(), name, options)?)
}
