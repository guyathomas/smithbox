//! A face owns its models rather than editing the shared resources used
//! by other views. The worker retains the rest pose and material originals.
//! The draw thread sees only the pending vertex transfers and frame bounds.
use std::{sync::Arc, time::Duration};

use ed_preview::{
    animation::{Source, Target},
    composition::{is_head, PartSource, BUNDLE_HEAD, COMPOSITE_MODEL, SHARED_HEAD},
    wardrobe::Clothes,
};
use sb_contract::{AppError, Result, TaskContext};
use sb_project::{
    locators::models,
    project_model::{containers_game, read_options},
};
use sb_render::{
    flver_model::ModelResource,
    mesh_proxies::{MeshLook, MeshProxy, MeshSource},
    resources::{AccessLevel, Kind, Kinds, Load, LoadOptions, OwnedPool},
};
use sb_resources::animation_data::ModelKind;
use sb_settings::{Localization, RenderFilter, Settings};

use super::{
    camera::Bounds,
    shape::{Part, Shape, Upload},
    snapshot::{Key, Snapshot},
    texture::Texture,
    tint::{self, Tint},
    Scene,
};

#[derive(Default)]
pub struct FrameData {
    pub bounds: Bounds,
    pub upload: Upload,
}

pub struct Drawn {
    pub key: Key,
    pub target: Option<Arc<Target>>,
    pub bounds: Bounds,
    mesh: Arc<MeshProxy>,
    shape: Shape,
    tint: Tint,
    texture: Texture,
    previous: Option<Vec<f32>>,
    loaded: usize,
    warnings: Vec<String>,
    pool: OwnedPool,
}

fn wait(cx: &TaskContext, scene: &Scene, load: &Load) -> Result<()> {
    while !load.wait(Duration::from_millis(100)) {
        cx.check()?;
        if !scene.stage.viewport.is_open() {
            return Err(AppError::not_found("The face viewport is closed"));
        }
    }
    cx.check()
}

impl Drawn {
    pub fn build(cx: &TaskContext, scene: &Scene, snapshot: &Snapshot) -> Result<Self> {
        let key = &snapshot.key;
        let appearance = &key.appearance;
        let clothes = Clothes::prepare(cx, appearance)?;
        let resources = &scene.assets.resources;
        let pool = resources.new_pool("FaceGen", false);
        let project = pool.project();
        let handles: Vec<_> = clothes.parts.iter().map(|p| pool.find::<ModelResource>(&p.source.name())).collect();
        let sources = handles.iter().map(MeshSource::resource);
        let look = MeshLook { visible: false, filter: RenderFilter::Meshes, ..Default::default() };
        let mesh = Arc::new(MeshProxy::new(&scene.stage.scene, sources, look));
        for (i, part) in clothes.parts.iter().enumerate() {
            mesh.change_source(i, |look| {
                look.filter = part.filter.clone();
                look.attach = part.attach;
            });
        }
        let job = cx.shared().get::<Localization>().get("FACEGEN_Load_Job_Parts").to_owned();
        let kinds =
            if key.texturing { Kinds::of(Kind::Model) | Kinds::of(Kind::Texture) } else { Kinds::of(Kind::Model) };
        let options = LoadOptions { kinds, access: AccessLevel::Full, job: Some(job.clone()), ..Default::default() };
        let mut loads: Vec<_> = clothes
            .parts
            .iter()
            .map(|part| match &part.source {
                PartSource::Part(asset) => pool.load_asset::<ModelResource>(asset, &options),
                PartSource::Container { file, .. } => pool.load_container(file, &options),
            })
            .collect();
        if key.texturing {
            let options = LoadOptions { kinds: Kinds::of(Kind::Texture), job: Some(job.clone()), ..Default::default() };
            if let Some(common) = &clothes.common {
                loads.push(pool.load_assets([common], &options, false))
            }
            let shared = appearance
                .parts
                .iter()
                .any(|part| part.name.eq_ignore_ascii_case(SHARED_HEAD) || part.name.eq_ignore_ascii_case(BUNDLE_HEAD));
            if let Some(path) = snapshot.bundle.path().filter(|_| shared) {
                loads.push(pool.load_container(path, &options));
            }
        }
        let load = Load::all(loads);
        resources.track(&job, &load);
        wait(cx, scene, &load)?;
        if key.texturing {
            resources.load_missing_textures();
        }
        let head = key
            .fields
            .iter()
            .filter_map(|p| p.model.as_deref())
            .find(|name| is_head(name))
            .or(appearance.head.as_deref());
        let mut warnings = Vec::new();
        let mut bounds = Bounds { body: mesh.bounds(), head: None };
        let models: Vec<_> = handles.iter().map(|handle| handle.get()).collect();
        let mut parts = Vec::new();
        for ((part, description), loaded) in appearance.parts.iter().zip(&clothes.parts).zip(&models) {
            let Some(model) = loaded else {
                warnings.push(part.name.clone());
                continue;
            };
            if Some(part.name.as_str()) == head && !model.meshes.is_empty() {
                bounds.head = Some(model.bounds)
            }
            let path = match &description.source {
                PartSource::Part(asset) => asset.container(project),
                PartSource::Container { file, .. } => Some(file.clone()),
            };
            parts.push(Part { name: &part.name, path, model });
        }
        let options = read_options(containers_game(project.descriptor.project_type)?, &cx.shared().get::<Settings>());
        let shape = Shape::new(project, &snapshot.bundle, &options, &parts, &mut warnings);
        let tint = Tint::new(&pool, &parts, &key.fields);
        let container = models::character(project, COMPOSITE_MODEL).container(project);
        let target = container.filter(|_| !parts.is_empty()).map(|container| {
            let source = Source::new(COMPOSITE_MODEL, ModelKind::Character, container);
            Arc::new(Target::new(source, vec![]).with_parts(&mesh, clothes.animated))
        });
        scene.stage.card.resources.geometry.flush();
        Ok(Self {
            key: key.clone(),
            bounds,
            loaded: parts.len(),
            target,
            mesh,
            shape,
            tint,
            texture: Texture::default(),
            previous: None,
            warnings,
            pool,
        })
    }

    pub fn apply(&mut self, cx: &TaskContext, scene: &Scene, snapshot: &mut Snapshot) -> Result<()> {
        let picture = &mut snapshot.picture;
        picture.warnings.clone_from(&self.warnings);
        picture.loaded = self.loaded;
        picture.morphs = self.shape.len();
        let face = match &snapshot.texture {
            Some(recipe) if self.tint.needs_face && self.key.texturing => {
                match self.texture.update(&scene.stage.card.resources.textures, &snapshot.bundle, recipe) {
                    Ok(value) => value,
                    Err(error) => {
                        picture.warnings.push(error);
                        None
                    }
                }
            }
            _ => None,
        };
        picture.texture = face.is_some();
        let decal = if let Some(part) = snapshot.colors.decal().filter(|_| self.tint.needs_decal && self.key.texturing)
        {
            let (texture, load) = tint::decal(&self.pool, &part);
            wait(cx, scene, &load)?;
            Some(texture)
        } else {
            None
        };
        self.tint.apply(&snapshot.colors, face, decal);
        let changed = self.previous != snapshot.shape;
        let update = changed.then(|| self.shape.prepare(snapshot.shape.as_deref().unwrap_or_default()));
        self.previous.clone_from(&snapshot.shape);
        let mut data = scene.data.lock();
        data.bounds = self.bounds;
        if let Some(update) = update {
            data.upload = update
        }
        if !self.mesh.look().visible {
            self.mesh.change(|look| look.visible = true)
        }
        Ok(())
    }
}
