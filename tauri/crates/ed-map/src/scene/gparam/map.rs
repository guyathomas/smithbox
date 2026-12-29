//! Geometry and the local lighting resources of a single read-only map.
use super::Renderer;
use crate::scene::{backdrop, irradiance, lightmaps, lights::Lamp};
use crate::{
    companion,
    entities::own_transform,
    session::{self, MapSource},
};
use sb_contract::{AppError, Result, TaskContext};
use sb_maps::read::find_map;
use sb_project::{project_model::ProjectModel, vfs::Text};
use sb_render::scene_pipeline::LightingProfile;
use sb_settings::{localization::Argument, Localization, Settings};
use std::sync::Arc;

pub(super) struct Map {
    pub name: String,
    pub geometry: backdrop::Backdrop,
    pub lamps: Vec<Lamp>,
    pub sources: Option<Arc<irradiance::Sources>>,
    pub lightmaps: Option<Arc<lightmaps::Map>>,
}

fn source(cx: &TaskContext, name: &str, settings: &Arc<Settings>) -> Result<MapSource> {
    let words = cx.shared().get::<Localization>();
    let text: Text = Arc::new(move |key, args| {
        let args = args.iter().map(|arg| arg as &dyn Argument).collect::<Vec<_>>();
        words.format(key, &args)
    });
    cx.read(|p| {
        let model = p.parts.get::<ProjectModel>()?;
        let map = find_map(model, name).ok_or_else(|| AppError::not_found("The selected map is unavailable"))?;
        Ok(MapSource { map, model: model.clone(), settings: settings.clone(), text })
    })
}

impl Map {
    pub(super) fn load(
        cx: &TaskContext,
        renderer: &Renderer,
        settings: &Arc<Settings>,
        name: &str,
        reload: bool,
    ) -> Result<Arc<Self>> {
        let file = backdrop::read(cx, name)?;
        let source = source(cx, name, settings)?;
        let game = source.model.descriptor.project_type;
        let profile = LightingProfile::of(game);
        let lamps = session::preview_lights(cx, &source)?
            .into_iter()
            .map(|light| Lamp::btl(game, &light, &own_transform(&light).matrix(), true))
            .collect();
        cx.check()?;
        let (atlas, probes) = companion::preview_lighting(&source);
        let sources = irradiance::Sources::for_preview(game, name, &file, probes);
        let options = backdrop::Options {
            assets: settings.gparam_editor.GparamEditor_Viewport_Load_Assets,
            characters: false,
            reload,
        };
        let geometry = backdrop::load(cx, &renderer.assets, &renderer.stage, name, &file, options)?;
        let lightmaps =
            if profile.has_dol_lightmaps { lightmaps::Map::for_preview(name, &file, &geometry, &atlas) } else { None };
        Ok(Arc::new(Self { name: name.to_owned(), geometry, lamps, sources, lightmaps }))
    }

    pub(super) fn bind(&self, lightmaps: Option<&lightmaps::Bindings>) {
        for part in self.geometry.parts.iter().filter(|p| p.piece) {
            let binding = lightmaps.and_then(|bindings| bindings.binding(u32::try_from(part.index).ok()?));
            part.mesh.change(|look| look.lightmaps = binding.map(|b| b.0));
        }
    }
}
