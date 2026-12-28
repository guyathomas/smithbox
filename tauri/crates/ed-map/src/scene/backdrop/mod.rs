//! A read-only map for an editor that draws one behind its own work.
//! Use the open Map Editor snapshot when it exists, without opening an
//! editor view, changing its selection or creating a map document.
//! C# CutsceneMapBackdrop and GparamUniverse.
mod source;

use ed_preview::{
    composition::{is_composite, Characters},
    wardrobe::Clothes,
};
use sb_contract::{AppError, Result, TaskContext};
use sb_fields::Object;
use sb_maps::read::{entries, find_map, open_map, MapFile, MapReader};
use sb_project::{
    locators::{asset_map_id, models, textures, ResourceDescriptor},
    project_model::ProjectModel,
    vfs::Text,
};
use sb_render::{
    editor::Assets,
    flver_model::ModelResource,
    mesh_proxies::{MeshLook, MeshProxy, MeshSource},
    resources::{Kind, Kinds, Load, LoadOptions},
    viewport_host::Stage,
};
use sb_settings::{localization::Argument, Localization, RenderFilter, Settings};
use sb_viewport::BoundingBox;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

pub(super) use source::shadows;
pub use source::{model, npc_masks, world};

#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// Also load objects, assets and the games' supported trees.
    pub assets: bool,
    /// Also load enemies, including their equipment.
    pub characters: bool,
    /// Replace previously cached geometry and textures.
    pub reload: bool,
}

pub struct Part {
    /// Zero-based index in the MSB's full part list, before filtering.
    pub index: usize,
    pub name: String,
    pub piece: bool,
    pub character: bool,
    pub mesh: Arc<MeshProxy>,
}

pub struct Backdrop {
    pub parts: Vec<Part>,
}
impl Backdrop {
    /// Fit to the map pieces when available. A distant decorative object
    /// shouldn't make the playable area as small as a single pixel.
    pub fn bounds(&self) -> Option<BoundingBox> {
        let bounds = |only_pieces: bool| {
            self.parts
                .iter()
                .filter(|p| !only_pieces || p.piece)
                .filter_map(|p| p.mesh.bounds())
                .reduce(BoundingBox::combine)
        };
        bounds(true).or_else(|| bounds(false))
    }
    pub fn show(&self, visible: bool) {
        for part in &self.parts {
            part.mesh.change(|look| look.visible = visible);
        }
    }
}

pub fn read(cx: &TaskContext, map: &str) -> Result<MapFile> {
    let (reader, info, open) = cx.read(|p| {
        let project = p.parts.get::<ProjectModel>()?;
        let info = find_map(project, map).ok_or_else(|| AppError::not_found("The map isn't available"))?;
        let words = p.shared.get::<Localization>();
        let text: Text = Arc::new(move |key, args| {
            let args = args.iter().map(|v| v as &dyn Argument).collect::<Vec<_>>();
            words.format(key, &args)
        });
        let reader = MapReader::new(project, &p.shared.get::<Settings>(), &text);
        let open = open_map(p, &info.name);
        Ok((reader, info, open))
    })?;
    cx.check()?;
    reader.read_open_or_saved(&info, open.as_deref())
}

fn wait(cx: &TaskContext, stage: &Stage, load: Load) -> Result<()> {
    while !load.wait(Duration::from_millis(60)) {
        cx.check()?;
        if !stage.viewport.is_open() {
            return Err(AppError::cancelled());
        }
    }
    cx.check()
}

struct Resources<'a> {
    assets: &'a Assets,
    stage: &'a Stage,
    models: HashSet<ResourceDescriptor>,
    textures: HashSet<ResourceDescriptor>,
    costumes: HashMap<i32, Clothes>,
    pending: Vec<Load>,
    texturing: bool,
}
impl Resources<'_> {
    fn model(&mut self, file: ResourceDescriptor, look: MeshLook) -> Option<Arc<MeshProxy>> {
        let pool = self.assets.resources.default_pool();
        let name = file.name();
        if name.is_empty() {
            return None;
        }
        let model = pool.find::<ModelResource>(&name);
        self.models.insert(file);
        let mesh = MeshProxy::new(&self.stage.scene, [MeshSource::resource(&model)], look);
        Some(Arc::new(mesh))
    }
    fn enemy(
        &mut self,
        cx: &TaskContext,
        part: &dyn Object,
        name: &str,
        model: &str,
        look: MeshLook,
    ) -> Result<Option<Arc<MeshProxy>>> {
        if !model.starts_with('c') {
            return Ok(None);
        }
        let pool = self.assets.resources.default_pool();
        let project = pool.project();
        self.textures.insert(textures::character_textures(project, model));
        if is_composite(model) {
            let row = source::integer(part, &["CharaInitID", "CharaInitParamId"]);
            if let std::collections::hash_map::Entry::Vacant(slot) = self.costumes.entry(row) {
                let style = cx.read(|p| Ok(Characters::of(p)?.of_row(row, None)))?;
                slot.insert(Clothes::prepare(cx, &style)?);
            }
            let costume = &self.costumes[&row];
            let Some(character) = costume.draw(&self.assets.resources, &self.stage.scene, look, name, self.texturing)
            else {
                return Ok(None);
            };
            self.pending.push(character.load);
            Ok(Some(Arc::new(character.proxy)))
        } else {
            let file = models::character(project, model);
            let npc = source::integer(part, &["NPCParamID", "NpcParamId"]);
            let masks = if npc > 0 { cx.read(|p| Ok(npc_masks(p, npc)))? } else { None };
            let mesh = self.model(file, look);
            if let Some(mesh) = &mesh {
                mesh.change_source(0, |look| look.filter.masks = masks);
            }
            Ok(mesh)
        }
    }
    fn finish(mut self, cx: &TaskContext, map: &str, reload: bool) -> Result<()> {
        let pool = self.assets.resources.default_pool();
        let mut options = LoadOptions {
            kinds: Kinds::of(Kind::Model) | Kinds::of(Kind::Texture),
            reload,
            job: Some(map.to_owned()),
            ..Default::default()
        };
        self.pending.push(pool.load_assets(&self.models, &options, false));
        wait(cx, self.stage, Load::all(self.pending))?;
        if self.texturing {
            options.kinds = Kinds::of(Kind::Texture);
            wait(cx, self.stage, pool.load_assets(&self.textures, &options, false))?;
            wait(cx, self.stage, self.assets.resources.load_missing_textures())?;
        }
        Ok(())
    }
}

/// Prepare hidden geometry on a worker. Show the parts only after the
/// caller has checked its viewport lease and current map selection.
pub fn load(
    cx: &TaskContext,
    assets: &Assets,
    stage: &Stage,
    map: &str,
    file: &MapFile,
    options: Options,
) -> Result<Backdrop> {
    let settings = cx.shared().get::<Settings>();
    assets.settings(&settings.viewport);
    let pool = assets.resources.default_pool();
    let project = pool.project();
    let folder = asset_map_id(project, map).unwrap_or_else(|| map.to_owned());
    let trees = cx.read(|p| {
        let names = p.parts.get::<sb_maps::meta::MapData>().ok().map(|data| data.speed_trees.clone());
        Ok(names.unwrap_or_default())
    })?;
    let mut resources = Resources {
        assets,
        stage,
        models: HashSet::new(),
        textures: HashSet::new(),
        costumes: HashMap::new(),
        pending: vec![],
        texturing: settings.viewport.Viewport_Enable_Texturing,
    };
    resources.textures.extend(textures::map_textures(project, &folder));
    resources.textures.extend(source::common_textures(project.descriptor.project_type));
    let mut models_for_textures = Vec::new();
    let mut parts = vec![];
    for (index, entry) in entries(file.parts()).enumerate() {
        cx.check()?;
        let kind = entry.kind().name;
        let Some(model) = model(entry) else { continue };
        let tree = trees.contains(&model);
        let Some(filter) = source::filter(project.descriptor.project_type, kind, tree, options) else {
            continue;
        };
        let piece = filter == RenderFilter::MapPiece;
        let character = filter == RenderFilter::Character;
        let (casts_shadow, receives_shadow) =
            source::shadows(entry, !character && settings.viewport.Viewport_Shadows_Use_Msb_Flags);
        let look = MeshLook {
            visible: false,
            world: world(entry),
            filter,
            casts_shadow,
            receives_shadow,
            ..Default::default()
        };
        let mesh = if character {
            resources.enemy(cx, entry, entry.name(), &model, look)?
        } else {
            let descriptor = if piece {
                let Some(asset) = models::map_asset_name(project, &folder, &model) else {
                    continue;
                };
                models::map_piece(project, &folder, &asset)
            } else {
                models_for_textures.push(model.clone());
                models::object(project, &model)
            };
            resources.model(descriptor, look)
        };
        if let Some(mesh) = mesh {
            parts.push(Part { index, name: entry.name().to_owned(), piece, character, mesh });
        }
    }
    if resources.texturing {
        source::collect_textures(project, models_for_textures, &settings, &mut resources.textures);
    }
    resources.finish(cx, map, options.reload)?;
    Ok(Backdrop { parts })
}
